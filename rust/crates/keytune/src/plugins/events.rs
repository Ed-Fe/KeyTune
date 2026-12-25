//! Os eventos que o player conta aos plugins: `playback.media_changed` e `tab.changed`.
//!
//! O Python os dispara dentro do motor de reprodução e da troca de aba. Aqui um relógio
//! compara o que está tocando e a aba à vista, o que dá o mesmo resultado sem tocar nesses
//! módulos.

use std::rc::Rc;

use serde_json::json;

use super::{service, with_state};
use crate::app::App;

/// "Artista - Faixa" vira ("Faixa", "Artista"); outro nome fica só como título.
pub(super) fn title_and_artist(label: &str) -> (String, String) {
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    for separator in [" — ", " – ", " - "] {
        if let Some((artist, title)) = label.split_once(separator)
            && !artist.trim().is_empty()
            && !title.trim().is_empty()
        {
            return (title.trim().to_owned(), artist.trim().to_owned());
        }
    }
    (label, String::new())
}

/// Chamada a cada meio segundo, na thread da tela.
pub fn tick(app: &Rc<App>) {
    let Some(service) = service() else { return };
    let tab = app.visible_tab();
    let (media, label, playing_tab) = {
        let state = app.state.borrow();
        let player = state.player();
        let media = player.path.filter(|_| !player.loading);
        let label = state.playing().current_label().unwrap_or_default().to_owned();
        (media, label, state.playing_tab)
    };
    let (changed_tab, changed_media) = with_state(|state| {
        let changed_tab = state.last_tab.is_some_and(|last| last != tab);
        state.last_tab = Some(tab);
        let changed_media = media.as_ref().filter(|path| state.last_media.as_ref() != Some(*path)).cloned();
        state.last_media = media;
        (changed_tab, changed_media)
    });
    if !service.has_running() {
        return;
    }
    if changed_tab {
        service.emit("tab.changed", json!({"index": tab}));
    }
    if let Some(path) = changed_media {
        let (title, artist) = title_and_artist(&label);
        service.emit(
            "playback.media_changed",
            json!({"media_path": path, "title": title, "artist": artist, "playlist_index": playing_tab}),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_split_into_title_and_artist() {
        assert_eq!(title_and_artist("Banda - Canção"), ("Canção".to_owned(), "Banda".to_owned()));
        assert_eq!(title_and_artist("  Banda —  Canção  longa "), ("Canção longa".to_owned(), "Banda".to_owned()));
        assert_eq!(title_and_artist("Só um nome"), ("Só um nome".to_owned(), String::new()));
        assert_eq!(title_and_artist(" - Sem artista"), (" - Sem artista".trim().to_owned(), String::new()));
    }
}
