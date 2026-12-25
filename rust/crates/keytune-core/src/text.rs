//! Texto para busca (`src/player/library/text.py`).

use caseless::Caseless;
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

/// Tira acentos e diferença entre maiúsculas, para comparar de forma tolerante.
pub fn normalize_search_text(text: &str) -> String {
    let folded: String = text.nfkd().filter(|c| canonical_combining_class(*c) == 0).default_case_fold().collect();
    folded.trim().to_owned()
}

/// Busca por letras digitadas numa lista.
///
/// Os nomes são normalizados uma vez só, quando a lista muda. No Python isso
/// era refeito em todos os itens a cada tecla, e a seta esperava.
#[derive(Debug, Default, Clone)]
pub struct TypeAhead {
    labels: Vec<String>,
    query: String,
}

impl TypeAhead {
    pub fn set_labels<'a>(&mut self, labels: impl IntoIterator<Item = &'a str>) {
        self.labels = labels.into_iter().map(normalize_search_text).collect();
        self.query.clear();
    }

    pub fn clear(&mut self) {
        self.query.clear();
    }

    /// O item para onde a letra leva, a partir de `current`. `restart` diz que
    /// passou tempo demais desde a última letra.
    pub fn type_char(&mut self, character: char, current: Option<usize>, restart: bool) -> Option<usize> {
        if restart {
            self.query.clear();
        }
        self.query.push(character);
        if let Some(found) = self.find(&self.query, current) {
            return Some(found);
        }
        if self.query.chars().count() > 1 {
            self.query = character.to_string();
            return self.find(&self.query, current);
        }
        None
    }

    fn find(&self, query: &str, current: Option<usize>) -> Option<usize> {
        let query = normalize_search_text(query);
        if query.is_empty() || self.labels.is_empty() {
            return None;
        }
        let count = self.labels.len();
        let start = current.map_or(0, |index| index + 1);
        (0..count).map(|offset| (start + offset) % count).find(|index| self.labels[*index].starts_with(&query))
    }
}

/// O tempo como o player fala: "m:ss", ou "h:mm:ss" a partir de uma hora. Negativo vale zero.
pub fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// Ano, mês e dia de uma contagem de dias desde 1970 (algoritmo de Howard Hinnant).
pub fn civil_date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_minutes_and_hours() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(59), "0:59");
        assert_eq!(clock(65), "1:05");
        assert_eq!(clock(3599), "59:59");
        assert_eq!(clock(3723), "1:02:03");
        assert_eq!(clock(-4), "0:00");
    }

    #[test]
    fn folds_accents_and_case() {
        assert_eq!(normalize_search_text("  Canção ÓTIMA "), "cancao otima");
        assert_eq!(normalize_search_text("Straße"), "strasse");
        assert_eq!(normalize_search_text("ﬁm"), "fim");
    }

    #[test]
    fn type_ahead_wraps_and_restarts() {
        let mut search = TypeAhead::default();
        search.set_labels(["Ária", "Bola", "Banana", "arroz"]);
        assert_eq!(search.type_char('b', Some(0), true), Some(1));
        assert_eq!(search.type_char('a', Some(1), false), Some(2));
        // "baz" não existe: recomeça só com a última letra, que também não existe.
        assert_eq!(search.type_char('z', Some(2), false), None);
        assert_eq!(search.type_char('a', Some(3), true), Some(0));
    }
}
