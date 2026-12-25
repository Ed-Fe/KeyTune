//! Descobrir conteúdo no YouTube: o que a conta recomenda, guarda e assistiu, a
//! busca de canais e playlists, as páginas de um canal e o que o YouTube Music
//! destaca (início, "Em alta", moods e gêneros).
//!
//! As listas da conta e a busca vêm do YouTube.js, com os cookies da conta; as
//! páginas de um canal, do yt-dlp; as do YouTube Music, da API dele. Quem usa
//! roda isto fora da tela.

use std::collections::HashMap;
use std::sync::Mutex;

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::account::Account;
use crate::music::{self, Found};
use crate::youtube::{self, Video};
use crate::yt_subscriptions;
use crate::{PAGE_SIZE, Page, youtubejs};

/// O código que o YouTube Music usa para "Em alta no mundo todo".
pub const GLOBAL_CHARTS: &str = "ZZ";

/// Os idiomas de conteúdo que o YouTube aceita, como nas Preferências do KeyTune.
const CONTENT_LANGUAGES: [&str; 16] =
    ["pt", "pt-PT", "en", "es", "fr", "de", "it", "nl", "pl", "tr", "ru", "ar", "hi", "ja", "ko", "zh-CN"];

/// O idioma e a região do conteúdo, como o YouTube.js os pede.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Locale {
    /// Vazio segue o inglês do YouTube.js.
    pub lang: String,
    pub location: String,
}

impl Locale {
    /// O idioma e a região pedidos nas Preferências; sem escolha, o idioma do KeyTune.
    pub fn resolve(language: &str, region: &str, app_language: &str) -> Self {
        let known = |text: &str| {
            let wanted = text.trim().replace('_', "-").to_lowercase();
            CONTENT_LANGUAGES.iter().find(|code| code.to_lowercase() == wanted).map(|code| (*code).to_owned())
        };
        let from_app = || known(app_language).or_else(|| known(app_language.split(['_', '-']).next().unwrap_or("")));
        let lang = known(language).or_else(from_app).unwrap_or_else(|| "en".to_owned());
        let region = region.trim().to_uppercase();
        let valid =
            region.len() == 2 && region.bytes().all(|byte| byte.is_ascii_uppercase()) && region != GLOBAL_CHARTS;
        Self { lang, location: if valid { region } else { String::new() } }
    }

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

/// O que se busca no YouTube.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    Videos,
    Channels,
    Playlists,
}

impl SearchKind {
    fn api(self) -> &'static str {
        match self {
            Self::Videos => "videos",
            Self::Channels => "channels",
            Self::Playlists => "playlists",
        }
    }
}

/// O canal de cada vídeo que as listas já mostraram, para "Ir para o canal".
static OWNERS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// Mais do que isto e a lista recomeça: o que ficou para trás já saiu da tela.
const MAX_OWNERS: usize = 4000;

fn remember_owner(video: &str, channel: &str) {
    let valid = channel.len() == 24 && channel.starts_with("UC");
    if !valid {
        return;
    }
    let mut owners = OWNERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let owners = owners.get_or_insert_with(HashMap::new);
    if owners.len() >= MAX_OWNERS {
        owners.clear();
    }
    owners.insert(video.to_owned(), channel.to_owned());
}

/// O código do canal que publicou o vídeo, se alguma lista já o trouxe.
pub fn owner_of(video: &str) -> Option<String> {
    OWNERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref()?.get(video).cloned()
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
        title: String,
        section: Section,
    },
    ChannelSearch {
        channel: String,
        title: String,
        text: String,
    },
    /// A pasta "YouTube" do início: o que a conta vê e guarda; quem monta a lista é a aba.
    GroupYoutube,
    /// A pasta "YouTube Music" do início; quem monta a lista é a aba.
    GroupMusic,
    /// As fileiras do início do YouTube Music.
    MusicHome,
    /// "Global" e os continentes do "Em alta".
    Charts,
    /// Os países de um continente do "Em alta": o lugar dele em `CONTINENTS`.
    ChartGroup {
        continent: usize,
    },
    ChartCountry {
        code: String,
    },
    Moods,
    /// Uma seção de moods e gêneros, com o nome e o código de cada categoria.
    MoodSection {
        categories: Vec<(String, String)>,
    },
    MoodCategory {
        params: String,
    },
}

impl Node {
    /// Se só a conta conectada vê esta lista.
    pub fn needs_account(&self) -> bool {
        matches!(self, Self::HomeFeed | Self::WatchLater | Self::LikedVideos | Self::WatchHistory | Self::Shorts)
    }

    /// O canal a que a lista pertence, se pertence a um: o código e o nome.
    pub fn channel(&self) -> Option<(&str, &str)> {
        match self {
            Self::Channel { id, title }
            | Self::Section { channel: id, title, .. }
            | Self::ChannelSearch { channel: id, title, .. } => Some((id, title)),
            _ => None,
        }
    }
}

/// O título de uma lista aberta, a partir do texto da linha que a abriu.
pub fn level_title(node: &Node, row: &str) -> String {
    match node {
        Node::ChartCountry { code } if code == GLOBAL_CHARTS => tr!("Em alta — {group}", group = row),
        Node::Channel { .. } => tr!("Canal {name}", name = row),
        Node::Section { title, section, .. } => {
            format!("{} — {}", tr!("Canal {name}", name = title), section.label())
        }
        Node::ChartGroup { .. } => tr!("Em alta — {group}", group = row),
        Node::ChartCountry { .. } => tr!("Em alta em {country}", country = row),
        Node::MoodCategory { .. } | Node::MoodSection { .. } => {
            tr!("Moods e gêneros — {category}", category = row)
        }
        _ => row.to_owned(),
    }
}

/// O que a lista diz de um vídeo além do título: a linha inteira, se está no ar e onde a conta parou.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    /// "Clipe — YouTube · vídeo · Canal · ao vivo · 14:15 · 652 mil visualizações · há 2 dias".
    pub label: String,
    /// Uma transmissão que está no ar agora.
    pub live: bool,
    /// Onde a conta parou o vídeo, em segundos; 0 quando não há o que retomar.
    pub resume_seconds: u64,
}

impl Note {
    /// A anotação de um vídeo que veio sem detalhes (do yt-dlp): quem a lê usa a linha de sempre.
    pub fn is_empty(&self) -> bool {
        self.label.is_empty()
    }
}

/// Uma linha de uma lista.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Video(Video, Note),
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
    /// Uma faixa ou página do YouTube Music.
    Music(Found),
}

impl Entry {
    /// Uma lista que se abre, sem detalhe.
    pub fn folder(node: Node, title: impl Into<String>) -> Self {
        Self::Folder { node, title: title.into(), detail: String::new() }
    }
}

/// O endereço de uma playlist do YouTube comum.
pub fn playlist_url(id: &str) -> String {
    format!("https://www.youtube.com/playlist?list={id}")
}

/// O início do KeyTube: as duas pastas dos serviços e o que vale para os dois.
pub fn home_folders() -> Vec<Entry> {
    vec![
        Entry::folder(Node::GroupYoutube, tr("YouTube")),
        Entry::folder(Node::GroupMusic, tr("YouTube Music")),
        Entry::folder(Node::Charts, tr("Em alta")),
        Entry::folder(Node::Moods, tr("Moods e gêneros")),
    ]
}

/// A pasta do YouTube Music que não pede conta.
pub fn music_home_folder() -> Entry {
    Entry::folder(Node::MusicHome, tr("Para você no YouTube Music"))
}

/// Os continentes do "Em alta", na ordem em que aparecem.
const CONTINENTS: [&str; 6] = ["América do Sul", "América do Norte e Central", "Europa", "Ásia", "África", "Oceania"];

/// Os países do "Em alta": o código, o nome e o continente. O "Brasil" vem logo depois do
/// mundo e os demais em ordem alfabética, como na versão em Python.
const CHART_COUNTRIES: [(&str, &str, usize); 57] = [
    ("BR", "Brasil", 0),
    ("ZA", "África do Sul", 4),
    ("DE", "Alemanha", 2),
    ("SA", "Arábia Saudita", 3),
    ("AR", "Argentina", 0),
    ("AU", "Austrália", 5),
    ("AT", "Áustria", 2),
    ("BE", "Bélgica", 2),
    ("BO", "Bolívia", 0),
    ("CA", "Canadá", 1),
    ("CL", "Chile", 0),
    ("CO", "Colômbia", 0),
    ("KR", "Coreia do Sul", 3),
    ("CR", "Costa Rica", 1),
    ("DK", "Dinamarca", 2),
    ("EG", "Egito", 4),
    ("SV", "El Salvador", 1),
    ("AE", "Emirados Árabes Unidos", 3),
    ("EC", "Equador", 0),
    ("ES", "Espanha", 2),
    ("US", "Estados Unidos", 1),
    ("EE", "Estônia", 2),
    ("FI", "Finlândia", 2),
    ("FR", "França", 2),
    ("GT", "Guatemala", 1),
    ("NL", "Holanda", 2),
    ("HN", "Honduras", 1),
    ("HU", "Hungria", 2),
    ("IN", "Índia", 3),
    ("ID", "Indonésia", 3),
    ("IE", "Irlanda", 2),
    ("IS", "Islândia", 2),
    ("IL", "Israel", 3),
    ("IT", "Itália", 2),
    ("JP", "Japão", 3),
    ("LU", "Luxemburgo", 2),
    ("MX", "México", 1),
    ("NI", "Nicarágua", 1),
    ("NG", "Nigéria", 4),
    ("NO", "Noruega", 2),
    ("NZ", "Nova Zelândia", 5),
    ("PA", "Panamá", 1),
    ("PY", "Paraguai", 0),
    ("PE", "Peru", 0),
    ("PL", "Polônia", 2),
    ("PT", "Portugal", 2),
    ("KE", "Quênia", 4),
    ("GB", "Reino Unido", 2),
    ("CZ", "República Tcheca", 2),
    ("DO", "República Dominicana", 1),
    ("RO", "Romênia", 2),
    ("RU", "Rússia", 2),
    ("SE", "Suécia", 2),
    ("CH", "Suíça", 2),
    ("TR", "Turquia", 3),
    ("UA", "Ucrânia", 2),
    ("UY", "Uruguai", 0),
];

/// O "Em alta": o mundo todo primeiro e depois cada continente.
pub fn chart_groups() -> Vec<Entry> {
    let global = Entry::folder(Node::ChartCountry { code: GLOBAL_CHARTS.to_owned() }, tr("Global"));
    let continents = CONTINENTS.iter().enumerate().filter_map(|(continent, name)| {
        let has_countries = CHART_COUNTRIES.iter().any(|(_, _, of)| *of == continent);
        has_countries.then(|| Entry::folder(Node::ChartGroup { continent }, tr(name)))
    });
    std::iter::once(global).chain(continents).collect()
}

/// Os países de um continente do "Em alta".
pub fn chart_countries(continent: usize) -> Vec<Entry> {
    let of_continent = CHART_COUNTRIES.iter().filter(|(_, _, of)| *of == continent);
    of_continent
        .map(|(code, name, _)| Entry::folder(Node::ChartCountry { code: (*code).to_owned() }, tr(name)))
        .collect()
}

/// As partes de um canal.
pub fn channel_folders(channel: &str, title: &str) -> Vec<Entry> {
    let section = |section: Section| {
        let node = Node::Section { channel: channel.to_owned(), title: title.to_owned(), section };
        Entry::folder(node, section.label())
    };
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
        let node = Node::Channel { id: channel, title: title.clone() };
        return Some(Entry::Folder { node, title, detail });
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
        music::duration(&text(entry, "duration_text")).unwrap_or(0)
    };
    remember_owner(&id, &text(entry, "channel_id"));
    // A linha com ao vivo, duração, visualizações e data, e o ponto em que a conta parou: o mesmo
    // que as listas das inscrições mostram.
    let note = match yt_subscriptions::entry_from_json(entry) {
        Some(yt_subscriptions::Entry::Video(listed)) => {
            Note { label: listed.label(), live: listed.live, resume_seconds: listed.resume_seconds }
        }
        _ => Note::default(),
    };
    // Uma transmissão no ar não tem duração.
    let duration_ms = if note.live { 0 } else { duration_ms };
    Some(Entry::Video(Video { id, title, channel: owner, duration_ms, music: false }, note))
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
    let arguments = ["--flat-playlist", "--playlist-start", &first, "--playlist-end", &last, "--", &url];
    let answer = match youtube::run(&arguments) {
        Ok(answer) => answer,
        Err(error) if error.to_string().contains(MISSING_TAB) => return Ok(Page::whole(Vec::new())),
        Err(error) => return Err(error.to_string()),
    };
    let received = answer.get("entries").and_then(Value::as_array).map_or(0, Vec::len);
    let mut page = parse_page(&answer);
    page.has_more = received >= PAGE_SIZE;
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

/// A busca de vídeos: pelo YouTube.js e, se ele falhar, pelo yt-dlp, como na versão em Python.
fn search_videos(text: &str, start: usize, account: Option<&Account>, locale: &Locale) -> Result<Page<Entry>, String> {
    let fields = json!({ "query": text, "kind": SearchKind::Videos.api() });
    ask("search", fields, start, account, locale).or_else(|_| {
        let page =
            youtube::list(&youtube::Source::Search(text.to_owned()), start).map_err(|error| error.to_string())?;
        Ok(Page {
            items: page.items.into_iter().map(|video| Entry::Video(video, Note::default())).collect(),
            has_more: page.has_more,
            next: None,
        })
    })
}

/// Uma página do YouTube Music, que não pede conta.
fn browse(body: Value, account: Option<&Account>) -> Result<Value, String> {
    music::public_request("browse", body, &[], account).map_err(|error| error.to_string())
}

/// Os shorts que vêm depois de `media_url`, o último que a conta viu: a sequência continua de onde parou.
pub fn shorts_after(media_url: &str, account: &Account, locale: &Locale) -> Result<Vec<Video>, String> {
    let page = ask("shorts_after", json!({ "media_url": media_url }), 0, Some(account), locale)?;
    Ok(page
        .items
        .into_iter()
        .filter_map(|entry| if let Entry::Video(video, _) = entry { Some(video) } else { None })
        .collect())
}

/// Uma lista que o YouTube Music entrega inteira.
fn music_entries(items: Vec<Found>) -> Page<Entry> {
    Page::whole(items.into_iter().map(Entry::Music).collect())
}

/// Tira o que se repete, na ordem em que aparece.
fn distinct(items: Vec<Found>) -> Vec<Found> {
    let mut kept: Vec<Found> = Vec::new();
    for item in items {
        if !kept.contains(&item) {
            kept.push(item);
        }
    }
    kept
}

/// As seções de uma página do YouTube Music.
fn sections(answer: &Value) -> &[Value] {
    let list = music::first(answer, "sectionListRenderer").and_then(|list| list.get("contents")?.as_array());
    list.map_or(&[], Vec::as_slice)
}

/// As faixas e playlists de todas as fileiras de uma página do YouTube Music, numa lista só.
fn parse_shelves(answer: &Value) -> Vec<Found> {
    let read = |section: &Value| {
        let shelf = section.get("musicCarouselShelfRenderer").or_else(|| section.get("gridRenderer"))?;
        Some(music::found_in(shelf.get("contents").or_else(|| shelf.get("items"))))
    };
    distinct(sections(answer).iter().filter_map(read).flatten().collect())
}

/// As seções de moods e gêneros: o nome de cada uma e as categorias dela, com o código de cada categoria.
fn parse_moods(answer: &Value) -> Vec<(String, Vec<(String, String)>)> {
    let read = |section: &Value| {
        let grid = section.get("gridRenderer")?;
        let title = music::text(music::first(grid.get("header")?, "title"));
        let button = |item: &Value| {
            let button = item.get("musicNavigationButtonRenderer")?;
            let name = music::text(button.get("buttonText"));
            let params = button.pointer("/clickCommand/browseEndpoint/params")?.as_str()?;
            (!name.is_empty()).then(|| (name, params.to_owned()))
        };
        let categories: Vec<(String, String)> = grid.get("items")?.as_array()?.iter().filter_map(button).collect();
        (!categories.is_empty()).then_some((title, categories))
    };
    sections(answer).iter().filter_map(read).collect()
}

/// As categorias de uma seção de moods e gêneros, como pastas.
fn mood_categories(categories: &[(String, String)]) -> Vec<Entry> {
    let category = |(title, params): &(String, String)| {
        Entry::folder(Node::MoodCategory { params: params.clone() }, title.clone())
    };
    categories.iter().map(category).collect()
}

/// Moods e gêneros: com uma seção só, as categorias dela; com várias, uma pasta para cada seção.
fn mood_entries(answer: &Value) -> Vec<Entry> {
    let mut groups = parse_moods(answer);
    if groups.len() == 1 {
        return mood_categories(&groups.remove(0).1);
    }
    let section = |(title, categories): (String, Vec<(String, String)>)| {
        let title = if title.is_empty() { tr("Categorias") } else { title };
        Entry::folder(Node::MoodSection { categories }, title)
    };
    groups.into_iter().map(section).collect()
}

/// Quantas fileiras o início do YouTube Music junta, páginas de continuação incluídas.
const HOME_ROWS: usize = 30;
/// Quantas páginas de continuação se pedem, no máximo, para juntá-las.
const HOME_CONTINUATIONS: usize = 6;

/// O código da página seguinte de uma lista de seções do YouTube Music.
fn section_continuation(list: &Value) -> Option<String> {
    let token = list.pointer("/continuations/0/nextContinuationData/continuation")?.as_str()?;
    Some(token.to_owned())
}

/// As fileiras do início do YouTube Music, seguindo as páginas de continuação até juntar as
/// que a versão em Python junta. Se uma página seguinte falha, ficam as que já vieram.
fn music_home(account: Option<&Account>) -> Result<Vec<Found>, String> {
    let body = json!({ "browseId": "FEmusic_home" });
    let answer = browse(body.clone(), account)?;
    let mut rows = music::parse_artist(&answer);
    let mut next = music::first(&answer, "sectionListRenderer").and_then(section_continuation);
    for _ in 0..HOME_CONTINUATIONS {
        let Some(token) = next.take().filter(|_| rows.len() < HOME_ROWS) else { break };
        let query = [("ctoken", token.as_str()), ("continuation", token.as_str())];
        let Ok(answer) = music::public_request("browse", body.clone(), &query, account) else { break };
        let Some(list) = answer.pointer("/continuationContents/sectionListContinuation") else { break };
        let sections = list.get("contents").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        rows.extend(music::parse_section_rows(sections));
        next = section_continuation(list);
    }
    Ok(rows)
}

/// Uma página de `node`. `Node::Charts` é montado pela aba, que sabe os países.
pub fn load(node: &Node, start: usize, account: Option<&Account>, locale: &Locale) -> Result<Page<Entry>, String> {
    if node.needs_account() && account.is_none() {
        return Err(tr("Conecte a conta do YouTube para fazer isto."));
    }
    match node {
        Node::HomeFeed => ask("home_feed", json!({}), start, account, locale),
        Node::WatchLater => ask("account_playlist", json!({ "playlist_id": "WL" }), start, account, locale),
        Node::LikedVideos => ask("account_playlist", json!({ "playlist_id": "LL" }), start, account, locale),
        Node::WatchHistory => ask("watch_history", json!({}), start, account, locale),
        Node::Shorts => ask("shorts", json!({}), start, account, locale),
        Node::Search { kind: SearchKind::Videos, text } => search_videos(text, start, account, locale),
        Node::Search { kind, text } => {
            ask("search", json!({ "query": text, "kind": kind.api() }), start, account, locale)
        }
        Node::Channel { id, title } => Ok(Page::whole(channel_folders(id, title))),
        Node::Section { channel, section, .. } => load_section(channel, *section, start),
        Node::ChannelSearch { channel, text, .. } => {
            ask("channel_search", json!({ "channel_id": channel, "query": text }), start, account, locale)
        }
        Node::MusicHome => Ok(music_entries(music_home(account)?)),
        // O que as pastas "YouTube" e "YouTube Music" reúnem depende da conta e das outras partes
        // do KeyTube: quem monta a lista é a aba.
        Node::GroupYoutube | Node::GroupMusic => Ok(Page::whole(Vec::new())),
        Node::Charts => Ok(Page::whole(chart_groups())),
        Node::ChartGroup { continent } => Ok(Page::whole(chart_countries(*continent))),
        Node::ChartCountry { code } => {
            let body = json!({ "browseId": "FEmusic_charts", "formData": { "selectedValues": [code] } });
            Ok(music_entries(parse_shelves(&browse(body, account)?)))
        }
        Node::Moods => {
            let answer = browse(json!({ "browseId": "FEmusic_moods_and_genres" }), account)?;
            Ok(Page::whole(mood_entries(&answer)))
        }
        Node::MoodSection { categories } => Ok(Page::whole(mood_categories(categories))),
        Node::MoodCategory { params } => {
            let body = json!({ "browseId": "FEmusic_moods_and_genres_category", "params": params });
            Ok(music_entries(parse_shelves(&browse(body, account)?)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::Target;

    fn video_of(entry: &Value) -> Video {
        match parse_entry(entry) {
            Some(Entry::Video(video, _)) => video,
            other => panic!("não é vídeo: {other:?}"),
        }
    }

    #[test]
    fn a_video_entry_becomes_a_video() {
        let entry = json!({
            "id": "dQw4w9WgXcQ", "title": "Clipe", "channel": "Canal", "channel_id": "UCabc", "duration": 212.0,
            "view_count_text": "1 mi de visualizações", "published": "há 2 dias",
        });
        let video = video_of(&entry);
        assert_eq!(
            (video.id.as_str(), video.title.as_str(), video.channel.as_str()),
            ("dQw4w9WgXcQ", "Clipe", "Canal")
        );
        assert_eq!((video.duration_ms, video.music), (212_000, false));
    }

    fn note_of(entry: &Value) -> Note {
        match parse_entry(entry) {
            Some(Entry::Video(_, note)) => note,
            other => panic!("não é vídeo: {other:?}"),
        }
    }

    #[test]
    fn a_video_row_says_live_views_and_date_and_where_the_account_stopped() {
        let entry = json!({
            "id": "dQw4w9WgXcQ", "title": "Palestra", "channel": "Canal", "duration": 3600.0,
            "view_count_text": "652 mil visualizações", "published": "há 2 dias", "watched_percent": 25.0,
        });
        let note = note_of(&entry);
        assert_eq!(note.label, "Palestra — YouTube · vídeo · Canal · 1:00:00 · 652 mil visualizações · há 2 dias");
        assert_eq!((note.live, note.resume_seconds), (false, 900));
        // Nem começado nem terminado: não há o que retomar.
        let started = json!({ "id": "dQw4w9WgXcQ", "title": "A", "duration": 600.0, "watched_percent": 0.0 });
        assert_eq!(note_of(&started).resume_seconds, 0);
        let finished = json!({ "id": "dQw4w9WgXcQ", "title": "A", "duration": 600.0, "watched_percent": 100.0 });
        assert_eq!(note_of(&finished).resume_seconds, 0);
    }

    #[test]
    fn a_live_stream_is_marked_and_has_no_duration_or_resume() {
        let entry = json!({
            "id": "dQw4w9WgXcQ", "title": "Jornal", "channel": "Canal", "live_status": "is_live",
            "duration": 120.0, "watched_percent": 40.0, "view_count_number_text": "1,2 mil",
        });
        let note = note_of(&entry);
        assert!(note.live);
        assert_eq!(note.resume_seconds, 0);
        assert!(note.label.contains("ao vivo"), "{}", note.label);
        assert!(note.label.contains("1,2 mil visualizações"), "{}", note.label);
        assert_eq!(video_of(&entry).duration_ms, 0);
    }

    #[test]
    fn the_duration_can_come_as_text() {
        let entry = json!({ "id": "dQw4w9WgXcQ", "title": "Clipe", "duration_text": "3:32" });
        assert_eq!(video_of(&entry).duration_ms, 212_000);
    }

    #[test]
    fn a_channel_entry_opens_the_channel() {
        let entry = json!({
            "id": "UCabcdefghijklmnopqrstuv", "title": "Canal",
            "url": "https://www.youtube.com/channel/UCabcdefghijklmnopqrstuv",
            "channel_id": "UCabcdefghijklmnopqrstuv", "detail_text": "1,2 mil inscritos",
        });
        let Some(Entry::Folder { node, title, detail }) = parse_entry(&entry) else { panic!("não é canal") };
        assert_eq!(node, Node::Channel { id: "UCabcdefghijklmnopqrstuv".into(), title: "Canal".into() });
        assert_eq!((title.as_str(), detail.as_str()), ("Canal", "1,2 mil inscritos"));
        assert_eq!(node.channel(), Some(("UCabcdefghijklmnopqrstuv", "Canal")));
    }

    #[test]
    fn a_channel_without_a_url_is_known_by_its_id() {
        let entry = json!({ "id": "UCabcdefghijklmnopqrstuv", "title": "Canal", "channel_follower_count": 1500 });
        let Some(Entry::Folder { detail, .. }) = parse_entry(&entry) else { panic!("não é canal") };
        assert_eq!(detail, "1500 inscritos");
    }

    #[test]
    fn the_channel_of_a_listed_video_is_remembered() {
        let channel = "UCabcdefghijklmnopqrstuv";
        let entry = json!({ "id": "owner000001", "title": "Clipe", "channel": "Canal", "channel_id": channel });
        assert_eq!(owner_of("owner000001"), None);
        video_of(&entry);
        assert_eq!(owner_of("owner000001").as_deref(), Some(channel));
        // Um código que não é de canal não vale.
        video_of(&json!({ "id": "owner000002", "title": "Clipe", "channel_id": "xyz" }));
        assert_eq!(owner_of("owner000002"), None);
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
        assert_eq!(playlist_url("PLabc"), "https://www.youtube.com/playlist?list=PLabc");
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
    fn the_locale_follows_the_preferences_and_then_the_app() {
        let chosen = Locale::resolve("pt-pt", "br", "en");
        assert_eq!((chosen.lang.as_str(), chosen.location.as_str()), ("pt-PT", "BR"));
        // Sem escolha o conteúdo segue o idioma do KeyTune.
        assert_eq!(Locale::resolve("", "", "pt_BR").lang, "pt");
        assert_eq!(Locale::resolve("", "", "es").lang, "es");
        assert_eq!(Locale::resolve("klingon", "", "").lang, "en");
        // Região inválida ou "Global" deixam o YouTube decidir.
        assert_eq!(Locale::resolve("", "ZZ", "en").location, "");
        assert_eq!(Locale::resolve("", "Brasil", "en").location, "");
    }

    #[test]
    fn account_lists_ask_for_the_account_first() {
        let locale = Locale::default();
        for node in [Node::HomeFeed, Node::WatchLater, Node::LikedVideos, Node::WatchHistory, Node::Shorts] {
            let error = load(&node, 0, None, &locale).err().unwrap();
            assert_eq!(error, "Conecte a conta do YouTube para fazer isto.", "{node:?}");
        }
        assert!(!Node::Search { kind: SearchKind::Channels, text: "x".into() }.needs_account());
        assert!(!Node::MusicHome.needs_account());
    }

    #[test]
    fn a_channel_has_its_four_sections() {
        let labels: Vec<String> = channel_folders("UC1", "Canal")
            .into_iter()
            .map(|entry| match entry {
                Entry::Folder { title, .. } => title,
                _ => String::new(),
            })
            .collect();
        assert_eq!(labels, ["Vídeos", "Shorts", "Ao vivo", "Playlists"]);
        assert_eq!(section_url("UC1", Section::Shorts), "https://www.youtube.com/channel/UC1/shorts");
        let page = load(&Node::Channel { id: "UC1".into(), title: "Canal".into() }, 0, None, &Locale::default());
        assert_eq!(page.map(|page| page.items.len()), Ok(4));
        let section = Node::Section { channel: "UC1".into(), title: "Canal".into(), section: Section::Videos };
        assert_eq!(section.channel(), Some(("UC1", "Canal")));
    }

    fn folder_titles(entries: Vec<Entry>) -> Vec<String> {
        entries
            .into_iter()
            .filter_map(|entry| if let Entry::Folder { title, .. } = entry { Some(title) } else { None })
            .collect()
    }

    #[test]
    fn the_home_has_the_two_services_and_what_both_share() {
        assert_eq!(folder_titles(home_folders()), ["YouTube", "YouTube Music", "Em alta", "Moods e gêneros"]);
        let nodes: Vec<Node> = home_folders()
            .into_iter()
            .filter_map(|entry| if let Entry::Folder { node, .. } = entry { Some(node) } else { None })
            .collect();
        assert_eq!(nodes, [Node::GroupYoutube, Node::GroupMusic, Node::Charts, Node::Moods]);
        assert!(!Node::GroupYoutube.needs_account() && !Node::GroupMusic.needs_account());
    }

    #[test]
    fn the_charts_start_with_the_world_and_then_the_continents() {
        let groups = chart_groups();
        let Some(Entry::Folder { node: Node::ChartCountry { code }, title, .. }) = groups.first() else {
            panic!("sem o mundo")
        };
        assert_eq!((code.as_str(), title.as_str()), (GLOBAL_CHARTS, "Global"));
        assert_eq!(
            folder_titles(groups),
            ["Global", "América do Sul", "América do Norte e Central", "Europa", "Ásia", "África", "Oceania"]
        );
        let south = folder_titles(chart_countries(0));
        assert_eq!(south.first().map(String::as_str), Some("Brasil"));
        assert_eq!(south.len(), 9);
        let total: usize = (0..CONTINENTS.len()).map(|continent| chart_countries(continent).len()).sum();
        assert_eq!(total, CHART_COUNTRIES.len());
        assert!(CHART_COUNTRIES.iter().all(|(_, _, continent)| *continent < CONTINENTS.len()));
    }

    #[test]
    fn the_levels_of_the_charts_and_moods_are_named_by_their_row() {
        assert_eq!(level_title(&Node::ChartCountry { code: GLOBAL_CHARTS.into() }, "Global"), "Em alta — Global");
        assert_eq!(level_title(&Node::ChartCountry { code: "BR".into() }, "Brasil"), "Em alta em Brasil");
        assert_eq!(level_title(&Node::ChartGroup { continent: 2 }, "Europa"), "Em alta — Europa");
        assert_eq!(level_title(&Node::MoodCategory { params: "p".into() }, "Treino"), "Moods e gêneros — Treino");
        assert_eq!(level_title(&Node::MoodSection { categories: Vec::new() }, "Gêneros"), "Moods e gêneros — Gêneros");
        assert_eq!(level_title(&Node::Shorts, "Shorts"), "Shorts");
        assert_eq!(level_title(&Node::Channel { id: "UC1".into(), title: "Mundo".into() }, "Mundo"), "Canal Mundo");
        let streams = Node::Section { channel: "UC1".into(), title: "Mundo".into(), section: Section::Streams };
        assert_eq!(level_title(&streams, "Ao vivo"), "Canal Mundo — Ao vivo");
    }

    fn tile(title: &str, browse_id: &str) -> Value {
        json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [{ "text": title }] },
            "subtitle": { "runs": [{ "text": "Playlist" }] },
            "navigationEndpoint": { "browseEndpoint": { "browseId": browse_id } },
        } })
    }

    #[test]
    fn the_shelves_of_a_page_become_one_list_without_repeats() {
        let answer = json!({ "contents": { "sectionListRenderer": { "contents": [
            { "musicCarouselShelfRenderer": { "contents": [tile("Top 100", "VLPL1"), tile("Top 50", "VLPL2")] } },
            { "gridRenderer": { "items": [tile("Top 100", "VLPL1"), tile("Novas", "VLPL3")] } },
            { "musicDescriptionShelfRenderer": { "description": { "runs": [{ "text": "ignorado" }] } } },
        ] } } });
        let found = parse_shelves(&answer);
        let titles: Vec<&str> = found
            .iter()
            .filter_map(|item| if let Found::Page { title, .. } = item { Some(title.as_str()) } else { None })
            .collect();
        assert_eq!(titles, ["Top 100", "Top 50", "Novas"]);
        assert!(
            matches!(&found[0], Found::Page { target: Target::List(music::List::Playlist(id)), .. } if id == "PL1")
        );
        assert!(parse_shelves(&json!({})).is_empty());
    }

    fn mood_button(name: &str, params: &str) -> Value {
        json!({ "musicNavigationButtonRenderer": {
            "buttonText": { "runs": [{ "text": name }] },
            "clickCommand": { "browseEndpoint": { "browseId": "FEmusic_moods_and_genres_category", "params": params } },
        } })
    }

    fn mood_section(title: &str, buttons: Vec<Value>) -> Value {
        json!({ "gridRenderer": {
            "header": { "gridHeaderRenderer": { "title": { "runs": [{ "text": title }] } } },
            "items": buttons,
        } })
    }

    #[test]
    fn moods_are_listed_by_section_only_when_there_are_several() {
        let one = json!({ "contents": { "sectionListRenderer": { "contents": [
            mood_section("Moods e momentos", vec![mood_button("Treino", "p1"), mood_button("Relaxar", "p2")]),
        ] } } });
        let entries = mood_entries(&one);
        assert_eq!(entries.len(), 2);
        assert!(matches!(&entries[0], Entry::Folder { node: Node::MoodCategory { params }, title, detail }
            if params == "p1" && title == "Treino" && detail.is_empty()));
        let two = json!({ "contents": { "sectionListRenderer": { "contents": [
            mood_section("Moods e momentos", vec![mood_button("Treino", "p1")]),
            mood_section("Gêneros", vec![mood_button("Rock", "p3"), json!({ "outro": 1 })]),
        ] } } });
        let entries = mood_entries(&two);
        assert_eq!(entries.len(), 2);
        assert!(matches!(&entries[1], Entry::Folder { node: Node::MoodSection { categories }, title, .. }
            if title == "Gêneros" && categories == &[("Rock".to_owned(), "p3".to_owned())]));
        assert!(mood_entries(&json!({})).is_empty());
    }

    #[test]
    fn the_home_of_the_music_follows_its_continuation() {
        let list = json!({ "continuations": [{ "nextContinuationData": { "continuation": "mais" } }] });
        assert_eq!(section_continuation(&list).as_deref(), Some("mais"));
        assert_eq!(section_continuation(&json!({})), None);
    }
}
