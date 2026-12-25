//! Podcasts: o diretório da Apple, os feeds e o OPML.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use keytune_core::constants::AUDIO_EXTENSIONS;

use crate::http::{self, Error, Result};
use crate::{PAGE_SIZE, Page, unique};

mod memory;

const SEARCH_URL: &str = "https://itunes.apple.com/search";
const LOOKUP_URL: &str = "https://itunes.apple.com/lookup";
const CHART_URL: &str = "https://rss.marketingtools.apple.com/api/v2";
/// A busca da Apple não devolve mais do que isto.
const SEARCH_LIMIT: usize = 200;
/// Feeds com milhares de episódios passam de 10 MB; mais do que isto não é um feed.
const MAX_FEED_BYTES: u64 = 40 * 1024 * 1024;
const FEED_TYPES: &str = "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.9, */*;q=0.5";
pub const MARK: &str = "#keytune-podcast=";
/// Quantos episódios a lista "Episódios novos das assinaturas" mostra (`NEW_EPISODES_LIMIT` do Python).
pub const NEW_EPISODES_LIMIT: usize = 100;
/// As extensões que o Python reconhece como vídeo num episódio sem tipo MIME (`_VIDEO_EXTENSIONS`).
const VIDEO_EXTENSIONS: [&str; 6] = [".mp4", ".m4v", ".mov", ".webm", ".mkv", ".avi"];

/// Um podcast. Os nomes dos campos são os do banco do KeyTune.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Show {
    pub title: String,
    pub feed_url: String,
    pub author: String,
    pub description: String,
    pub website: String,
    pub artwork_url: String,
    pub genre: String,
    pub episode_count: i64,
    pub collection_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Episode {
    pub title: String,
    pub enclosure_url: String,
    pub feed_url: String,
    pub podcast_title: String,
    pub guid: String,
    pub published_epoch: i64,
    pub duration_ms: i64,
    pub mime_type: String,
    pub size_bytes: i64,
    pub description: String,
    pub link: String,
}

fn is_web(address: &str) -> bool {
    let address = address.to_lowercase();
    address.starts_with("http://") || address.starts_with("https://")
}

/// O endereço de um feed como fica guardado. `None` se não é um.
pub fn feed_url(address: &str) -> Option<String> {
    let address = address.trim();
    let lower = address.to_lowercase();
    let address = if lower.starts_with("feed:http") {
        address["feed:".len()..].to_owned()
    } else {
        match ["feed://", "pcast://", "itpc://", "podcast://"].iter().find(|scheme| lower.starts_with(**scheme)) {
            Some(scheme) => format!("https://{}", &address[scheme.len()..]),
            None => address.to_owned(),
        }
    };
    is_web(&address).then_some(address)
}

/// A identidade do feed: sem o esquema, sem a barra final e sem maiúsculas.
pub fn feed_key(address: &str) -> String {
    let Some(address) = feed_url(address) else { return String::new() };
    address.split_once("://").map_or("", |(_, rest)| rest).trim_end_matches('/').to_lowercase()
}

impl Show {
    pub fn custom(address: &str) -> Option<Self> {
        let feed_url = feed_url(address)?;
        Some(Self { title: feed_url.clone(), feed_url, ..Self::default() })
    }

    pub fn key(&self) -> String {
        feed_key(&self.feed_url)
    }

    pub fn label(&self) -> String {
        let episodes = keytune_core::i18n::trn("{count} episódio", "{count} episódios", self.episode_count)
            .replace("{count}", &self.episode_count.to_string());
        let mut parts = vec![self.title.clone(), self.author.clone(), self.genre.clone()];
        if self.episode_count > 0 {
            parts.push(episodes);
        }
        parts.retain(|part| !part.is_empty());
        parts.join(" — ")
    }

    /// Completa com o que o feed diz; o que já se sabia só cede ao preenchido.
    fn merged_with(self, other: Self) -> Self {
        let pick = |new: String, old: String| if new.is_empty() { old } else { new };
        Self {
            // Um feed sem nome usa o endereço; ele não apaga um nome de verdade.
            title: if other.title == other.feed_url {
                pick(self.title, other.title)
            } else {
                pick(other.title, self.title)
            },
            feed_url: pick(other.feed_url, self.feed_url),
            author: pick(other.author, self.author),
            description: pick(other.description, self.description),
            website: pick(other.website, self.website),
            artwork_url: pick(other.artwork_url, self.artwork_url),
            genre: pick(other.genre, self.genre),
            episode_count: if other.episode_count > 0 { other.episode_count } else { self.episode_count },
            collection_id: pick(other.collection_id, self.collection_id),
        }
    }

    fn from_directory(data: &Value) -> Option<Self> {
        let feed_url = feed_url(&text(data, &["feedUrl"]))?;
        let title = text(data, &["collectionName", "trackName"]);
        Some(Self {
            title: if title.is_empty() { feed_url.clone() } else { title },
            feed_url,
            author: text(data, &["artistName"]),
            website: text(data, &["collectionViewUrl"]),
            artwork_url: text(data, &["artworkUrl600", "artworkUrl100"]),
            genre: text(data, &["primaryGenreName"]),
            episode_count: number(data, "trackCount"),
            collection_id: number(data, "collectionId").to_string(),
            description: String::new(),
        })
    }
}

impl Episode {
    /// Como o episódio aparece numa playlist: o arquivo com a marca do feed.
    pub fn media_path(&self) -> String {
        let key = feed_key(&self.feed_url);
        let mark = if key.is_empty() {
            String::new()
        } else {
            sha1_smol::Sha1::from(key).digest().to_string()[..12].to_owned()
        };
        format!("{}{MARK}{mark}", self.enclosure_url.trim().split('#').next().unwrap_or_default())
    }

    pub fn key(&self) -> String {
        self.media_path().to_lowercase()
    }

    /// O nome na playlist: o episódio e, se faltar nele, o podcast.
    pub fn playlist_label(&self) -> String {
        if self.podcast_title.is_empty() || self.title.to_lowercase().contains(&self.podcast_title.to_lowercase()) {
            return self.title.clone();
        }
        keytune_core::tr!("{episode} — {podcast}", episode = self.title, podcast = self.podcast_title)
    }

    /// Se o episódio é só áudio (`is_podcast_audio`): o tipo MIME decide e, sem ele, a extensão do
    /// arquivo. Sem tipo e sem extensão, vale áudio, que é o que quase todo podcast é.
    pub fn is_audio(&self) -> bool {
        let kind = self.mime_type.trim().to_lowercase();
        if kind.starts_with("video/") {
            return false;
        }
        if kind.starts_with("audio/") {
            return true;
        }
        let extension = url_extension(&self.enclosure_url);
        if VIDEO_EXTENSIONS.contains(&extension.as_str()) {
            return false;
        }
        extension.is_empty() || AUDIO_EXTENSIONS.iter().any(|audio| extension.strip_prefix('.') == Some(*audio))
    }

    pub fn is_video(&self) -> bool {
        !self.is_audio()
    }

    fn from_directory(data: &Value) -> Option<Self> {
        let enclosure_url = text(data, &["episodeUrl"]);
        let title = text(data, &["trackName"]);
        let kind = text(data, &["episodeContentType"]).to_lowercase();
        let extension = text(data, &["episodeFileExtension"]).to_lowercase();
        is_web(&enclosure_url).then(|| Self {
            title: if title.is_empty() { enclosure_url.clone() } else { title },
            enclosure_url,
            feed_url: feed_url(&text(data, &["feedUrl"])).unwrap_or_default(),
            podcast_title: text(data, &["collectionName"]),
            guid: text(data, &["episodeGuid"]),
            published_epoch: epoch(&text(data, &["releaseDate"])),
            duration_ms: number(data, "trackTimeMillis"),
            // Só "audio" e "video" formam um tipo MIME, sempre em minúsculas.
            mime_type: if matches!(kind.as_str(), "audio" | "video") && !extension.is_empty() {
                format!("{kind}/{extension}")
            } else {
                String::new()
            },
            size_bytes: 0,
            description: text(data, &["description", "shortDescription"]),
            link: text(data, &["trackViewUrl"]),
        })
    }
}

/// A extensão, em minúsculas e com o ponto, do arquivo de um endereço (`_url_extension`): o caminho
/// sem consulta nem fragmento, com os `%` desfeitos, como `os.path.splitext` o divide.
fn url_extension(address: &str) -> String {
    let path = keytune_core::url::unquote(&keytune_core::url::split(address.trim()).path);
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    // Os pontos do começo do nome não separam extensão: ".mp3" é um nome, não uma extensão.
    let stem_start = name.len() - name.trim_start_matches('.').len();
    match name[stem_start..].rfind('.') {
        Some(dot) => name[stem_start + dot..].to_lowercase(),
        None => String::new(),
    }
}

/// O primeiro dos campos que estiver preenchido.
fn text(data: &Value, keys: &[&str]) -> String {
    let find = |key: &&str| data.get(*key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    keys.iter().find_map(find).unwrap_or_default().to_owned()
}

fn number(data: &Value, key: &str) -> i64 {
    data.get(key).and_then(keytune_core::pyvalue::int).unwrap_or(0).max(0)
}

/// `2024-05-01T10:00:00Z` em segundos desde 1970; 0 quando não dá para ler.
fn epoch(date: &str) -> i64 {
    let digits = |range: std::ops::Range<usize>| date.get(range).and_then(|part| part.parse::<i64>().ok());
    let (Some(year), Some(month), Some(day)) = (digits(0..4), digits(5..7), digits(8..10)) else { return 0 };
    let time = |range| digits(range).unwrap_or(0);
    let seconds = time(11..13) * 3600 + time(14..16) * 60 + time(17..19);
    // Dias desde 1970 no calendário gregoriano (algoritmo de Howard Hinnant).
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    ((era * 146_097 + day_of_era - 719_468) * 86_400 + seconds).max(0)
}

fn country(code: &str) -> &str {
    if code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic()) { code } else { "US" }
}

fn results(url: &str, query: &[(&str, &str)]) -> Result<Vec<Value>> {
    let mut answer = http::get_json(url, query)?;
    Ok(match answer.get_mut("results").map(Value::take) {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    })
}

/// A Apple não divide em páginas: pede-se mais e corta-se o que já foi visto.
fn search(term: &str, entity: &str, country_code: &str, start: usize) -> Result<(Vec<Value>, bool)> {
    let limit = (start + PAGE_SIZE).min(SEARCH_LIMIT);
    let found = results(
        SEARCH_URL,
        &[
            ("term", term.trim()),
            ("media", "podcast"),
            ("entity", entity),
            ("country", country(country_code)),
            ("limit", &limit.to_string()),
        ],
    )?;
    let has_more = found.len() >= limit && limit < SEARCH_LIMIT;
    Ok((found, has_more))
}

fn page<T>(items: Vec<T>, start: usize, has_more: bool) -> Page<T> {
    let items: Vec<T> = items.into_iter().skip(start).take(PAGE_SIZE).collect();
    Page { has_more: has_more && !items.is_empty(), items, next: None }
}

pub fn search_shows(term: &str, country_code: &str, start: usize) -> Result<Page<Show>> {
    let (found, has_more) = search(term, "podcast", country_code, start)?;
    Ok(page(unique(found.iter().filter_map(Show::from_directory), Show::key), start, has_more))
}

pub fn search_episodes(term: &str, country_code: &str, start: usize) -> Result<Page<Episode>> {
    let (found, has_more) = search(term, "podcastEpisode", country_code, start)?;
    Ok(page(unique(found.iter().filter_map(Episode::from_directory), Episode::key), start, has_more))
}

/// Os mais populares de um país, na ordem da Apple.
pub fn top_shows(country_code: &str) -> Result<Vec<Show>> {
    let country = country(country_code);
    let chart = http::get_json(&format!("{CHART_URL}/{}/podcasts/top/100/podcasts.json", country.to_lowercase()), &[])?;
    let entries = chart.pointer("/feed/results").and_then(Value::as_array).cloned().unwrap_or_default();
    let ids = unique(entries.iter().map(|entry| text(entry, &["id"])).filter(|id| !id.is_empty()), Clone::clone);
    let mut found: HashMap<String, Show> = HashMap::new();
    for ids in ids.chunks(50) {
        let shows = results(LOOKUP_URL, &[("id", &ids.join(",")), ("entity", "podcast"), ("country", country)])?;
        found.extend(shows.iter().filter_map(Show::from_directory).map(|show| (show.collection_id.clone(), show)));
    }
    Ok(unique(ids.iter().filter_map(|id| found.remove(id)), Show::key))
}

/// Lê o feed: o podcast e os episódios, do mais novo para o mais antigo. Um feed lido
/// há menos de 15 minutos não é baixado outra vez (`forget_cached_feeds` muda isso).
pub fn read_feed(show: &Show) -> Result<(Show, Vec<Episode>)> {
    let key = show.key();
    if !key.is_empty()
        && let Some(feed) = memory::with(|memory| memory.fresh(&key, std::time::Instant::now()))
    {
        return Ok(feed);
    }
    let content = http::get_bytes(&show.feed_url, FEED_TYPES, MAX_FEED_BYTES)?;
    let (found, episodes) = parse_feed(&content, &show.feed_url)?;
    // O diretório sabe o gênero e o identificador; o feed sabe a descrição e o site.
    let feed = (memory::with(|memory| memory.known(show)).merged_with(found), episodes);
    if !key.is_empty() {
        memory::with(|memory| memory.store(&key, std::time::Instant::now(), feed.clone()));
    }
    Ok(feed)
}

/// Os `limit` episódios mais novos de vários feeds juntos, do mais novo para o mais antigo e sem repetir
/// (`PodcastService.new_episodes`). Entre episódios da mesma data fica a ordem em que vieram.
pub fn newest_episodes(feeds: Vec<Vec<Episode>>, limit: usize) -> Vec<Episode> {
    let mut episodes: Vec<Episode> = feeds.into_iter().flatten().collect();
    episodes.sort_by_key(|episode| std::cmp::Reverse(episode.published_epoch));
    let mut episodes = unique(episodes, Episode::key);
    episodes.truncate(limit.max(1));
    episodes
}

/// Faz o próximo `read_feed` baixar de novo: o feed de `show` ou, sem ele, todos.
pub fn forget_cached_feeds(show: Option<&Show>) {
    memory::with(|memory| memory.forget(show.map(Show::key).as_deref()));
}

/// `show` com o que o diretório e o feed já disseram dele: nome, descrição, site.
pub fn known_show(show: &Show) -> Show {
    memory::with(|memory| memory.known(show))
}

/// O que o Python diz quando o endereço não traz um podcast (`PodcastFeedError`).
pub fn not_a_podcast_text() -> String {
    keytune_core::i18n::tr("O endereço não trouxe um feed de podcast que o KeyTune consiga ler.")
}

fn not_a_podcast() -> Error {
    Error::Refused(not_a_podcast_text())
}

pub fn parse_feed(content: &[u8], address: &str) -> Result<(Show, Vec<Episode>)> {
    // Sem `base_uri` o leitor não completa nem segue endereço nenhum.
    let feed = feed_rs::parser::parse(content).map_err(|_| not_a_podcast())?;
    let plain = |text: Option<feed_rs::model::Text>| text.map(|text| html_to_text(&text.content)).unwrap_or_default();
    let title = plain(feed.title);
    let has_title = !title.is_empty();
    let title = if has_title { title } else { address.to_owned() };
    let mut episodes = Vec::new();
    for entry in feed.entries {
        let media = entry.media.iter().flat_map(|media| media.content.iter().map(move |content| (media, content)));
        let playable = media.filter_map(|(media, content)| {
            let address = content.url.as_ref()?.to_string();
            is_web(&address).then_some((media, content, address))
        });
        let is_media = |kind: &str| kind.starts_with("audio/") || kind.starts_with("video/");
        let kind = |content: &feed_rs::model::MediaContent| {
            content.content_type.as_ref().map(|kind| kind.essence().to_string().to_lowercase()).unwrap_or_default()
        };
        let mut playable: Vec<_> = playable.collect();
        playable.sort_by_key(|(_, content, _)| !is_media(&kind(content)));
        let Some((media, content, enclosure_url)) = playable.into_iter().next() else { continue };
        let duration = content.duration.or(media.duration).map_or(0, |duration| duration.as_millis() as i64);
        let name = plain(entry.title);
        let description = plain(entry.summary);
        episodes.push(Episode {
            title: if name.is_empty() { enclosure_url.clone() } else { name },
            mime_type: kind(content),
            size_bytes: content.size.unwrap_or(0) as i64,
            enclosure_url,
            feed_url: address.to_owned(),
            podcast_title: title.clone(),
            guid: entry.id,
            published_epoch: entry.published.or(entry.updated).map_or(0, |date| date.timestamp().max(0)),
            duration_ms: duration,
            description: if description.is_empty() {
                entry.content.and_then(|content| content.body).map(|body| html_to_text(&body)).unwrap_or_default()
            } else {
                description
            },
            link: entry.links.first().map(|link| link.href.clone()).unwrap_or_default(),
        });
    }
    let mut episodes = unique(episodes, Episode::key);
    // Um feed sem nome e sem nenhum episódio com arquivo não é um podcast (um que tem nome, ainda sem
    // episódios, é).
    if episodes.is_empty() && !has_title {
        return Err(not_a_podcast());
    }
    episodes.sort_by_key(|episode| std::cmp::Reverse(episode.published_epoch));
    let show = Show {
        author: feed.authors.first().map(|author| author.name.clone()).unwrap_or_default(),
        description: plain(feed.description),
        website: feed.links.first().map(|link| link.href.clone()).unwrap_or_default(),
        artwork_url: feed.logo.or(feed.icon).map(|image| image.uri).unwrap_or_default(),
        genre: feed.categories.first().map(|category| category.term.clone()).unwrap_or_default(),
        episode_count: episodes.len() as i64,
        title,
        feed_url: address.to_owned(),
        collection_id: String::new(),
    };
    Ok((show, episodes))
}

/// Uma descrição sem as marcas de HTML, em parágrafos.
pub fn html_to_text(source: &str) -> String {
    const BREAKS: [&str; 12] = ["br", "p", "div", "li", "tr", "ul", "h1", "h2", "h3", "h4", "h5", "h6"];
    let mut text = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        // "a < b" não é uma marca.
        let is_tag = after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        let Some(end) = after.find('>').filter(|_| is_tag) else {
            text.push('<');
            rest = after;
            continue;
        };
        let name: String =
            after[..end].trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect();
        if BREAKS.contains(&name.to_lowercase().as_str()) {
            text.push('\n');
        }
        rest = &after[end + 1..];
    }
    text.push_str(rest);
    let mut lines: Vec<String> = Vec::new();
    for line in unescape(&text).lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

fn unescape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let decoded = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let character = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                "ndash" => '–',
                "mdash" => '—',
                "hellip" => '…',
                "ldquo" => '“',
                "rdquo" => '”',
                "lsquo" => '‘',
                "rsquo" => '’',
                "bull" => '•',
                _ => {
                    let code = name.strip_prefix('#')?;
                    let code = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((character, end + 1))
        });
        let (character, length) = decoded.unwrap_or(('&', 1));
        result.push(character);
        rest = &rest[length..];
    }
    result + rest
}

/// O texto de um arquivo, como o `ElementTree` do Python o lê: UTF-8 (com ou sem BOM) ou UTF-16
/// (com BOM, ou sem ele quando o arquivo começa por `<`); outra coisa vale por Latin-1, que é
/// o que os arquivos que declaram `ISO-8859-1` ou `windows-1252` trazem.
fn decode_xml(content: &[u8]) -> String {
    let utf16 = |bytes: &[u8], little: bool| {
        let units = bytes.chunks_exact(2).map(|pair| {
            let pair = [pair[0], pair[1]];
            if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) }
        });
        char::decode_utf16(units).map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER)).collect::<String>()
    };
    match content {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        [b'<', 0, ..] => utf16(content, true),
        [0, b'<', ..] => utf16(content, false),
        _ => match std::str::from_utf8(content) {
            Ok(text) => text.to_owned(),
            Err(_) => content.iter().map(|byte| char::from(*byte)).collect(),
        },
    }
}

/// Os podcasts de um arquivo OPML, nos bytes que ele tem no disco.
pub fn parse_opml_bytes(content: &[u8]) -> Result<Vec<Show>> {
    parse_opml(&decode_xml(content))
}

/// Os podcasts de um OPML, em qualquer nível e sem repetir.
pub fn parse_opml(content: &str) -> Result<Vec<Show>> {
    // O leitor recusa DOCTYPE por padrão, o que evita a expansão sem fim de entidades.
    let document = roxmltree::Document::parse(content.trim_start_matches('\u{feff}'))
        .map_err(|e| Error::Unreadable(e.to_string()))?;
    // `<OPML>` também vale: o Python compara a marca sem olhar a caixa.
    if !document.root_element().tag_name().name().eq_ignore_ascii_case("opml") {
        return Err(Error::Unreadable("OPML".into()));
    }
    let outlines = document.descendants().filter(|node| node.has_tag_name("outline")).filter_map(|node| {
        let get = |name: &str| node.attribute(name).unwrap_or_default().trim().to_owned();
        let address = ["xmlUrl", "xmlurl", "url"].iter().find_map(|name| node.attribute(*name))?;
        let show = Show::custom(address)?;
        let title = [get("title"), get("text")].into_iter().find(|title| !title.is_empty()).unwrap_or(show.title);
        Some(Show { title, website: get("htmlUrl"), description: get("description"), ..Show::custom(address)? })
    });
    Ok(unique(outlines, Show::key))
}

/// "Thu, 25 Dec 2026 12:00:00 GMT": o `formatdate(now, usegmt=True)` do Python, o que vai em `dateCreated`.
fn http_date(epoch: i64) -> String {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, seconds) = (epoch.div_euclid(86_400), epoch.rem_euclid(86_400));
    let (year, month, day) = keytune_core::text::civil_date(days);
    // O dia 0 (1/1/1970) foi uma quinta-feira.
    let weekday = DAYS[(days + 3).rem_euclid(7) as usize];
    let month = MONTHS[(month - 1) as usize];
    format!(
        "{weekday}, {day:02} {month} {year:04} {:02}:{:02}:{:02} GMT",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

/// O OPML 2.0 das assinaturas, com a data de agora em `dateCreated`.
pub fn build_opml(shows: &[Show]) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
    build_opml_at(shows, now)
}

/// Como [`build_opml`], com a data (segundos desde 1970) dada.
pub fn build_opml_at(shows: &[Show], now: i64) -> String {
    // O que o `ElementTree` escreve num atributo.
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\r', "&#13;")
            .replace('\n', "&#10;")
            .replace('\t', "&#09;")
    };
    let mut text = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head>\n    <title>KeyTune podcasts</title>\n    <dateCreated>{}</dateCreated>\n  </head>\n",
        http_date(now)
    );
    // Sem assinaturas o `ElementTree` fecha o corpo na própria marca.
    if shows.is_empty() {
        return text + "  <body />\n</opml>\n";
    }
    text += "  <body>\n";
    for show in shows {
        let title = escape(&show.title);
        text += &format!(
            "    <outline type=\"rss\" text=\"{title}\" title=\"{title}\" xmlUrl=\"{}\"",
            escape(&show.feed_url)
        );
        if !show.website.is_empty() {
            text += &format!(" htmlUrl=\"{}\"", escape(&show.website));
        }
        text += " />\n";
    }
    text + "  </body>\n</opml>\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"><channel>
<title>Prosa &amp; Café</title><link>https://exemplo.com</link><description>Um podcast</description>
<itunes:author>Ana</itunes:author>
<item><title>Antigo</title><guid>1</guid><pubDate>Mon, 01 Jan 2024 10:00:00 GMT</pubDate>
<enclosure url="https://exemplo.com/1.mp3" type="audio/mpeg" length="10"/><itunes:duration>1:02:03</itunes:duration>
<description><![CDATA[<p>Olá &amp; tchau</p><p>Fim</p>]]></description></item>
<item><title>Sem arquivo</title><guid>2</guid></item>
<item><title>Novo</title><guid>3</guid><pubDate>Tue, 02 Jan 2024 10:00:00 GMT</pubDate>
<enclosure url="https://exemplo.com/2.mp4" type="video/mp4" length="20"/></item>
</channel></rss>"#;

    #[test]
    fn reads_a_feed_newest_first() {
        let (show, episodes) = parse_feed(FEED.as_bytes(), "https://exemplo.com/feed").unwrap();
        assert_eq!((show.title.as_str(), show.episode_count), ("Prosa & Café", 2));
        assert_eq!(episodes.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Novo", "Antigo"]);
        assert!(episodes[0].is_video() && !episodes[1].is_video());
        assert_eq!((episodes[1].duration_ms, episodes[1].published_epoch), (3_723_000, epoch("2024-01-01T10:00:00Z")));
        assert_eq!(episodes[1].description, "Olá & tchau\n\nFim");
        assert_eq!(episodes[1].playlist_label(), "Antigo — Prosa & Café");
        assert!(parse_feed(b"<html><body>404</body></html>", "https://x").is_err());
    }

    #[test]
    fn a_feed_with_a_title_and_no_episodes_is_accepted_but_one_with_neither_is_not() {
        let feed = |title: &str, items: &str| {
            format!(
                "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel>{title}<link>https://a</link>{items}</channel></rss>"
            )
        };
        let (show, episodes) = parse_feed(feed("<title>Vazio</title>", "").as_bytes(), "https://a/f").unwrap();
        assert_eq!((show.title.as_str(), show.episode_count, episodes.len()), ("Vazio", 0, 0));
        // Sem nome e sem episódio com arquivo: não é um podcast.
        let item = "<item><title>Sem arquivo</title><guid>1</guid></item>";
        let refused = parse_feed(feed("", item).as_bytes(), "https://a/f").unwrap_err();
        assert_eq!(
            refused,
            Error::Refused("O endereço não trouxe um feed de podcast que o KeyTune consiga ler.".into())
        );
        // Sem nome, mas com um episódio com arquivo: o endereço dá o nome.
        let item = "<item><title>E</title><guid>2</guid><enclosure url=\"https://a/e.mp3\" type=\"audio/mpeg\" length=\"1\"/></item>";
        let (show, episodes) = parse_feed(feed("", item).as_bytes(), "https://a/f").unwrap();
        assert_eq!((show.title.as_str(), episodes.len()), ("https://a/f", 1));
        // Uma página qualquer também recebe a mesma resposta.
        assert_eq!(parse_feed(b"<html><body>404</body></html>", "https://a/f").unwrap_err(), refused);
    }

    fn episode(guid: &str, published: i64) -> Episode {
        Episode {
            enclosure_url: format!("https://h/{guid}.mp3"),
            feed_url: "https://h/feed".into(),
            guid: guid.into(),
            published_epoch: published,
            ..Episode::default()
        }
    }

    #[test]
    fn the_new_episodes_are_the_newest_of_all_feeds_without_repeats() {
        assert_eq!(NEW_EPISODES_LIMIT, 100);
        let first = vec![episode("a", 10), episode("b", 30), episode("a", 10)];
        let second = vec![episode("c", 20), episode("b", 30), episode("d", 5)];
        let guids = |episodes: Vec<Episode>| episodes.into_iter().map(|episode| episode.guid).collect::<Vec<_>>();
        assert_eq!(guids(newest_episodes(vec![first.clone(), second.clone()], 100)), ["b", "c", "a", "d"]);
        // O corte vem depois de ordenar tudo, e nunca fica abaixo de um.
        assert_eq!(guids(newest_episodes(vec![first.clone(), second.clone()], 2)), ["b", "c"]);
        assert_eq!(guids(newest_episodes(vec![first, second], 0)), ["b"]);
        assert!(newest_episodes(Vec::new(), 100).is_empty());
        // Datas iguais ficam na ordem em que os feeds vieram.
        let tied = newest_episodes(vec![vec![episode("x", 7)], vec![episode("y", 7)]], 100);
        assert_eq!(guids(tied), ["x", "y"]);
    }

    #[test]
    fn the_directory_mime_type_is_lowercase_and_only_audio_or_video() {
        let episode = |kind: &str, extension: &str| {
            Episode::from_directory(&serde_json::json!({
                "trackName": "T", "episodeUrl": "https://h/e", "feedUrl": "https://h/f",
                "episodeContentType": kind, "episodeFileExtension": extension,
            }))
            .unwrap()
            .mime_type
        };
        assert_eq!(episode("Audio", "MP3"), "audio/mp3");
        assert_eq!(episode("video", "mp4"), "video/mp4");
        assert_eq!(episode("image", "jpg"), "");
        assert_eq!(episode("audio", ""), "");
        assert_eq!(episode("", "mp3"), "");
    }

    #[test]
    fn audio_or_video_follows_the_python_rules() {
        let with =
            |url: &str, mime: &str| Episode { enclosure_url: url.into(), mime_type: mime.into(), ..Episode::default() };
        // O tipo MIME decide, em qualquer caixa e sem olhar o arquivo.
        assert!(with("https://h/e.mp4", "Audio/MP4").is_audio());
        assert!(with("https://h/e.mp3", " VIDEO/mp4 ").is_video());
        // Sem tipo, vale a extensão do caminho: sem consulta, sem marca e sem diferença de caixa.
        assert!(with("https://h/e.MP4?token=1.mp3", "").is_video());
        assert!(with("https://h/e.webm#x.mp3", "").is_video());
        assert!(with("https://h/a%2Eavi", "").is_video());
        assert!(with("https://h/e.MP3?x=e.mp4", "").is_audio());
        assert!(with("https://h/e.M4A", "application/octet-stream").is_audio());
        // Sem extensão, ou com um nome que só começa com ponto: áudio.
        assert!(with("https://h/episodio", "").is_audio());
        assert!(with("https://h/.mp4", "").is_audio());
        // Uma extensão que não é de áudio nem de vídeo conhecido não é só áudio.
        assert!(with("https://h/e.bin", "").is_video());
        assert!(with("https://h/e.mp3", "text/plain").is_audio());
    }

    #[test]
    fn the_opml_carries_the_creation_date_like_the_python_one() {
        assert_eq!(http_date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
        // formatdate(1_766_664_000, usegmt=True)
        assert_eq!(http_date(1_766_664_000), "Thu, 25 Dec 2025 12:00:00 GMT");
        // O dia bissexto e a virada de mês.
        assert_eq!(http_date(1_709_251_199), "Thu, 29 Feb 2024 23:59:59 GMT");
        assert_eq!(http_date(1_709_251_200), "Fri, 01 Mar 2024 00:00:00 GMT");
        let show =
            Show { title: "A & \"B\"\n".into(), website: "https://a".into(), ..Show::custom("https://a/f").unwrap() };
        let text = build_opml_at(&[show, Show::custom("https://b/f").unwrap()], 1_766_664_000);
        assert_eq!(
            text,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head>\n    <title>KeyTune podcasts</title>\n    <dateCreated>Thu, 25 Dec 2025 12:00:00 GMT</dateCreated>\n  </head>\n  <body>\n    <outline type=\"rss\" text=\"A &amp; &quot;B&quot;&#10;\" title=\"A &amp; &quot;B&quot;&#10;\" xmlUrl=\"https://a/f\" htmlUrl=\"https://a\" />\n    <outline type=\"rss\" text=\"https://b/f\" title=\"https://b/f\" xmlUrl=\"https://b/f\" />\n  </body>\n</opml>\n"
        );
        // Sem assinaturas o corpo fica numa marca só, como o `ElementTree` escreve.
        assert!(build_opml_at(&[], 0).contains("  <body />\n</opml>\n"));
        assert!(parse_opml(&build_opml_at(&[], 0)).unwrap().is_empty());
        // A data de agora entra em `build_opml`.
        assert!(build_opml(&[]).contains("<dateCreated>"));
    }

    #[test]
    fn keys_match_the_python_version() {
        assert_eq!(feed_url("feed://X.com/a").as_deref(), Some("https://X.com/a"));
        assert_eq!(feed_url("feed:https://x.com/a").as_deref(), Some("https://x.com/a"));
        assert!(feed_url("procura comum").is_none());
        let episode = Episode {
            enclosure_url: "https://h/e.mp3#x".into(),
            feed_url: "https://Exemplo.com/feed/".into(),
            ..Episode::default()
        };
        // hashlib.sha1(b"exemplo.com/feed").hexdigest()[:12]
        assert_eq!(episode.media_path(), "https://h/e.mp3#keytune-podcast=661615fd61cd");
        assert_eq!(epoch("1970-01-02"), 86_400);
    }

    #[test]
    fn opml_round_trips() {
        let shows =
            [Show { title: "A & \"B\"".into(), website: "https://a".into(), ..Show::custom("https://a/f").unwrap() }];
        let nested = build_opml(&shows)
            .replace("<body>", "<body><outline text=\"Pasta\">")
            .replace("</body>", "</outline></body>");
        assert_eq!(parse_opml(&nested).unwrap(), shows);
        assert!(parse_opml("<!DOCTYPE x [<!ENTITY a \"b\">]><opml/>").is_err());
        assert!(parse_opml("<rss/>").is_err());
    }

    #[test]
    fn an_opml_is_read_in_the_encodings_the_python_version_reads() {
        let text =
            "<?xml version=\"1.0\"?><OPML><body><outline text=\"Programa Ação\" xmlUrl=\"https://a/f\"/></body></OPML>";
        let title = |bytes: &[u8]| parse_opml_bytes(bytes).unwrap().remove(0).title;
        assert_eq!(title(text.as_bytes()), "Programa Ação");
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let with_bom = [&[0xFF, 0xFE][..], &utf16].concat();
        assert_eq!(title(&with_bom), "Programa Ação");
        assert_eq!(title(&utf16), "Programa Ação");
        let big_endian: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(title(&[&[0xFE, 0xFF][..], &big_endian].concat()), "Programa Ação");
        // Um arquivo "ISO-8859-1": "Ação" com os bytes de uma letra só.
        let latin1: Vec<u8> = text.chars().map(|letter| u8::try_from(u32::from(letter)).unwrap()).collect();
        assert_eq!(title(&latin1), "Programa Ação");
        assert!(parse_opml_bytes(b"\xEF\xBB\xBF<rss/>").is_err());
    }
}
