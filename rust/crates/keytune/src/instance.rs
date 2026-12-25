//! Uma janela só: abrir o KeyTune de novo entrega os arquivos à que já existe.
//!
//! A primeira segura uma trava na pasta de dados. As outras deixam o pedido num
//! arquivo ao lado e saem; a primeira olha a pasta uma vez por segundo.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::app::App;
use crate::files::OpenMode;

const LOCK: &str = "keytune-rust.lock";
const PREFIX: &str = "abrir-";
/// Quanto se espera por uma janela que não responde. Fechar leva alguns segundos.
const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// A trava vale enquanto isto existir.
pub struct Instance {
    _lock: Option<File>,
}

/// Fica com a trava ou, se já há outra janela, entrega o pedido a ela e devolve `None`.
///
/// Uma janela que está fechando ainda segura a trava, mas não atende mais: nesse
/// caso espera ela sair e fica com a trava.
pub fn claim(folder: &Path, paths: &[String]) -> Option<Instance> {
    claim_within(folder, paths, LONGEST_WAIT)
}

fn claim_within(folder: &Path, paths: &[String], longest: Duration) -> Option<Instance> {
    let _ = fs::create_dir_all(folder);
    let Ok(file) = File::create(folder.join(LOCK)) else {
        // Sem poder gravar não há como saber: abrir é melhor do que não abrir.
        return Some(Instance { _lock: None });
    };
    let request = folder.join(format!("{PREFIX}{}.json", std::process::id()));
    let start = Instant::now();
    // Reaberto pelo próprio KeyTune: o antigo ainda está fechando, e esperar a trava vale mais que pedir.
    let restarted = std::env::var_os("KEYTUNE_RESTARTED").is_some();
    let mut asked = restarted;
    loop {
        match file.try_lock() {
            Err(fs::TryLockError::WouldBlock) => {}
            result => {
                if asked {
                    let _ = fs::remove_file(&request);
                }
                discard_old_requests(folder);
                return Some(Instance { _lock: result.is_ok().then_some(file) });
            }
        }
        if !asked {
            asked = true;
            let paths: Vec<String> = paths.iter().map(|path| complete(path)).collect();
            let _ = keytune_core::storage::write_json(&request, &Value::from(paths));
        }
        if restarted && start.elapsed() >= longest {
            return Some(Instance { _lock: None });
        }
        // O pedido some quando a outra janela o atende.
        if !restarted && (!request.exists() || start.elapsed() >= longest) {
            return None;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Um caminho relativo só faz sentido na pasta desta execução.
fn complete(path: &str) -> String {
    if keytune_core::media::is_remote(path) {
        path.to_owned()
    } else {
        keytune_core::paths::absolute(path).to_string_lossy().into_owned()
    }
}

/// Pedidos que ninguém atendeu: abri-los agora seria uma surpresa. Os recentes são
/// de quem ainda espera.
fn discard_old_requests(folder: &Path) {
    for request in requests(folder) {
        let age = fs::metadata(&request).and_then(|data| data.modified()).ok().and_then(|time| time.elapsed().ok());
        if age.is_some_and(|age| age > LONGEST_WAIT * 2) {
            let _ = fs::remove_file(&request);
        }
    }
}

fn requests(folder: &Path) -> Vec<PathBuf> {
    let is_request = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(PREFIX) && name.ends_with(".json")
    };
    fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(is_request).collect()
}

/// Os pedidos que chegaram, cada um com os arquivos dele. Cada pedido sai uma vez só.
pub fn take_requests(folder: &Path) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    for request in requests(folder) {
        let paths = keytune_core::storage::read_json(&request);
        // Um pedido que não sai do lugar seria atendido para sempre.
        if fs::remove_file(&request).is_ok() {
            let paths = paths.as_ref().and_then(Value::as_array).cloned().unwrap_or_default();
            found.push(paths.iter().filter_map(|path| path.as_str().map(str::to_owned)).collect());
        }
    }
    found
}

impl App {
    /// Atende quem tentou abrir o KeyTune de novo.
    pub fn answer_requests(self: &Rc<Self>) {
        for paths in take_requests(&self.storage) {
            self.bring_to_front();
            self.open_paths(paths, OpenMode::Alone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_window_hands_over_its_files() {
        let folder = tempfile::tempdir().unwrap();
        let first = claim(folder.path(), &[]).expect("a primeira fica com a trava");
        let short = Duration::from_millis(120);
        assert!(claim_within(folder.path(), &["https://x/y".into()], short).is_none());
        let found = requests(folder.path());
        assert_eq!(keytune_core::storage::read_json(&found[0]).unwrap(), serde_json::json!(["https://x/y"]));

        // A janela que fecha não atende: quem chegou fica com a trava e com os arquivos.
        let closing = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        let second = claim(folder.path(), &["https://x/y".into()]);
        closing.join().unwrap();
        assert!(second.is_some() && requests(folder.path()).is_empty());
        drop(second);

        // Um pedido esquecido não abre na próxima vez.
        let old = folder.path().join("abrir-0.json");
        fs::write(&old, "[\"https://x/z\"]").unwrap();
        let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        File::options().write(true).open(&old).unwrap().set_modified(hour_ago).unwrap();
        assert!(claim(folder.path(), &[]).is_some());
        assert!(!old.exists());
    }
}
