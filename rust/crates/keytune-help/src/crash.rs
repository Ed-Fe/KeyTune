//! O que fazer quando o programa entra em pânico (um erro que o Rust não deixa seguir).
//!
//! A versão em Python não tem isso; aqui o erro vai para o arquivo de log, com a
//! pilha, e quem está na tela principal recebe um aviso antes de o programa
//! fechar. Um erro em outra thread só é gravado no log.

use std::any::Any;
use std::panic::PanicHookInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::ThreadId;

/// Se o aviso já foi mostrado nesta execução.
static NOTIFIED: AtomicBool = AtomicBool::new(false);

/// Se este erro abre o aviso: só o primeiro da thread principal. Um erro que se repete a cada
/// meio segundo (num relógio da janela, por exemplo) não pode abrir uma caixa atrás da outra.
fn should_notify(on_main_thread: bool, notified: &AtomicBool) -> bool {
    on_main_thread && !notified.swap(true, Ordering::SeqCst)
}

/// O texto que o pânico carregou, se for um texto.
pub fn payload_text(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "sem mensagem".to_owned()
    }
}

/// A linha que vai para o log: a thread, o lugar no código e a mensagem.
pub fn describe(thread: &str, location: Option<&str>, message: &str) -> String {
    match location {
        Some(place) => format!("Panic in thread '{thread}' at {place}: {message}"),
        None => format!("Panic in thread '{thread}': {message}"),
    }
}

fn describe_info(info: &PanicHookInfo<'_>) -> (String, ThreadId) {
    let thread = std::thread::current();
    let place =
        info.location().map(|location| format!("{}:{}:{}", location.file(), location.line(), location.column()));
    (describe(thread.name().unwrap_or("sem nome"), place.as_deref(), &payload_text(info.payload())), thread.id())
}

/// Liga o registro dos pânicos. Deve ser chamada pela thread principal.
///
/// `notify` recebe a descrição quando é a thread principal que entra em pânico,
/// para mostrar um aviso, uma vez só. O wxDragon segura o erro que passa por uma função
/// da janela e o programa segue; um erro fora delas termina o programa.
///
/// O aviso roda em outra thread, e esta espera por ele. Uma caixa de mensagem aberta
/// aqui mesmo deixaria os relógios da janela dispararem no meio do erro, com o estado
/// ainda emprestado, e um novo erro dentro do aviso derruba o programa.
pub fn install(notify: fn(&str)) {
    let main = std::thread::current().id();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let (text, thread) = describe_info(info);
        let trace = std::backtrace::Backtrace::force_capture();
        log::error!("{text}\n{trace}");
        // O que o Rust escreve no terminal continua saindo, para quem roda de lá.
        previous(info);
        if should_notify(thread == main, &NOTIFIED) {
            let shown = text.clone();
            match std::thread::Builder::new().name("keytune-erro".into()).spawn(move || notify(&shown)) {
                Ok(worker) => {
                    let _ = worker.join();
                }
                Err(_) => notify(&text),
            }
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caught(action: impl FnOnce() + std::panic::UnwindSafe) -> Box<dyn Any + Send> {
        std::panic::catch_unwind(action).unwrap_err()
    }

    #[test]
    fn reads_both_kinds_of_message() {
        assert_eq!(payload_text(&*caught(|| panic!("fixo"))), "fixo");
        assert_eq!(payload_text(&*caught(|| panic!("com {}", 7))), "com 7");
        assert_eq!(payload_text(&*caught(|| std::panic::panic_any(42_u8))), "sem mensagem");
    }

    #[test]
    fn only_the_first_error_of_the_main_thread_opens_the_notice() {
        let notified = AtomicBool::new(false);
        // Um erro de outra thread só vai para o log e não gasta a vez do principal.
        assert!(!should_notify(false, &notified));
        assert!(should_notify(true, &notified));
        assert!(!should_notify(true, &notified));
        assert!(!should_notify(false, &notified));
    }

    #[test]
    fn the_line_says_where_it_happened() {
        assert_eq!(
            describe("main", Some("src/app.rs:10:5"), "boom"),
            "Panic in thread 'main' at src/app.rs:10:5: boom"
        );
        assert_eq!(describe("worker", None, "boom"), "Panic in thread 'worker': boom");
    }
}
