//! Tocar um vídeo do YouTube que a pessoa achou numa janela do KeyTube.

use std::rc::Rc;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::playlist::build_title;

use crate::app::{App, Attempt};

/// O endereço é do mesmo vídeo que está tocando.
pub fn is_playing(app: &App, url: &str) -> bool {
    let state = app.state.borrow();
    let playing = state.playing().current_path().and_then(youtube_video_id);
    playing.zip(youtube_video_id(url)).is_some_and(|(playing, wanted)| playing == wanted)
}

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

#[cfg(test)]
mod tests {
    use keytune_core::bookmarks::youtube_video_id;

    #[test]
    fn the_same_video_in_other_addresses_is_the_same() {
        let long = youtube_video_id("https://www.youtube.com/watch?v=abcdefghijk");
        let music = youtube_video_id("https://music.youtube.com/watch?v=abcdefghijk&list=RDx");
        let short = youtube_video_id("https://youtu.be/abcdefghijk");
        assert!(long.is_some());
        assert_eq!(long, music);
        assert_eq!(long, short);
    }
}
