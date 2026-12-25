//! O que dizer quando o MPV não abre.

use keytune_core::i18n::tr;

/// O erro do player com a explicação do que falta na instalação, se houve.
pub(super) fn load_failure_detail(hint: &str, error: &str) -> String {
    let hint = hint.trim();
    if hint.is_empty() { error.to_owned() } else { format!("{hint}\n\n{error}") }
}

/// O que se fala quando o player não abre: a explicação, ou a frase de sempre.
pub(super) fn spoken_audio_failure(detail: &str) -> String {
    match detail.split_once("\n\n") {
        Some((hint, _)) if !hint.trim().is_empty() => hint.trim().to_owned(),
        _ => tr("A biblioteca do MPV não foi encontrada na instalação."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_comes_before_the_error() {
        assert_eq!(load_failure_detail("Faltam bibliotecas.", "erro 126"), "Faltam bibliotecas.\n\nerro 126");
        assert_eq!(load_failure_detail("  ", "erro 126"), "erro 126");
        assert_eq!(load_failure_detail("", "erro 126"), "erro 126");
    }

    #[test]
    fn the_hint_is_what_gets_spoken() {
        let detail = load_failure_detail("Faltam bibliotecas.", "erro 126");
        assert_eq!(spoken_audio_failure(&detail), "Faltam bibliotecas.");
    }

    #[test]
    fn without_a_hint_the_usual_sentence_is_spoken() {
        assert_eq!(
            spoken_audio_failure("MPV não encontrado"),
            "A biblioteca do MPV não foi encontrada na instalação."
        );
    }
}
