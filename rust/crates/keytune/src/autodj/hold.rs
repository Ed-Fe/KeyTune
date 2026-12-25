//! O pular silêncio perto de uma passagem entre faixas
//! (`_update_silence_skip_transition_hold` de `frames/playback/crossfade.py`).
//!
//! A passagem começa numa posição da faixa que sai, medida duas vezes por
//! segundo. A 4x, cada volta do relógio anda 2 s da faixa: um silêncio logo
//! antes passaria do ponto marcado sem ninguém ver, e a mistura entraria fora
//! do compasso. Por isso o pular silêncio fica segurado desde antes da janela.

use super::mix::LEAD_MS;
use super::settings;
use crate::app::App;

/// Folga além da janela da transição.
const MARGIN_MS: i64 = 4000;
/// A mistura do AutoDJ que ainda não tem plano pode ir até 30 s.
const UNPLANNED_MIX_MS: i64 = 30_000;
/// Quanto antes do fim o crossfade comum começa a abrir a faixa seguinte.
const CROSSFADE_HEADROOM_MS: i64 = 1500;

/// O que se espera no fim da faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upcoming {
    Nothing,
    /// Crossfade comum, ou AutoDJ sem plano: vale a janela contada do fim da faixa.
    Tail {
        window_ms: i64,
    },
    /// AutoDJ com plano: a passagem começa nesta posição da faixa que sai.
    Planned {
        start_ms: i64,
    },
}

/// O que vem depois, pelas escolhas da playlist. `planned_start_ms` é o início da
/// passagem do plano pronto, se há um.
pub fn upcoming(planned_start_ms: Option<i64>, autodj_enabled: bool, crossfade_ms: i64) -> Upcoming {
    if let Some(start_ms) = planned_start_ms {
        Upcoming::Planned { start_ms }
    } else if autodj_enabled {
        Upcoming::Tail { window_ms: UNPLANNED_MIX_MS + MARGIN_MS }
    } else if crossfade_ms > 0 {
        Upcoming::Tail { window_ms: crossfade_ms + CROSSFADE_HEADROOM_MS + MARGIN_MS }
    } else {
        Upcoming::Nothing
    }
}

/// Se o pular silêncio fica segurado agora.
pub fn should_hold(upcoming: Upcoming, position_ms: i64, total_ms: i64) -> bool {
    match upcoming {
        Upcoming::Nothing => false,
        Upcoming::Tail { window_ms } => window_ms > 0 && total_ms - position_ms <= window_ms,
        Upcoming::Planned { start_ms } => position_ms >= start_ms - LEAD_MS - MARGIN_MS,
    }
}

/// Duas vezes por segundo: segura ou solta o pular silêncio da faixa que toca.
pub fn update(app: &App) {
    let state = app.state.borrow();
    if !state.settings.bool("audio_skip_silence_enabled") {
        return;
    }
    let Some(deck) = &state.deck else { return };
    // Com a passagem já pedida ou em curso, ela é quem manda na velocidade.
    if deck.is_transitioning() {
        return;
    }
    let playlist = state.playing();
    if playlist.is_folder_tab() || playlist.current_path().is_none() {
        return;
    }
    let player = state.player();
    let (Some(position), Some(total)) = (player.position_ms, player.duration_ms) else { return };
    if position < 0 || total <= 0 {
        return;
    }
    let effective = settings::resolve(&state.settings, &playlist.autodj);
    let planned = super::jobs::ready_for(playlist, &state.settings)
        .and_then(|ready| super::mix::span_for(&ready.plan, ready.outgoing.bpm, total))
        .map(|(span, _)| span.start);
    let upcoming = upcoming(planned, effective.enabled, effective.crossfade_seconds * 1000);
    // Num trecho repetido (A-B) a faixa não chega ao fim: volta a pular as pausas.
    let held = player.ab_loop.is_none() && should_hold(upcoming, position, total);
    deck.active().hold_silence_skip(held);
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOTAL: i64 = 300_000;

    #[test]
    fn far_from_the_end_nothing_is_held() {
        let upcoming = upcoming(None, false, 4000);
        assert!(!should_hold(upcoming, 10_000, TOTAL));
    }

    #[test]
    fn inside_the_crossfade_window_and_margin_it_is_held() {
        let upcoming = upcoming(None, false, 4000);
        let window = 4000 + CROSSFADE_HEADROOM_MS + MARGIN_MS;
        assert!(should_hold(upcoming, TOTAL - window + 100, TOTAL));
        assert!(!should_hold(upcoming, TOTAL - window - 100, TOTAL));
    }

    #[test]
    fn without_crossfade_or_autodj_nothing_is_held() {
        let upcoming = upcoming(None, false, 0);
        assert_eq!(upcoming, Upcoming::Nothing);
        assert!(!should_hold(upcoming, 299_000, TOTAL));
    }

    #[test]
    fn a_playlist_with_autodj_holds_before_its_plan_is_ready() {
        let upcoming = upcoming(None, true, 0);
        assert!(should_hold(upcoming, 280_000, TOTAL));
        assert!(!should_hold(upcoming, 100_000, TOTAL));
    }

    #[test]
    fn a_ready_autodj_plan_holds_from_its_preload_point() {
        let upcoming = upcoming(Some(200_000), true, 0);
        let from = 200_000 - LEAD_MS - MARGIN_MS;
        assert!(!should_hold(upcoming, from - 500, TOTAL));
        assert!(should_hold(upcoming, from + 500, TOTAL));
    }
}
