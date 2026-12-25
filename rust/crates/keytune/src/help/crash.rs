//! O aviso de erro inesperado.
//!
//! A versão em Python não tem isto. Quando a thread da tela entra em pânico, o
//! erro vai para o log (com a pilha) e esta mensagem aparece, uma vez só; sem ela,
//! a pessoa não saberia que algo deu errado, ou só veria o KeyTune sumir.

use keytune_core::i18n::tr;
use keytune_core::tr;

/// Liga o registro dos erros e o aviso. Chame na thread da tela.
pub fn install() {
    keytune_help::crash::install(notify);
}

/// O que a mensagem diz, com o motivo que o programa registrou.
fn message(detail: &str) -> String {
    tr!(
        "O KeyTune encontrou um erro inesperado. Se algo parar de funcionar, feche o programa e abra de novo. Se o registro de logs estiver ativado, os detalhes foram gravados nele.\n\n{detail}",
        detail = detail
    )
}

fn notify(detail: &str) {
    show(&tr("Erro inesperado"), &message(detail));
}

#[cfg(windows)]
fn show(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};

    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (title, text) = (wide(title), wide(text));
    // SAFETY: os dois textos terminam em zero e vivem até a chamada voltar.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

#[cfg(not(windows))]
fn show(title: &str, text: &str) {
    eprintln!("{title}\n{text}");
}

#[cfg(test)]
mod tests {
    use super::message;

    #[test]
    fn the_message_says_what_happened_and_where_the_details_went() {
        let text = message("Panic in thread 'main': boom");
        assert!(text.starts_with("O KeyTune encontrou um erro inesperado. Se algo parar de funcionar"));
        assert!(text.ends_with("\n\nPanic in thread 'main': boom"));
    }
}
