//! A lista de rádios de um idioma, juntando todas as grafias dele no diretório
//! (`radio/folders.py` do Python, a pasta "Idioma").

use std::sync::{Arc, Mutex, PoisonError};

use keytune_core::i18n::trn;
use keytune_net::http::Result;
use keytune_net::radio::Station;
use keytune_net::radio_languages::LanguageGroup;
use keytune_net::radio_merge::{self, Fetch, MergedPager};
use keytune_net::{PAGE_SIZE, Page};

/// Um idioma e o paginador das rádios dele. Quem abre a pasta de novo recomeça da primeira página.
#[derive(Clone)]
pub struct Merged {
    group: LanguageGroup,
    pager: Arc<Mutex<Option<MergedPager>>>,
}

impl std::fmt::Debug for Merged {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(formatter, "Language({})", self.group.key)
    }
}

impl PartialEq for Merged {
    fn eq(&self, other: &Self) -> bool {
        self.group == other.group
    }
}

impl Merged {
    pub fn new(group: LanguageGroup) -> Self {
        Self { group, pager: Arc::default() }
    }

    pub fn title(&self) -> &str {
        &self.group.title
    }

    /// Quantas rádios o idioma tem, escrito para a lista.
    pub fn count_text(&self) -> String {
        count_text(self.group.stations(), self.group.is_estimate())
    }

    /// A página que começa em `start`. A primeira refaz o paginador: a lista reaberta pode ter mudado.
    pub fn page(&self, start: usize) -> Result<Page<Station>> {
        let mut pager = self.pager.lock().unwrap_or_else(PoisonError::into_inner);
        if start == 0 || pager.is_none() {
            *pager = Some(self.build());
        }
        pager.as_mut().map_or_else(|| Ok(Page::whole(Vec::new())), |pager| pager.page(start, PAGE_SIZE))
    }

    /// Uma grafia com 3 rádios pede 3, e não um pedaço inteiro; a contagem do
    /// diretório pode estar velha, então o pedido seguinte confere se há mais.
    fn build(&self) -> MergedPager {
        let source = |variant: &keytune_net::radio_languages::Variant| -> (Fetch, usize) {
            let wanted = usize::try_from(variant.stations).ok().filter(|count| *count > 0).unwrap_or(PAGE_SIZE);
            (radio_merge::language_source(&variant.name), wanted)
        };
        MergedPager::new(self.group.variants.iter().map(source).collect(), PAGE_SIZE)
    }
}

/// "cerca de 3 rádios" quando as grafias somadas contam duas vezes a rádio que aparece em mais de uma.
pub fn count_text(count: i64, estimate: bool) -> String {
    if count <= 0 {
        return String::new();
    }
    let text = if estimate {
        trn("cerca de {count} rádio", "cerca de {count} rádios", count)
    } else {
        trn("{count} rádio", "{count} rádios", count)
    };
    text.replace("{count}", &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use keytune_net::radio_languages::Variant;

    #[test]
    fn counts_are_written_for_the_list() {
        assert_eq!(count_text(0, false), "");
        assert_eq!(count_text(1, false), "1 rádio");
        assert_eq!(count_text(3, false), "3 rádios");
        assert_eq!(count_text(3, true), "cerca de 3 rádios");
    }

    #[test]
    fn a_language_with_several_spellings_is_an_estimate() {
        let variants =
            vec![Variant { name: "portuguese".into(), stations: 2 }, Variant { name: "português".into(), stations: 1 }];
        let group = LanguageGroup { key: "code:pt".into(), title: "Português".into(), variants };
        assert_eq!(Merged::new(group).count_text(), "cerca de 3 rádios");
    }
}
