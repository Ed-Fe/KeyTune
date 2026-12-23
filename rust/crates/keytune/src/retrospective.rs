//! A retrospectiva do ano, montada com o histórico local.

use std::collections::HashMap;
use std::hash::Hash;

use keytune_core::i18n::{tr, trn};
use keytune_core::tr;
use keytune_library::{Played, path_key};

fn counted(one: &str, many: &str, count: i64) -> String {
    trn(one, many, count).replace("{count}", &count.to_string())
}

/// Horas e minutos por extenso: o leitor de tela lê "1:02:03" como um horário.
fn listening_time(duration_ms: i64) -> String {
    let minutes = ((duration_ms as f64 / 60_000.0).round() as i64).max(1);
    let hours_text = counted("{count} hora", "{count} horas", minutes / 60);
    let minutes_text = counted("{count} minuto", "{count} minutos", minutes % 60);
    match (minutes / 60, minutes % 60) {
        (0, _) => minutes_text,
        (_, 0) => hours_text,
        _ => tr!("{hours} e {minutes}", hours = hours_text, minutes = minutes_text),
    }
}

/// Os mais contados; no empate, pela ordem alfabética.
fn ranking(counts: HashMap<String, (String, i64)>, limit: usize) -> Vec<String> {
    let mut items: Vec<(String, i64)> = counts.into_values().collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    let line = |(index, (name, count)): (usize, (String, i64))| {
        let plays = counted("{count} reprodução", "{count} reproduções", count);
        tr!("{rank}. {name} — {plays}", rank = index + 1, name = name, plays = plays)
    };
    items.into_iter().take(limit).enumerate().map(line).collect()
}

fn favorite<K: Ord + Copy + Hash>(counts: &HashMap<K, i64>) -> Option<K> {
    counts.iter().min_by_key(|(key, count)| (-**count, **key)).map(|(key, _)| *key)
}

/// `entries` vem da mais nova para a mais antiga.
pub fn text(entries: &[Played], year: i64) -> String {
    let mut tracks: HashMap<String, (String, i64)> = HashMap::new();
    let mut artists: HashMap<String, (String, i64)> = HashMap::new();
    let (mut months, mut weekdays): (HashMap<i64, i64>, HashMap<i64, i64>) = Default::default();
    let (mut total, mut duration, mut first) = (0, 0, String::new());
    for entry in entries.iter().rev() {
        let Some(when) = entry.when.as_ref().filter(|when| when.year == year) else { continue };
        let title = entry.label.split_whitespace().collect::<Vec<_>>().join(" ");
        if total == 0 {
            first.clone_from(&title);
        }
        total += 1;
        duration += entry.duration_ms;
        *months.entry(when.month).or_default() += 1;
        *weekdays.entry(when.weekday).or_default() += 1;
        if let Some((artist, song)) = title.split_once(" - ")
            && !artist.trim().is_empty()
            && !song.trim().is_empty()
        {
            let artist = artist.trim();
            artists.entry(artist.to_lowercase()).or_insert_with(|| (artist.to_owned(), 0)).1 += 1;
        }
        let track = tracks.entry(path_key(&entry.path)).or_default();
        track.0 = title;
        track.1 += 1;
    }
    let (Some(month), Some(weekday)) = (favorite(&months), favorite(&weekdays)) else {
        return tr!(
            "Seu histórico de {year} ainda está em silêncio. Quando houver reproduções registradas, elas aparecem aqui.",
            year = year
        );
    };
    let month_names = [
        "Janeiro",
        "Fevereiro",
        "Março",
        "Abril",
        "Maio",
        "Junho",
        "Julho",
        "Agosto",
        "Setembro",
        "Outubro",
        "Novembro",
        "Dezembro",
    ];
    let weekday_names =
        ["Segunda-feira", "Terça-feira", "Quarta-feira", "Quinta-feira", "Sexta-feira", "Sábado", "Domingo"];
    let plays = counted("{count} reprodução", "{count} reproduções", total);
    let mut sections = vec![
        tr!("Sua trilha sonora de {year}", year = year),
        tr!("O histórico local registrou {plays}.", plays = plays),
    ];
    if duration > 0 {
        let time = listening_time(duration);
        sections.push(tr!("Tempo estimado pelas durações conhecidas: {duration}.", duration = time));
    }
    let section =
        |title: &str, lines: Vec<String>| std::iter::once(tr(title)).chain(lines).collect::<Vec<_>>().join("\n");
    sections.push(section("Faixas no replay", ranking(tracks, 10)));
    if !artists.is_empty() {
        sections.push(section("Artistas mais ouvidos", ranking(artists, 5)));
    }
    let month = tr(month_names[(month - 1).clamp(0, 11) as usize]);
    let weekday = tr(weekday_names[weekday as usize]);
    sections.push(section(
        "Quando o som rolou",
        vec![
            tr!("Mês com mais reproduções: {month}.", month = month),
            tr!("Dia da semana favorito: {weekday}.", weekday = weekday),
        ],
    ));
    sections.push(section("A faixa de abertura", vec![first]));
    sections.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use keytune_library::Moment;

    fn played(label: &str, year: i64) -> Played {
        Played {
            id: 1,
            path: format!("/{label}.mp3"),
            label: label.to_owned(),
            when: Some(Moment { year, month: 5, weekday: 2, ..Moment::default() }),
            play_count: 1,
            position_ms: 0,
            duration_ms: 3_660_000,
            favorite: false,
            rating: 0,
        }
    }

    #[test]
    fn ranks_tracks_and_artists_of_the_year() {
        let entries = [played("Ana - B", 2026), played("ana - C", 2026), played("Ana - B", 2026), played("X", 2025)];
        let text = text(&entries, 2026);
        assert!(text.contains("1. Ana - B — 2 reproduções\n2. ana - C — 1 reprodução"), "{text}");
        assert!(text.contains("Artistas mais ouvidos\n1. Ana — 3 reproduções"), "{text}");
        assert!(text.contains("3 horas e 3 minutos") && text.contains("Maio") && text.contains("Quarta-feira"));
        assert!(super::text(&entries, 2020).contains("ainda está em silêncio"));
    }
}
