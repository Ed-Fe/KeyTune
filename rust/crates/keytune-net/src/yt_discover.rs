//! Descobrir conteúdo no YouTube: o que a conta recomenda, guarda e assistiu, a
//! busca de canais e playlists e as páginas de um canal.
//!
//! As listas da conta e a busca vêm do YouTube.js, com os cookies da conta; as
//! páginas de um canal, do yt-dlp. Quem usa roda isto fora da tela.

use keytune_core::i18n::tr;
use serde_json::{Value, json};

use crate::account::Account;
use crate::youtube::{self, Video};
use crate::{PAGE_SIZE, Page, youtubejs};

/// O idioma e a região do conteúdo, como o YouTube.js os pede.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Locale {
    /// Vazio segue o inglês do YouTube.js.
    pub lang: String,
    pub location: String,
}

impl Locale {
    fn fields(&self) -> Value {
        let mut fields = json!({});
        if !self.lang.is_empty() {
            fields["lang"] = json!(self.lang);
        }
        if !self.location.is_empty() {
            fields["location"] = json!(self.location);
        }
        fields
    }
}

/// O que se busca além dos vídeos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    Channels,
    Playlists,
}

impl SearchKind {
    fn api(self) -> &'static str {
        match self {
            Self::Channels => "channels",
            Self::Playlists => "playlists",
        }
    }
}

/// As partes da página de um canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Videos,
    Shorts,
    Streams,
    Playlists,
}

impl Section {
    pub const ALL: [Self; 4] = [Self::Videos, Self::Shorts, Self::Streams, Self::Playlists];

    /// O que vai no endereço do canal.
    fn path(self) -> &'static str {
        match self {
            Self::Videos => "videos",
            Self::Shorts => "shorts",
            Self::Streams => "streams",
            Self::Playlists => "playlists",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Videos => tr("Vídeos"),
            Self::Shorts => tr("Shorts"),
            Self::Streams => tr("Ao vivo"),
            Self::Playlists => tr("Playlists"),
        }
    }
}

/// Uma lista que se abre.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// As pastas do YouTube comum; quem monta as linhas é a aba.
    GroupYoutube,
    /// As pastas do YouTube Music; quem monta as linhas é a aba.
    GroupMusic,
    HomeFeed,
    WatchLater,
    LikedVideos,
    WatchHistory,
    Shorts,
    Search {
        kind: SearchKind,
        text: String,
    },
    Channel {
        id: String,
        title: String,
    },
    Section {
        channel: String,
        section: Section,
    },
    ChannelSearch {
        channel: String,
        text: String,
    },
}

impl Node {
    /// Se só a conta conectada vê esta lista.
    pub fn needs_account(&self) -> bool {
        matches!(self, Self::HomeFeed | Self::WatchLater | Self::LikedVideos | Self::WatchHistory | Self::Shorts)
    }

    /// O canal a que a lista pertence, se pertence a um.
    pub fn channel(&self) -> Option<&str> {
        match self {
            Self::Channel { id, .. } | Self::Section { channel: id, .. } | Self::ChannelSearch { channel: id, .. } => {
                Some(id)
            }
            _ => None,
        }
    }
}

/// Uma linha de uma lista.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Video(Video),
    /// Uma lista que se abre.
    Folder {
        node: Node,
        title: String,
        detail: String,
    },
    /// Uma playlist do YouTube, que se abre pelo endereço dela.
    Playlist {
        id: String,
        title: String,
        owner: String,
    },
}

impl Entry {
    fn folder(node: Node, title: impl Into<String>) -> Self {
        Self::Folder { node, title: title.into(), detail: String::new() }
    }
}

/// Os dois grupos do início da aba.
pub fn home() -> Vec<Entry> {
    vec![Entry::folder(Node::GroupYoutube, tr("YouTube")), Entry::folder(Node::GroupMusic, tr("YouTube Music"))]
}

/// O que há no grupo do YouTube comum, para a conta conectada.
pub fn youtube_folders() -> Vec<Entry> {
    vec![
        Entry::folder(Node::HomeFeed, tr("Recomendados do YouTube")),
        Entry::folder(Node::WatchLater, tr("Assistir mais tarde")),
        Entry::folder(Node::LikedVideos, tr("Vídeos curtidos do YouTube")),
        Entry::folder(Node::WatchHistory, tr("Histórico do YouTube")),
        Entry::folder(Node::Shorts, tr("Shorts")),
    ]
}

/// As partes de um canal.
pub fn channel_folders(channel: &str) -> Vec<Entry> {
    let section =
        |section: Section| Entry::folder(Node::Section { channel: channel.to_owned(), section }, section.label());
    Section::ALL.into_iter().map(section).collect()
}

fn text(entry: &Value, key: &str) -> String {
    entry.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

/// Uma linha da resposta do YouTube.js ou do yt-dlp: vídeo, canal ou playlist.
pub fn parse_entry(entry: &Value) -> Option<Entry> {
    let (id, url, title) = (text(entry, "id"), text(entry, "url"), text(entry, "title"));
    if title.is_empty() || (id.is_empty() && url.is_empty()) {
        return None;
    }
    let owner = [text(entry, "channel"), text(entry, "uploader")].into_iter().find(|name| !name.is_empty());
    let owner = owner.unwrap_or_default();
    if url.contains("/channel/") || (url.is_empty() && id.starts_with("UC")) {
        let detail = match text(entry, "detail_text") {
            detail if detail.is_empty() => follower_count(entry),
            detail => detail,
        };
        let channel = [text(entry, "channel_id"), id].into_iter().find(|id| !id.is_empty())?;
        return Some(Entry::Folder { node: Node::Channel { id: channel, title: title.clone() }, title, detail });
    }
    if url.contains("list=") {
        return Some(Entry::Playlist { id, title, owner });
    }
    let id = if id.is_empty() { url } else { id };
    if id.len() != 11 {
        return None;
    }
    let seconds = entry.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
    let duration_ms = if seconds > 0.0 {
        (seconds * 1000.0) as i64
    } else {
        crate::music::duration(&text(entry, "duration_text")).unwrap_or(0)
    };
    Some(Entry::Video(Video { id, title, channel: owner, duration_ms, music: false }))
}

/// "12345 inscritos", quando o yt-dlp só dá o número.
fn follower_count(entry: &Value) -> String {
    match entry.get("channel_follower_count").and_then(Value::as_u64) {
        Some(count) if count > 0 => format!("{count}{}", tr(" inscritos")),
        _ => String::new(),
    }
}

/// As linhas de uma resposta com `entries`.
fn parse_entries(answer: &Value) -> Vec<Entry> {
    answer.get("entries").and_then(Value::as_array).into_iter().flatten().filter_map(parse_entry).collect()
}

/// A página de uma resposta do YouTube.js.
fn parse_page(answer: &Value) -> Page<Entry> {
    let has_more = answer.get("has_more").and_then(Value::as_bool).unwrap_or(false);
    Page { items: parse_entries(answer), has_more, next: None }
}

/// O endereço de uma parte da página de um canal.
pub fn section_url(channel: &str, section: Section) -> String {
    format!("https://www.youtube.com/channel/{channel}/{}", section.path())
}

/// O texto do yt-dlp quando o canal não tem a parte pedida (nunca publicou Shorts, por exemplo).
const MISSING_TAB: &str = "does not have a";

fn load_section(channel: &str, section: Section, start: usize) -> Result<Page<Entry>, String> {
    let (first, last) = ((start + 1).to_string(), (start + PAGE_SIZE).to_string());
    let url = section_url(channel, section);
    let answer =
        match youtube::run(&["--flat-playlist", "--playlist-start", &first, "--playlist-end", &last, "--", &url]) {
            Ok(answer) => answer,
            Err(error) if error.to_string().contains(MISSING_TAB) => return Ok(Page::whole(Vec::new())),
            Err(error) => return Err(error.to_string()),
        };
    let entries: Vec<&Value> = answer.get("entries").and_then(Value::as_array).into_iter().flatten().collect();
    let mut page = parse_page(&answer);
    page.has_more = entries.len() >= PAGE_SIZE;
    Ok(page)
}

/// O pedido ao YouTube.js de uma página, com o idioma do conteúdo.
fn ask(
    action: &str,
    mut fields: Value,
    start: usize,
    account: Option<&Account>,
    locale: &Locale,
) -> Result<Page<Entry>, String> {
    fields["start"] = json!(start);
    fields["count"] = json!(PAGE_SIZE);
    if let (Some(fields), Some(extra)) = (fields.as_object_mut(), locale.fields().as_object()) {
        fields.extend(extra.clone());
    }
    youtubejs::action(action, fields, account).map(|answer| parse_page(&answer))
}

/// Uma página de `node`. Os grupos não passam por aqui: a aba monta as linhas deles.
pub fn load(node: &Node, start: usize, account: Option<&Account>, locale: &Locale) -> Result<Page<Entry>, String> {
    if node.needs_account() && account.is_none() {
        return Err(tr("Conecte a conta do YouTube para fazer isto."));
    }
    match node {
        Node::GroupYoutube | Node::GroupMusic => Ok(Page::whole(Vec::new())),
        Node::HomeFeed => ask("home_feed", json!({}), start, account, locale),
        Node::WatchLater => ask("account_playlist", json!({ "playlist_id": "WL" }), start, account, locale),
        Node::LikedVideos => ask("account_playlist", json!({ "playlist_id": "LL" }), start, account, locale),
        Node::WatchHistory => ask("watch_history", json!({}), start, account, locale),
        Node::Shorts => ask("shorts", json!({}), start, account, locale),
        Node::Search { kind, text } => {
            ask("search", json!({ "query": text, "kind": kind.api() }), start, account, locale)
        }
        Node::Channel { id, .. } => Ok(Page::whole(channel_folders(id))),
        Node::Section { channel, section } => load_section(channel, *section, start),
        Node::ChannelSearch { channel, text } => {
            ask("channel_search", json!({ "channel_id": channel, "query": text }), start, account, locale)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_entry_becomes_a_video() {
        let entry = json!({
            "id": "dQw4w9WgXcQ", "title": "Clipe", "channel": "Canal", "channel_id": "UCabc", "duration": 212.0,
            "view_count_text": "1 mi de visualizações", "published": "há 2 dias",
        });
        let Some(Entry::Video(video)) = parse_entry(&entry) else { panic!("não é vídeo") };
        assert_eq!(
            (video.id.as_str(), video.title.as_str(), video.channel.as_str()),
            ("dQw4w9WgXcQ", "Clipe", "Canal")
        );
        assert_eq!((video.duration_ms, video.music), (212_000, false));
    }

    #[test]
    fn the_duration_can_come_as_text() {
        let entry = json!({ "id": "dQw4w9WgXcQ", "title": "Clipe", "duration_text": "3:32" });
        let Some(Entry::Video(video)) = parse_entry(&entry) else { panic!("não é vídeo") };
        assert_eq!(video.duration_ms, 212_000);
    }

    #[test]
    fn a_channel_entry_opens_the_channel() {
        let entry = json!({
            "id": "UCabcdefghijklmnopqrstuv", "title": "Canal", "url": "https://www.youtube.com/channel/UCabcdefghijklmnopqrstuv",
            "channel_id": "UCabcdefghijklmnopqrstuv", "detail_text": "1,2 mil inscritos",
        });
        let Some(Entry::Folder { node, title, detail }) = parse_entry(&entry) else { panic!("não é canal") };
        assert_eq!(node, Node::Channel { id: "UCabcdefghijklmnopqrstuv".into(), title: "Canal".into() });
        assert_eq!((title.as_str(), detail.as_str()), ("Canal", "1,2 mil inscritos"));
        assert_eq!(node.channel(), Some("UCabcdefghijklmnopqrstuv"));
    }

    #[test]
    fn a_channel_without_a_url_is_known_by_its_id() {
        let entry = json!({ "id": "UCabcdefghijklmnopqrstuv", "title": "Canal", "channel_follower_count": 1500 });
        let Some(Entry::Folder { detail, .. }) = parse_entry(&entry) else { panic!("não é canal") };
        assert_eq!(detail, "1500 inscritos");
    }

    #[test]
    fn a_playlist_entry_keeps_the_owner() {
        let entry = json!({
            "id": "PLabc", "title": "Lista", "url": "https://www.youtube.com/playlist?list=PLabc", "channel": "Dono",
        });
        assert_eq!(
            parse_entry(&entry),
            Some(Entry::Playlist { id: "PLabc".into(), title: "Lista".into(), owner: "Dono".into() })
        );
    }

    #[test]
    fn entries_without_title_or_identity_are_dropped() {
        assert_eq!(parse_entry(&json!({ "id": "dQw4w9WgXcQ" })), None);
        assert_eq!(parse_entry(&json!({ "title": "Sem id" })), None);
        // Um id que não é de vídeo, canal nem playlist.
        assert_eq!(parse_entry(&json!({ "id": "curto", "title": "Estranho" })), None);
        assert_eq!(parse_entry(&json!(null)), None);
    }

    #[test]
    fn a_page_says_whether_there_is_more() {
        let answer = json!({ "entries": [{ "id": "dQw4w9WgXcQ", "title": "Um" }, { "id": "x" }], "has_more": true });
        let page = parse_page(&answer);
        assert_eq!(page.items.len(), 1);
        assert!(page.has_more);
        assert!(!parse_page(&json!({ "entries": [] })).has_more);
    }

    #[test]
    fn the_locale_goes_into_the_request_only_when_set() {
        assert_eq!(Locale::default().fields(), json!({}));
        let locale = Locale { lang: "pt".into(), location: "BR".into() };
        assert_eq!(locale.fields(), json!({ "lang": "pt", "location": "BR" }));
    }

    #[test]
    fn account_lists_ask_for_the_account_first() {
        let locale = Locale::default();
        for node in [Node::HomeFeed, Node::WatchLater, Node::LikedVideos, Node::WatchHistory, Node::Shorts] {
            let error = load(&node, 0, None, &locale).err().unwrap();
            assert_eq!(error, "Conecte a conta do YouTube para fazer isto.", "{node:?}");
        }
        assert!(!Node::Search { kind: SearchKind::Channels, text: "x".into() }.needs_account());
    }

    #[test]
    fn a_channel_has_its_four_sections() {
        let labels: Vec<String> = channel_folders("UC1")
            .into_iter()
            .map(|entry| match entry {
                Entry::Folder { title, .. } => title,
                _ => String::new(),
            })
            .collect();
        assert_eq!(labels, ["Vídeos", "Shorts", "Ao vivo", "Playlists"]);
        assert_eq!(section_url("UC1", Section::Shorts), "https://www.youtube.com/channel/UC1/shorts");
        let Ok(page) = load(&Node::Channel { id: "UC1".into(), title: "Canal".into() }, 0, None, &Locale::default())
        else {
            panic!("o canal abre sem rede")
        };
        assert_eq!(page.items.len(), 4);
    }

    #[test]
    fn the_start_has_the_two_groups_and_the_account_folders_are_listed() {
        assert_eq!(home().len(), 2);
        let titles: Vec<String> = youtube_folders()
            .into_iter()
            .filter_map(|entry| if let Entry::Folder { title, .. } = entry { Some(title) } else { None })
            .collect();
        assert_eq!(titles.first().map(String::as_str), Some("Recomendados do YouTube"));
        assert_eq!(titles.len(), 5);
    }
}
