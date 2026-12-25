//! Os capítulos de um vídeo do YouTube: a lista, e ir direto ao escolhido.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::yt_chapters::{self, Chapter};
use keytune_net::yt_request::clock;

use super::{access, fail, is_latest, new_request, playing};
use crate::app::{App, Notice};
use crate::dialogs;

/// Ctrl+Alt+P num vídeo do YouTube cujo player não traz capítulos. `false` se não é o caso.
pub fn choose_chapter(app: &Rc<App>) -> bool {
    // Com capítulos do arquivo, ou já trazidos do YouTube, a lista de sempre os mostra.
    if !crate::yt_playing_chapters::chapters_for(&app.state.borrow().player()).is_empty() {
        return false;
    }
    match super::current_media(app) {
        Some(media) => {
            open(app, &media.url, &media.title);
            true
        }
        None => false,
    }
}

/// A linha de um capítulo: o nome e o tempo em que começa.
fn row(chapter: &Chapter) -> String {
    format!("{} — {}", chapter.title, clock(chapter.start_seconds))
}

/// Em que capítulo a pessoa está, dado o ponto em que o vídeo toca.
fn chapter_at(chapters: &[Chapter], position_seconds: i64) -> usize {
    chapters.iter().rposition(|chapter| chapter.start_seconds <= position_seconds).unwrap_or(0)
}

fn view_title(title: &str) -> String {
    match title.trim() {
        "" => tr("Capítulos"),
        title => tr!("Capítulos de {title}", title = title),
    }
}

/// Os capítulos do vídeo em `media_url`, de nome `title`.
pub fn open(app: &Rc<App>, media_url: &str, title: &str) {
    let request = new_request();
    app.announce(tr("Carregando os capítulos."), Notice::Progress);
    let (url, title, access) = (media_url.to_owned(), title.to_owned(), access(app));
    let work_url = url.clone();
    app.in_background(
        "yt-chapters",
        move || yt_chapters::fetch(&work_url, &access),
        move |app, found| {
            if !is_latest(request) {
                return;
            }
            match found {
                Ok(chapters) if chapters.is_empty() => {
                    app.announce(tr("Este vídeo não tem capítulos."), Notice::Errors)
                }
                Ok(chapters) => choose(app, &url, &title, &chapters),
                Err(detail) => fail(app, &app.ui.frame, &tr("Não foi possível carregar os capítulos agora."), &detail),
            }
        },
    );
}

fn choose(app: &Rc<App>, url: &str, title: &str, chapters: &[Chapter]) {
    let rows: Vec<String> = chapters.iter().map(row).collect();
    let playing_now = playing::is_playing(app, url);
    let position = if playing_now { app.state.borrow().player().position_ms.unwrap_or(0) / 1000 } else { 0 };
    let current = chapter_at(chapters, position);
    let view = view_title(title);
    let Some(index) = dialogs::choose(&app.ui.frame, &view, &tr("&Capítulos:"), &rows, current) else { return };
    let chapter = &chapters[index];
    // A janela já fechou: agora o vídeo vai ao capítulo, ou começa nele.
    if playing::is_playing(app, url) {
        app.seek_to(chapter.start_seconds * 1000);
        app.announce(chapter.title.clone(), Notice::Navigation);
    } else {
        let announcement = tr!("Tocando {name}.", name = title);
        playing::open_video(app, url, title, chapter.start_seconds * 1000, announcement);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapters() -> Vec<Chapter> {
        [(0, "Abertura"), (65, "Primeira parte"), (3725, "Fim")]
            .map(|(start_seconds, title)| Chapter { title: title.into(), start_seconds })
            .to_vec()
    }

    #[test]
    fn rows_show_the_name_and_the_start() {
        let rows: Vec<String> = chapters().iter().map(row).collect();
        assert_eq!(rows, ["Abertura — 0:00", "Primeira parte — 1:05", "Fim — 1:02:05"]);
    }

    #[test]
    fn the_current_chapter_is_the_last_one_that_started() {
        let chapters = chapters();
        assert_eq!(chapter_at(&chapters, 0), 0);
        assert_eq!(chapter_at(&chapters, 64), 0);
        assert_eq!(chapter_at(&chapters, 65), 1);
        assert_eq!(chapter_at(&chapters, 99999), 2);
    }

    #[test]
    fn the_title_names_the_video() {
        assert_eq!(view_title(""), "Capítulos");
        assert_eq!(view_title("Aula 1"), "Capítulos de Aula 1");
    }
}
