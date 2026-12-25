//! Os eventos que o player conta aos plugins: `playback.media_changed` e `tab.changed`.
//!
//! O Python os dispara dentro do motor de reprodução (quando a mídia abre) e da troca de
//! aba. Aqui o player chama estas funções nos mesmos lugares, então uma troca rápida de
//! faixa nunca passa despercebida. Nada espera: o evento só entra na fila do plugin.

use serde_json::{Value, json};

use super::service;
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

/// O que o plugin recebe em `playback.media_changed`.
fn media_payload(path: &str, label: &str, playlist_index: usize) -> Value {
    let (title, artist) = title_and_artist(label);
    json!({"media_path": path, "title": title, "artist": artist, "playlist_index": playlist_index})
}

/// O que o plugin recebe em `tab.changed`.
fn tab_payload(index: usize) -> Value {
    json!({"index": index})
}

/// Uma mídia acabou de abrir, ou a passagem para ela começou. Na thread da tela.
pub fn media_changed(app: &App) {
    let Some(service) = service().filter(|service| service.has_running()) else { return };
    let payload = {
        let state = app.state.borrow();
        let Some(path) = state.player().path else { return };
        let label = state.playing().current_label().unwrap_or_default().to_owned();
        media_payload(&path, &label, state.playing_tab)
    };
    service.emit("playback.media_changed", payload);
}

/// A pessoa trocou de aba. Na thread da tela.
pub fn tab_changed(index: usize) {
    if let Some(service) = service().filter(|service| service.has_running()) {
        service.emit("tab.changed", tab_payload(index));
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

    #[test]
    fn the_payloads_have_the_keys_of_the_python_events() {
        let media = media_payload("C:\\musicas\\a.mp3", "Banda - Canção", 2);
        assert_eq!(
            media,
            json!({"media_path": "C:\\musicas\\a.mp3", "title": "Canção", "artist": "Banda", "playlist_index": 2})
        );
        assert_eq!(tab_payload(3), json!({"index": 3}));
    }
}
