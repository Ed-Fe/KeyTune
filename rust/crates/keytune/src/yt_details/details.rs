//! Os detalhes de um vídeo: título, canal, números e descrição, numa caixa de leitura.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_net::yt_details::{self, Details};

use super::owner::{self, Owner};
use super::{access, fail, is_latest, new_request, reading};
use crate::app::{App, Notice};

/// Ctrl+Shift+I: os detalhes da mídia que toca.
pub fn show_current(app: &Rc<App>) {
    match super::current_media(app) {
        Some(media) => open(app, &media.url, &media.title),
        None => app.announce(tr("A mídia atual não é do YouTube: não há detalhes para mostrar."), Notice::Errors),
    }
}

/// Os detalhes do vídeo em `media_url`.
pub fn open(app: &Rc<App>, media_url: &str, _title: &str) {
    let request = new_request();
    app.announce(tr("Carregando os detalhes."), Notice::Progress);
    let (url, access) = (media_url.to_owned(), access(app));
    let shown = url.clone();
    app.in_background(
        "yt-details",
        move || yt_details::fetch(&url, &access),
        move |app, found| {
            if !is_latest(request) {
                return;
            }
            match found {
                Ok(details) => present(app, &shown, &details),
                Err(detail) => fail(app, &app.ui.frame, &tr("Não foi possível carregar os detalhes agora."), &detail),
            }
        },
    );
}

/// O único botão da caixa: ir para o canal (ou o artista) de quem publicou, quando o YouTube diz qual é.
fn owner_of(media_url: &str, details: &Details) -> Option<Owner> {
    Owner::from_details(media_url, &details.channel_id, &details.channel)
}

fn present(app: &Rc<App>, media_url: &str, details: &Details) {
    let owner = owner_of(media_url, details);
    let labels: Vec<String> = owner.iter().map(Owner::button_text).collect();
    let chosen =
        reading::read(&app.ui.frame, &details.window_title(), &tr("Detalhes"), &details.reading_text(), &labels);
    // A caixa já fechou: só agora a ação segue.
    if let (Some(_), Some(owner)) = (chosen, owner) {
        owner::open(app, &owner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_only_button_needs_a_known_channel() {
        let mut details = Details::default();
        let url = "https://www.youtube.com/watch?v=abcdefghijk";
        assert!(owner_of(url, &details).is_none());
        details.channel_id = "UC123".into();
        details.channel = "Ana".into();
        assert_eq!(owner_of(url, &details).map(|owner| owner.button_text()).as_deref(), Some("Ir para o &canal"));
    }
}
