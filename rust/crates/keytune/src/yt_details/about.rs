//! A página "Sobre" de um canal, numa caixa de leitura.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_net::yt_channel::{self, About};

use super::{access, fail, is_latest, new_request, reading};
use crate::app::{App, Notice};

/// Os dados do canal `channel_id`, que no momento aparece como `channel`.
pub fn open(app: &Rc<App>, channel_id: &str, channel: &str) {
    if channel_id.trim().is_empty() {
        app.announce(tr("Não foi possível carregar os dados do canal agora."), Notice::Errors);
        return;
    }
    let request = new_request();
    app.announce(tr("Carregando os dados do canal."), Notice::Progress);
    let (id, name, access) = (channel_id.to_owned(), channel.to_owned(), access(app));
    let work_id = id.clone();
    app.in_background(
        "yt-channel",
        move || yt_channel::about(&work_id, &access),
        move |app, found| {
            if !is_latest(request) {
                return;
            }
            match found {
                Ok(about) => present(app, &about, &id, &name),
                Err(detail) => {
                    fail(app, &app.ui.frame, &tr("Não foi possível carregar os dados do canal agora."), &detail)
                }
            }
        },
    );
}

fn present(app: &Rc<App>, about: &About, channel_id: &str, channel: &str) {
    let posts = tr("Posts");
    let chosen = reading::read(
        &app.ui.frame,
        &about.window_title(channel),
        &tr("Sobre o canal"),
        &about.reading_text(),
        std::slice::from_ref(&posts),
    );
    // A caixa já fechou: só agora a ação segue.
    if chosen.is_some() {
        let name = if channel.trim().is_empty() { about.title.as_str() } else { channel };
        crate::online::yt_levels::open_posts(app, channel_id, name);
    }
}
