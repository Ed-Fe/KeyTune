//! Atualização do programa (`update/` e `frames/update.py` do Python).
//!
//! "Ajuda > Verificar atualizações" e a verificação automática, dois segundos
//! depois de a janela estar em uso. A rede e o disco ficam em outra thread; aqui
//! só há as janelas e os avisos.

mod available;
mod download;
mod reader;
mod texts;

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use keytune_core::constants::APP_VERSION;
use keytune_core::i18n::tr;
use keytune_update::links::{self, Route};
use keytune_update::release::{Context, UpdateInfo};
use keytune_update::{UpdateError, install, pending, portable, service};
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::sounds::Sound;

const MARGIN: i32 = 12;
/// A verificação automática espera a janela se acomodar.
const STARTUP_CHECK_DELAY: Duration = Duration::from_millis(2000);

/// O que o usuário vê numa verificação que terminou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Failed(String),
    UpToDate,
    Available(Box<UpdateInfo>),
}

thread_local! {
    /// Uma verificação por vez; só a thread da tela mexe.
    static CHECKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STARTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    if command != "check_updates" {
        return false;
    }
    check(app, true);
    true
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(app: &Rc<App>) {
    if STARTED.replace(true) {
        return;
    }
    warn_about_portable_storage();
    if !install::can_self_update() {
        return;
    }
    clean_python_leftovers(app);
    let failed = pending::take_failed_update(&app.storage, APP_VERSION);
    // Nada disto pede pressa: a pessoa já está usando o programa.
    app.in_background(
        "update-wait",
        || std::thread::sleep(STARTUP_CHECK_DELAY),
        move |app, ()| {
            if let Some(failed) = failed {
                warn_about_failed_update(app, &failed);
            }
            check(app, false);
        },
    );
}

/// Cópia portátil sem permissão para gravar em `data`: avisa onde os dados ficam.
/// O aviso espera a janela aparecer, como no Python.
fn warn_about_portable_storage() {
    let Some((portable_path, _)) = keytune_core::paths::portable_storage_warning() else { return };
    let local_path = keytune_core::paths::storage_dir();
    crate::app::post(move |app| {
        let text = keytune_core::tr!(
            "A pasta de dados portátil {portable_path} está em modo somente leitura. Os dados ficarão neste computador, em {local_path}.",
            portable_path = portable_path.display(),
            local_path = local_path.display()
        );
        MessageDialog::builder(&app.ui.frame, &text, &tr("Versão portátil"))
            .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning)
            .build()
            .show_modal();
    });
}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {}

/// Com o KeyTune como navegador padrão, um link que não é do YouTube vai para o
/// navegador de verdade e o programa nem abre. `true` se o link foi tratado.
pub fn route_link(paths: &[String], folder: &Path) -> bool {
    match keytune_update::links::route_launch(paths, folder) {
        Route::Continue => false,
        Route::Forwarded => true,
        Route::NoBrowser => {
            warn_without_browser(folder);
            true
        }
    }
}

/// Nenhum navegador aceitou o link: avisa na língua da pessoa e sai.
fn warn_without_browser(folder: &Path) {
    let settings = keytune_core::settings::Settings::load(folder);
    let chosen = settings.text("language");
    let language = if chosen.is_empty() { crate::system_language() } else { chosen.to_owned() };
    keytune_core::i18n::activate(&crate::locale_dir(), &language);
    show_error_box(&links::no_browser_message());
}

/// Uma caixa de erro do Windows, antes de a interface existir.
fn show_error_box(message: &str) {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn MessageBoxW(window: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
        let (text, caption) = (wide(message), wide(keytune_core::constants::APP_TITLE));
        // SAFETY: os dois textos terminam em zero e valem durante a chamada.
        unsafe { MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10) };
    }
    #[cfg(not(windows))]
    eprintln!("{message}");
}

/// Numa pasta portátil que veio da versão em Python, a pasta `_internal` não serve mais.
fn clean_python_leftovers(app: &Rc<App>) {
    let Some(folder) = keytune_core::paths::portable_dir() else { return };
    app.in_background("update-clean", move || portable::clean_python_leftovers(&folder), |_, _| {});
}

fn warn_about_failed_update(app: &Rc<App>, failed: &pending::PendingUpdate) {
    let portable = keytune_core::paths::portable_dir().is_some();
    let message = texts::failed_update(&failed.target_version, &failed.current_version, portable);
    app.announce(message.clone(), Notice::Errors);
    dialogs::warn(&app.ui.frame, &tr("Atualizações"), &message);
}

/// Uma caixa de mensagem com o título "Atualizações".
fn notify(app: &App, text: &str, icon: MessageDialogStyle) {
    MessageDialog::builder(&app.ui.frame, text, &tr("Atualizações"))
        .with_style(MessageDialogStyle::OK | icon)
        .build()
        .show_modal();
}

/// Vê se há versão nova. `manual` é o pedido do menu; o automático só fala se houver.
fn check(app: &Rc<App>, manual: bool) {
    if CHECKING.get() {
        if manual {
            notify(app, &tr("A verificação já está em andamento."), MessageDialogStyle::IconInformation);
        }
        return;
    }
    CHECKING.set(true);
    if manual {
        app.status(&tr("Verificando atualizações..."));
    }
    // Lido aqui, na thread da tela; a verificação roda em outra.
    let channel = app.state.borrow().settings.text("update_channel").to_owned();
    app.in_background(
        "update-check",
        move || look_for_update(&channel),
        move |app, verdict| {
            CHECKING.set(false);
            finish_check(app, manual, verdict);
        },
    );
}

/// O trabalho da outra thread. Um erro de qualquer tipo vira uma mensagem.
fn look_for_update(channel: &str) -> Verdict {
    let work = std::panic::AssertUnwindSafe(|| service::check_for_update(channel));
    match std::panic::catch_unwind(work) {
        Ok(Ok(Some(info))) => Verdict::Available(Box::new(info)),
        Ok(Ok(None)) => Verdict::UpToDate,
        Ok(Err(UpdateError::Failed(message))) => Verdict::Failed(message),
        Ok(Err(UpdateError::Cancelled)) | Err(_) => Verdict::Failed(tr("Não foi possível verificar as atualizações.")),
    }
}

fn finish_check(app: &Rc<App>, manual: bool, verdict: Verdict) {
    match verdict {
        Verdict::Failed(message) => {
            if manual {
                notify(app, &message, MessageDialogStyle::IconError);
            }
            app.status("");
        }
        Verdict::UpToDate => {
            if manual {
                notify(app, &tr("Você já está na versão mais recente."), MessageDialogStyle::IconInformation);
            }
            app.status(&tr("Você está na versão mais recente."));
        }
        Verdict::Available(info) => {
            app.status(&keytune_core::tr!("Atualização disponível: versão {version}.", version = info.latest_version));
            offer(app, &info);
        }
    }
}

/// Mostra as novidades e, se a pessoa quiser, baixa e instala.
fn offer(app: &Rc<App>, info: &UpdateInfo) {
    let context = Context::current();
    let can_install = install::can_self_update();
    let (install_message, confirm_label) = if context.portable && can_install {
        (
            tr(
                "Esta é a versão portátil. A atualização troca os arquivos desta pasta, mantém o portable.ini e a pasta data, e abre o KeyTune de novo. O instalador do Windows não é usado.",
            ),
            tr("&Baixar e atualizar"),
        )
    } else if can_install {
        (String::new(), String::new())
    } else {
        (install::unsupported_install_message(), String::new())
    };
    app.play_sound(Sound::UpdateAvailable);
    let offer = available::Offer { info, install_message: &install_message, confirm_label: &confirm_label };
    if !available::ask(&app.ui.frame, &offer) {
        return;
    }
    if !can_install {
        notify(app, &install::unsupported_install_message(), MessageDialogStyle::IconInformation);
        return;
    }
    download_and_install(app, info, context);
}

fn download_and_install(app: &Rc<App>, info: &UpdateInfo, context: Context) {
    match download::run(app, info.clone(), context.clone()) {
        download::Outcome::Done(archive) => install_and_restart(app, info, &context, &archive),
        download::Outcome::Cancelled => app.announce(tr("Download da atualização cancelado."), Notice::Errors),
        download::Outcome::Failed(message) => notify(app, &message, MessageDialogStyle::IconError),
    }
}

/// Entrega o arquivo baixado ao instalador (ou ao atualizador portátil) e fecha o programa.
fn install_and_restart(app: &Rc<App>, info: &UpdateInfo, context: &Context, archive: &Path) {
    // O que a pessoa mudou até aqui precisa estar no disco antes de o programa fechar.
    app.save_settings();
    app.save_session();
    let (archive, storage) = (archive.to_path_buf(), app.storage.clone());
    let (version, portable) = (info.latest_version.clone(), context.portable);
    // Copiar o instalador e esperar para ver se ele abriu leva alguns segundos: fora da tela.
    let work = move || {
        let launched = launch_update(&archive, &storage, &version, portable);
        discard_download(&archive);
        launched
    };
    app.in_background("update-launch", work, move |app, launched| {
        if let Err(error) = launched {
            notify(app, &error.to_string(), MessageDialogStyle::IconError);
            return;
        }
        let (spoken, status) = restart_messages(portable);
        app.announce(spoken, Notice::Confirmations);
        app.status(&status);
        // Reiniciando, não há o que confirmar nem som de despedida, e a bandeja não esconde.
        app.ending_session.set(true);
        app.exit();
    });
}

/// Abre o instalador ou o atualizador portátil. Roda fora da thread da tela.
fn launch_update(archive: &Path, storage: &Path, version: &str, is_portable: bool) -> Result<(), UpdateError> {
    if is_portable {
        portable::launch_portable_update(archive, storage, version)
    } else {
        let machine = install::read_install_info().is_some_and(|install| install.mode == "machine");
        install::launch_installer_update(archive, storage, version, machine)
    }
}

/// O aviso falado e o da barra de status quando o programa vai fechar para atualizar.
fn restart_messages(portable: bool) -> (String, String) {
    if portable {
        (
            tr("Atualização baixada. O player será fechado para trocar os arquivos e aberto de novo."),
            tr("Atualização baixada. Fechando para atualizar..."),
        )
    } else {
        (
            tr("Atualização baixada. O player será reiniciado para concluir a instalação."),
            tr("Atualização baixada. Reiniciando para instalar..."),
        )
    }
}

/// O instalador e o zip já foram copiados para onde vão rodar; a pasta do download sai.
fn discard_download(archive: &Path) {
    let folder = archive.parent();
    let ours =
        folder.and_then(Path::file_name).is_some_and(|name| name.to_string_lossy().starts_with("keytune-update-"));
    if let Some(folder) = folder.filter(|_| ours) {
        let _ = std::fs::remove_dir_all(folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portable_version_is_told_the_files_will_be_swapped() {
        let (spoken, status) = restart_messages(true);
        assert!(spoken.contains("trocar os arquivos"));
        assert_eq!(status, "Atualização baixada. Fechando para atualizar...");
    }

    #[test]
    fn the_installed_version_is_told_it_will_restart() {
        let (spoken, status) = restart_messages(false);
        assert!(spoken.contains("reiniciado"));
        assert_eq!(status, "Atualização baixada. Reiniciando para instalar...");
    }

    #[test]
    fn only_the_download_folder_of_this_program_is_removed() {
        let root = tempfile::tempdir().unwrap();
        let ours = root.path().join("keytune-update-abc");
        let other = root.path().join("minhas-coisas");
        for folder in [&ours, &other] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("KeyTune-Setup.exe"), b"x").unwrap();
        }
        discard_download(&ours.join("KeyTune-Setup.exe"));
        discard_download(&other.join("KeyTune-Setup.exe"));
        assert!(!ours.exists());
        assert!(other.join("KeyTune-Setup.exe").exists());
    }
}
