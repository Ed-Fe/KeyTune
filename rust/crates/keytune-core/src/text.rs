//! Texto para busca (`src/player/library/text.py`).

use caseless::Caseless;
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

/// Tira acentos e diferença entre maiúsculas, para comparar de forma tolerante.
pub fn normalize_search_text(text: &str) -> String {
    let folded: String = text
        .nfkd()
        .filter(|c| canonical_combining_class(*c) == 0)
        .default_case_fold()
        .collect();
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
        (0..count)
            .map(|offset| (start + offset) % count)
            .find(|index| self.labels[*index].starts_with(&query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
