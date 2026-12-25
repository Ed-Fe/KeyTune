//! O que os plugins pedem ao YouTube Music e que o resto do programa não usa assim:
//! o conteúdo de uma playlist com o título, a avaliação sem opinião e a criação com descrição.
//!
//! O resto (busca, playlists da conta, adicionar faixas) já está em `music`.

use keytune_core::i18n::tr;
use serde_json::{Value, json};

use crate::account::Account;
use crate::http::{Error, Result};
use crate::music::{self, List};
use crate::youtube::Video;
use crate::yt_playlists::{self, Privacy};

/// Quantas páginas de uma playlist se lêem, no máximo: a de 5 mil faixas já é rara.
const MAX_PAGES: usize = 100;

/// O que o YouTube Music sabe de uma playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    pub id: String,
    pub title: String,
    pub videos: Vec<Video>,
}

/// O endereço de uma faixa, com a playlist de onde veio.
pub fn watch_url(video_id: &str, playlist_id: &str) -> String {
    if playlist_id.is_empty() {
        format!("https://music.youtube.com/watch?v={video_id}")
    } else {
        format!("https://music.youtube.com/watch?v={video_id}&list={playlist_id}")
    }
}

/// "Artista — Faixa", como a lista de playlists do programa em Python escreve.
pub fn label(video: &Video) -> String {
    let title = if video.title.trim().is_empty() { tr("Faixa sem título") } else { video.title.trim().to_owned() };
    if video.channel.trim().is_empty() { title } else { format!("{} — {title}", video.channel.trim()) }
}

/// O título que o cabeçalho de uma playlist mostra.
fn header_title(answer: &Value) -> Option<String> {
    let header = ["musicResponsiveHeaderRenderer", "musicDetailHeaderRenderer", "musicImmersiveHeaderRenderer"]
        .iter()
        .find_map(|name| music::first(answer, name))?;
    Some(music::text(header.get("title"))).filter(|title| !title.is_empty())
}

/// As playlists montadas pelo YouTube (mixes e rádios) abrem pela fila "A seguir".
fn is_mix(id: &str) -> bool {
    id.starts_with("RD")
}

/// Todas as faixas de uma playlist e o título dela. Não pede conta: uma playlist pública
/// abre sem ela, e a conta, se há, só entra para as particulares.
pub fn playlist(id: &str, account: Option<&Account>) -> Result<Content> {
    let id = id.trim().trim_start_matches("VL").to_owned();
    if is_mix(&id) {
        return mix(&id, account);
    }
    let body = json!({ "browseId": format!("VL{id}") });
    let answer = match music::request("browse", body.clone(), &[], account) {
        // Uma playlist pública abre mesmo com o login vencido.
        Err(Error::SignedOut) => music::request("browse", body, &[], None)?,
        other => other?,
    };
    let title = header_title(&answer).unwrap_or_else(|| tr("Playlist do YouTube Music"));
    let mut page = music::parse_tracks(&answer);
    let mut videos = std::mem::take(&mut page.items);
    for _ in 0..MAX_PAGES {
        let Some(next) = page.next.take() else { break };
        page = music::list(&List::Playlist(id.clone()), Some(&next), account)?;
        videos.append(&mut page.items);
    }
    Ok(Content { id, title, videos })
}

/// Um mix: a fila que o YouTube Music monta, sem título próprio.
fn mix(id: &str, account: Option<&Account>) -> Result<Content> {
    let body = json!({
        "playlistId": id,
        "enablePersistentPlaylistPanel": true,
        "isAudioOnly": true,
        "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
    });
    let answer = match music::request("next", body.clone(), &[], account) {
        Err(Error::SignedOut) => music::request("next", body, &[], None)?,
        other => other?,
    };
    let (videos, _) = music::parse_radio(&answer);
    Ok(Content { id: id.to_owned(), title: tr("Seleção do YouTube Music"), videos })
}

/// Como a conta avalia uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opinion {
    Like,
    Dislike,
    /// Tira a avaliação que havia.
    Indifferent,
}

impl Opinion {
    /// `LIKE`, `DISLIKE` ou `INDIFFERENT`, em qualquer caixa.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_uppercase().as_str() {
            "LIKE" => Some(Self::Like),
            "DISLIKE" => Some(Self::Dislike),
            "INDIFFERENT" => Some(Self::Indifferent),
            _ => None,
        }
    }

    fn endpoint(self) -> &'static str {
        match self {
            Self::Like => "like/like",
            Self::Dislike => "like/dislike",
            Self::Indifferent => "like/removelike",
        }
    }
}

/// Avalia uma faixa na conta, sem conferir antes como estava.
pub fn rate(video_id: &str, opinion: Opinion, account: &Account) -> Result<()> {
    music::request(opinion.endpoint(), json!({ "target": { "videoId": video_id } }), &[], Some(account)).map(|_| ())
}

/// Cria uma playlist privada, já com as faixas, e devolve o id dela.
pub fn create(title: &str, description: &str, video_ids: &[String], account: &Account) -> Result<String> {
    let mut body = yt_playlists::create_body(title, Privacy::Private, video_ids);
    body["description"] = json!(description.trim());
    let answer = music::request("playlist/create", body, &[], Some(account))?;
    yt_playlists::created_id(&answer)
        .map(str::to_owned)
        .ok_or_else(|| Error::Refused(tr("O YouTube Music não confirmou a criação da playlist. Tente novamente.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(title: &str, channel: &str) -> Video {
        Video { id: "aaaaaaaaaaa".into(), title: title.into(), channel: channel.into(), duration_ms: 0, music: true }
    }

    #[test]
    fn the_title_comes_from_whichever_header_the_page_has() {
        let run = |text: &str| json!({ "runs": [{ "text": text }] });
        let new = json!({ "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": { "content": {
            "sectionListRenderer": { "contents": [{ "musicResponsiveHeaderRenderer": { "title": run("Minhas favoritas") } }] }
        } } }] } } });
        assert_eq!(header_title(&new).as_deref(), Some("Minhas favoritas"));
        let old = json!({ "header": { "musicDetailHeaderRenderer": { "title": run("Álbum") } } });
        assert_eq!(header_title(&old).as_deref(), Some("Álbum"));
        let editable = json!({ "header": { "musicEditablePlaylistDetailHeaderRenderer": { "header": {
            "musicResponsiveHeaderRenderer": { "title": run("Minha") }
        } } } });
        assert_eq!(header_title(&editable).as_deref(), Some("Minha"));
        assert_eq!(header_title(&json!({})), None);
        assert_eq!(header_title(&json!({ "header": { "musicDetailHeaderRenderer": { "title": run("") } } })), None);
    }

    #[test]
    fn the_watch_address_carries_the_playlist_when_there_is_one() {
        assert_eq!(watch_url("abc", ""), "https://music.youtube.com/watch?v=abc");
        assert_eq!(watch_url("abc", "PL1"), "https://music.youtube.com/watch?v=abc&list=PL1");
    }

    #[test]
    fn the_label_puts_the_artist_before_the_title() {
        assert_eq!(label(&video("Canção", "Ana")), "Ana — Canção");
        assert_eq!(label(&video("Canção", " ")), "Canção");
        assert_eq!(label(&video("", "Ana")), "Ana — Faixa sem título");
    }

    #[test]
    fn opinions_are_read_in_any_case_and_use_their_own_endpoint() {
        assert_eq!(Opinion::parse(" like "), Some(Opinion::Like));
        assert_eq!(Opinion::parse("Dislike"), Some(Opinion::Dislike));
        assert_eq!(Opinion::parse("indifferent"), Some(Opinion::Indifferent));
        assert_eq!(Opinion::parse("meh"), None);
        assert_eq!(Opinion::Indifferent.endpoint(), "like/removelike");
        assert_ne!(Opinion::Like.endpoint(), Opinion::Dislike.endpoint());
    }

    #[test]
    fn mixes_are_the_playlists_the_youtube_builds() {
        assert!(is_mix("RDAMPLPL1") && is_mix("RDCLAK5uy"));
        assert!(!is_mix("PLabc") && !is_mix("OLAK5uy"));
    }
}
