//! Entregar o instalador baixado e saber como o KeyTune foi instalado
//! (`install_info.py` e `launch_installer_update` do `service.py`).

use std::fs;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use crate::registry::{Registry, Root};
use crate::{UpdateError, pending};
use keytune_core::i18n::tr;

/// As opções do instalador silencioso. O `[Run]` do instalador abre o KeyTune de novo.
pub const SILENT_FLAGS: [&str; 5] = ["/VERYSILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCANCEL"];
/// Quanto esperar para ver se o instalador morreu ao abrir.
const STARTUP_CHECK: Duration = Duration::from_secs(2);
const INSTALL_KEY: &str = r"Software\KeyTune";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallInfo {
    pub install_dir: String,
    /// `user` ou `machine`.
    pub mode: String,
}

/// O que o instalador do Windows gravou em `Software\KeyTune`, ou `None` se o
/// KeyTune não foi instalado por ele.
pub fn read_install_info_from(registry: &dyn Registry) -> Option<InstallInfo> {
    [(Root::CurrentUser, "user"), (Root::LocalMachine, "machine")].into_iter().find_map(|(root, default_mode)| {
        let read = |name: &str| registry.get_string(root, INSTALL_KEY, name).map(|value| value.trim().to_owned());
        let install_dir = read("InstallDir").filter(|value| !value.is_empty())?;
        let mode = read("InstallMode").filter(|value| !value.is_empty()).unwrap_or_else(|| default_mode.to_owned());
        Some(InstallInfo { install_dir, mode })
    })
}

pub fn read_install_info() -> Option<InstallInfo> {
    read_install_info_from(&crate::registry::system())
}

/// Só o KeyTune empacotado para Windows se atualiza sozinho. Uma versão de
/// desenvolvimento (a de depuração) não.
pub fn can_self_update() -> bool {
    cfg!(windows) && !cfg!(debug_assertions)
}

pub fn unsupported_install_message() -> String {
    tr("A instalação automática só está disponível na versão do Windows empacotada.")
}

/// Falha cedo se o instalador morrer logo ao abrir (bloqueio, erro de início).
///
/// Sem isso o KeyTune fecharia para atualizar e nada o reabriria. O código 0 é
/// normal (o setup pode reabrir a si mesmo com permissão de administrador); só um
/// código de erro conta.
fn ensure_it_did_not_fail_at_once(child: &mut Child) -> std::io::Result<()> {
    let started = Instant::now();
    while started.elapsed() < STARTUP_CHECK {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other(format!("o instalador saiu com {status}")))
            };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Abre o instalador pedindo permissão de administrador (`runas`).
#[cfg(windows)]
fn launch_elevated(installer: &Path, args: &[&str]) -> std::io::Result<()> {
    use std::ffi::c_void;
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            window: *mut c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
    let folder = installer.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
    let (operation, file) = (wide("runas"), wide(&installer.to_string_lossy()));
    let (parameters, directory) = (wide(&args.join(" ")), wide(&folder));
    // SAFETY: todos os textos terminam em zero e valem durante a chamada.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            directory.as_ptr(),
            1,
        )
    };
    if result <= 32 { Err(std::io::Error::other(format!("ShellExecuteW falhou com {result}"))) } else { Ok(()) }
}

#[cfg(not(windows))]
fn launch_elevated(_: &Path, _: &[&str]) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Quem de fato abre o instalador. O de verdade cria o processo; os testes só anotam o que
/// seria aberto, com que opções, de onde e se com permissão de administrador.
pub trait InstallerLauncher {
    fn launch(&self, installer: &Path, working_dir: &Path, args: &[&str], elevated: bool) -> std::io::Result<()>;
}

/// Abre o instalador como o Windows abriria: um processo seu, ou `runas` para todos os usuários.
pub struct SystemLauncher;

impl InstallerLauncher for SystemLauncher {
    fn launch(&self, installer: &Path, working_dir: &Path, args: &[&str], elevated: bool) -> std::io::Result<()> {
        if elevated {
            return launch_elevated(installer, args);
        }
        let mut child = Command::new(installer).args(args).current_dir(working_dir).spawn()?;
        ensure_it_did_not_fail_at_once(&mut child)
    }
}

/// Roda o instalador baixado em silêncio, para atualizar no lugar.
///
/// O instalador fecha o KeyTune que está aberto, troca os arquivos e o abre de
/// novo. Uma instalação para todos os usuários precisa de administrador, então
/// nesse caso o instalador é aberto com `runas`.
pub fn launch_installer_update(
    installer: &Path,
    storage: &Path,
    target_version: &str,
    needs_elevation: bool,
) -> Result<(), UpdateError> {
    if !can_self_update() {
        return Err(UpdateError::failed(unsupported_install_message()));
    }
    launch_installer_update_with(&SystemLauncher, installer, storage, target_version, needs_elevation)
}

/// O mesmo caminho de `launch_installer_update`, com o lançador à escolha (e sem a regra de
/// só atualizar a versão empacotada): copia o instalador para fora da pasta do download,
/// anota a atualização pendente e o abre com `SILENT_FLAGS`.
pub fn launch_installer_update_with(
    launcher: &dyn InstallerLauncher,
    installer: &Path,
    storage: &Path,
    target_version: &str,
    needs_elevation: bool,
) -> Result<(), UpdateError> {
    let installer = crate::resolve(installer);
    if !installer.is_file() {
        return Err(UpdateError::failed(tr("Não foi possível encontrar o arquivo baixado.")));
    }
    let unavailable = || UpdateError::failed(tr("Não foi possível abrir o instalador da atualização."));
    // Fora da pasta do download, que pode ser limpa enquanto o instalador roda.
    let runner = tempfile::Builder::new().prefix("keytune-setup-runner-").tempdir().map_err(|_| unavailable())?.keep();
    let runner_installer = runner.join(installer.file_name().unwrap_or_default());
    fs::copy(&installer, &runner_installer).map_err(|_| unavailable())?;

    pending::record(storage, target_version, keytune_core::constants::APP_VERSION);
    if launcher.launch(&runner_installer, &runner, &SILENT_FLAGS, needs_elevation).is_err() {
        pending::clear(storage);
        return Err(unavailable());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::fake::Memory;

    #[test]
    fn the_installer_marker_says_where_and_for_whom() {
        let registry = Memory::default();
        assert_eq!(read_install_info_from(&registry), None);
        registry.set_string(INSTALL_KEY, "InstallDir", r"C:\Users\ana\AppData\Local\Programs\KeyTune").unwrap();
        let info = read_install_info_from(&registry).unwrap();
        assert_eq!(info.install_dir, r"C:\Users\ana\AppData\Local\Programs\KeyTune");
        assert_eq!(info.mode, "user");
        registry.set_string(INSTALL_KEY, "InstallMode", "machine").unwrap();
        assert_eq!(read_install_info_from(&registry).unwrap().mode, "machine");
    }

    #[test]
    fn an_empty_install_dir_does_not_count() {
        let registry = Memory::default();
        registry.set_string(INSTALL_KEY, "InstallDir", "  ").unwrap();
        assert_eq!(read_install_info_from(&registry), None);
    }

    #[test]
    fn the_silent_flags_match_the_python_updater() {
        assert_eq!(SILENT_FLAGS.join(" "), "/VERYSILENT /SP- /SUPPRESSMSGBOXES /NORESTART /NOCANCEL");
    }

    #[test]
    fn a_debug_build_does_not_update_itself() {
        if cfg!(debug_assertions) {
            assert!(!can_self_update());
        }
    }
}
