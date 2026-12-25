//! O país mudou nas preferências: o início das rádios e o dos podcasts acompanham
//! (`_apply_radio_region_change` e `_handle_podcast_preferences_change` do Python).

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::settings::Settings;

use super::{Kind, Screen, regions};
use crate::app::App;

/// O país dos podcasts: o escolhido, se o diretório o conhece; senão, o das rádios.
pub(crate) fn podcast_code(podcast: &str, radio: &str, known: &[(String, String)]) -> String {
    if known.iter().any(|(code, _)| code == podcast) { podcast.to_owned() } else { radio.to_owned() }
}

/// Onde a busca de rádios pode procurar: o mundo todo e, havendo país, o país.
pub(crate) fn radio_scopes(country: &(String, String)) -> Vec<String> {
    let mut scopes = vec![tr("Todo o mundo")];
    if !country.0.is_empty() {
        scopes.push(country.1.clone());
    }
    scopes
}

impl App {
    /// Depois de salvar as preferências: se o país das rádios ou o dos podcasts mudou, as abas
    /// abertas acompanham.
    pub fn follow_region_preferences(self: &Rc<Self>, previous: &Settings) {
        let now = self.state.borrow().settings.clone();
        let known = regions();
        let podcast = |settings: &Settings| {
            podcast_code(settings.text("podcast_country_code"), settings.text("radio_country_code"), &known)
        };
        let radio = now.text("radio_country_code") != previous.text("radio_country_code");
        let podcasts = podcast(&now) != podcast(previous);
        if radio || podcasts {
            self.apply_region_change(radio, podcasts);
        }
    }

    /// Põe as abas abertas de acordo com o país que as preferências agora dizem.
    pub fn apply_region_change(self: &Rc<Self>, radio: bool, podcasts: bool) {
        let screens: Vec<Rc<Screen>> = self.state.borrow().tabs.iter().filter_map(|tab| tab.screen.clone()).collect();
        for screen in screens {
            match screen.kind {
                Kind::Radio if radio => self.follow_radio_region(&screen),
                Kind::Podcasts if podcasts => self.follow_podcast_region(&screen),
                _ => {}
            }
        }
    }

    /// O nome do país nas opções de busca e o início da aba mudam; o resto da pilha fica.
    fn follow_radio_region(self: &Rc<Self>, screen: &Rc<Screen>) {
        if let Some(scope) = screen.scope {
            let chosen = scope.get_selection().and_then(|index| usize::try_from(index).ok());
            let scopes = radio_scopes(&self.region());
            scope.clear();
            scopes.iter().for_each(|name| scope.append(name));
            let kept = chosen.filter(|index| *index < scopes.len()).unwrap_or(0);
            scope.set_selection(kept as u32);
        }
        self.refresh_local(screen);
    }

    /// A pilha volta ao início, que já traz o país novo; um pedido em andamento é dado por perdido.
    fn follow_podcast_region(self: &Rc<Self>, screen: &Rc<Screen>) {
        screen.levels.borrow_mut().truncate(1);
        screen.ticket.set(screen.ticket.get() + 1);
        screen.loading.set(false);
        self.refresh_local(screen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn podcasts_follow_the_radio_country_when_theirs_is_unknown() {
        let known = vec![("br".to_owned(), "Brasil".to_owned()), ("us".to_owned(), "Estados Unidos".to_owned())];
        assert_eq!(podcast_code("us", "br", &known), "us");
        assert_eq!(podcast_code("", "br", &known), "br");
        assert_eq!(podcast_code("zz", "pt", &known), "pt");
        assert_eq!(podcast_code("", "", &known), "");
    }

    #[test]
    fn the_radio_search_offers_the_country_only_when_there_is_one() {
        assert_eq!(radio_scopes(&(String::new(), String::new())), ["Todo o mundo"]);
        assert_eq!(radio_scopes(&("BR".into(), "Brasil".into())), ["Todo o mundo", "Brasil"]);
    }
}
