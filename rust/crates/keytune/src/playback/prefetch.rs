//! A busca antecipada do áudio do vídeo do YouTube que vem a seguir, assim que a faixa atual
//! toca: pular para ele ou passar por crossfade não espera a rede
//! (`_prefetch_upcoming_media_stream` do Python).

use std::rc::Rc;

use keytune_audio::Media;
use keytune_core::bookmarks::youtube_video_id;
use keytune_core::constants::REPEAT_ALL;
use keytune_core::playlist::Direction;
use keytune_net::yt_audio::{self, Prefetch};

use crate::app::App;

/// A mídia da passagem entre faixas: a que abre direto ou o áudio do YouTube já localizado.
/// `None` quando o endereço de um vídeo ainda precisa ser localizado.
pub(crate) fn media_for_transition(path: &str, preference: &str) -> Option<Media> {
    super::media_for(path).or_else(|| cached_media(path, preference))
}

fn cached_media(path: &str, preference: &str) -> Option<Media> {
    youtube_video_id(path)?;
    let stream = yt_audio::cached_stream(path, preference)?;
    // Uma transmissão ao vivo nunca fica guardada, mas a conferência é de graça.
    (!stream.live).then(|| Media { address: Some(stream.url), headers: stream.headers, ..Media::new(path) })
}

/// Só um vídeo do YouTube que não é o que já toca.
fn worth_prefetching(current: &str, next: &str) -> bool {
    next != current && youtube_video_id(next).is_some() && !crate::yt_resume::chapter_pending(next)
}

impl App {
    /// Chamado duas vezes por segundo: localiza, em segundo plano, o áudio do vídeo do
    /// YouTube que é o seguinte, para a passagem poder abri-lo sem esperar a rede.
    pub(super) fn prefetch_next_stream(self: &Rc<Self>) {
        let Some((next, youtubejs, preference, locale)) = self.upcoming_youtube_stream() else { return };
        // Uma busca por vídeo de cada vez, e uma que falhou só se repete depois de um minuto.
        let Some(prefetch) = Prefetch::begin(&next, &preference) else { return };
        let account = self.account();
        self.in_background(
            "youtube-adiantado",
            move || prefetch.run(&next, youtubejs, account.as_deref(), &preference, &locale),
            |_, found| {
                if let Err(error) = found {
                    log::warn!("Prefetch: could not locate the next YouTube audio: {error}");
                }
            },
        );
    }

    /// O vídeo seguinte, se vale localizá-lo agora, com o que a busca precisa.
    fn upcoming_youtube_stream(&self) -> Option<(String, bool, String, keytune_net::yt_request::Locale)> {
        let state = self.state.borrow();
        state.deck.as_ref()?;
        let player = state.player();
        if !player.playing || player.live || player.loading {
            return None;
        }
        let playlist = state.playing();
        let next = playlist.peek(Direction::Next, playlist.repeat_mode() == REPEAT_ALL)?;
        if !worth_prefetching(playlist.current_path()?, &next) {
            return None;
        }
        let settings = &state.settings;
        let preference = settings.text("youtube_audio_language").to_owned();
        let locale = crate::yt_details::locale(settings);
        Some((next, settings.bool("youtube_music_use_youtubejs"), preference, locale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &str = "https://www.youtube.com/watch?v=abcdefghijk";

    #[test]
    fn only_another_youtube_video_is_located_ahead() {
        assert!(worth_prefetching("C:/musicas/a.mp3", VIDEO));
        assert!(worth_prefetching("https://youtu.be/lmnopqrstuv", VIDEO));
        assert!(!worth_prefetching(VIDEO, VIDEO));
        assert!(!worth_prefetching(VIDEO, "C:/musicas/b.mp3"));
        assert!(!worth_prefetching(VIDEO, "http://radio.example/stream"));
    }

    #[test]
    fn a_video_that_is_not_located_yet_has_no_media_for_the_transition() {
        let link = "https://www.youtube.com/watch?v=semCacheAAA";
        assert!(media_for_transition(link, "").is_none());
        // O resto abre direto, como sempre.
        assert!(media_for_transition("C:/musicas/a.mp3", "").is_some());
    }

    #[test]
    fn a_located_video_opens_from_its_stream_address_with_its_headers() {
        let link = "https://www.youtube.com/watch?v=comCacheAAA";
        let stream = keytune_net::youtube::Stream {
            url: "https://rr1.googlevideo.com/videoplayback?id=1".to_owned(),
            title: "Faixa".to_owned(),
            headers: vec![("User-Agent".to_owned(), "KeyTune".to_owned())],
            live: false,
        };
        assert!(yt_audio::remember_stream(link, "", &stream));
        let media = media_for_transition(link, "").expect("o endereço está guardado");
        assert_eq!(media.path, link);
        assert_eq!(media.address.as_deref(), Some(stream.url.as_str()));
        assert_eq!(media.headers, stream.headers);
        assert!(!media.live);
        // Outra faixa de áudio pedida é outro endereço.
        assert!(media_for_transition(link, "pt").is_none());
        yt_audio::forget_stream(link, "");
        assert!(media_for_transition(link, "").is_none());
    }
}
