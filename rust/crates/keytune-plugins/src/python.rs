//! O Python que roda os plugins em processo separado.
//!
//! O KeyTune em Rust não traz um interpretador. Ele procura um Python do sistema
//! (3.10 ou mais novo), grava o worker embutido na pasta de dados e o inicia com
//! `python -I`, sem as variáveis de ambiente do usuário.

use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;

use crate::registry::InstalledPlugin;
use crate::service::{Launcher, plugin_environment};

/// O worker, igual em conteúdo ao `worker.py` da versão em Python.
pub const WORKER_SOURCE: &str = include_str!("worker/keytune_worker.py");
const WORKER_FILE: &str = "keytune_worker.py";
const MINIMUM_VERSION: (u32, u32) = (3, 10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Um Python que pode ser iniciado: o programa e os argumentos que vão antes do `-I`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonProgram {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
}

impl PythonProgram {
    fn plain(program: PathBuf) -> Self {
        Self { program, arguments: Vec::new() }
    }
}

/// Onde procurar. Separado do ambiente real para poder ser testado.
#[derive(Debug, Clone, Default)]
pub struct Roots {
    /// O programa indicado em `KEYTUNE_PYTHON`.
    pub explicit: Option<PathBuf>,
    /// As pastas do `PATH`.
    pub path: Vec<PathBuf>,
    /// Pastas que contêm `Python3*` (`%LOCALAPPDATA%\Programs\Python`, `C:\`, `%ProgramFiles%`).
    pub installations: Vec<PathBuf>,
    /// Pastas com o `py.exe`.
    pub launchers: Vec<PathBuf>,
}

impl Roots {
    pub fn from_environment() -> Self {
        let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        let local = variable("LOCALAPPDATA");
        let mut installations: Vec<PathBuf> = Vec::new();
        installations.extend(local.iter().map(|local| local.join("Programs").join("Python")));
        installations.extend(variable("ProgramFiles"));
        installations.push(PathBuf::from("C:\\"));
        let mut launchers: Vec<PathBuf> = variable("SystemRoot").into_iter().collect();
        launchers.extend(local.iter().map(|local| local.join("Programs").join("Python").join("Launcher")));
        Self {
            explicit: variable("KEYTUNE_PYTHON"),
            path: std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default(),
            installations,
            launchers,
        }
    }
}

fn executable(folder: &Path, name: &str) -> PathBuf {
    folder.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() })
}

/// O atalho `python.exe` da Microsoft Store só abre a loja: não serve.
fn is_store_stub(folder: &Path) -> bool {
    folder.to_string_lossy().to_lowercase().contains("windowsapps")
}

/// As pastas `Python3*` de uma instalação, da versão mais nova para a mais antiga.
fn installed_versions(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut found: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let digits = name.strip_prefix("python3")?.trim_start_matches('-');
            let minor = digits.chars().take_while(char::is_ascii_digit).collect::<String>();
            let minor: u32 = if minor.is_empty() { 0 } else { minor.parse().ok()? };
            Some((minor, entry.path()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, path)| path).collect()
}

/// Os Pythons possíveis, do mais indicado ao menos. Só confere se o arquivo existe.
pub fn candidates(roots: &Roots) -> Vec<PythonProgram> {
    let mut found: Vec<PythonProgram> = Vec::new();
    let mut add = |program: PythonProgram| {
        if program.program.is_file() && !found.contains(&program) {
            found.push(program);
        }
    };
    if let Some(explicit) = &roots.explicit {
        add(PythonProgram::plain(explicit.clone()));
    }
    for folder in roots.path.iter().filter(|folder| !is_store_stub(folder)) {
        for name in ["python", "python3"] {
            add(PythonProgram::plain(executable(folder, name)));
        }
    }
    for root in &roots.installations {
        for folder in installed_versions(root) {
            add(PythonProgram::plain(executable(&folder, "python")));
        }
    }
    for folder in roots.launchers.iter().chain(roots.path.iter().filter(|folder| !is_store_stub(folder))) {
        add(PythonProgram { program: executable(folder, "py"), arguments: vec!["-3".into()] });
    }
    found
}

/// A versão `(maior, menor)` do interpretador, ou `None` se ele não responder a tempo.
pub fn probe(program: &PythonProgram) -> Option<(u32, u32)> {
    let mut command = Command::new(&program.program);
    command
        .args(&program.arguments)
        .args(["-I", "-c", "import sys; print(sys.version_info[0], sys.version_info[1])"])
        .env_clear()
        .envs(plugin_environment())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::util::hide_window(&mut command);
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.by_ref().take(64).read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let text = reader.join().ok()?;
    if !status.success() {
        return None;
    }
    let mut numbers = text.split_whitespace().map(str::parse::<u32>);
    match (numbers.next(), numbers.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => Some((major, minor)),
        _ => None,
    }
}

/// O primeiro Python que responde e é novo o bastante.
pub fn find(roots: &Roots) -> Option<PythonProgram> {
    candidates(roots).into_iter().find(|program| probe(program).is_some_and(|version| version >= MINIMUM_VERSION))
}

/// Grava o worker se ele ainda não estiver igual ao embutido. Devolve o caminho.
pub fn write_worker(folder: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let path = folder.join(WORKER_FILE);
    if fs::read(&path).is_ok_and(|current| current == WORKER_SOURCE.as_bytes()) {
        return Ok(path);
    }
    let temporary = folder.join(format!("{WORKER_FILE}.tmp"));
    fs::write(&temporary, WORKER_SOURCE).map_err(|error| error.to_string())?;
    fs::rename(&temporary, &path).map_err(|error| error.to_string())?;
    Ok(path)
}

/// Inicia os plugins com o Python do sistema.
pub struct PythonLauncher {
    runtime_dir: PathBuf,
    found: Mutex<Option<PythonProgram>>,
}

impl PythonLauncher {
    /// `runtime_dir` é onde o worker é gravado (por exemplo `<dados>/plugin-runtime`).
    pub fn new(runtime_dir: PathBuf) -> Self {
        Self { runtime_dir, found: Mutex::new(None) }
    }

    /// O Python, procurado uma vez e lembrado. Lento: chame fora da janela.
    pub fn interpreter(&self) -> Result<PythonProgram, String> {
        let mut found = self.found.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(program) = found.as_ref() {
            return Ok(program.clone());
        }
        let program = find(&Roots::from_environment()).ok_or_else(|| {
            tr("Não foi possível encontrar o Python 3.10 ou mais novo. Instale o Python, ou indique o programa na variável de ambiente KEYTUNE_PYTHON, para usar plugins em Python.")
        })?;
        *found = Some(program.clone());
        Ok(program)
    }
}

impl Launcher for PythonLauncher {
    fn command(&self, _installed: &InstalledPlugin) -> Result<Command, String> {
        let interpreter = self.interpreter()?;
        let worker = write_worker(&self.runtime_dir)?;
        let mut command = Command::new(&interpreter.program);
        command.args(&interpreter.arguments).arg("-I").arg(worker).env_clear().envs(plugin_environment());
        Ok(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn candidates_follow_the_documented_order() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let explicit = root.join("meu").join("py.exe");
        let on_path = root.join("bin");
        let store = root.join("Microsoft").join("WindowsApps");
        let installations = root.join("Programs").join("Python");
        let launcher = root.join("Windows");
        touch(&explicit);
        touch(&executable(&on_path, "python"));
        touch(&executable(&store, "python"));
        touch(&executable(&installations.join("Python312"), "python"));
        touch(&executable(&installations.join("Python314"), "python"));
        touch(&executable(&launcher, "py"));
        let roots = Roots {
            explicit: Some(explicit.clone()),
            path: vec![store, on_path.clone()],
            installations: vec![installations.clone()],
            launchers: vec![launcher.clone()],
        };
        let found = candidates(&roots);
        assert_eq!(
            found,
            vec![
                PythonProgram::plain(explicit),
                PythonProgram::plain(executable(&on_path, "python")),
                PythonProgram::plain(executable(&installations.join("Python314"), "python")),
                PythonProgram::plain(executable(&installations.join("Python312"), "python")),
                PythonProgram { program: executable(&launcher, "py"), arguments: vec!["-3".into()] },
            ]
        );
    }

    #[test]
    fn missing_files_are_never_candidates() {
        let folder = tempfile::tempdir().unwrap();
        let roots = Roots {
            explicit: Some(folder.path().join("nao-existe.exe")),
            path: vec![folder.path().to_path_buf()],
            installations: vec![folder.path().join("nada")],
            launchers: vec![folder.path().to_path_buf()],
        };
        assert!(candidates(&roots).is_empty());
        assert_eq!(find(&roots), None);
    }

    #[test]
    fn the_windows_store_stub_is_skipped() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("AppData").join("Local").join("Microsoft").join("WindowsApps");
        touch(&executable(&store, "python"));
        let roots = Roots { path: vec![store], ..Roots::default() };
        assert!(candidates(&roots).is_empty());
    }

    #[test]
    fn a_program_that_is_not_python_is_not_accepted() {
        let folder = tempfile::tempdir().unwrap();
        let fake = folder.path().join("python.exe");
        fs::write(&fake, b"isto nao eh um executavel").unwrap();
        assert_eq!(probe(&PythonProgram::plain(fake)), None);
    }

    #[test]
    fn the_worker_is_written_once_and_rewritten_when_it_changes() {
        let folder = tempfile::tempdir().unwrap();
        let path = write_worker(&folder.path().join("runtime")).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), WORKER_SOURCE);
        fs::write(&path, "alterado").unwrap();
        assert_eq!(write_worker(&folder.path().join("runtime")).unwrap(), path);
        assert_eq!(fs::read_to_string(&path).unwrap(), WORKER_SOURCE);
        assert!(!folder.path().join("runtime").join("keytune_worker.py.tmp").exists());
    }

    /// Roda um plugin de verdade com o Python do computador. Pulado se não houver Python.
    #[test]
    fn a_real_python_plugin_runs_through_the_service() {
        let Some(interpreter) = find(&Roots::from_environment()) else {
            eprintln!("sem Python 3.10+: teste pulado");
            return;
        };
        let folder = tempfile::tempdir().unwrap();
        let plugin = folder.path().join("plugins").join("org.test.real");
        fs::create_dir_all(&plugin).unwrap();
        fs::write(
            plugin.join(crate::registry::MANIFEST_NAME),
            serde_json::json!({
                "id": "org.test.real", "name": "Real", "version": "1.0.0", "api_version": "3.0",
                "entrypoint": "real_plugin:Plugin", "author": "Testes",
                "permissions": ["ui.menu", "notifications"]
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            plugin.join("real_plugin.py"),
            "from player.plugins.api import PluginAPI\n\
             class Plugin:\n\
             \x20   def __init__(self, api):\n\
             \x20       self.api = api\n\
             \x20   def on_start(self):\n\
             \x20       self.api.ui.add_menu_action('abrir', 'Abrir tela', lambda: self.api.notifications.show('clicou'))\n",
        )
        .unwrap();
        struct Fixed(PythonProgram, PathBuf);
        impl Launcher for Fixed {
            fn command(&self, _installed: &InstalledPlugin) -> Result<Command, String> {
                let worker = write_worker(&self.1)?;
                let mut command = Command::new(&self.0.program);
                command.args(&self.0.arguments).arg("-I").arg(worker).env_clear().envs(plugin_environment());
                Ok(command)
            }
        }
        struct Recording(Mutex<Vec<String>>, Mutex<Vec<String>>);
        impl crate::service::Host for Recording {
            fn dispatch(
                &self,
                method: &str,
                arguments: &serde_json::Value,
                manifest: &crate::manifest::PluginManifest,
            ) -> Result<serde_json::Value, crate::contract::HostError> {
                if method == "notifications.show" {
                    self.1.lock().unwrap().push(arguments["message"].as_str().unwrap_or("").to_owned());
                    return Ok(serde_json::Value::Null);
                }
                let _ = manifest;
                Err(crate::contract::HostError::runtime("não suportado"))
            }
            fn contribution_added(
                &self,
                _manifest: &crate::manifest::PluginManifest,
                contribution: &crate::service::Contribution,
            ) {
                self.0.lock().unwrap().push(contribution.id.clone());
            }
        }
        let host = std::sync::Arc::new(Recording(Mutex::new(Vec::new()), Mutex::new(Vec::new())));
        let service = crate::service::PluginService::new(
            folder.path(),
            host.clone(),
            std::sync::Arc::new(Fixed(interpreter, folder.path().join("rt"))),
        );
        let installed = service.discover().remove(0);
        service.registry().update("org.test.real", true, &installed.manifest.permissions).unwrap();
        let status = service.start(&service.discover().remove(0));
        assert!(status.error.is_empty(), "{}", status.error);
        let deadline = Instant::now() + Duration::from_secs(30);
        while !service.status("org.test.real").is_some_and(|status| status.ready) {
            let log =
                fs::read_to_string(folder.path().join("plugin-logs").join("org.test.real.log")).unwrap_or_default();
            assert!(
                Instant::now() < deadline
                    && service.status("org.test.real").is_some_and(|status| status.error.is_empty()),
                "o plugin não ficou pronto: {:?}\n{log}",
                service.status("org.test.real")
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(host.0.lock().unwrap().as_slice(), ["abrir"]);
        assert!(service.send_event("org.test.real", "ui.action", serde_json::json!({"id": "abrir"})));
        while host.1.lock().unwrap().is_empty() {
            assert!(Instant::now() < deadline, "a ação do menu não chegou ao plugin");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(host.1.lock().unwrap().as_slice(), ["clicou"]);
        service.stop_all();
    }
}
