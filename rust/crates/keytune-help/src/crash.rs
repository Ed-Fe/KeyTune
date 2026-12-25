//! O que fazer quando o programa entra em pânico (um erro que o Rust não deixa seguir).
//!
//! A versão em Python não tem isso; aqui o erro vai para o arquivo de log, com a
//! pilha, e quem está na tela principal recebe um aviso antes de o programa
//! fechar. Um erro em outra thread só é gravado no log.

use std::any::Any;
use std::panic::PanicHookInfo;
use std::thread::ThreadId;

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
/// para mostrar um aviso; o programa fecha logo depois, porque o erro passou por
/// código do wxWidgets, que não se recupera de um pânico.
pub fn install(notify: fn(&str)) {
    let main = std::thread::current().id();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let (text, thread) = describe_info(info);
        let trace = std::backtrace::Backtrace::force_capture();
        log::error!("{text}\n{trace}");
        // O que o Rust escreve no terminal continua saindo, para quem roda de lá.
        previous(info);
        if thread == main {
            notify(&text);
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
    fn the_line_says_where_it_happened() {
        assert_eq!(
            describe("main", Some("src/app.rs:10:5"), "boom"),
            "Panic in thread 'main' at src/app.rs:10:5: boom"
        );
        assert_eq!(describe("worker", None, "boom"), "Panic in thread 'worker': boom");
    }
}
