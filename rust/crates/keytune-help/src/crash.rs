//! O que fazer quando o programa entra em pânico (um erro que o Rust não deixa seguir).
//!
//! A versão em Python não tem isso; aqui o erro vai para o arquivo de log, com a
//! pilha, e quem está na tela principal recebe um aviso, uma vez só. Um erro em outra thread também é gravado, e a janela recebe um aviso
//! (no máximo um a cada poucos segundos) sem fechar: só aquela tarefa se perdeu.

use std::any::Any;
use std::panic::PanicHookInfo;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// O tempo mínimo entre dois avisos de erro em outras threads: uma tarefa que quebra em
/// repetição não enche a fala do leitor de tela.
const NOTICE_GAP: Duration = Duration::from_secs(10);

/// Se já passou tempo bastante desde o último aviso. Anota `now` quando deixa avisar.
pub fn may_notify(last: &mut Option<Instant>, now: Instant) -> bool {
    if last.is_some_and(|before| now.saturating_duration_since(before) < NOTICE_GAP) {
        return false;
    }
    *last = Some(now);
    true
}

static LAST_NOTICE: Mutex<Option<Instant>> = Mutex::new(None);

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
///
/// `notify_other` recebe a descrição quando é outra thread: ela é chamada na thread
/// que quebrou, então só deve entregar o aviso à da tela e voltar logo. O programa
/// segue aberto.
pub fn install(notify: fn(&str), notify_other: fn(&str)) {
    let main = std::thread::current().id();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let (text, thread) = describe_info(info);
        let trace = std::backtrace::Backtrace::force_capture();
        log::error!("{text}\n{trace}");
        // O que o Rust escreve no terminal continua saindo, para quem roda de lá.
        previous(info);
        if thread == main {
            if should_notify(true, &NOTIFIED) {
                let shown = text.clone();
                match std::thread::Builder::new().name("keytune-erro".into()).spawn(move || notify(&shown)) {
                    Ok(worker) => {
                        let _ = worker.join();
                    }
                    Err(_) => notify(&text),
                }
            }
            return;
        }
        let allowed = LAST_NOTICE
            .lock()
            .map(|mut last| may_notify(&mut last, Instant::now()))
            .unwrap_or(false);
        if allowed {
            notify_other(&text);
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
    fn notices_from_other_threads_come_at_most_once_in_a_while() {
        let start = Instant::now();
        let mut last = None;
        assert!(may_notify(&mut last, start));
        assert!(!may_notify(&mut last, start + Duration::from_secs(3)));
        // O aviso barrado não adia o próximo.
        assert!(may_notify(&mut last, start + NOTICE_GAP));
        assert!(!may_notify(&mut last, start + NOTICE_GAP + Duration::from_secs(1)));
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
