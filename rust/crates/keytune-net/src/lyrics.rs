//! Letras pelo LRCLIB (<https://lrclib.net>).

use serde_json::Value;

use crate::http::{self, Error, Result};

const API: &str = "https://lrclib.net/api";
/// A diferença de duração que o próprio LRCLIB aceita.
const TOLERANCE_SECONDS: f64 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Lyrics {
    Text(String),
    Instrumental,
}

/// As palavras que marcam um enfeite de título de vídeo, como "(Clipe Oficial)".
const NOISE: [&str; 21] = [
    "official",
    "oficial",
    "video",
    "vídeo",
    "lyric",
    "lyrics",
    "letra",
    "audio",
    "áudio",
    "clipe",
    "clip",
    "visualizer",
    "hd",
    "4k",
    "remaster",
    "remastered",
    "live",
    "ao vivo",
    "en vivo",
    "videoclipe",
    "mv",
];

/// O título sem "(Official Video)", "[Lyrics]" e afins.
fn clean_title(title: &str) -> String {
    let mut result = String::new();
    let mut rest = title;
    while let Some(start) = rest.find(['(', '[']) {
        let Some(length) = rest[start..].find([')', ']']) else { break };
        let inside = rest[start + 1..start + length].to_lowercase();
        let words = format!(" {} ", inside.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().join(" "));
        result.push_str(&rest[..start]);
        if !NOISE.iter().any(|noise| words.contains(&format!(" {noise} "))) {
            result.push_str(&rest[start..=start + length]);
        }
        rest = &rest[start + length + 1..];
    }
    result.push_str(rest);
    result.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches([' ', '-']).to_owned()
}

/// O texto da letra, sem os tempos.
fn text_of(record: &Value) -> Option<String> {
    let field = |key: &str| record.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    if let Some(text) = field("plainLyrics") {
        return Some(text.to_owned());
    }
    let without_time = |line: &str| {
        let mut line = line.trim();
        while let Some(end) = line.strip_prefix('[').and_then(|rest| rest.find(']')) {
            line = line[end + 2..].trim_start();
        }
        line.to_owned()
    };
    Some(field("syncedLyrics")?.lines().map(without_time).collect::<Vec<_>>().join("\n").trim().to_owned())
}

fn best(records: &Value, seconds: f64) -> Option<Lyrics> {
    let instrumental = |record: &Value| record.get("instrumental").and_then(Value::as_bool).unwrap_or(false);
    let far = |record: &Value| {
        let duration = record.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
        seconds <= 0.0 || duration <= 0.0 || (duration - seconds).abs() > TOLERANCE_SECONDS
    };
    let found = records.as_array()?.iter().filter(|record| !instrumental(record) && text_of(record).is_some());
    found.min_by_key(|record| far(record)).and_then(text_of).map(Lyrics::Text)
}

fn search(query: &[(&str, &str)], seconds: f64) -> Result<Option<Lyrics>> {
    match http::get_json(&format!("{API}/search"), query) {
        Ok(records) => Ok(best(&records, seconds)),
        Err(error) => none_unless_offline(error),
    }
}

/// "Não achei" é uma resposta; sem internet é um erro.
fn none_unless_offline(error: Error) -> Result<Option<Lyrics>> {
    match error {
        Error::Status(code) if code != 429 && code < 500 => Ok(None),
        Error::Unreadable(_) => Ok(None),
        error => Err(error),
    }
}

/// Procura da forma mais exata para a mais ampla.
pub fn find(artist: &str, title: &str, duration_ms: i64) -> Result<Option<Lyrics>> {
    let (artist, title) = (artist.trim(), title.trim());
    let seconds = Some(duration_ms as f64 / 1000.0).filter(|seconds| (1.0..=3600.0).contains(seconds)).unwrap_or(0.0);
    if !artist.is_empty() && !title.is_empty() && seconds > 0.0 {
        let duration = format!("{seconds:.0}");
        let query = [("track_name", title), ("artist_name", artist), ("duration", &duration)];
        match http::get_json(&format!("{API}/get"), &query) {
            Ok(record) if record.get("instrumental").and_then(Value::as_bool) == Some(true) => {
                return Ok(Some(Lyrics::Instrumental));
            }
            Ok(record) => {
                if let Some(text) = text_of(&record) {
                    return Ok(Some(Lyrics::Text(text)));
                }
            }
            Err(error) => {
                none_unless_offline(error)?;
            }
        }
    }
    if !title.is_empty()
        && let Some(found) = search(&[("track_name", title), ("artist_name", artist)], seconds)?
    {
        return Ok(Some(found));
    }
    let query = format!("{artist} {}", clean_title(title));
    if query.trim().is_empty() { Ok(None) } else { search(&[("q", query.trim())], seconds) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cleans_video_titles() {
        assert_eq!(clean_title("Ana - Canção (Official Video) [4K]"), "Ana - Canção");
        assert_eq!(clean_title("Canção (Parte 2) (Ao Vivo em SP)"), "Canção (Parte 2)");
        assert_eq!(clean_title("Sem fim (oficial"), "Sem fim (oficial");
    }

    #[test]
    fn prefers_the_right_duration_and_drops_times() {
        let records = json!([
            {"duration": 100.0, "plainLyrics": "errada"},
            {"duration": 201.0, "syncedLyrics": "[00:01.00] linha um\n[00:02.00][00:09.00]linha dois"},
            {"duration": 200.0, "instrumental": true}
        ]);
        assert_eq!(best(&records, 200.0), Some(Lyrics::Text("linha um\nlinha dois".into())));
        assert_eq!(best(&records, 0.0), Some(Lyrics::Text("errada".into())));
        assert_eq!(best(&json!({"erro": 1}), 0.0), None);
    }
}
