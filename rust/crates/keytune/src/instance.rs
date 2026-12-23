//! Uma janela só: abrir o KeyTune de novo entrega os arquivos à que já existe.
//!
//! A primeira segura uma trava na pasta de dados. As outras deixam o pedido num
//! arquivo ao lado e saem; a primeira olha a pasta uma vez por segundo.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde_json::Value;

use crate::app::App;
use crate::files::OpenMode;

const LOCK: &str = "keytune-rust.lock";
const PREFIX: &str = "abrir-";

/// A trava vale enquanto isto existir.
pub struct Instance {
    _lock: Option<File>,
}

/// Fica com a trava ou, se já há outra janela, entrega o pedido a ela e devolve `None`.
pub fn claim(folder: &Path, paths: &[String]) -> Option<Instance> {
    let _ = fs::create_dir_all(folder);
    let Ok(file) = File::create(folder.join(LOCK)) else {
        // Sem poder gravar não há como saber: abrir é melhor do que não abrir.
        return Some(Instance { _lock: None });
    };
    match file.try_lock() {
        Ok(()) => Some(Instance { _lock: Some(file) }),
        Err(fs::TryLockError::WouldBlock) => {
            // Um caminho relativo só faz sentido na pasta desta execução.
            let paths: Vec<String> = paths
                .iter()
                .map(|path| {
                    if keytune_core::media::is_remote(path) {
                        path.clone()
                    } else {
                        keytune_core::paths::absolute(path).to_string_lossy().into_owned()
                    }
                })
                .collect();
            let request = folder.join(format!("{PREFIX}{}.json", std::process::id()));
            let _ = keytune_core::storage::write_json(&request, &Value::from(paths));
            None
        }
        Err(fs::TryLockError::Error(_)) => Some(Instance { _lock: None }),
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
        assert!(claim(folder.path(), &["https://x/y".into()]).is_none());
        let found = requests(folder.path());
        assert_eq!(keytune_core::storage::read_json(&found[0]).unwrap(), serde_json::json!(["https://x/y"]));
        drop(first);
        assert!(claim(folder.path(), &[]).is_some());
    }
}
