//! O que as pontes de `media.*` e `youtube_music.*` repartem.
//!
//! Essas chamadas rodam na linha de leitura do plugin, como no Python: a internet e o disco
//! nunca são tocados na thread da tela. Quando falta algo que só a tela sabe (um ajuste, o
//! serviço do AutoDJ), a chamada pede à tela e espera até 30 segundos, e só então segue.

use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, mpsc};
use std::time::Duration;

use keytune_autodj::Request;
use keytune_core::i18n::tr;
use keytune_core::pyvalue::truthy;
use keytune_net::account::Account;
use keytune_net::http::Error as NetError;
use keytune_net::youtube::Stop;
use keytune_plugins::contract::{ErrorKind, HostError};
use serde_json::Value;

use crate::app::{App, post};

/// Quanto a thread da tela tem para responder, como no Python.
const UI_TIMEOUT: Duration = Duration::from_secs(30);

/// Pede algo à thread da tela e espera a resposta, sem nunca prender a tela.
pub fn ask_ui<R: Send + 'static>(work: impl FnOnce(&Rc<App>) -> R + Send + 'static) -> Result<R, HostError> {
    let (sender, receiver) = mpsc::sync_channel(1);
    post(move |app| {
        let _ = sender.send(work(app));
    });
    receiver
        .recv_timeout(UI_TIMEOUT)
        .map_err(|_| HostError::new(ErrorKind::Timeout, tr("O player não respondeu ao plugin em 30 segundos.")))
}

// -- O que roda fora da tela e precisa parar ao fechar -------------------------------

/// A raiz de todos os yt-dlp abertos por plugins: cancelar a raiz encerra todos.
fn root() -> &'static Stop {
    static ROOT: OnceLock<Stop> = OnceLock::new();
    ROOT.get_or_init(Stop::default)
}

/// Por onde um yt-dlp de plugin é cancelado.
pub fn processes() -> &'static Stop {
    root()
}

fn analyses() -> MutexGuard<'static, Vec<(u64, Request)>> {
    static LIST: Mutex<Vec<(u64, Request)>> = Mutex::new(Vec::new());
    LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Uma análise do AutoDJ em andamento: sai da lista quando acaba.
pub struct Tracked(u64);

impl Drop for Tracked {
    fn drop(&mut self) {
        analyses().retain(|(id, _)| *id != self.0);
    }
}

/// Anota uma análise para que `cancel_all` a alcance.
pub fn track(request: &Request) -> Tracked {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    analyses().push((id, request.clone()));
    Tracked(id)
}

/// Ao fechar o programa: encerra os yt-dlp e as análises que os plugins pediram.
pub fn cancel_all() {
    root().cancel();
    cancel_analyses();
}

fn cancel_analyses() {
    let running: Vec<Request> = analyses().drain(..).map(|(_, request)| request).collect();
    for request in running {
        request.cancel();
    }
}

// -- Argumentos e conta -------------------------------------------------------------

/// `bool(arguments.get(chave, False))` do Python.
pub fn flag(arguments: &Value, key: &str) -> bool {
    arguments.get(key).is_some_and(truthy)
}

/// A conta do YouTube guardada, lida do disco a cada chamada (a pessoa pode ter trocado de
/// conta). `None` sem conta.
pub fn saved_account(storage: &Path) -> Option<Account> {
    Account::load(storage)
}

/// A conta para o que só ela faz; sem ela, a mesma frase do Python.
pub fn required_account(storage: &Path) -> Result<Account, HostError> {
    saved_account(storage)
        .ok_or_else(|| HostError::runtime(tr("Faça a autenticação do navegador antes de buscar playlists.")))
}

/// Um erro da internet como o plugin o recebe: `RuntimeError` com a frase.
pub fn net_error(error: NetError) -> HostError {
    HostError::runtime(error.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn flags_follow_the_truth_of_python_values() {
        let arguments = json!({"a": true, "b": false, "c": 0, "d": "", "e": "falso", "f": [], "g": null, "h": 2});
        let read = |key| flag(&arguments, key);
        assert!(read("a") && read("e") && read("h"));
        assert!(!read("b") && !read("c") && !read("d") && !read("f") && !read("g") && !read("ausente"));
    }

    #[test]
    fn a_missing_account_gets_the_python_phrase() {
        let folder = tempfile::tempdir().unwrap();
        let error = required_account(folder.path()).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Runtime);
        assert_eq!(error.message, "Faça a autenticação do navegador antes de buscar playlists.");
        assert!(saved_account(folder.path()).is_none());
    }

    #[test]
    fn a_tracked_analysis_leaves_the_list_when_it_ends_and_the_others_are_cancelled() {
        let (first, second) = (Request::new(), Request::new());
        let (tracked_first, tracked_second) = (track(&first), track(&second));
        drop(tracked_first);
        cancel_analyses();
        assert!(!first.was_stopped(), "a análise que já acabou não é tocada");
        assert!(second.was_stopped());
        drop(tracked_second);
    }
}
