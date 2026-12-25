//! `youtube_music.*`: a ponte dos plugins com o YouTube Music (`PluginHostAdapter` do Python).
//!
//! Tudo roda na linha de leitura do plugin: a rede nunca é tocada na thread da tela. A conta é a
//! guardada em disco, a mesma da versão em Python. Os resultados têm as mesmas chaves dos
//! modelos do Python (`YouTubeMediaSearchResult`, `YouTubeMusicPlaylistSummary`...).

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_net::music::{self, SearchKind};
use keytune_net::plugin_music::{self, Opinion};
use keytune_net::plugin_search;
use keytune_net::youtube::Video;
use keytune_plugins::contract::HostError;
use keytune_plugins::host_api::{clamped, text_argument};
use serde_json::{Value, json};

use super::bridge::{net_error, required_account, saved_account};

pub const METHODS: [&str; 7] = [
    "youtube_music.account",
    "youtube_music.search",
    "youtube_music.playlists",
    "youtube_music.playlist",
    "youtube_music.rate",
    "youtube_music.create_playlist",
    "youtube_music.add_tracks",
];

/// Quantos resultados uma busca devolve ao plugin.
const SEARCH_LIMIT: usize = 20;
/// Quantas páginas da biblioteca se pedem, no máximo, para juntar as playlists.
const MAX_LIBRARY_PAGES: usize = 40;
/// O nome da conta muda pouco: o Python também o guarda.
const NAME_TTL: Duration = Duration::from_secs(300);

/// Trata uma chamada `youtube_music.*`.
pub fn call(method: &str, arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    match method {
        "youtube_music.account" => account(storage),
        "youtube_music.search" => search(arguments, storage),
        "youtube_music.playlists" => playlists(arguments, storage),
        "youtube_music.playlist" => playlist(arguments, storage),
        "youtube_music.rate" => rate(arguments, storage),
        "youtube_music.create_playlist" => create_playlist(arguments, storage),
        "youtube_music.add_tracks" => add_tracks(arguments, storage),
        other => Err(HostError::value(format!("Método desconhecido: {other}"))),
    }
}

// -- Conta --------------------------------------------------------------------------

fn name_cache() -> &'static Mutex<Option<(String, Instant)>> {
    static CACHE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// O nome que o YouTube Music dá à conta; sem nome, uma frase no lugar dele.
fn account_name(storage: &Path) -> Result<String, HostError> {
    let mut cache = name_cache().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((name, when)) = cache.as_ref()
        && when.elapsed() < NAME_TTL
    {
        return Ok(name.clone());
    }
    let account = saved_account(storage).ok_or_else(|| {
        HostError::runtime(tr(
            "Não foi possível validar a autenticação salva do YouTube agora. Tente novamente em instantes.",
        ))
    })?;
    let name = music::account_name(&account).map_err(net_error)?;
    let name = if name.is_empty() { tr("Conta do YouTube Music") } else { name };
    *cache = Some((name.clone(), Instant::now()));
    Ok(name)
}

fn account(storage: &Path) -> Result<Value, HostError> {
    let connected = keytune_net::account::Account::is_saved(storage);
    if !connected {
        *name_cache().lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        return Ok(json!({"connected": false, "name": ""}));
    }
    Ok(json!({"connected": true, "name": account_name(storage)?}))
}

// -- Busca --------------------------------------------------------------------------

/// Onde uma busca procura: uma das partes do YouTube Music ou o YouTube comum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Music(SearchKind),
    Youtube,
}

/// O `scope` do plugin; um que não existe vale "músicas", como no Python.
fn scope_of(id: &str) -> Scope {
    match id.trim() {
        "music_videos" => Scope::Music(SearchKind::Videos),
        "music_albums" => Scope::Music(SearchKind::Albums),
        "music_artists" => Scope::Music(SearchKind::Artists),
        "music_playlists" => Scope::Music(SearchKind::Playlists),
        "youtube_videos" | "youtube_channels" | "youtube_playlists" => Scope::Youtube,
        _ => Scope::Music(SearchKind::Songs),
    }
}

/// Os campos de `YouTubeMediaSearchResult`, todos sempre presentes.
#[derive(Default)]
struct Hit {
    source: &'static str,
    result_type: &'static str,
    title: String,
    subtitle: String,
    detail_text: String,
    video_id: String,
    playlist_id: String,
    browse_id: String,
    playback_url: String,
    source_badge: &'static str,
    feedback_add_token: String,
    feedback_remove_token: String,
    in_library: bool,
    owner_browse_id: String,
    owner_title: String,
    is_live: bool,
    duration_seconds: i64,
}

impl Hit {
    fn value(&self) -> Value {
        json!({
            "source": self.source,
            "result_type": self.result_type,
            "title": self.title,
            "subtitle": self.subtitle,
            "detail_text": self.detail_text,
            "video_id": self.video_id,
            "playlist_id": self.playlist_id,
            "browse_id": self.browse_id,
            "playback_url": self.playback_url,
            "source_badge": self.source_badge,
            "feedback_add_token": self.feedback_add_token,
            "feedback_remove_token": self.feedback_remove_token,
            // A busca não traz a avaliação da conta.
            "like_status": "",
            "in_library": self.in_library,
            "library_playlist": false,
            "owner_browse_id": self.owner_browse_id,
            "owner_title": self.owner_title,
            "is_live": self.is_live,
            "resume_seconds": 0,
            "duration_seconds": self.duration_seconds,
            "chapter_start_seconds": Value::Null,
        })
    }
}

/// Um resultado da busca, com todos os campos que a versão em Python entrega.
fn hit(item: &plugin_search::Item) -> Hit {
    let is_youtube = item.source == "youtube";
    let playback_url = match (item.video_id.is_empty(), is_youtube) {
        (true, _) => String::new(),
        (false, true) => format!("https://www.youtube.com/watch?v={}", item.video_id),
        (false, false) => plugin_music::watch_url(&item.video_id, ""),
    };
    Hit {
        source: item.source,
        result_type: item.result_type,
        title: item.title.clone(),
        subtitle: item.subtitle.clone(),
        detail_text: item.detail_text.clone(),
        video_id: item.video_id.clone(),
        playlist_id: item.playlist_id.clone(),
        browse_id: item.browse_id.clone(),
        playback_url,
        source_badge: if is_youtube { "YouTube" } else { "YouTube Music" },
        feedback_add_token: item.feedback_add_token.clone(),
        feedback_remove_token: item.feedback_remove_token.clone(),
        in_library: item.in_library,
        owner_browse_id: item.owner_browse_id.clone(),
        owner_title: item.owner_title.clone(),
        is_live: item.is_live,
        duration_seconds: item.duration_seconds,
    }
}

fn search(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let query = text_argument(arguments, "query", "");
    let query = query.trim();
    if query.is_empty() {
        return Ok(json!([]));
    }
    let hits: Vec<Hit> = match scope_of(&text_argument(arguments, "scope", "music_songs")) {
        Scope::Music(kind) => {
            let account = saved_account(storage);
            let found = plugin_search::search(query, kind, SEARCH_LIMIT, account.as_ref()).map_err(net_error)?;
            found.iter().map(hit).collect()
        }
        Scope::Youtube => {
            let found = plugin_search::youtube(query, SEARCH_LIMIT).map_err(net_error)?;
            found.iter().take(SEARCH_LIMIT).map(hit).collect()
        }
    };
    Ok(Value::Array(hits.iter().map(Hit::value).collect()))
}

// -- Playlists ----------------------------------------------------------------------

/// As playlists da biblioteca, de `limit` em `limit` páginas, pelo título sem caixa.
fn playlists(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let limit = clamped(arguments, "limit", 100, 1, 500)? as usize;
    let account = required_account(storage)?;
    let mut found = Vec::new();
    let mut token = None;
    for _ in 0..MAX_LIBRARY_PAGES {
        let mut page = music::playlists(token.as_ref(), &account).map_err(net_error)?;
        found.append(&mut page.items);
        token = page.next.take();
        if found.len() >= limit || token.is_none() {
            break;
        }
    }
    found.truncate(limit);
    Ok(Value::Array(summaries(found)))
}

/// `{playlist_id, title, track_count_text, source_badge}`, sem repetidas, pelo título sem caixa.
fn summaries(found: Vec<music::Playlist>) -> Vec<Value> {
    let mut seen = std::collections::HashSet::new();
    let mut kept: Vec<music::Playlist> = found
        .into_iter()
        .filter(|item| !item.id.trim().is_empty() && !item.title.trim().is_empty() && seen.insert(item.id.clone()))
        .collect();
    kept.sort_by_key(|item| item.title.trim().to_lowercase());
    kept.iter()
        .map(|item| {
            json!({
                "playlist_id": item.id.trim(),
                "title": item.title.trim(),
                "track_count_text": item.detail.trim(),
                "source_badge": "",
            })
        })
        .collect()
}

fn playlist(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let id = text_argument(arguments, "playlist_id", "");
    let id = id.trim();
    if id.is_empty() {
        return Err(HostError::value("playlist_id é obrigatório."));
    }
    let account = saved_account(storage);
    let content = plugin_music::playlist(id, account.as_ref()).map_err(net_error)?;
    Ok(content_value(&content))
}

/// `{playlist_id, title, item_urls, item_labels}`.
fn content_value(content: &plugin_music::Content) -> Value {
    let videos: Vec<&Video> = content.videos.iter().filter(|video| !video.id.trim().is_empty()).collect();
    json!({
        "playlist_id": content.id,
        "title": content.title,
        "item_urls": videos.iter().map(|video| plugin_music::watch_url(video.id.trim(), &content.id)).collect::<Vec<_>>(),
        "item_labels": videos.iter().map(|video| plugin_music::label(video)).collect::<Vec<_>>(),
    })
}

// -- Avaliar, criar e adicionar -----------------------------------------------------

/// O id do vídeo de um link do YouTube, ou o próprio id (11 letras, números, `-` e `_`).
fn video_id_of(media: &str) -> Option<String> {
    let media = media.trim();
    if let Some(id) = youtube_video_id(media) {
        return Some(id.to_owned());
    }
    let bare =
        media.len() == 11 && media.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    bare.then(|| media.to_owned())
}

fn from_music(media: &str) -> bool {
    let rest = media.trim().split_once("://").map_or("", |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().is_some_and(|host| host.eq_ignore_ascii_case("music.youtube.com"))
}

/// A frase que o Python devolve depois de avaliar.
fn rated_text(opinion: Opinion, music: bool) -> String {
    match (opinion, music) {
        (Opinion::Like, true) => tr("Mídia atual curtida no YouTube Music."),
        (Opinion::Like, false) => tr("Mídia atual curtida no YouTube."),
        (Opinion::Dislike, true) => tr("Mídia atual marcada como não gostei no YouTube Music."),
        (Opinion::Dislike, false) => tr("Mídia atual marcada como não gostei no YouTube."),
        (Opinion::Indifferent, true) => tr("Avaliação da mídia atual removida no YouTube Music."),
        (Opinion::Indifferent, false) => tr("Avaliação da mídia atual removida no YouTube."),
    }
}

fn rate(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let Some(opinion) = Opinion::parse(&text_argument(arguments, "rating", "")) else {
        return Err(HostError::value("rating deve ser LIKE, DISLIKE ou INDIFFERENT."));
    };
    let media = text_argument(arguments, "media_path", "");
    let Some(id) = video_id_of(&media) else {
        return Err(HostError::runtime(tr(
            "A mídia atual não tem um vídeo compatível para curtir ou marcar como não gostei.",
        )));
    };
    let account = required_account(storage)?;
    plugin_music::rate(&id, opinion, &account).map_err(net_error)?;
    Ok(Value::String(rated_text(opinion, from_music(&media))))
}

/// Os ids sem vazios nem repetidos, na ordem em que vieram.
fn video_ids(arguments: &Value) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let items = arguments.get("video_ids").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    items
        .iter()
        .map(|item| keytune_plugins::host_api::text_of(item).trim().to_owned())
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .collect()
}

fn create_playlist(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let title = text_argument(arguments, "title", "");
    let title = title.trim();
    if title.is_empty() {
        return Err(HostError::value("O título da playlist é obrigatório."));
    }
    let description = text_argument(arguments, "description", "");
    let ids = video_ids(arguments);
    let account = required_account(storage)?;
    let id = plugin_music::create(title, &description, &ids, &account).map_err(net_error)?;
    Ok(Value::String(id))
}

fn add_tracks(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let playlist = text_argument(arguments, "playlist_id", "");
    let playlist = playlist.trim();
    if playlist.is_empty() {
        return Err(HostError::runtime(tr("A playlist selecionada é inválida.")));
    }
    let ids = video_ids(arguments);
    if ids.is_empty() {
        return Err(HostError::runtime(tr("Nenhuma faixa válida do YouTube Music foi selecionada.")));
    }
    let account = required_account(storage)?;
    let added = music::add_to_playlist(playlist, &ids, &account).map_err(net_error)?;
    Ok(json!(added))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, title: &str, channel: &str, duration_ms: i64) -> Video {
        Video { id: id.into(), title: title.into(), channel: channel.into(), duration_ms, music: true }
    }

    #[test]
    fn every_scope_of_the_python_search_is_known_and_an_unknown_one_means_songs() {
        assert_eq!(scope_of("music_songs"), Scope::Music(SearchKind::Songs));
        assert_eq!(scope_of(" music_videos "), Scope::Music(SearchKind::Videos));
        assert_eq!(scope_of("music_albums"), Scope::Music(SearchKind::Albums));
        assert_eq!(scope_of("music_artists"), Scope::Music(SearchKind::Artists));
        assert_eq!(scope_of("music_playlists"), Scope::Music(SearchKind::Playlists));
        for scope in ["youtube_videos", "youtube_channels", "youtube_playlists"] {
            assert_eq!(scope_of(scope), Scope::Youtube);
        }
        assert_eq!(scope_of(""), Scope::Music(SearchKind::Songs));
        assert_eq!(scope_of("qualquer"), Scope::Music(SearchKind::Songs));
    }

    fn song(id: &str, title: &str) -> plugin_search::Item {
        plugin_search::Item {
            source: "youtube_music",
            result_type: "song",
            title: title.into(),
            subtitle: "Ana, Bia".into(),
            detail_text: "3:05 · Disco · 1,1 mi de reproduções".into(),
            video_id: id.into(),
            feedback_add_token: "ADD".into(),
            feedback_remove_token: "REMOVE".into(),
            in_library: true,
            owner_browse_id: "UCana".into(),
            owner_title: "Ana".into(),
            ..plugin_search::Item::default()
        }
    }

    #[test]
    fn a_search_result_has_all_the_keys_of_the_python_model() {
        let hit = hit(&song("abcdefghijk", "Canção")).value();
        let keys: Vec<&str> = hit.as_object().unwrap().keys().map(String::as_str).collect();
        let mut expected = [
            "source",
            "result_type",
            "title",
            "subtitle",
            "detail_text",
            "video_id",
            "playlist_id",
            "browse_id",
            "playback_url",
            "source_badge",
            "feedback_add_token",
            "feedback_remove_token",
            "like_status",
            "in_library",
            "library_playlist",
            "owner_browse_id",
            "owner_title",
            "is_live",
            "resume_seconds",
            "duration_seconds",
            "chapter_start_seconds",
        ];
        expected.sort_unstable();
        let mut found = keys.clone();
        found.sort_unstable();
        assert_eq!(found, expected);
        assert_eq!(hit["source"], "youtube_music");
        assert_eq!(hit["result_type"], "song");
        assert_eq!(hit["subtitle"], "Ana, Bia");
        assert_eq!(hit["detail_text"], "3:05 · Disco · 1,1 mi de reproduções");
        assert_eq!(hit["playback_url"], "https://music.youtube.com/watch?v=abcdefghijk");
        assert_eq!(hit["source_badge"], "YouTube Music");
        assert!(hit["chapter_start_seconds"].is_null());
        // Tudo o que a busca descobre chega ao plugin: os códigos da biblioteca e o artista da faixa.
        assert_eq!(
            (hit["feedback_add_token"].as_str(), hit["feedback_remove_token"].as_str()),
            (Some("ADD"), Some("REMOVE"))
        );
        assert_eq!(hit["in_library"], true);
        assert_eq!((hit["owner_browse_id"].as_str(), hit["owner_title"].as_str()), (Some("UCana"), Some("Ana")));
        assert_eq!(hit["like_status"], "");
    }

    #[test]
    fn a_youtube_video_points_to_the_youtube_site_with_its_length_owner_and_live_flag() {
        let video = plugin_search::Item {
            source: "youtube",
            result_type: "video",
            title: "Aula".into(),
            subtitle: "Canal".into(),
            detail_text: "ao vivo · 1:02:05 · 1.234 visualizações".into(),
            video_id: "abcdefghijk".into(),
            owner_browse_id: "UCcanal".into(),
            owner_title: "Canal".into(),
            is_live: true,
            duration_seconds: 3725,
            ..plugin_search::Item::default()
        };
        let hit = hit(&video).value();
        assert_eq!(hit["source"], "youtube");
        assert_eq!(hit["result_type"], "video");
        assert_eq!(hit["playback_url"], "https://www.youtube.com/watch?v=abcdefghijk");
        assert_eq!(hit["detail_text"], "ao vivo · 1:02:05 · 1.234 visualizações");
        assert_eq!(hit["duration_seconds"], 3725);
        assert_eq!(hit["source_badge"], "YouTube");
        assert_eq!(hit["is_live"], true);
        assert_eq!((hit["owner_browse_id"].as_str(), hit["owner_title"].as_str()), (Some("UCcanal"), Some("Canal")));
        // Os campos que só a conta ou o histórico preenchem ficam como o Python os deixa.
        assert_eq!((hit["resume_seconds"].as_i64(), hit["in_library"].as_bool()), (Some(0), Some(false)));
    }

    #[test]
    fn albums_artists_and_playlists_have_no_video_and_no_play_link() {
        let item = |result_type, playlist_id: &str, browse_id: &str| plugin_search::Item {
            source: "youtube_music",
            result_type,
            title: "Nome".into(),
            subtitle: "Oasis".into(),
            detail_text: "Album · 1995".into(),
            playlist_id: playlist_id.into(),
            browse_id: browse_id.into(),
            ..plugin_search::Item::default()
        };
        let album = hit(&item("album", "OLAK5uy_x", "MPREb_1")).value();
        assert_eq!((album["result_type"].as_str(), album["playlist_id"].as_str()), (Some("album"), Some("OLAK5uy_x")));
        assert_eq!((album["browse_id"].as_str(), album["video_id"].as_str()), (Some("MPREb_1"), Some("")));
        assert_eq!((album["playback_url"].as_str(), album["subtitle"].as_str()), (Some(""), Some("Oasis")));
        assert_eq!(album["detail_text"], "Album · 1995");
        let playlist = hit(&item("playlist", "PL1", "VLPL1")).value();
        assert_eq!((playlist["playlist_id"].as_str(), playlist["browse_id"].as_str()), (Some("PL1"), Some("VLPL1")));
        let artist = hit(&item("artist", "", "UC1")).value();
        assert_eq!((artist["result_type"].as_str(), artist["browse_id"].as_str()), (Some("artist"), Some("UC1")));
        assert_eq!(artist["in_library"], false);
    }

    #[test]
    fn playlists_are_unique_named_and_sorted_without_case() {
        let item = |id: &str, title: &str, detail: &str| music::Playlist {
            id: id.into(),
            title: title.into(),
            detail: detail.into(),
        };
        let found = vec![
            item("b", "zebra", "3 faixas"),
            item("a", "Ábaco", ""),
            item("a", "repetida", ""),
            item("", "sem id", ""),
            item("c", "  ", ""),
            item("d", "Beta", " 5 faixas "),
        ];
        let list = summaries(found);
        let titles: Vec<&str> = list.iter().map(|item| item["title"].as_str().unwrap()).collect();
        // Como o `casefold` do Python: pela ordem dos caracteres, então o "Á" vem depois do "z".
        assert_eq!(titles, ["Beta", "zebra", "Ábaco"]);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["playlist_id"], "d");
        assert_eq!(list[0]["track_count_text"], "5 faixas");
        assert_eq!(list[0]["source_badge"], "");
    }

    #[test]
    fn playlist_content_has_urls_with_the_list_and_artist_title_labels() {
        let content = plugin_music::Content {
            id: "PL1".into(),
            title: "Minha".into(),
            videos: vec![
                video("aaaaaaaaaaa", "Um", "Ana", 0),
                video(" ", "Sem id", "X", 0),
                video("bbbbbbbbbbb", "Dois", "", 0),
            ],
        };
        let value = content_value(&content);
        assert_eq!(value["playlist_id"], "PL1");
        assert_eq!(value["title"], "Minha");
        assert_eq!(
            value["item_urls"],
            json!([
                "https://music.youtube.com/watch?v=aaaaaaaaaaa&list=PL1",
                "https://music.youtube.com/watch?v=bbbbbbbbbbb&list=PL1"
            ])
        );
        assert_eq!(value["item_labels"], json!(["Ana — Um", "Dois"]));
    }

    #[test]
    fn the_video_of_a_media_comes_from_the_link_or_is_the_bare_id() {
        assert_eq!(
            video_id_of("https://music.youtube.com/watch?v=abcdefghijk&list=PL1").as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(video_id_of("https://youtu.be/abcdefghijk").as_deref(), Some("abcdefghijk"));
        assert_eq!(video_id_of(" abcdefghijk ").as_deref(), Some("abcdefghijk"));
        assert_eq!(video_id_of("C:\\musicas\\a.mp3"), None);
        assert_eq!(video_id_of("curto"), None);
        assert_eq!(video_id_of("https://example.com/watch?v=abcdefghijk"), None);
    }

    #[test]
    fn the_rating_answer_says_where_the_media_came_from() {
        assert!(from_music("https://music.youtube.com/watch?v=abcdefghijk"));
        assert!(!from_music("https://www.youtube.com/watch?v=abcdefghijk"));
        assert_eq!(rated_text(Opinion::Like, true), "Mídia atual curtida no YouTube Music.");
        assert_eq!(rated_text(Opinion::Dislike, false), "Mídia atual marcada como não gostei no YouTube.");
        assert_eq!(rated_text(Opinion::Indifferent, true), "Avaliação da mídia atual removida no YouTube Music.");
    }

    #[test]
    fn the_arguments_are_checked_in_the_order_the_python_host_checks_them() {
        let folder = tempfile::tempdir().unwrap();
        let storage = folder.path();
        let error = |method: &str, arguments: Value| call(method, &arguments, storage).unwrap_err();
        assert_eq!(
            error("youtube_music.rate", json!({"rating": "meh"})).message,
            "rating deve ser LIKE, DISLIKE ou INDIFFERENT."
        );
        assert!(
            error("youtube_music.rate", json!({"rating": "like", "media_path": "a.mp3"}))
                .message
                .contains("vídeo compatível")
        );
        assert!(
            error("youtube_music.rate", json!({"rating": "like", "media_path": "abcdefghijk"}))
                .message
                .contains("autenticação")
        );
        assert_eq!(error("youtube_music.playlist", json!({"playlist_id": "  "})).message, "playlist_id é obrigatório.");
        assert_eq!(
            error("youtube_music.create_playlist", json!({"title": " "})).message,
            "O título da playlist é obrigatório."
        );
        assert!(error("youtube_music.create_playlist", json!({"title": "x"})).message.contains("autenticação"));
        assert_eq!(error("youtube_music.add_tracks", json!({})).message, "A playlist selecionada é inválida.");
        assert!(
            error("youtube_music.add_tracks", json!({"playlist_id": "PL", "video_ids": [" ", ""]}))
                .message
                .contains("Nenhuma faixa válida")
        );
        assert!(
            error("youtube_music.add_tracks", json!({"playlist_id": "PL", "video_ids": ["a"]}))
                .message
                .contains("autenticação")
        );
        assert!(error("youtube_music.playlists", json!({"limit": 5})).message.contains("autenticação"));
        assert_eq!(call("youtube_music.search", &json!({"query": "  "}), storage).unwrap(), json!([]));
        assert_eq!(
            call("youtube_music.account", &json!({}), storage).unwrap(),
            json!({"connected": false, "name": ""})
        );
    }

    #[test]
    fn video_ids_drop_blanks_and_repeats_and_keep_the_order() {
        assert_eq!(video_ids(&json!({"video_ids": ["b", " a ", "b", "", 7]})), ["b", "a", "7"]);
        assert!(video_ids(&json!({})).is_empty());
        assert!(video_ids(&json!({"video_ids": "abc"})).is_empty());
    }
}
