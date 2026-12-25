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
///
/// Com `enqueue`, quem já está aberto só acrescenta os arquivos ao fim da playlist, sem tocar
/// nem trocar de aba (o «Adicionar à playlist» do Explorador).
pub fn claim(folder: &Path, paths: &[String], enqueue: bool) -> Option<Instance> {
    claim_within(folder, paths, enqueue, LONGEST_WAIT)
}

fn claim_within(folder: &Path, paths: &[String], enqueue: bool, longest: Duration) -> Option<Instance> {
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
            let _ = keytune_core::storage::write_json(&request, &request_value(paths, enqueue));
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

/// O que vai para o arquivo do pedido: só a lista, ou a lista e o pedido de acrescentar.
fn request_value(paths: Vec<String>, enqueue: bool) -> Value {
    if enqueue { serde_json::json!({ "enqueue": true, "paths": paths }) } else { Value::from(paths) }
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

/// Um pedido de outra janela: os arquivos e se é só para acrescentar à playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub paths: Vec<String>,
    pub enqueue: bool,
}

/// O pedido que um arquivo guarda: uma lista, ou um objeto com a lista e `enqueue`.
fn parse_request(value: Option<&Value>) -> Request {
    let (list, enqueue) = match value {
        Some(Value::Object(object)) => {
            (object.get("paths"), object.get("enqueue").and_then(Value::as_bool).unwrap_or(false))
        }
        other => (other, false),
    };
    let paths = list.and_then(Value::as_array).cloned().unwrap_or_default();
    Request { paths: paths.iter().filter_map(|path| path.as_str().map(str::to_owned)).collect(), enqueue }
}

/// Os pedidos que chegaram. Cada pedido sai uma vez só.
pub fn take_all_requests(folder: &Path) -> Vec<Request> {
    let mut found = Vec::new();
    for request in requests(folder) {
        let value = keytune_core::storage::read_json(&request);
        // Um pedido que não sai do lugar seria atendido para sempre.
        if fs::remove_file(&request).is_ok() {
            found.push(parse_request(value.as_ref()));
        }
    }
    found
}

/// Os arquivos de cada pedido que chegou.
pub fn take_requests(folder: &Path) -> Vec<Vec<String>> {
    take_all_requests(folder).into_iter().map(|request| request.paths).collect()
}

impl App {
    /// Atende quem tentou abrir o KeyTune de novo.
    pub fn answer_requests(self: &Rc<Self>) {
        for request in take_all_requests(&self.storage) {
            if request.enqueue {
                // Só acrescenta: nada de trazer a janela para a frente nem trocar de aba.
                self.open_paths(request.paths, OpenMode::Append);
            } else {
                self.bring_to_front();
                self.open_paths(request.paths, OpenMode::Alone);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_window_hands_over_its_files() {
        let folder = tempfile::tempdir().unwrap();
        let first = claim(folder.path(), &[], false).expect("a primeira fica com a trava");
        let short = Duration::from_millis(120);
        assert!(claim_within(folder.path(), &["https://x/y".into()], false, short).is_none());
        let found = requests(folder.path());
        assert_eq!(keytune_core::storage::read_json(&found[0]).unwrap(), serde_json::json!(["https://x/y"]));

        // A janela que fecha não atende: quem chegou fica com a trava e com os arquivos.
        let closing = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        let second = claim(folder.path(), &["https://x/y".into()], false);
        closing.join().unwrap();
        assert!(second.is_some() && requests(folder.path()).is_empty());
        drop(second);

        // Acrescentar ao fim da playlist é um pedido à parte.
        assert_eq!(parse_request(Some(&serde_json::json!(["a", "b"]))), Request { paths: vec!["a".into(), "b".into()], enqueue: false });
        let enqueue = request_value(vec!["a".into()], true);
        assert_eq!(parse_request(Some(&enqueue)), Request { paths: vec!["a".into()], enqueue: true });
        assert_eq!(parse_request(Some(&serde_json::json!("lixo"))), Request { paths: Vec::new(), enqueue: false });
        assert_eq!(parse_request(None).paths, Vec::<String>::new());

        // Um pedido esquecido não abre na próxima vez.
        let old = folder.path().join("abrir-0.json");
        fs::write(&old, "[\"https://x/z\"]").unwrap();
        let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        File::options().write(true).open(&old).unwrap().set_modified(hour_ago).unwrap();
        assert!(claim(folder.path(), &[], false).is_some());
        assert!(!old.exists());
    }
}
