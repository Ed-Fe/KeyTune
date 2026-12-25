//! A busca antecipada do áudio do vídeo do YouTube que vem a seguir: o endereço dele tem de
//! estar localizado antes de a passagem entre as faixas começar, senão ela não acontece e o
//! vídeo só toca quando a anterior acaba (`_prefetch_upcoming_media_stream` do Python).

use std::rc::Rc;

use keytune_audio::Media;
use keytune_core::bookmarks::youtube_video_id;
use keytune_core::constants::{REPEAT_ALL, REPEAT_ONE, REPEAT_STOP};
use keytune_core::playlist::Direction;
use keytune_net::yt_audio::{self, Prefetch};

use super::crossfade::{crossfade_ms, is_audio_track};
use crate::app::{App, SleepTimer, State};

/// O endereço só é buscado quando faltam até tantos milissegundos para o fim da faixa que
/// toca: ele vale 5 minutos, e uma faixa mais curta que isso o busca assim que começa.
const PREFETCH_LEAD_MS: i64 = 120_000;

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

/// O que decide se vale localizar já o áudio da faixa seguinte.
pub(super) struct Ahead<'a> {
    /// Há uma passagem a esperar: crossfade ligado ou AutoDJ.
    pub transition: bool,
    /// A reprodução segue sozinha para a faixa seguinte.
    pub plays_on: bool,
    pub current: &'a str,
    pub next: &'a str,
    pub remaining_ms: i64,
}

/// Só o vídeo do YouTube que a passagem recebe depois de uma faixa de áudio, perto do fim dela.
pub(super) fn worth_prefetching(ahead: &Ahead) -> bool {
    ahead.transition
        && ahead.plays_on
        && ahead.remaining_ms <= PREFETCH_LEAD_MS
        && ahead.next != ahead.current
        && youtube_video_id(ahead.next).is_some()
        && !crate::yt_resume::chapter_pending(ahead.next)
        && is_audio_track(ahead.current)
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
        if !player.playing || player.live || player.loading || player.ab_loop.is_some() {
            return None;
        }
        let remaining_ms = player.duration_ms? - player.position_ms?;
        let playlist = state.playing();
        let mode = playlist.repeat_mode();
        let next = playlist.peek(Direction::Next, mode == REPEAT_ALL)?;
        let ahead = Ahead {
            transition: transition_expected(&state),
            plays_on: ![REPEAT_ONE, REPEAT_STOP].contains(&mode)
                && crate::autodj::autoplays(&state)
                && state.sleep_timer != Some(SleepTimer::EndOfTrack),
            current: playlist.current_path()?,
            next: &next,
            remaining_ms,
        };
        if !worth_prefetching(&ahead) {
            return None;
        }
        let settings = &state.settings;
        let preference = settings.text("youtube_audio_language").to_owned();
        let locale = crate::yt_details::locale(settings);
        Some((next, settings.bool("youtube_music_use_youtubejs"), preference, locale))
    }
}

/// A faixa seguinte deve entrar por uma passagem: o crossfade está ligado ou o AutoDJ mistura.
fn transition_expected(state: &State) -> bool {
    let playlist = state.playing();
    let duration = crossfade_ms(playlist.autodj.crossfade_seconds, state.settings.int("crossfade_seconds"));
    duration > 0
        || playlist.autodj.enabled.unwrap_or_else(|| state.settings.bool("autodj_enabled"))
        || crate::autodj::is_session(playlist)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &str = "https://www.youtube.com/watch?v=abcdefghijk";

    fn ahead() -> Ahead<'static> {
        Ahead { transition: true, plays_on: true, current: "C:/musicas/a.mp3", next: VIDEO, remaining_ms: 90_000 }
    }

    #[test]
    fn the_next_youtube_video_is_located_in_the_last_two_minutes_when_a_transition_is_expected() {
        assert!(worth_prefetching(&ahead()));
        assert!(worth_prefetching(&Ahead { remaining_ms: 120_000, ..ahead() }));
        assert!(!worth_prefetching(&Ahead { remaining_ms: 120_001, ..ahead() }), "cedo demais");
        // Do YouTube para o YouTube também vale.
        let other = "https://youtu.be/lmnopqrstuv";
        assert!(worth_prefetching(&Ahead { current: other, next: VIDEO, ..ahead() }));
    }

    #[test]
    fn nothing_is_located_when_the_next_one_will_not_follow_by_a_transition() {
        assert!(!worth_prefetching(&Ahead { transition: false, ..ahead() }));
        assert!(!worth_prefetching(&Ahead { plays_on: false, ..ahead() }));
        assert!(!worth_prefetching(&Ahead { next: VIDEO, current: VIDEO, ..ahead() }));
        // Só o vídeo do YouTube precisa disto: o resto abre pelo próprio endereço.
        assert!(!worth_prefetching(&Ahead { next: "C:/musicas/b.mp3", ..ahead() }));
        assert!(!worth_prefetching(&Ahead { next: "http://radio.example/stream", ..ahead() }));
        // Um vídeo de arquivo na frente não passa por passagem.
        assert!(!worth_prefetching(&Ahead { current: "C:/videos/a.mp4", ..ahead() }));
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
