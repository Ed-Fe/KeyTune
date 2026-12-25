//! Tocar um vídeo do YouTube que a pessoa achou numa janela do KeyTube.

use std::rc::Rc;

use keytune_core::playlist::build_title;

use crate::app::{App, Attempt};

/// Põe o vídeo no fim da playlist à vista e toca a partir de `start_ms`, dizendo `announcement`.
pub fn open_video(app: &Rc<App>, url: &str, title: &str, start_ms: i64, announcement: String) {
    let url = url.trim();
    let tab = app.playlist_tab();
    {
        let mut state = app.state.borrow_mut();
        let Some(entry) = state.tabs.get_mut(tab) else { return };
        let playlist = &mut entry.playlist;
        let was_empty = playlist.is_empty();
        let label = Some(title.trim().to_owned()).filter(|label| !label.is_empty());
        playlist.append([(url.to_owned(), label)]);
        if was_empty {
            playlist.title = build_title(playlist.labels());
        }
        let Some(index) = playlist.index_of(url) else { return };
        playlist.select(index);
    }
    app.refresh_tab_title(tab);
    app.refresh_list(tab);
    app.play_current(tab, start_ms, false, Attempt { announcement: Some(announcement), ..Attempt::default() });
}
