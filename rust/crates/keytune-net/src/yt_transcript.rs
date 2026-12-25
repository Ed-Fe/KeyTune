//! A transcrição de um vídeo do YouTube: a legenda lida como texto, com o tempo de cada fala.
//!
//! O YouTube.js não alcança o texto das legendas sem um token que o YouTube exige; o
//! yt-dlp sabe pedi-lo, então é ele que lista as legendas e dá o endereço de cada uma.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::Value;

use crate::yt_request::{clock, text};
use crate::{http, youtube};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub start_seconds: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    pub language: String,
    /// A legenda foi gerada pelo YouTube, não escrita pelo autor.
    pub automatic: bool,
    pub lines: Vec<Line>,
}

/// Os códigos de idioma que valem, do mais ao menos desejado.
fn language_preferences(content_language: &str, video_language: &str) -> Vec<String> {
    let mut wanted: Vec<String> = Vec::new();
    for code in [content_language, video_language, "en"] {
        let code = code.trim();
        if code.is_empty() {
            continue;
        }
        for candidate in [code, code.split('-').next().unwrap_or(code)] {
            if !candidate.is_empty() && !wanted.iter().any(|known| known == candidate) {
                wanted.push(candidate.to_owned());
            }
        }
    }
    wanted.into_iter().map(|code| code.to_lowercase()).collect()
}

fn json3_url(entries: &Value) -> Option<&str> {
    entries.as_array()?.iter().find_map(|entry| {
        let url = entry.get("url").and_then(Value::as_str).filter(|url| !url.is_empty())?;
        (entry.get("ext").and_then(Value::as_str) == Some("json3")).then_some(url)
    })
}

fn matches(code: &str, language: &str) -> bool {
    let code = code.to_lowercase();
    code == language || code.starts_with(&format!("{language}-"))
}

/// `(idioma, endereço, automática)` da melhor legenda do vídeo.
///
/// A do autor no idioma da pessoa vem primeiro; depois a gerada no idioma original do
/// vídeo (`xx-orig`) e, por fim, a automática já traduzida para o idioma dela.
pub fn pick_track(info: &Value, content_language: &str) -> Option<(String, String, bool)> {
    let video_language = text(info, "language");
    let preferences = language_preferences(content_language, &video_language);
    let tracks = |key: &str| info.get(key).and_then(Value::as_object).into_iter().flatten().collect::<Vec<_>>();
    let (manual, automatic) = (tracks("subtitles"), tracks("automatic_captions"));
    for language in &preferences {
        for (code, entries) in &manual {
            if let Some(url) = json3_url(entries).filter(|_| matches(code, language)) {
                return Some(((*code).clone(), url.to_owned(), false));
            }
        }
    }
    for (code, entries) in &automatic {
        if let Some(url) = json3_url(entries).filter(|_| code.ends_with("-orig")) {
            return Some(((*code).clone(), url.to_owned(), true));
        }
    }
    for language in &preferences {
        for (code, entries) in &automatic {
            if let Some(url) = json3_url(entries).filter(|_| matches(code, language)) {
                return Some(((*code).clone(), url.to_owned(), true));
            }
        }
    }
    None
}

/// As falas de uma legenda no formato json3 do YouTube.
pub fn parse_json3(payload: &Value) -> Vec<Line> {
    let events = payload.get("events").and_then(Value::as_array).into_iter().flatten();
    events
        .filter_map(|event| {
            let segments = event.get("segs").and_then(Value::as_array).filter(|segments| !segments.is_empty())?;
            let joined: String =
                segments.iter().filter_map(|segment| segment.get("utf8").and_then(Value::as_str)).collect();
            let spoken = joined.replace('\n', " ");
            let spoken = spoken.trim();
            let start_ms = event.get("tStartMs").and_then(Value::as_i64).unwrap_or(0);
            (!spoken.is_empty()).then(|| Line { start_seconds: start_ms / 1000, text: spoken.to_owned() })
        })
        .collect()
}

/// A transcrição do vídeo; o erro diz por que ele não a tem.
pub fn fetch(media_url: &str, content_language: &str) -> Result<Transcript, String> {
    let info =
        youtube::run(&["--no-playlist", "--ignore-no-formats-error", "--socket-timeout", "20", "--", media_url.trim()])
            .map_err(|error| match error.to_string() {
                detail if detail.is_empty() => tr("O yt-dlp não conseguiu consultar as legendas do vídeo."),
                detail => detail,
            })?;
    let Some((language, url, automatic)) = pick_track(&info, content_language) else {
        return Err(tr("Este vídeo não tem legenda no seu idioma, nem no idioma original, para transcrever."));
    };
    let payload = http::get_json_as_browser(&url).map_err(|_| tr("Não foi possível baixar a legenda do vídeo."))?;
    let lines = parse_json3(&payload);
    if lines.is_empty() {
        return Err(tr("A legenda deste vídeo veio vazia."));
    }
    Ok(Transcript { language, automatic, lines })
}

impl Transcript {
    /// O texto da caixa de leitura: um aviso curto e uma fala por linha, com o tempo dela.
    pub fn reading_text(&self) -> String {
        let origin = if self.automatic { tr("legenda automática") } else { tr("legenda do autor") };
        let header = tr!("Transcrição ({origin}, {language}).", origin = origin, language = self.language);
        let body: Vec<String> =
            self.lines.iter().map(|line| format!("{}  {}", clock(line.start_seconds), line.text)).collect();
        format!("{header}\n\n{}", body.join("\n"))
    }
}

/// O título da janela da transcrição.
pub fn window_title(media_title: &str) -> String {
    match media_title.trim() {
        "" => tr("Transcrição"),
        title => tr!("Transcrição de {title}", title = title),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn track(code: &str) -> Value {
        json!([{ "ext": "vtt", "url": "https://x/vtt" }, { "ext": "json3", "url": format!("https://x/{code}") }])
    }

    #[test]
    fn the_authors_subtitle_in_the_users_language_comes_first() {
        let info = json!({
            "language": "en",
            "subtitles": { "en": track("en"), "pt-BR": track("pt-BR") },
            "automatic_captions": { "pt-orig": track("pt-orig") },
        });
        assert_eq!(pick_track(&info, "pt"), Some(("pt-BR".into(), "https://x/pt-BR".into(), false)));
        assert_eq!(pick_track(&info, "en"), Some(("en".into(), "https://x/en".into(), false)));
    }

    #[test]
    fn the_original_automatic_one_comes_before_the_translated_one() {
        let info = json!({ "automatic_captions": { "pt": track("pt"), "ja-orig": track("ja-orig") } });
        assert_eq!(pick_track(&info, "pt"), Some(("ja-orig".into(), "https://x/ja-orig".into(), true)));
        let translated = json!({ "automatic_captions": { "es": track("es"), "pt-BR": track("pt-BR") } });
        assert_eq!(pick_track(&translated, "pt-BR"), Some(("pt-BR".into(), "https://x/pt-BR".into(), true)));
    }

    #[test]
    fn a_video_without_a_usable_subtitle_has_no_track() {
        assert_eq!(pick_track(&json!({}), "pt"), None);
        let only_vtt = json!({ "subtitles": { "pt": [{ "ext": "vtt", "url": "https://x/vtt" }] } });
        assert_eq!(pick_track(&only_vtt, "pt"), None);
        let other = json!({ "subtitles": { "ja": track("ja") } });
        assert_eq!(pick_track(&other, "pt"), None);
    }

    #[test]
    fn the_preferences_follow_the_user_then_the_video_then_english() {
        assert_eq!(language_preferences("pt-BR", "ja",), ["pt-br", "pt", "ja", "en"]);
        assert_eq!(language_preferences("", "",), ["en"]);
        assert_eq!(language_preferences("en", "en"), ["en"]);
    }

    #[test]
    fn json3_becomes_timed_lines() {
        let payload = json!({ "events": [
            { "tStartMs": 0 },
            { "tStartMs": 1500, "segs": [{ "utf8": "Olá, " }, { "utf8": "mundo\n" }] },
            { "tStartMs": 4000, "segs": [{ "utf8": "\n" }] },
            { "tStartMs": 3_723_000, "segs": [{ "utf8": "Fim" }] },
        ] });
        assert_eq!(
            parse_json3(&payload),
            [Line { start_seconds: 1, text: "Olá, mundo".into() }, Line { start_seconds: 3723, text: "Fim".into() }]
        );
        assert!(parse_json3(&json!({})).is_empty());
    }

    #[test]
    fn the_reading_text_says_where_the_subtitle_came_from() {
        let transcript = Transcript {
            language: "pt-BR".into(),
            automatic: true,
            lines: vec![
                Line { start_seconds: 1, text: "Olá".into() },
                Line { start_seconds: 3723, text: "Fim".into() },
            ],
        };
        assert_eq!(transcript.reading_text(), "Transcrição (legenda automática, pt-BR).\n\n0:01  Olá\n1:02:03  Fim");
        let written = Transcript { automatic: false, ..transcript };
        assert!(written.reading_text().starts_with("Transcrição (legenda do autor, pt-BR)."));
        assert_eq!(window_title("Clipe"), "Transcrição de Clipe");
        assert_eq!(window_title(""), "Transcrição");
    }
}
