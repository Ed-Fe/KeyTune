//! A letra da música atual, numa janela de leitura.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::lyrics::{self, Lyrics};

use crate::app::{App, Notice};
use crate::dialogs;

/// O artista e a música de um nome como "Ana - Canção.mp3".
fn split_name(name: &str) -> (String, String) {
    let is_file = keytune_core::media::is_media(name);
    let name = if is_file { keytune_core::paths::file_stem(name) } else { name };
    match name.split_once(" - ") {
        // "03 - Canção": o número da faixa não é um artista.
        Some((artist, title)) if !artist.trim().chars().all(|c| c.is_ascii_digit() || c == '.') => {
            (artist.trim().to_owned(), title.trim().to_owned())
        }
        Some((_, title)) => (String::new(), title.trim().to_owned()),
        None => (String::new(), name.trim().to_owned()),
    }
}

impl App {
    pub fn show_lyrics(self: &Rc<Self>) {
        let (player, name) = {
            let state = self.state.borrow();
            (state.player(), state.playing().current_label().unwrap_or_default().to_owned())
        };
        let Some(path) = player.path else {
            self.announce(tr("Nenhuma mídia carregada."), Notice::Errors);
            return;
        };
        // Numa rádio, quem diz a música é a própria transmissão.
        let name = if player.stream_title.is_empty() { name } else { player.stream_title };
        let (artist, title) = split_name(&name);
        if title.is_empty() {
            self.announce(tr("Informações da faixa incompletas para buscar a letra."), Notice::Errors);
            return;
        }
        self.announce(tr("Buscando letra..."), Notice::Progress);
        let duration = player.duration_ms.unwrap_or(0);
        let work = move || lyrics::find(&artist, &title, duration);
        self.in_background("letra", work, move |app, found| {
            // Outra mídia começou: a letra não é mais a dela.
            if app.state.borrow().player().path.as_deref() != Some(path.as_str()) {
                return;
            }
            let info = tr!("Letra da música {info}", info = name);
            match found {
                Ok(Some(Lyrics::Text(text))) => dialogs::read_text(&app.ui.frame, &info, &tr("Letra da música"), &text),
                Ok(Some(Lyrics::Instrumental)) => {
                    let text = tr("Segundo o LRCLIB, esta faixa é instrumental: não tem letra.");
                    app.announce(text, Notice::Errors);
                }
                Ok(None) => app.announce(tr("Letra não encontrada para esta mídia."), Notice::Errors),
                Err(error) => app.announce(tr!("Detalhes: {detail}", detail = error), Notice::Errors),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::split_name;

    #[test]
    fn splits_artist_and_title() {
        let split = |name| split_name(name);
        assert_eq!(split("Ana - Canção.mp3"), ("Ana".into(), "Canção".into()));
        assert_eq!(split("03 - Canção.flac"), (String::new(), "Canção".into()));
        assert_eq!(split("Canção vol. 2"), (String::new(), "Canção vol. 2".into()));
    }
}
