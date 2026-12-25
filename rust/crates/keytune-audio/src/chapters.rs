//! Os capítulos que o MPV informa na propriedade `chapter-list`.
//!
//! Chegam arrumados como o programa em Python faz: em ordem de início, sem dois
//! no mesmo ponto, sem posição negativa e sem entrada que não diga o tempo.

use std::collections::BTreeMap;

use serde_json::Value;

/// Um capítulo: onde começa, em milissegundos, e o título (vazio se o arquivo não dá).
pub type Chapter = (i64, String);

/// Os capítulos de um `chapter-list` em JSON. Entrada sem tempo válido é ignorada.
pub(crate) fn parse(value: Option<&str>) -> Vec<Chapter> {
    let entries: Vec<Value> = value.and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    normalize(entries.iter().filter_map(entry))
}

fn entry(item: &Value) -> Option<Chapter> {
    let time = item.get("time")?;
    let seconds = time.as_f64().or_else(|| time.as_str()?.trim().parse().ok()).filter(|seconds| seconds.is_finite())?;
    let title = item.get("title").and_then(Value::as_str).unwrap_or_default();
    Some(((seconds * 1000.0).round() as i64, title.to_owned()))
}

/// Em ordem de início, sem repetidos e sem posições negativas. Dois capítulos no
/// mesmo ponto: vale o primeiro que tem título. Os títulos perdem os espaços a mais.
pub fn normalize(chapters: impl IntoIterator<Item = Chapter>) -> Vec<Chapter> {
    let mut by_start: BTreeMap<i64, String> = BTreeMap::new();
    for (start, title) in chapters {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let slot = by_start.entry(start.max(0)).or_default();
        if slot.is_empty() {
            *slot = title;
        }
    }
    by_start.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapter(start: i64, title: &str) -> Chapter {
        (start, title.to_owned())
    }

    #[test]
    fn the_mpv_list_becomes_sorted_chapters() {
        let json = r#"[
            {"time": 120.0, "title": "  Parte   dois "},
            {"time": 0.0, "title": "Abertura"},
            {"time": 60.5},
            {"title": "sem tempo"},
            {"time": "x"},
            {"time": "nan", "title": "inválido"},
            "não é um dicionário"
        ]"#;
        assert_eq!(parse(Some(json)), [chapter(0, "Abertura"), chapter(60_500, ""), chapter(120_000, "Parte dois")]);
    }

    #[test]
    fn an_empty_or_missing_list_has_no_chapters() {
        assert!(parse(None).is_empty());
        assert!(parse(Some("[]")).is_empty());
        assert!(parse(Some("{quebrado")).is_empty());
    }

    #[test]
    fn duplicates_keep_the_titled_one_and_negatives_start_at_zero() {
        let found = normalize([
            chapter(10_000, ""),
            chapter(10_000, "Com nome"),
            chapter(-500, "Antes"),
            chapter(10_000, "Outro"),
        ]);
        assert_eq!(found, [chapter(0, "Antes"), chapter(10_000, "Com nome")]);
    }
}
