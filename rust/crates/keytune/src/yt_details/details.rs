//! Os detalhes de um vídeo: título, canal, números e descrição, numa caixa de leitura.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_net::yt_details::{self, Details};

use super::{access, fail, is_latest, new_request, reading, window};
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
    app.in_background(
        "yt-details",
        move || yt_details::fetch(&url, &access),
        move |app, found| {
            if !is_latest(request) {
                return;
            }
            match found {
                Ok(details) => present(app, &details),
                Err(detail) => fail(app, &app.ui.frame, &tr("Não foi possível carregar os detalhes agora."), &detail),
            }
        },
    );
}

/// O que a caixa de detalhes leva a fazer depois de fechada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    About,
    Posts,
}

/// Os botões da caixa: sobre o canal e os posts dele, quando o canal é conhecido.
fn actions(details: &Details) -> Vec<(String, Next)> {
    if details.channel_id.is_empty() {
        return Vec::new();
    }
    vec![(tr("Sobre o canal"), Next::About), (tr("Posts"), Next::Posts)]
}

fn present(app: &Rc<App>, details: &Details) {
    let actions = actions(details);
    let labels: Vec<String> = actions.iter().map(|(label, _)| label.clone()).collect();
    let chosen =
        reading::read(&app.ui.frame, &details.window_title(), &tr("Detalhes"), &details.reading_text(), &labels);
    // A caixa já fechou: só agora a ação segue.
    match chosen.and_then(|index| actions.get(index)) {
        Some((_, Next::About)) => super::about::open(app, &details.channel_id, &details.channel),
        Some((_, Next::Posts)) => window::open_posts(app, &details.channel_id, &details.channel),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channel_buttons_need_a_known_channel() {
        let mut details = Details::default();
        assert!(actions(&details).is_empty());
        details.channel_id = "UC123".into();
        let next: Vec<Next> = actions(&details).into_iter().map(|(_, next)| next).collect();
        assert_eq!(next, [Next::About, Next::Posts]);
    }
}
