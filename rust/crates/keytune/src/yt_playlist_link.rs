//! Links de playlist do YouTube e do YouTube Music: reconhece o link, lê as faixas e abre a playlist
//! numa aba, como `youtube_links.py` e `_load_youtube_music_playlist_by_id` da versão em Python.

use std::rc::Rc;

use keytune_core::i18n::{tr, trn};
use keytune_core::tr;
use keytune_net::account::Account;
use keytune_net::music::{self, List};
use keytune_net::youtube::{self, Source, Video};
use keytune_net::yt_mixes::{self, Content};

use crate::app::{App, Notice};
use crate::dialogs;
use crate::files::OpenMode;

/// Os endereços do YouTube que o KeyTune reconhece.
const HOSTS: [&str; 4] = ["youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com"];

/// Como começa a origem que o programa guarda numa playlist do YouTube Music.
const SOURCE_PREFIX: &str = "ytmusic://";

/// Mais faixas que isto numa lista só: o resto fica de fora, para a leitura não ser eterna.
const MAX_TRACKS: usize = 5000;

/// O endereço de um link do YouTube, aos pedaços.
struct Link<'a> {
    segments: Vec<&'a str>,
    query: &'a str,
}

fn parse(link: &str) -> Option<Link<'_>> {
    let link = link.trim();
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let rest = rest.split('#').next()?;
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = address.split_once('/').unwrap_or((address, ""));
    let host = host.rsplit('@').next()?.split(':').next()?.trim_end_matches('.').to_lowercase();
    HOSTS
        .contains(&host.as_str())
        .then(|| Link { segments: path.split('/').filter(|segment| !segment.is_empty()).collect(), query })
}

/// Os valores de um campo do endereço, na ordem em que aparecem.
fn values<'a>(query: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    query.split('&').filter_map(move |pair| pair.strip_prefix(name)?.strip_prefix('=')).map(str::trim)
}

fn is_playlist_id(text: &str) -> bool {
    text.len() >= 2 && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// O id da playlist de um link `playlist?list=`, no YouTube ou no YouTube Music. `None` para um
/// vídeo (mesmo dentro de uma playlist) e para qualquer outro link: ele toca só o vídeo.
pub fn playlist_id(link: &str) -> Option<String> {
    let link = parse(link)?;
    let [only] = link.segments.as_slice() else { return None };
    if !only.eq_ignore_ascii_case("playlist") {
        return None;
    }
    values(link.query, "list").find(|id| is_playlist_id(id)).map(str::to_owned)
}

/// O id de uma origem `ytmusic://playlist/ID` ou `ytmusic://mix/ID`, que o programa guarda nas playlists.
fn source_id(text: &str) -> Option<String> {
    let rest = text.get(..SOURCE_PREFIX.len()).filter(|start| start.eq_ignore_ascii_case(SOURCE_PREFIX))?;
    let rest = &text[rest.len()..];
    let (kind, id) = rest.split_once('/')?;
    let known = kind.eq_ignore_ascii_case("playlist") || kind.eq_ignore_ascii_case("mix");
    let id = id.trim_matches('/');
    (known && !id.is_empty()).then(|| id.to_owned())
}

/// O id da playlist que um link cita, de qualquer site e mesmo o de um vídeo dentro dela: é o que a
/// busca da aba KeyTube e a colagem abrem como playlist (`extract_playlist_id_from_text` do Python).
/// Também reconhece o `ytmusic://` que o programa usa como origem.
pub fn playlist_id_in(link: &str) -> Option<String> {
    let link = link.trim();
    if let Some(id) = source_id(link) {
        return Some(id);
    }
    let (_, rest) = link.split_once("://")?;
    let query = rest.split('#').next()?.split_once('?')?.1;
    values(query, "list").find(|id| !id.is_empty()).map(str::to_owned)
}

/// O id que vale para abrir `link` do jeito que `mode` pede: um link recebido de fora do programa
/// (`Alone`) só vira playlist se for o de uma playlist; o colado, também se citar uma.
pub fn wanted_id(link: &str, mode: OpenMode) -> Option<String> {
    match mode {
        OpenMode::Alone => playlist_id(link),
        _ => playlist_id_in(link),
    }
}

/// O que a playlist guarda como origem: "ytmusic://playlist/ID", ou "mix" quando o YouTube a monta.
pub fn source_of(id: &str) -> String {
    let kind = if id.trim().to_uppercase().starts_with("RD") { "mix" } else { "playlist" };
    format!("ytmusic://{kind}/{}", id.trim())
}

/// A playlist, como o yt-dlp a lê.
pub fn playlist_url(id: &str) -> String {
    keytune_net::yt_discover::playlist_url(id)
}

/// O texto de uma faixa na lista: "artista — título" no YouTube Music, só o título no YouTube.
pub fn label_of(video: &Video) -> String {
    if video.music && !video.channel.trim().is_empty() {
        format!("{} — {}", video.channel.trim(), video.title)
    } else {
        video.title.clone()
    }
}

/// Todas as faixas de uma lista do YouTube Music, página a página.
pub fn music_tracks(list: &List, account: Option<&Account>) -> Result<Vec<Video>, String> {
    // Uma mix é montada pelo YouTube e vem como a lista "Watch Next".
    if let List::Playlist(id) = list
        && yt_mixes::is_mix_id(id)
    {
        return yt_mixes::watch_tracks(id, account);
    }
    let mut tracks: Vec<Video> = Vec::new();
    let mut token = None;
    loop {
        let page = music::list(list, token.as_ref(), account).map_err(|error| error.to_string())?;
        tracks.extend(page.items);
        token = page.next;
        if !page.has_more || token.is_none() || tracks.len() >= MAX_TRACKS {
            return Ok(tracks);
        }
    }
}

/// Todos os vídeos de uma lista que o yt-dlp lê, página a página.
pub fn listed_videos(source: &Source) -> Result<Vec<Video>, String> {
    let mut videos: Vec<Video> = Vec::new();
    loop {
        let page = youtube::list(source, videos.len()).map_err(|error| error.to_string())?;
        let received = page.items.len();
        videos.extend(page.items);
        if !page.has_more || received == 0 || videos.len() >= MAX_TRACKS {
            return Ok(videos);
        }
    }
}

/// A playlist `id` com o nome que o YouTube dá a ela: pelo YouTube Music e, se ele não souber ou ela
/// vier vazia, pelo yt-dlp. Sem nome, vale `fallback_title`, como no Python.
pub fn content_of(id: &str, fallback_title: &str, account: Option<&Account>) -> Result<Content, String> {
    let read = yt_mixes::playlist_content(id, fallback_title, account, MAX_TRACKS);
    match read {
        Ok(content) if !content.tracks.is_empty() => Ok(content),
        other => {
            let title = other.map_or_else(|_| fallback_title.to_owned(), |content| content.title);
            listed_videos(&Source::List(playlist_url(id))).map(|tracks| Content { title, tracks })
        }
    }
}

/// O texto dito quando a playlist chega.
fn loaded_text(title: &str, count: usize) -> String {
    let text = trn(
        "Playlist do YouTube Music carregada: {title}. {count} item.",
        "Playlist do YouTube Music carregada: {title}. {count} itens.",
        count as i64,
    );
    keytune_core::i18n::fill(&text, &[("title", title), ("count", &count.to_string())])
}

impl App {
    /// Abre a playlist `id` numa aba nova e a toca, lendo as faixas fora da tela.
    pub fn open_youtube_playlist(self: &Rc<Self>, id: String) {
        // Até a playlist chegar não se sabe o nome dela; depois vale o que o YouTube diz.
        self.open_youtube_playlist_named(id, tr("Playlist do YouTube Music"));
    }

    /// O mesmo, com o nome que a lista já mostrava: vale até o YouTube dizer o dela.
    pub fn open_youtube_playlist_named(self: &Rc<Self>, id: String, fallback: String) {
        self.announce(tr!("Carregando playlist do YouTube Music: {title}.", title = fallback), Notice::Progress);
        let account = self.account();
        let wanted = id.clone();
        let work = move || content_of(&wanted, &fallback, account.as_deref());
        self.in_background("playlist-link", work, move |app, found| match found {
            Ok(content) if content.tracks.is_empty() => {
                let text = tr("A playlist selecionada não tem faixas reproduzíveis no momento.");
                dialogs::warn(&app.ui.frame, "YouTube Music", &text);
            }
            Ok(Content { title, tracks }) => {
                let announcement = loaded_text(&title, tracks.len());
                let items = tracks.iter().map(|video| (video.url(), Some(label_of(video)))).collect();
                app.open_prepared_playlist(items, title, source_of(&id), announcement);
            }
            Err(detail) => {
                let text = format!(
                    "{}\n\n{}",
                    tr("Não foi possível carregar a playlist do YouTube Music."),
                    tr!("Detalhes: {detail}", detail = detail)
                );
                dialogs::error(&app.ui.frame, "YouTube Music", &text);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_link_gives_the_playlist() {
        assert_eq!(playlist_id("https://www.youtube.com/playlist?list=PLabc123"), Some("PLabc123".into()));
        assert_eq!(playlist_id("https://music.youtube.com/playlist?list=OLAK5uy_x&si=1"), Some("OLAK5uy_x".into()));
        assert_eq!(playlist_id("  https://m.youtube.com/playlist/?list=PLabc123#t  "), Some("PLabc123".into()));
    }

    #[test]
    fn a_video_link_is_not_a_playlist_even_inside_one() {
        assert_eq!(playlist_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLabc123"), None);
        assert_eq!(playlist_id("https://youtu.be/dQw4w9WgXcQ?list=PLabc123"), None);
        assert_eq!(playlist_id("https://www.youtube.com/playlist"), None);
        assert_eq!(playlist_id("https://www.youtube.com/playlist?list=x"), None);
    }

    #[test]
    fn other_sites_and_texts_are_left_alone() {
        assert_eq!(playlist_id("https://example.com/playlist?list=PLabc123"), None);
        assert_eq!(playlist_id("ftp://www.youtube.com/playlist?list=PLabc123"), None);
        assert_eq!(playlist_id("PLabc123"), None);
    }

    #[test]
    fn a_link_from_any_site_that_names_a_list_opens_it_as_a_playlist() {
        assert_eq!(playlist_id_in("https://example.com/?list=PLabc123"), Some("PLabc123".into()));
        assert_eq!(playlist_id_in("https://youtu.be/dQw4w9WgXcQ?list=PLabc123&t=5"), Some("PLabc123".into()));
        assert_eq!(
            playlist_id_in("  https://invidious.example/watch?v=x&list=&list=PLdef456#a  "),
            Some("PLdef456".into())
        );
        assert_eq!(playlist_id_in("https://example.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(playlist_id_in("https://example.com/?list="), None);
        // Sem endereço completo, ou só o id solto, não é link.
        assert_eq!(playlist_id_in("www.youtube.com/playlist?list=PLabc123"), None);
        assert_eq!(playlist_id_in("PLabc123"), None);
    }

    #[test]
    fn the_source_the_program_keeps_gives_back_its_id() {
        assert_eq!(playlist_id_in("ytmusic://playlist/PLabc123"), Some("PLabc123".into()));
        assert_eq!(playlist_id_in("YTMUSIC://mix/RDAMVMdQw4w9WgXcQ/"), Some("RDAMVMdQw4w9WgXcQ".into()));
        assert_eq!(playlist_id_in("ytmusic://other/PLabc123"), None);
        assert_eq!(playlist_id_in("ytmusic://playlist/"), None);
    }

    #[test]
    fn pasting_a_video_inside_a_playlist_opens_the_playlist() {
        let link = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLabc123&index=2";
        assert_eq!(playlist_id_in(link), Some("PLabc123".into()));
        assert_eq!(wanted_id(link, OpenMode::Here), Some("PLabc123".into()));
        assert_eq!(wanted_id(link, OpenMode::Alone), None);
        assert_eq!(playlist_id_in("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), None);
        let plain = "https://www.youtube.com/playlist?list=PLabc123";
        assert_eq!(wanted_id(plain, OpenMode::Alone), Some("PLabc123".into()));
    }

    #[test]
    fn the_source_tells_a_mix_from_a_playlist() {
        assert_eq!(source_of("PLabc123"), "ytmusic://playlist/PLabc123");
        assert_eq!(source_of(" RDAMVMdQw4w9WgXcQ "), "ytmusic://mix/RDAMVMdQw4w9WgXcQ");
    }

    #[test]
    fn a_music_track_is_listed_with_its_artist() {
        let track = |music, channel: &str| Video {
            id: "dQw4w9WgXcQ".into(),
            title: "Canção".into(),
            channel: channel.into(),
            duration_ms: 0,
            music,
        };
        assert_eq!(label_of(&track(true, "Ana")), "Ana — Canção");
        assert_eq!(label_of(&track(true, " ")), "Canção");
        assert_eq!(label_of(&track(false, "Canal")), "Canção");
    }

    #[test]
    fn the_loaded_text_counts_the_items() {
        assert_eq!(loaded_text("Mix", 1), "Playlist do YouTube Music carregada: Mix. 1 item.");
        assert_eq!(loaded_text("Mix", 25), "Playlist do YouTube Music carregada: Mix. 25 itens.");
    }
}
