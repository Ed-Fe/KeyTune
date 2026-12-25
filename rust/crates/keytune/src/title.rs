//! O nome da janela (`_update_title` do Python): o que toca e, sem nada tocando, onde a pessoa está.

use keytune_core::constants::APP_TITLE;

/// O nome da janela. `media` é o que toca; `screen` é o título da tela à vista (rádios online,
/// podcasts, KeyTube, equalizador), ou `None` se a aba à vista é uma playlist.
///
/// Com uma tela à vista e nada tocando o nome diz a tela: "KeyTune — Rádios online". Com uma
/// playlist à vista e nada tocando, é só "KeyTune". O que toca vale para as duas.
pub fn window_title(media: Option<&str>, screen: Option<&str>) -> String {
    match media.or(screen) {
        Some(name) => format!("{APP_TITLE} — {name}"),
        None => APP_TITLE.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_plays_names_the_window_whatever_tab_is_in_view() {
        assert_eq!(window_title(Some("Time"), None), "KeyTune — Time");
        assert_eq!(window_title(Some("Time"), Some("Rádios online")), "KeyTune — Time");
    }

    #[test]
    fn a_screen_in_view_names_the_window_when_nothing_plays() {
        assert_eq!(window_title(None, Some("Rádios online")), "KeyTune — Rádios online");
        assert_eq!(window_title(None, Some("Equalizador")), "KeyTune — Equalizador");
    }

    #[test]
    fn a_playlist_in_view_with_nothing_playing_is_just_the_name_of_the_program() {
        assert_eq!(window_title(None, None), "KeyTune");
    }
}
