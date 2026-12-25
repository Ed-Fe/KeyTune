//! Uma janela só: abrir o KeyTune de novo entrega os arquivos à que já existe.
//!
//! A primeira segura uma trava na pasta de dados. As outras deixam o pedido num
//! arquivo ao lado e saem; a primeira olha a pasta uma vez por segundo.
//!
//! O pedido é um de três, como no Python (`single_instance.py`): abrir arquivos (sem
//! roubar o foco), acrescentá-los à playlist (`--enqueue`, do Explorador) ou só trazer
//! a janela (abrir o KeyTune de novo, sem arquivo).

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use wxdragon::prelude::UserAttentionFlag;

use crate::app::App;
use crate::files::OpenMode;

const LOCK: &str = "keytune-rust.lock";
const PREFIX: &str = "abrir-";
/// Quanto se espera por uma janela que não responde. Fechar leva alguns segundos.
const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// O que a segunda abertura pede à janela que já existe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Tocar os arquivos, sem tirar o foco de quem está usando outro programa.
    Open(Vec<String>),
    /// Acrescentar ao fim da playlist, sem tocar, sem foco e sem trocar de aba.
    Enqueue(Vec<String>),
    /// Trazer a janela de volta: o KeyTune foi aberto de novo, sem arquivo.
    Focus,
}

impl Request {
    /// `--enqueue` sem arquivo vira um pedido de foco, como uma abertura sem nada.
    pub fn new(paths: &[String], enqueue: bool) -> Self {
        let paths: Vec<String> =
            paths.iter().filter(|path| !path.trim().is_empty()).map(|path| complete(path)).collect();
        match (paths.is_empty(), enqueue) {
            (true, _) => Self::Focus,
            (false, true) => Self::Enqueue(paths),
            (false, false) => Self::Open(paths),
        }
    }

    fn to_json(&self) -> Value {
        match self {
            Self::Open(paths) => serde_json::json!({ "action": "open", "paths": paths }),
            Self::Enqueue(paths) => serde_json::json!({ "action": "enqueue", "paths": paths }),
            Self::Focus => serde_json::json!({ "action": "focus" }),
        }
    }

    /// Lê o pedido. Uma lista de caminhos sozinha é o formato antigo: abrir.
    fn from_json(value: &Value) -> Option<Self> {
        let paths_of = |list: &Value| -> Vec<String> {
            list.as_array().into_iter().flatten().filter_map(|path| path.as_str().map(str::to_owned)).collect()
        };
        if value.is_array() {
            return Some(Self::Open(paths_of(value)));
        }
        let paths = paths_of(value.get("paths").unwrap_or(&Value::Null));
        match value.get("action")?.as_str()? {
            "open" => Some(Self::Open(paths)),
            "enqueue" => Some(Self::Enqueue(paths)),
            "focus" => Some(Self::Focus),
            _ => None,
        }
    }
}

/// Separa o que o KeyTune recebeu na linha de comando: as opções (`--enqueue`) e os arquivos ou links.
///
/// Um link que chega entre aspas, como alguns navegadores entregam, perde as aspas; o resto fica
/// como veio (`_collect_initial_paths` do `main.py`).
pub fn split_arguments(arguments: impl IntoIterator<Item = String>) -> (Vec<String>, Vec<String>) {
    let (flags, paths): (Vec<String>, Vec<String>) =
        arguments.into_iter().partition(|argument| argument.starts_with("--"));
    let unquoted = |argument: String| {
        let bare = argument.trim().trim_matches('"');
        let lower = bare.to_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") { bare.to_owned() } else { argument }
    };
    (flags, paths.into_iter().map(unquoted).collect())
}

/// A trava vale enquanto isto existir.
pub struct Instance {
    _lock: Option<File>,
}

/// Fica com a trava ou, se já há outra janela, entrega o pedido a ela e devolve `None`.
///
/// Uma janela que está fechando ainda segura a trava, mas não atende mais: nesse
/// caso espera ela sair e fica com a trava.
pub fn claim(folder: &Path, paths: &[String], enqueue: bool) -> Option<Instance> {
    claim_within(folder, &Request::new(paths, enqueue), LONGEST_WAIT)
}

fn claim_within(folder: &Path, wanted: &Request, longest: Duration) -> Option<Instance> {
    let _ = fs::create_dir_all(folder);
    let Ok(file) = File::create(folder.join(LOCK)) else {
        // Sem poder gravar não há como saber: abrir é melhor do que não abrir.
        return Some(Instance { _lock: None });
    };
    let request = folder.join(format!("{PREFIX}{}.json", std::process::id()));
    let start = Instant::now();
    let mut asked = false;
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
            let _ = keytune_core::storage::write_json(&request, &wanted.to_json());
        }
        // O pedido some quando a outra janela o atende.
        if !request.exists() || start.elapsed() >= longest {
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

/// Os pedidos que chegaram. Cada pedido sai uma vez só.
pub fn take_requests(folder: &Path) -> Vec<Request> {
    let mut found = Vec::new();
    for request in requests(folder) {
        let wanted = keytune_core::storage::read_json(&request);
        // Um pedido que não sai do lugar seria atendido para sempre.
        if fs::remove_file(&request).is_ok() {
            found.push(wanted.as_ref().and_then(Request::from_json).unwrap_or(Request::Focus));
        }
    }
    found
}

impl App {
    /// Atende quem tentou abrir o KeyTune de novo.
    pub fn answer_requests(self: &Rc<Self>) {
        for request in take_requests(&self.storage) {
            match request {
                // Arquivo aberto pelo Explorador não puxa a janela: só pisca na barra de tarefas.
                Request::Open(paths) => {
                    self.ui.frame.request_user_attention(UserAttentionFlag::Info);
                    self.open_paths(paths, OpenMode::Alone);
                }
                Request::Enqueue(paths) => self.open_paths(paths, OpenMode::Append),
                Request::Focus => self.bring_to_front(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(link: &str) -> Request {
        Request::Open(vec![link.to_owned()])
    }

    #[test]
    fn a_second_window_hands_over_its_files() {
        let folder = tempfile::tempdir().unwrap();
        let first = claim(folder.path(), &[], false).expect("a primeira fica com a trava");
        let short = Duration::from_millis(120);
        assert!(claim_within(folder.path(), &open("https://x/y"), short).is_none());
        let found = requests(folder.path());
        let wanted = keytune_core::storage::read_json(&found[0]).unwrap();
        assert_eq!(wanted, serde_json::json!({ "action": "open", "paths": ["https://x/y"] }));

        // A janela que fecha não atende: quem chegou fica com a trava e com os arquivos.
        let closing = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        let second = claim(folder.path(), &["https://x/y".into()], false);
        closing.join().unwrap();
        assert!(second.is_some() && requests(folder.path()).is_empty());
        drop(second);

        // Um pedido esquecido não abre na próxima vez.
        let old = folder.path().join("abrir-0.json");
        fs::write(&old, "[\"https://x/z\"]").unwrap();
        let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        File::options().write(true).open(&old).unwrap().set_modified(hour_ago).unwrap();
        assert!(claim(folder.path(), &[], false).is_some());
        assert!(!old.exists());
    }

    #[test]
    fn the_request_depends_on_the_arguments_of_the_launch() {
        let link = vec!["https://x/y".to_owned()];
        assert_eq!(Request::new(&link, false), open("https://x/y"));
        assert_eq!(Request::new(&link, true), Request::Enqueue(link));
        assert_eq!(Request::new(&[], false), Request::Focus);
        // Adicionar sem arquivo nenhum é só abrir de novo.
        assert_eq!(Request::new(&[], true), Request::Focus);
        assert_eq!(Request::new(&["  ".to_owned()], true), Request::Focus);
    }

    #[test]
    fn the_command_line_splits_into_options_and_paths() {
        let arguments =
            ["--enqueue", "C:\\Música\\a.mp3", "\"https://youtu.be/abc\"", "  HTTP://x/y ", "\"C:\\com aspas.mp3\""];
        let (flags, paths) = split_arguments(arguments.map(str::to_owned));
        assert_eq!(flags, ["--enqueue"]);
        // Só o link perde as aspas e os espaços; um arquivo fica como veio.
        assert_eq!(paths, ["C:\\Música\\a.mp3", "https://youtu.be/abc", "HTTP://x/y", "\"C:\\com aspas.mp3\""]);
        assert_eq!(split_arguments(Vec::new()), (Vec::new(), Vec::new()));
    }

    #[test]
    fn every_request_survives_its_file() {
        for request in
            [open("https://x/y"), Request::Enqueue(vec!["https://a/b".into(), "https://c/d".into()]), Request::Focus]
        {
            assert_eq!(Request::from_json(&request.to_json()), Some(request));
        }
    }

    #[test]
    fn the_old_list_of_paths_still_means_open() {
        assert_eq!(Request::from_json(&serde_json::json!(["https://x/y"])), Some(open("https://x/y")));
        assert_eq!(Request::from_json(&serde_json::json!([])), Some(Request::Open(Vec::new())));
        assert_eq!(Request::from_json(&serde_json::json!({ "action": "desconhecida" })), None);
        assert_eq!(Request::from_json(&serde_json::json!("texto")), None);
    }

    #[test]
    fn requests_are_taken_once_and_unreadable_ones_become_a_focus() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("abrir-1.json"), r#"{"action":"enqueue","paths":["https://x/y"]}"#).unwrap();
        fs::write(folder.path().join("abrir-2.json"), "isto não é json").unwrap();
        let mut found = take_requests(folder.path());
        found.sort_by_key(|request| matches!(request, Request::Focus));
        assert_eq!(found, [Request::Enqueue(vec!["https://x/y".into()]), Request::Focus]);
        assert!(take_requests(folder.path()).is_empty());
    }
}
