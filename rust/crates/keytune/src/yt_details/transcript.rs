//! A transcrição de um vídeo: a legenda inteira, com o tempo de cada fala.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_net::yt_transcript;

use super::{access, fail, is_latest, new_request, reading};
use crate::app::{App, Notice};

/// A transcrição da mídia que toca.
pub fn show_current(app: &Rc<App>) {
    match super::current_media(app) {
        Some(media) => open(app, &media.url, &media.title),
        None => app.announce(tr("A mídia atual não é do YouTube: não há transcrição para mostrar."), Notice::Errors),
    }
}

/// A transcrição do vídeo em `media_url`, de nome `title`.
pub fn open(app: &Rc<App>, media_url: &str, title: &str) {
    let request = new_request();
    app.announce(tr("Carregando a transcrição."), Notice::Progress);
    let (url, title) = (media_url.to_owned(), title.to_owned());
    let language = access(app).locale.language;
    app.in_background(
        "yt-transcript",
        move || yt_transcript::fetch(&url, &language),
        move |app, found| {
            if !is_latest(request) {
                return;
            }
            match found {
                Ok(transcript) => {
                    let window_title = yt_transcript::window_title(&title);
                    reading::read(&app.ui.frame, &window_title, &tr("Transcrição"), &transcript.reading_text(), &[]);
                }
                Err(detail) => fail(app, &app.ui.frame, &tr("Não foi possível carregar a transcrição agora."), &detail),
            }
        },
    );
}
