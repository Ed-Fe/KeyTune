//! Os capítulos de um vídeo do YouTube, para ir direto a um deles.
//!
//! Vêm do YouTube.js (os que o autor marcou ou os que o YouTube gera) ou, sem eles,
//! da descrição do vídeo, como o próprio YouTube faz.

use serde_json::{Value, json};

use crate::yt_details;
use crate::yt_request::{Access, integer, text};

/// O mínimo de linhas com tempo na descrição para valerem como capítulos.
const MINIMUM_FROM_DESCRIPTION: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    pub start_seconds: i64,
}

/// De uma a duas casas decimais, e o que sobra depois delas.
fn digits(text: &str) -> Option<(i64, &str)> {
    let count = text.bytes().take(2).take_while(u8::is_ascii_digit).count();
    (count > 0).then(|| (text[..count].parse().unwrap_or(0), &text[count..]))
}

/// Exatamente dois dígitos.
fn seconds(text: &str) -> Option<(i64, &str)> {
    let (number, rest) = digits(text)?;
    (text.len() - rest.len() == 2).then_some((number, rest))
}

/// "0:00 Introdução", "1:02:03 - Final": o que o YouTube lê na descrição como capítulo.
fn description_line(line: &str) -> Option<Chapter> {
    let (first, rest) = digits(line.trim_start())?;
    let rest = rest.strip_prefix(':')?;
    let with_hours = digits(rest).and_then(|(minutes, tail)| {
        let (seconds, tail) = seconds(tail.strip_prefix(':')?)?;
        Some((first * 3600 + minutes * 60 + seconds, tail))
    });
    let (start, tail) = match with_hours {
        Some(found) => found,
        None => {
            let (seconds, tail) = seconds(rest)?;
            (first * 60 + seconds, tail)
        }
    };
    let title = tail.trim_start().trim_start_matches(['-', '–', '—', ':', '.', ')']).trim();
    (!title.is_empty()).then(|| Chapter { title: title.to_owned(), start_seconds: start })
}

/// Os capítulos que a descrição marca; o YouTube exige o primeiro em 0:00, três ao todo e a ordem crescente.
pub fn from_description(description: &str) -> Vec<Chapter> {
    let chapters: Vec<Chapter> = description.lines().filter_map(description_line).collect();
    let increasing = chapters.windows(2).all(|pair| pair[0].start_seconds < pair[1].start_seconds);
    if chapters.len() < MINIMUM_FROM_DESCRIPTION || chapters[0].start_seconds != 0 || !increasing {
        return Vec::new();
    }
    chapters
}

/// Os capítulos da resposta do YouTube.js, sem os que não têm título.
pub fn from_youtubejs(answer: &Value) -> Vec<Chapter> {
    let entries = answer.get("chapters").and_then(Value::as_array).into_iter().flatten();
    entries
        .map(|entry| Chapter { title: text(entry, "title"), start_seconds: integer(entry, "start_seconds") })
        .filter(|chapter| !chapter.title.is_empty())
        .collect()
}

/// Os capítulos do vídeo, em ordem; vazio quando ele não os tem.
pub fn fetch(media_url: &str, access: &Access) -> Result<Vec<Chapter>, String> {
    let media_url = media_url.trim();
    if access.youtubejs {
        match access.call_anonymous("chapters", json!({ "media_url": media_url })) {
            Ok(answer) => {
                let chapters = from_youtubejs(&answer);
                if !chapters.is_empty() {
                    return Ok(chapters);
                }
            }
            Err(error) => eprintln!("O YouTube.js não trouxe os capítulos; lendo a descrição: {error}"),
        }
    }
    Ok(from_description(&yt_details::fetch(media_url, access)?.description))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(chapters: &[Chapter]) -> Vec<(i64, &str)> {
        chapters.iter().map(|chapter| (chapter.start_seconds, chapter.title.as_str())).collect()
    }

    #[test]
    fn the_description_marks_the_chapters() {
        let text = "Um vídeo bom\n0:00 Introdução\n1:30 - Primeira parte\n  12:05) Segunda\n1:02:03 — Final\nfim";
        assert_eq!(
            titles(&from_description(text)),
            [(0, "Introdução"), (90, "Primeira parte"), (725, "Segunda"), (3723, "Final")]
        );
    }

    #[test]
    fn the_description_needs_three_chapters_from_zero_in_order() {
        assert!(from_description("0:00 A\n1:00 B").is_empty());
        assert!(from_description("0:05 A\n1:00 B\n2:00 C").is_empty());
        assert!(from_description("0:00 A\n2:00 B\n1:00 C").is_empty());
        assert!(from_description("0:00 A\n1:00 B\n1:00 C").is_empty());
        assert!(from_description("sem tempos aqui").is_empty());
        assert_eq!(from_description("0:00 A\n1:00 B\n2:00 C").len(), 3);
    }

    #[test]
    fn only_well_formed_times_count() {
        assert!(description_line("123:45 não").is_none());
        assert!(description_line("1:5 curto").is_none());
        assert!(description_line("0:00").is_none());
        assert_eq!(description_line("10:05 Dez").map(|chapter| chapter.start_seconds), Some(605));
        assert_eq!(description_line("1:02:03 Hora").map(|chapter| chapter.start_seconds), Some(3723));
    }

    #[test]
    fn youtubejs_chapters_skip_the_untitled() {
        let answer = json!({ "chapters": [
            { "title": "Começo", "start_seconds": 0 },
            { "title": "", "start_seconds": 10 },
            { "title": "Meio", "start_seconds": 90 },
        ], "automatic": false });
        assert_eq!(titles(&from_youtubejs(&answer)), [(0, "Começo"), (90, "Meio")]);
        assert!(from_youtubejs(&json!({})).is_empty());
    }
}
