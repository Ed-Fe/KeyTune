//! "Ir para o canal" e "Ir para o artista": a página de quem publicou um vídeo, na aba KeyTube.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::youtube::Video;
use keytune_net::yt_details;

use super::{access, is_latest, new_request};
use crate::app::{App, Notice};
use crate::sounds::Sound;

/// As faixas do YouTube Music ficam num canal automático, "Artista - Topic", cujo
/// identificador é o do artista no YouTube Music.
const TOPIC_SUFFIX: &str = " - Topic";

/// Quem publicou um vídeo: o canal, ou o artista quando a faixa é do YouTube Music.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub id: String,
    pub name: String,
    pub artist: bool,
}

impl Owner {
    /// O artista (faixa do YouTube Music) ou o canal da mídia, a partir dos detalhes dela.
    /// `None` quando o YouTube não disse qual é o canal.
    pub fn from_details(media_url: &str, channel_id: &str, channel: &str) -> Option<Self> {
        let id = channel_id.trim();
        if id.is_empty() {
            return None;
        }
        let channel = channel.trim();
        if media_url.contains("music.youtube.com") && channel.ends_with(TOPIC_SUFFIX) {
            let name = channel.trim_end_matches(TOPIC_SUFFIX).to_owned();
            return Some(Self { id: id.to_owned(), name, artist: true });
        }
        Some(Self { id: id.to_owned(), name: channel.to_owned(), artist: false })
    }

    /// O texto do botão da caixa de detalhes.
    pub fn button_text(&self) -> String {
        if self.artist { tr("Ir para o &artista") } else { tr("Ir para o &canal") }
    }
}

/// O texto da linha do menu Ações, com o nome de quem publicou.
pub fn menu_text(artist: bool, name: &str) -> String {
    let name = name.replace('&', "&&");
    if artist { tr!("Ir para o artista {name}", name = name) } else { tr!("Ir para o canal {name}", name = name) }
}

/// Abre a aba do KeyTube na página do canal ou do artista, com o foco na lista.
pub fn open(app: &Rc<App>, owner: &Owner) {
    app.open_owner_page(&owner.id, &owner.name, owner.artist);
}

/// Vai à página de quem publicou `video`. Se a lista já trouxe o canal (`known`), abre direto; senão
/// o descobre com os detalhes do vídeo, sem travar a janela.
pub fn go_to_video(app: &Rc<App>, video: &Video, known: Option<&str>) {
    if let Some(id) = known.filter(|id| !id.is_empty()) {
        open(app, &Owner { id: id.to_owned(), name: video.channel.clone(), artist: false });
        return;
    }
    let request = new_request();
    app.announce(tr("Carregando os detalhes."), Notice::Progress);
    let (url, access) = (video.url(), access(app));
    let shown = url.clone();
    app.in_background(
        "yt-owner",
        move || yt_details::fetch(&url, &access),
        move |app, found| {
            if !is_latest(request) {
                return;
            }
            let owner =
                found.ok().and_then(|details| Owner::from_details(&shown, &details.channel_id, &details.channel));
            match owner {
                Some(owner) => open(app, &owner),
                None => {
                    app.play_sound(Sound::Failure);
                    app.announce(tr("Não foi possível carregar os dados do canal agora."), Notice::Errors);
                }
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_music_track_goes_to_its_artist_without_the_topic_suffix() {
        let owner = Owner::from_details("https://music.youtube.com/watch?v=abcdefghijk", "UC1", "Ana - Topic").unwrap();
        assert_eq!(owner, Owner { id: "UC1".into(), name: "Ana".into(), artist: true });
        assert_eq!(owner.button_text(), "Ir para o &artista");
    }

    #[test]
    fn a_video_goes_to_its_channel_even_when_the_name_ends_like_a_topic() {
        let owner = Owner::from_details("https://www.youtube.com/watch?v=abcdefghijk", "UC1", "Ana - Topic").unwrap();
        assert_eq!(owner, Owner { id: "UC1".into(), name: "Ana - Topic".into(), artist: false });
        assert_eq!(owner.button_text(), "Ir para o &canal");
        let music = Owner::from_details("https://music.youtube.com/watch?v=abcdefghijk", "UC1", "Rádio Ana").unwrap();
        assert!(!music.artist);
    }

    #[test]
    fn without_the_channel_there_is_nowhere_to_go() {
        assert_eq!(Owner::from_details("https://www.youtube.com/watch?v=abcdefghijk", "  ", "Ana"), None);
    }

    #[test]
    fn the_menu_line_names_the_owner_and_doubles_the_ampersand() {
        assert_eq!(menu_text(false, "Ana"), "Ir para o canal Ana");
        assert_eq!(menu_text(true, "Rock & Roll"), "Ir para o artista Rock && Roll");
    }
}
