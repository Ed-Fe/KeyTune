//! O diretório Radio Browser (<https://www.radio-browser.info>).

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{self, Error, Result, encode};
use crate::{PAGE_SIZE, Page, unique};

const DISCOVERY_URL: &str = "https://all.api.radio-browser.info/json/servers";
/// Usados quando a descoberta falha.
const FALLBACK_SERVERS: [&str; 4] = [
    "all.api.radio-browser.info",
    "de1.api.radio-browser.info",
    "fi1.api.radio-browser.info",
    "de2.api.radio-browser.info",
];
const STREAM_PREFIXES: [&str; 5] = ["http://", "https://", "mms://", "rtsp://", "rtmp://"];
pub const MARK: &str = "#keytune-radio=";

/// Uma rádio. Os nomes dos campos são os do banco do KeyTune.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    pub name: String,
    pub stream_url: String,
    pub station_uuid: String,
    pub homepage: String,
    pub country: String,
    pub country_code: String,
    pub state: String,
    pub language: String,
    pub tags: Vec<String>,
    pub codec: String,
    pub bitrate: i64,
    pub votes: i64,
    pub click_count: i64,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

fn number(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(keytune_core::pyvalue::int).unwrap_or(0).max(0)
}

/// O endereço do stream sem a marca de rádio. `None` se não é um stream.
pub fn stream_url(address: &str) -> Option<&str> {
    let address = address.trim().split('#').next()?;
    let lower = address.to_lowercase();
    STREAM_PREFIXES.iter().any(|prefix| lower.starts_with(prefix)).then_some(address)
}

impl Station {
    fn from_api(data: &Value) -> Option<Self> {
        let resolved = text(data, "url_resolved");
        let address = if resolved.is_empty() { text(data, "url") } else { resolved };
        let name = text(data, "name");
        let stream = stream_url(&address)?.to_owned();
        (!name.is_empty()).then(|| Self {
            name,
            stream_url: stream,
            station_uuid: text(data, "stationuuid"),
            homepage: text(data, "homepage"),
            country: text(data, "country"),
            country_code: text(data, "countrycode").to_uppercase(),
            state: text(data, "state"),
            language: text(data, "language"),
            tags: text(data, "tags")
                .split(',')
                .map(|tag| tag.trim().to_owned())
                .filter(|tag| !tag.is_empty())
                .collect(),
            codec: text(data, "codec"),
            bitrate: number(data, "bitrate"),
            votes: number(data, "votes"),
            click_count: number(data, "clickcount"),
        })
    }

    /// Uma rádio fora do diretório. `None` se o endereço não é um stream.
    pub fn custom(name: &str, address: &str) -> Option<Self> {
        let stream = stream_url(address)?;
        let name = Some(name.trim()).filter(|name| !name.is_empty()).unwrap_or(stream);
        Some(Self { name: name.to_owned(), stream_url: stream.to_owned(), ..Self::default() })
    }

    /// Como a rádio aparece numa playlist: o stream com a marca e o id dela.
    pub fn media_path(&self) -> String {
        format!("{}{MARK}{}", self.stream_url, self.station_uuid)
    }

    pub fn key(&self) -> String {
        if self.station_uuid.is_empty() { self.stream_url.to_lowercase() } else { self.station_uuid.clone() }
    }

    pub fn quality(&self) -> String {
        match (self.codec.as_str(), self.bitrate) {
            (codec, 0) => codec.to_owned(),
            ("", bitrate) => keytune_core::tr!("{bitrate} kbps", bitrate = bitrate),
            (codec, bitrate) => keytune_core::tr!("{codec} {bitrate} kbps", codec = codec, bitrate = bitrate),
        }
    }

    pub fn label(&self) -> String {
        let place = join(&[&self.state, &self.country], ", ");
        let tags = self.tags.iter().take(3).map(String::as_str).collect::<Vec<_>>().join(", ");
        join(&[&self.name, &place, &tags, &self.quality()], " — ")
    }
}

fn join(parts: &[&str], separator: &str) -> String {
    parts.iter().copied().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(separator)
}

/// O que se pode pedir ao diretório.
#[derive(Debug, Clone, PartialEq)]
pub enum Query {
    Name {
        text: String,
        country_code: String,
    },
    Top {
        country_code: String,
    },
    /// Todas de um país, em ordem alfabética.
    Country(String),
    State {
        country_code: String,
        state: String,
    },
    Tag(String),
    Language(String),
}

/// Um país, estado, gênero ou idioma, com quantas rádios ele tem.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub code: String,
    pub stations: i64,
}

static SERVERS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn servers() -> Vec<String> {
    let mut known = SERVERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if known.is_empty() {
        let found = http::get_json(DISCOVERY_URL, &[]).unwrap_or_default();
        let names = found.as_array().into_iter().flatten().map(|server| text(server, "name"));
        let mut names = unique(names.filter(|name| !name.is_empty()), Clone::clone);
        // O projeto pede que cada programa sorteie o espelho, para dividir a carga.
        if names.len() > 1 {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |time| time.subsec_nanos() as usize);
            let count = names.len();
            names.rotate_left(seed % count);
        }
        names.extend(FALLBACK_SERVERS.map(str::to_owned));
        *known = unique(names, Clone::clone);
    }
    known.clone()
}

pub(crate) fn get(path: &str, query: &[(&str, &str)]) -> Result<Value> {
    let mut last = Error::Network(String::new());
    for server in servers() {
        match http::get_json(&format!("https://{server}/json/{path}"), query) {
            Ok(answer) => return Ok(answer),
            Err(error) => last = error,
        }
        // Os próximos pedidos começam por outro espelho.
        let mut known = SERVERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(index) = known.iter().position(|name| *name == server) {
            let slow = known.remove(index);
            known.push(slow);
        }
    }
    Err(last)
}

pub fn stations(query: &Query, start: usize) -> Result<Page<Station>> {
    stations_sized(query, start, PAGE_SIZE)
}

/// Como `stations`, com o tamanho do pedaço escolhido.
pub fn stations_sized(query: &Query, start: usize, count: usize) -> Result<Page<Station>> {
    let (offset, limit) = (start.to_string(), count.to_string());
    let mut parameters = vec![("offset", offset.as_str()), ("limit", &limit), ("hidebroken", "true")];
    let by_audience = [("order", "clickcount"), ("reverse", "true")];
    match query {
        Query::Name { text, country_code } => {
            parameters.extend([("name", text.trim()), ("countrycode", country_code)]);
            parameters.extend(by_audience);
        }
        Query::Top { country_code } => {
            parameters.push(("countrycode", country_code));
            parameters.extend(by_audience);
        }
        Query::Country(code) => {
            parameters.extend([("countrycode", code.as_str()), ("order", "name"), ("reverse", "false")])
        }
        Query::State { country_code, state } => {
            parameters.extend([("countrycode", country_code.as_str()), ("state", state)]);
            parameters.extend(by_audience);
        }
        Query::Tag(tag) => {
            parameters.extend([("tag", tag.as_str()), ("tagExact", "true")]);
            parameters.extend(by_audience);
        }
        Query::Language(language) => {
            parameters.extend([("language", language.as_str()), ("languageExact", "true")]);
            parameters.extend(by_audience);
        }
    }
    Ok(parse_stations(&get("stations/search", &parameters)?, count))
}

fn parse_stations(answer: &Value, count: usize) -> Page<Station> {
    let raw = answer.as_array().map(Vec::as_slice).unwrap_or_default();
    let items = unique(raw.iter().filter_map(Station::from_api), Station::key);
    Page { items, has_more: raw.len() >= count, next: None }
}

fn groups(path: &str, order: &str, reverse: &str, start: usize, limit: usize) -> Result<Vec<Group>> {
    let (offset, limit) = (start.to_string(), limit.to_string());
    let answer = get(
        path,
        &[("order", order), ("reverse", reverse), ("offset", &offset), ("limit", &limit), ("hidebroken", "true")],
    )?;
    let read = |group: &Value| Group {
        name: text(group, "name"),
        code: text(group, "iso_3166_1").to_uppercase(),
        stations: number(group, "stationcount"),
    };
    Ok(answer.as_array().into_iter().flatten().map(read).filter(|group| !group.name.is_empty()).collect())
}

pub fn countries() -> Result<Vec<Group>> {
    groups("countries", "name", "false", 0, 500)
}

/// Os estados de um país, pelo código dele.
pub fn states(country_code: &str) -> Result<Vec<Group>> {
    let countries = countries()?;
    let Some(country) = countries.iter().find(|country| country.code == country_code) else { return Ok(Vec::new()) };
    groups(&format!("states/{}/", encode(&country.name)), "name", "false", 0, 500)
}

pub fn tags(start: usize) -> Result<Page<Group>> {
    let items = groups("tags", "stationcount", "true", start, PAGE_SIZE)?;
    Ok(Page { has_more: items.len() >= PAGE_SIZE, items, next: None })
}

pub fn languages() -> Result<Vec<Group>> {
    groups("languages", "stationcount", "true", 0, 500)
}

/// O diretório tem algumas centenas de grafias de idioma; a lista vem inteira,
/// para que cada idioma junte todas as suas antes de aparecer.
const LANGUAGE_LIST_LIMIT: usize = 5000;

/// Os idiomas do diretório, cada um com todas as grafias que o nomeiam.
pub fn language_groups() -> Result<Vec<crate::radio_languages::LanguageGroup>> {
    let limit = LANGUAGE_LIST_LIMIT.to_string();
    let answer =
        get("languages", &[("order", "stationcount"), ("reverse", "true"), ("limit", &limit), ("hidebroken", "true")])?;
    Ok(crate::radio_languages::group_languages(answer.as_array().map(Vec::as_slice).unwrap_or_default()))
}

/// Avisa o diretório de que a rádio foi ouvida; é o que ordena as mais ouvidas.
pub fn count_click(station_uuid: &str) {
    if !station_uuid.is_empty() {
        let _ = get(&format!("url/{}", encode(station_uuid)), &[]);
    }
}

/// `Ok(None)` quando o voto valeu; `Ok(Some(motivo))` quando foi recusado.
pub fn vote(station_uuid: &str) -> Result<Option<String>> {
    let answer = get(&format!("vote/{}", encode(station_uuid)), &[])?;
    let accepted = match answer.get("ok") {
        Some(Value::Bool(ok)) => *ok,
        Some(Value::String(ok)) => ok.trim().eq_ignore_ascii_case("true"),
        _ => false,
    };
    Ok((!accepted).then(|| text(&answer, "message")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_stations_and_skips_what_cannot_play() {
        let answer = json!([
            {"name": " Rádio A ", "url": "http://a/x", "url_resolved": "https://a/stream", "stationuuid": "u1",
             "country": "Brazil", "countrycode": "br", "state": "SP", "tags": "rock,, pop", "codec": "MP3",
             "bitrate": 128, "clickcount": "7"},
            {"name": "Repetida", "url": "http://a/y", "stationuuid": "u1"},
            {"name": "", "url": "http://b"},
            {"name": "Sem stream", "url": "file:///c"}
        ]);
        let page = parse_stations(&answer, PAGE_SIZE);
        assert_eq!(page.items.len(), 1);
        let station = &page.items[0];
        assert_eq!(station.media_path(), "https://a/stream#keytune-radio=u1");
        assert_eq!(station.label(), "Rádio A — SP, Brazil — rock, pop — MP3 128 kbps");
        assert_eq!((station.country_code.as_str(), station.click_count), ("BR", 7));
        let saved = serde_json::to_value(station).unwrap();
        assert_eq!(serde_json::from_value::<Station>(saved).unwrap(), *station);
        assert_eq!(Station::custom("", " http://x/y#z ").unwrap().name, "http://x/y");
        assert!(Station::custom("x", "C:\\a.mp3").is_none());
    }
}
