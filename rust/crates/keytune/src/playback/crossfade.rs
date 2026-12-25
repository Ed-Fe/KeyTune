//! A passagem entre faixas: até quando esperar a seguinte abrir e a abertura dela
//! antes da hora. Igual a `frames/playback/crossfade.py` e `preload.py`.

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use keytune_core::constants::{MAX_CROSSFADE_SECONDS, REPEAT_ALL, REPEAT_ONE, REPEAT_STOP};
use keytune_core::playlist::Direction;
use keytune_net::{podcasts, radio};

use super::{CROSSFADE_HEADROOM_MS, media_for};
use crate::app::{App, Attempt, SleepTimer, State};

/// Quanto se espera a faixa seguinte abrir antes de tocá-la sem passagem.
const PENDING_TIMEOUT: Duration = Duration::from_secs(5);
/// No YouTube Music abrir demora mais; ainda mais se a faixa que sai já acabou.
const YOUTUBE_MUSIC_TIMEOUT: Duration = Duration::from_secs(15);
const YOUTUBE_MUSIC_ENDED_TIMEOUT: Duration = Duration::from_secs(20);
/// A seguinte só é aberta antes da hora quando faltam até tantos milissegundos para o fim.
const PRELOAD_LEAD_MS: i64 = 60_000;
/// Folga mínima entre a abertura da seguinte e o começo da passagem.
const PRELOAD_MARGIN_MS: i64 = 2_000;

/// A duração da passagem em milissegundos: a da playlist, ou a das preferências, de
/// zero ao máximo.
pub(super) fn crossfade_ms(own: Option<i64>, preferred: i64) -> i64 {
    own.unwrap_or(preferred).clamp(0, MAX_CROSSFADE_SECONDS) * 1000
}

/// O endereço é do YouTube ou do YouTube Music.
fn is_youtube_music(path: &str) -> bool {
    let path = path.trim();
    if path.get(..10).is_some_and(|start| start.eq_ignore_ascii_case("ytmusic://")) {
        return true;
    }
    let Some((_, rest)) = path.split_once("://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default().to_lowercase();
    ["music.youtube.com", "www.youtube.com", "youtube.com", "m.youtube.com", "youtu.be"].contains(&host.as_str())
}

/// Até quando esperar a faixa da passagem abrir, para a mídia dada.
pub(super) fn pending_timeout(path: &str, outgoing_ended: bool) -> Duration {
    match (is_youtube_music(path), outgoing_ended) {
        (false, _) => PENDING_TIMEOUT,
        (true, false) => YOUTUBE_MUSIC_TIMEOUT,
        (true, true) => YOUTUBE_MUSIC_ENDED_TIMEOUT,
    }
}

/// A mídia é só áudio: vídeo não passa por passagem.
pub(super) fn is_audio_track(path: &str) -> bool {
    if path.contains(radio::MARK) {
        return true;
    }
    if let Some(at) = path.find(podcasts::MARK) {
        let address = path[..at].split(['?', '#']).next().unwrap_or_default();
        let extension = Path::new(address).extension().and_then(|extension| extension.to_str());
        // Sem como saber, vale áudio: é o que quase todo podcast é.
        return extension.is_none_or(|extension| keytune_core::media::is_audio(&format!("a.{extension}")));
    }
    keytune_core::media::is_audio(path)
}

/// Já é hora de abrir a seguinte: perto do fim, mas com folga antes de a passagem começar.
pub(super) fn preload_window_is_open(remaining_ms: i64, crossfade_ms: i64) -> bool {
    remaining_ms > crossfade_ms + CROSSFADE_HEADROOM_MS + PRELOAD_MARGIN_MS && remaining_ms <= PRELOAD_LEAD_MS
}

/// O que decide se a faixa seguinte vale abrir antes da hora.
pub(super) struct Outlook<'a> {
    pub crossfade_ms: i64,
    /// O AutoDJ (ligado ou numa sessão) mistura as faixas por conta própria.
    pub autodj: bool,
    pub is_folder_tab: bool,
    pub repeat_mode: &'a str,
    pub autoplays: bool,
    pub sleeps_at_end: bool,
    pub current: &'a str,
    pub next: &'a str,
}

/// Só a passagem comum entre duas faixas de áudio diferentes, e só se a reprodução segue sozinha.
pub(super) fn worth_preloading(outlook: &Outlook) -> bool {
    outlook.crossfade_ms > 0
        && !outlook.autodj
        && !outlook.is_folder_tab
        && ![REPEAT_ONE, REPEAT_STOP].contains(&outlook.repeat_mode)
        && outlook.autoplays
        && !outlook.sleeps_at_end
        && outlook.next != outlook.current
        && is_audio_track(outlook.current)
        && is_audio_track(outlook.next)
}

/// A faixa seguinte que vale abrir antes da hora, e de que aba ela é.
fn preload_target(state: &State) -> Option<(String, usize)> {
    let deck = state.deck.as_ref()?;
    if deck.is_transitioning() || deck.is_mixing() {
        return None;
    }
    let playlist = state.playing();
    let player = state.player();
    if !player.playing || player.live || player.loading || player.ab_loop.is_some() {
        return None;
    }
    let current = playlist.current_path()?;
    let mode = playlist.repeat_mode();
    let next = playlist.peek(Direction::Next, mode == REPEAT_ALL)?;
    let outlook = Outlook {
        crossfade_ms: crossfade_ms(playlist.autodj.crossfade_seconds, state.settings.int("crossfade_seconds")),
        autodj: playlist.autodj.enabled.unwrap_or_else(|| state.settings.bool("autodj_enabled"))
            || crate::autodj::is_session(playlist),
        is_folder_tab: playlist.is_folder_tab(),
        repeat_mode: mode,
        autoplays: crate::autodj::autoplays(state),
        sleeps_at_end: state.sleep_timer == Some(SleepTimer::EndOfTrack),
        current,
        next: &next,
    };
    // O endereço de um vídeo ainda teria de ser localizado.
    (worth_preloading(&outlook) && media_for(&next).is_some()).then(|| (next, state.playing_tab))
}

impl App {
    /// Chamado duas vezes por segundo: desiste da faixa seguinte que demora a abrir.
    pub(super) fn check_pending_crossfade(self: &Rc<Self>) {
        let late = {
            let state = self.state.borrow();
            let Some(deck) = &state.deck else { return };
            let Some(age) = deck.pending_age().filter(|_| deck.pending_is_opening()) else { return };
            let path = state.playing().current_path().unwrap_or_default();
            age > pending_timeout(path, state.player().ended)
        };
        if late {
            log::warn!("Crossfade: the next track did not open in time; playing it without a transition.");
            self.fall_back_to_regular_playback();
        }
    }

    /// A passagem não saiu: a faixa seguinte toca do começo, como se não houvesse passagem.
    fn fall_back_to_regular_playback(self: &Rc<Self>) {
        let (tab, attempt, has_track) = {
            let mut state = self.state.borrow_mut();
            if let Some(deck) = &mut state.deck {
                deck.cancel_pending();
            }
            let attempt = std::mem::take(&mut state.attempt);
            (state.playing_tab, attempt, state.playing().current_path().is_some())
        };
        if has_track {
            self.play_current(tab, 0, false, Attempt { automatic: false, ..attempt });
        } else if let Some(before) = attempt.before {
            self.state.borrow_mut().playing_mut().restore(before);
        }
    }

    /// Chamado duas vezes por segundo: abre a faixa seguinte perto do fim da atual, e larga
    /// a que deixou de ser a seguinte.
    pub(super) fn check_preload(&self) {
        let mut state = self.state.borrow_mut();
        let target = preload_target(&state);
        let current = state.playing().current_path().unwrap_or_default().to_owned();
        let has_media = state.player().path.is_some();
        let player = state.player();
        let remaining = player.duration_ms.zip(player.position_ms).map(|(total, position)| total - position);
        let duration = crossfade_ms(state.playing().autodj.crossfade_seconds, state.settings.int("crossfade_seconds"));
        let Some(deck) = &mut state.deck else { return };
        if let Some((path, owner)) = deck.preload_target().map(|(path, owner)| (path.to_owned(), owner)) {
            let unchanged = target.as_ref().is_some_and(|(next, tab)| *next == path && *tab == owner);
            if !has_media || !unchanged {
                deck.discard_preload();
            } else if deck.expire_preload(&current) {
                log::warn!("Preload: the next track did not open in time.");
            }
            return;
        }
        let Some((next, tab)) = target else { return };
        if !remaining.is_some_and(|remaining| preload_window_is_open(remaining, duration))
            || deck.preload_is_blocked(&current, &next)
            || crate::tags::being_written(&next)
        {
            return;
        }
        if let Some(media) = media_for(&next) {
            deck.preload(media, tab);
        }
    }

    /// A faixa que esperava no player livre abriu.
    pub(super) fn preload_opened(&self, load: u64) {
        if let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.note_preload_loaded(load);
        }
    }

    /// A faixa que esperava no player livre não abriu: segue sem ela, sem avisar.
    pub(super) fn preload_failed(&self, load: u64) {
        let mut state = self.state.borrow_mut();
        let current = state.playing().current_path().unwrap_or_default().to_owned();
        if let Some(deck) = &mut state.deck
            && deck.note_preload_failed(load, &current)
        {
            log::warn!("Preload: the MPV could not open the next track.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outlook<'a>() -> Outlook<'a> {
        Outlook {
            crossfade_ms: 4000,
            autodj: false,
            is_folder_tab: false,
            repeat_mode: "off",
            autoplays: true,
            sleeps_at_end: false,
            current: "a.mp3",
            next: "b.mp3",
        }
    }

    #[test]
    fn the_crossfade_is_clamped_like_the_preferences_are() {
        assert_eq!(crossfade_ms(None, 4), 4000);
        assert_eq!(crossfade_ms(Some(0), 4), 0, "a playlist pode desligar a passagem");
        assert_eq!(crossfade_ms(Some(-3), 4), 0);
        assert_eq!(crossfade_ms(None, 99), MAX_CROSSFADE_SECONDS * 1000);
        assert_eq!(crossfade_ms(Some(500), 4), MAX_CROSSFADE_SECONDS * 1000);
    }

    #[test]
    fn a_track_gets_five_seconds_to_open_and_youtube_music_more() {
        assert_eq!(pending_timeout("C:/musicas/a.mp3", false), Duration::from_secs(5));
        assert_eq!(pending_timeout("C:/musicas/a.mp3", true), Duration::from_secs(5));
        assert_eq!(pending_timeout("https://music.youtube.com/watch?v=abc", false), Duration::from_secs(15));
        assert_eq!(pending_timeout("https://music.youtube.com/watch?v=abc", true), Duration::from_secs(20));
        assert_eq!(pending_timeout("ytmusic://playlist/PL1", false), Duration::from_secs(15));
        assert_eq!(pending_timeout("YTMUSIC://playlist/PL1", true), Duration::from_secs(20));
        assert_eq!(pending_timeout("https://youtu.be/abc", false), Duration::from_secs(15));
        assert_eq!(pending_timeout("https://example.com/a.mp3", false), Duration::from_secs(5));
    }

    #[test]
    fn only_audio_goes_through_a_crossfade() {
        assert!(is_audio_track("C:/musicas/a.mp3"));
        assert!(!is_audio_track("C:/videos/a.mp4"));
        assert!(is_audio_track(&format!("http://radio.example/stream{}Radio", radio::MARK)));
        assert!(is_audio_track(&format!("http://pod.example/ep1.mp3{}x", podcasts::MARK)));
        assert!(!is_audio_track(&format!("http://pod.example/ep1.mp4{}x", podcasts::MARK)));
        assert!(is_audio_track(&format!("http://pod.example/feed/ep1{}x", podcasts::MARK)), "sem extensão vale áudio");
    }

    #[test]
    fn the_preload_window_opens_a_minute_before_the_end_and_closes_before_the_crossfade() {
        // Crossfade de 4 s: janela de 4 s + 1,5 s de folga, e 2 s de margem.
        assert!(!preload_window_is_open(120_000, 4000), "cedo demais");
        assert!(!preload_window_is_open(60_001, 4000));
        assert!(preload_window_is_open(60_000, 4000));
        assert!(preload_window_is_open(7_600, 4000));
        assert!(!preload_window_is_open(7_500, 4000), "não dá tempo de abrir");
        assert!(!preload_window_is_open(3_000, 4000));
    }

    #[test]
    fn a_plain_crossfade_between_two_audio_tracks_is_worth_preloading() {
        assert!(worth_preloading(&outlook()));
        assert!(worth_preloading(&Outlook { repeat_mode: REPEAT_ALL, ..outlook() }));
    }

    #[test]
    fn nothing_is_preloaded_when_the_next_track_will_not_follow_by_crossfade() {
        assert!(!worth_preloading(&Outlook { crossfade_ms: 0, ..outlook() }));
        assert!(!worth_preloading(&Outlook { autodj: true, ..outlook() }));
        assert!(!worth_preloading(&Outlook { is_folder_tab: true, ..outlook() }));
        assert!(!worth_preloading(&Outlook { repeat_mode: REPEAT_ONE, ..outlook() }));
        assert!(!worth_preloading(&Outlook { repeat_mode: REPEAT_STOP, ..outlook() }));
        assert!(!worth_preloading(&Outlook { autoplays: false, ..outlook() }));
        assert!(!worth_preloading(&Outlook { sleeps_at_end: true, ..outlook() }));
        assert!(!worth_preloading(&Outlook { next: "a.mp3", ..outlook() }));
        assert!(!worth_preloading(&Outlook { next: "clipe.mp4", ..outlook() }));
        assert!(!worth_preloading(&Outlook { current: "clipe.mp4", ..outlook() }));
    }
}
