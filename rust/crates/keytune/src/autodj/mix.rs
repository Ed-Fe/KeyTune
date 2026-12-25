//! A passagem entre duas faixas pelo AutoDJ: quando ela começa, como o volume
//! corre e o efeito de DJ (`frames/playback/crossfade.py`).
//!
//! O player já sabe misturar (veja `keytune_audio::Mix`); aqui se decide o que
//! misturar e quando pedir. A faixa que entra é aberta antes, parada e muda, e a
//! passagem só começa quando a que sai chega ao ponto marcado no plano.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use keytune_audio::{Event, Media, Mix, MixFilters, MixLevels, Player, PlayerOptions};
use keytune_autodj::mixing::{
    incoming_gain_at, mix_duration_ms, mix_filter_gains, mix_values, neutral_mix_filters, uses_mix_equalizer,
};
use keytune_autodj::{AudioAnalysis, Profile, TransitionPlan, effects};
use keytune_core::bookmarks::youtube_video_id;
use keytune_core::constants::{REPEAT_ALL, REPEAT_ONE, REPEAT_STOP};
use keytune_core::playlist::Direction;
use keytune_core::sound::MIX_LABEL;
use wxdragon::prelude::*;

use super::jobs;
use super::settings::{self, Effective};
use super::state::{self, Mixing, Ready};
use crate::app::{App, Attempt, SleepTimer, State, current};

/// Quanto antes do ponto marcado a faixa seguinte começa a abrir.
pub(super) const LEAD_MS: i64 = 1200;
/// O mesmo para um vídeo do YouTube, que demora mais a abrir (`_autodj_preload_lead_ms`).
const YOUTUBE_LEAD_MS: i64 = 3000;

/// Quanto antes do ponto marcado `next` começa a abrir.
pub(super) fn lead_ms(next: &str) -> i64 {
    if keytune_core::bookmarks::youtube_video_id(next).is_some() { YOUTUBE_LEAD_MS } else { LEAD_MS }
}
/// De quanto em quanto tempo se confere se a passagem já pode começar.
const WATCH_MS: i32 = 20;
/// O efeito de DJ não passa disto.
const EFFECT_LIMIT: Duration = Duration::from_secs(10);

/// Onde a passagem acontece nas duas faixas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: i64,
    pub end: i64,
    pub incoming_start: i64,
    pub tempo_ratio: f64,
}

/// O trecho da faixa que sai e a duração da mistura. `None` se o plano não diz quanto dura.
///
/// Num plano sem batidas compatíveis a passagem é um crossfade comum no fim da faixa.
pub fn span_for(plan: &TransitionPlan, outgoing_bpm: f64, total_ms: i64) -> Option<(Span, i64)> {
    let window = plan.outgoing_start_ms.zip(plan.outgoing_end_ms);
    let duration = mix_duration_ms(window, plan.beat_count, outgoing_bpm);
    if duration <= 0 {
        return None;
    }
    let beat_aligned = plan.outgoing_start_ms.zip(plan.outgoing_end_ms).filter(|_| !plan.fallback_crossfade);
    let span = match beat_aligned {
        Some((start, end)) => {
            Span { start, end, incoming_start: plan.incoming_start_ms.unwrap_or(0), tempo_ratio: plan.tempo_ratio }
        }
        None => Span { start: (total_ms - duration).max(0), end: total_ms, incoming_start: 0, tempo_ratio: 1.0 },
    };
    Some((span, duration))
}

/// A faixa seguinte já pode começar a abrir, `lead_ms` antes do ponto marcado.
pub fn is_due(position_ms: i64, span: &Span, lead_ms: i64) -> bool {
    position_ms >= (span.start - lead_ms).max(0)
}

/// Num pulo manual a passagem começa na primeira batida da faixa que sai depois de
/// agora, ou já, se não há mais batidas.
pub fn manual_span(
    plan: &TransitionPlan,
    outgoing: &AudioAnalysis,
    position_ms: i64,
    total_ms: i64,
) -> Option<(Span, i64)> {
    if position_ms < 0 || total_ms <= position_ms {
        return None;
    }
    let window = plan.outgoing_start_ms.zip(plan.outgoing_end_ms);
    let duration = mix_duration_ms(window, plan.beat_count, outgoing.bpm);
    if duration <= 0 {
        return None;
    }
    let start =
        outgoing.beats_ms.iter().copied().find(|beat| position_ms <= *beat && *beat < total_ms).unwrap_or(position_ms);
    let end = total_ms.min(start + duration);
    if end <= start {
        return None;
    }
    let ratio = if plan.fallback_crossfade { 1.0 } else { plan.tempo_ratio };
    Some((Span { start, end, incoming_start: plan.incoming_start_ms.unwrap_or(0), tempo_ratio: ratio }, duration))
}

/// A mistura para o player: os volumes de cada perfil, que somam potência constante.
///
/// `neutral` desliga o ajuste de volume da faixa que entra (a normalização já iguala as
/// faixas); `replaygain` o desliga só nas faixas que têm ReplayGain gravado.
pub fn build_mix(span: &Span, plan: &TransitionPlan, profile: Profile, neutral: bool, replaygain: bool) -> Mix {
    let gain_db = if neutral { 0.0 } else { plan.incoming_gain_db };
    // Só o perfil que corta graves ou médios move filtros durante a mistura.
    let equalizer = uses_mix_equalizer(profile);
    Mix {
        outgoing_start_ms: span.start,
        outgoing_end_ms: span.end,
        incoming_start_ms: span.incoming_start,
        tempo_ratio: span.tempo_ratio.clamp(0.25, 4.0),
        beat_ms: plan.incoming_beat_ms,
        replaygain,
        curve: Arc::new(move |progress| {
            let values = mix_values(progress, profile);
            MixLevels {
                incoming: values.incoming_volume,
                outgoing: values.outgoing_volume,
                incoming_gain_db: incoming_gain_at(gain_db, progress),
                filters: equalizer.then(|| MixFilters {
                    label: MIX_LABEL,
                    incoming: mix_filter_gains(values.incoming_bass_db, values.incoming_mid_db),
                    outgoing: mix_filter_gains(values.outgoing_bass_db, values.outgoing_mid_db),
                }),
            }
        }),
    }
}

/// Os filtros do equalizador da mistura que a cadeia do player leva enquanto o AutoDJ está
/// ligado para a playlist que toca e o perfil corta graves ou médios: ficam em 0 dB e a
/// passagem os move. Trocar a cadeia no meio da faixa que sai a interromperia, por isso eles
/// não entram só na hora da mistura. Vazio com os perfis de hoje, que não cortam nada.
pub fn mix_filters(state: &State) -> Vec<String> {
    filters_for(&settings::resolve(&state.settings, &state.playing().autodj))
}

fn filters_for(effective: &Effective) -> Vec<String> {
    if effective.enabled && uses_mix_equalizer(effective.profile) { neutral_mix_filters() } else { Vec::new() }
}

/// Uma passagem pronta para pedir ao player.
pub struct Prepared {
    pub mix: Mix,
    pub mixing: Mixing,
}

fn prepare(state: &State, ready: &Ready, effective: Effective, span: Span, duration: i64) -> Prepared {
    let neutral = state.settings.bool("audio_normalization_enabled");
    let replaygain = matches!(state.settings.text("audio_replaygain_mode"), "track" | "album");
    Prepared {
        mix: build_mix(&span, &ready.plan, effective.profile, neutral, replaygain),
        mixing: Mixing { effective, duration_ms: duration, effect_played: false },
    }
}

/// Pede ao player a faixa que a playlist já aponta, para passar a ela com a mistura.
/// `false` se não dá: a playlist continua como estava, quem chamou decide.
pub fn start_mix(app: &App, prepared: Prepared, attempt: Attempt) -> bool {
    let started = {
        let mut state = app.state.borrow_mut();
        let player = state.player();
        let path = state.playing().current_path().map(str::to_owned);
        let preference = state.settings.text("youtube_audio_language");
        let media = path.as_deref().and_then(|path| crate::playback::media_for_transition(path, preference));
        match (media, player.playing && !player.live && !player.ended && !super::failed::is_failed(&state)) {
            (Some(media), true) if state.deck.is_some() => {
                state.attempt = attempt;
                if let Some(deck) = &mut state.deck {
                    deck.prepare_mix(media, prepared.mix);
                }
                true
            }
            _ => false,
        }
    };
    if started {
        state::with(|shared| shared.mixing = Some(prepared.mixing));
    }
    started
}

/// Chamado duas vezes por segundo no lugar do crossfade comum. `true` quando o AutoDJ
/// cuida desta passagem, e o crossfade comum não deve agir.
pub fn maybe_mix(app: &App) -> bool {
    let (ready, prepared, position, before, wrap) = {
        let state = app.state.borrow();
        let playlist = state.playing();
        let Some(ready) = jobs::ready_for(playlist, &state.settings) else { return false };
        if state::with(|shared| shared.unmixable.as_ref() == Some(&ready.pair)) {
            return false;
        }
        let player = state.player();
        let mode = playlist.repeat_mode();
        let stops_here = mode == REPEAT_ONE
            || mode == REPEAT_STOP
            || !state.settings.bool("autoplay_next")
            || state.sleep_timer == Some(SleepTimer::EndOfTrack);
        let busy = state.deck.as_ref().is_none_or(|deck| deck.pending_load().is_some() || deck.is_mixing());
        let (Some(position), Some(total)) = (player.position_ms, player.duration_ms) else { return true };
        if busy || stops_here || !player.playing || player.live || player.ab_loop.is_some() {
            return true;
        }
        let Some((span, duration)) = span_for(&ready.plan, ready.outgoing.bpm, total) else { return false };
        let next = playlist.peek(Direction::Next, mode == REPEAT_ALL);
        if !is_due(position, &span, next.as_deref().map_or(LEAD_MS, lead_ms)) {
            return true;
        }
        let effective = settings::resolve(&state.settings, &playlist.autodj);
        (
            ready.clone(),
            prepare(&state, &ready, effective, span, duration),
            position,
            playlist.snapshot(),
            mode == REPEAT_ALL,
        )
    };
    let _ = position;
    let attempt = {
        let mut state = app.state.borrow_mut();
        if state.playing_mut().advance(Direction::Next, wrap).is_none() {
            return true;
        }
        let announcement = Some(crate::playback::describe_position(state.playing()));
        Attempt {
            direction: Some(Direction::Next),
            before: Some(before.clone()),
            announcement,
            failures: 0,
            automatic: true,
        }
    };
    if !start_mix(app, prepared, attempt) {
        // Um vídeo do YouTube cujo endereço ainda não foi localizado só precisa de mais um pouco: a
        // busca adiantada começa nos dois últimos minutos da faixa, e a mistura pode estar marcada
        // antes disso. Quem espera tenta de novo; a dupla só é dada como sem mistura nos outros casos.
        let waits_for_address = {
            let state = app.state.borrow();
            let preference = state.settings.text("youtube_audio_language");
            state.playing().current_path().is_some_and(|path| {
                youtube_video_id(path).is_some() && crate::playback::media_for_transition(path, preference).is_none()
            })
        };
        app.state.borrow_mut().playing_mut().restore(before);
        if !waits_for_address {
            // Sem a faixa seguinte pronta a passagem comum, ou o fim da faixa, resolvem.
            state::with(|shared| shared.unmixable = Some(ready.pair));
        }
        return false;
    }
    true
}

/// A passagem pedida num pulo manual, se há uma transição preparada para a dupla.
pub fn manual_mix(app: &App) -> Option<Prepared> {
    let state = app.state.borrow();
    let playlist = state.playing();
    let ready = jobs::ready_for(playlist, &state.settings)?;
    if state.deck.as_ref().is_none_or(|deck| deck.pending_load().is_some() || deck.is_mixing()) {
        return None;
    }
    let player = state.player();
    if !player.playing || player.live || player.ended {
        return None;
    }
    let (position, total) = (player.position_ms?, player.duration_ms?);
    let (span, duration) = manual_span(&ready.plan, &ready.outgoing, position, total)?;
    let effective = settings::resolve(&state.settings, &playlist.autodj);
    Some(prepare(&state, &ready, effective, span, duration))
}

/// Chamado quando a faixa que entra abriu. `true` enquanto a passagem do AutoDJ ainda
/// espera a faixa que sai chegar ao ponto marcado.
pub fn hold_mix(app: &Rc<App>) -> bool {
    let (is_mix, due) = {
        let state = app.state.borrow();
        state.deck.as_ref().map_or((false, false), |deck| (deck.has_pending_mix(), deck.mix_is_due()))
    };
    if !is_mix {
        return false;
    }
    if !due {
        watch(true);
        return true;
    }
    watch(false);
    play_effect(app);
    false
}

/// A duração da mistura que acaba de começar, para o locutor esperar por ela.
pub fn take_wait_ms() -> Option<i64> {
    state::with(|shared| shared.mixing.take().map(|mixing| mixing.duration_ms))
}

/// Esquece a passagem pedida que o player já não tem.
pub fn forget_stale(app: &App) {
    let pending = app.state.borrow().deck.as_ref().is_some_and(|deck| deck.has_pending_mix());
    if !pending {
        state::with(|shared| shared.mixing = None);
    }
}

/// O vigia que deixa a passagem começar na hora certa, e não meio segundo depois.
pub fn make_watch(app: &App) {
    let timer = Timer::new(&app.ui.frame);
    timer.on_tick(|_| {
        let Some(app) = current() else { return };
        let (pending, due) = {
            let state = app.state.borrow();
            state.deck.as_ref().map_or((false, false), |deck| (deck.has_pending_mix(), deck.mix_is_due()))
        };
        if !pending {
            watch(false);
        } else if due {
            watch(false);
            app.begin_crossfade();
        }
    });
    state::with(|shared| shared.timer = Some(timer));
}

fn watch(on: bool) {
    state::with(|shared| {
        if let Some(timer) = &shared.timer {
            if on && !timer.is_running() {
                timer.start(WATCH_MS, false);
            } else if !on && timer.is_running() {
                timer.stop();
            }
        }
    });
}

/// O efeito curto de DJ do começo da passagem, se está ligado. Toca por conta própria.
fn play_effect(app: &App) {
    let (profile, device, volume, folder) = {
        let state = app.state.borrow();
        let wanted = state::with(|shared| match &mut shared.mixing {
            Some(mixing) if mixing.effective.transition_sounds && !mixing.effect_played => {
                mixing.effect_played = true;
                Some(mixing.effective.profile)
            }
            _ => None,
        });
        let Some(profile) = wanted else { return };
        (profile, state.output_device(), crate::monitor::output_volume(&state), app.storage.join("autodj-effects"))
    };
    let _ = std::thread::Builder::new()
        .name("keytune-effect".into())
        .spawn(move || play_file(profile, &device, volume, &folder));
}

fn play_file(profile: Profile, device: &str, volume: f64, folder: &Path) {
    let path = folder.join(effects::effect_name(profile));
    if !path.is_file()
        && (std::fs::create_dir_all(folder).is_err() || std::fs::write(&path, effects::effect_bytes(profile)).is_err())
    {
        return;
    }
    let (done, finished) = std::sync::mpsc::channel();
    let failed = done.clone();
    let options = PlayerOptions { video: false, output_device: device.to_owned(), window: None };
    let player = Player::spawn(
        crate::playback::open_mpv,
        options,
        move |ready| {
            if ready.is_err() {
                let _ = failed.send(());
            }
        },
        move |event| {
            if matches!(event, Event::Ended { .. } | Event::Failed { .. }) {
                let _ = done.send(());
            }
        },
    );
    player.set_volume(volume);
    player.load(Media::new(path.to_string_lossy()), 0, false);
    let start = Instant::now();
    while start.elapsed() < EFFECT_LIMIT && finished.recv_timeout(Duration::from_millis(50)).is_err() {}
    // O fim do arquivo chega antes do fim do som que já está na saída.
    std::thread::sleep(Duration::from_millis(300));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(fallback: bool) -> TransitionPlan {
        TransitionPlan {
            beat_count: 16,
            outgoing_start_ms: Some(60_000),
            incoming_start_ms: Some(8_000),
            tempo_ratio: 1.02,
            confidence: 0.9,
            fallback_crossfade: fallback,
            reason: String::new(),
            outgoing_end_ms: Some(68_000),
            incoming_beat_ms: 500.0,
            incoming_gain_db: -3.0,
            vocal_overlap: 0.0,
        }
    }

    #[test]
    fn a_beat_plan_keeps_its_window_and_a_fallback_plan_ends_with_the_track() {
        let (span, duration) = span_for(&plan(false), 120.0, 200_000).unwrap();
        assert_eq!((span.start, span.end, span.incoming_start, duration), (60_000, 68_000, 8_000, 8_000));
        assert_eq!(span.tempo_ratio, 1.02);
        let (span, duration) = span_for(&plan(true), 120.0, 200_000).unwrap();
        assert_eq!((span.start, span.end, span.incoming_start, span.tempo_ratio), (192_000, 200_000, 0, 1.0));
        assert_eq!(duration, 8_000);
    }

    #[test]
    fn a_plan_without_a_window_uses_the_beats_at_the_outgoing_tempo() {
        let mut open = plan(true);
        open.outgoing_start_ms = None;
        open.outgoing_end_ms = None;
        // 16 batidas a 120 BPM: 8 segundos.
        let (span, duration) = span_for(&open, 120.0, 100_000).unwrap();
        assert_eq!((duration, span.start), (8_000, 92_000));
        // Sem andamento não há como saber a duração.
        assert!(span_for(&open, 0.0, 100_000).is_none());
    }

    #[test]
    fn the_next_track_opens_a_little_before_the_marked_point() {
        let span = Span { start: 60_000, end: 68_000, incoming_start: 0, tempo_ratio: 1.0 };
        assert!(!is_due(58_700, &span, LEAD_MS));
        assert!(is_due(58_800, &span, LEAD_MS));
        let early = Span { start: 500, ..span };
        assert!(is_due(0, &early, LEAD_MS));
    }

    #[test]
    fn a_youtube_video_opens_three_seconds_before_the_marked_point() {
        assert_eq!(lead_ms("C:/musicas/a.mp3"), 1200);
        assert_eq!(lead_ms("https://www.youtube.com/watch?v=abcdefghijk"), 3000);
        let span = Span { start: 60_000, end: 68_000, incoming_start: 0, tempo_ratio: 1.0 };
        assert!(!is_due(56_900, &span, lead_ms("https://youtu.be/abcdefghijk")));
        assert!(is_due(57_000, &span, lead_ms("https://youtu.be/abcdefghijk")));
    }

    #[test]
    fn a_mix_with_todays_profiles_moves_no_filters() {
        let (span, _) = span_for(&plan(false), 120.0, 200_000).unwrap();
        for profile in Profile::ALL {
            let mix = build_mix(&span, &plan(false), profile, false, false);
            for progress in [0.0, 0.3, 0.7, 1.0] {
                assert_eq!((mix.curve)(progress).filters, None, "{profile:?} em {progress}");
            }
        }
    }

    #[test]
    fn the_mix_group_stays_out_of_the_chain_while_no_profile_cuts() {
        for profile in Profile::ALL {
            let effective = Effective {
                enabled: true,
                profile,
                beats: 16,
                transition_sounds: false,
                crossfade_seconds: 4,
                own: false,
            };
            assert!(filters_for(&effective).is_empty(), "{profile:?}");
        }
    }

    #[test]
    fn a_manual_skip_starts_on_the_next_beat() {
        let mut outgoing = AudioAnalysis::new(120.0, vec![0, 500, 1000, 1500, 2000], 0.9, 0.5);
        let plan = plan(false);
        let (span, duration) = manual_span(&plan, &outgoing, 1200, 3000).unwrap();
        assert_eq!((span.start, span.end, duration), (1500, 3000, 8_000));
        assert_eq!(span.incoming_start, 8_000);
        // Sem batidas à frente, começa já.
        outgoing.beats_ms.clear();
        assert_eq!(manual_span(&plan, &outgoing, 1200, 20_000).unwrap().0.start, 1200);
        assert!(manual_span(&plan, &outgoing, 3000, 3000).is_none());
    }

    #[test]
    fn the_curve_swaps_the_tracks_and_gives_back_the_volume_trim() {
        let span = Span { start: 0, end: 8000, incoming_start: 0, tempo_ratio: 1.5 };
        let mix = build_mix(&span, &plan(false), Profile::Smooth, false, false);
        let start = (mix.curve)(0.0);
        let middle = (mix.curve)(0.5);
        let end = (mix.curve)(1.0);
        assert!(start.incoming < 0.01 && start.outgoing > 0.99);
        assert!((middle.incoming - middle.outgoing).abs() < 1e-9);
        assert!(end.incoming > 0.99 && end.outgoing < 0.01);
        assert_eq!(start.incoming_gain_db, -3.0);
        assert_eq!(end.incoming_gain_db, 0.0);
        assert_eq!(mix.tempo_ratio, 1.5);
        // A normalização já iguala as faixas: sem ajuste.
        let neutral = build_mix(&span, &plan(false), Profile::Smooth, true, false);
        assert_eq!((neutral.curve)(0.0).incoming_gain_db, 0.0);
        let wild = build_mix(&Span { tempo_ratio: 9.0, ..span }, &plan(false), Profile::Party, false, true);
        assert_eq!(wild.tempo_ratio, 4.0);
        assert!(wild.replaygain);
    }
}
