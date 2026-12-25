//! O volume da mistura de cada perfil (`mixing.py`).
//!
//! As curvas somam potência constante: a que entra sobe com o seno e a que
//! sai desce com o cosseno. Os cortes de graves e médios do Python valem 0 dB
//! em todos os perfis, então o equalizador da mistura não muda o som.

use crate::planner::Profile;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixValues {
    pub incoming_volume: f64,
    pub outgoing_volume: f64,
    pub incoming_bass_db: f64,
    pub outgoing_bass_db: f64,
    pub incoming_mid_db: f64,
    pub outgoing_mid_db: f64,
}

struct MixProfile {
    volume_fade_start: f64,
    volume_fade_end: f64,
    bass_cut_db: f64,
    mid_cut_db: f64,
    bass_swap_start: f64,
    bass_swap_end: f64,
}

fn settings(profile: Profile) -> MixProfile {
    let (volume_fade_start, volume_fade_end, bass_swap_start, bass_swap_end) = match profile {
        Profile::Smooth => (0.0, 1.0, 0.25, 0.75),
        Profile::Party => (0.15, 0.85, 0.40, 0.60),
        Profile::Electronic => (0.30, 0.70, 0.44, 0.56),
    };
    MixProfile { volume_fade_start, volume_fade_end, bass_cut_db: 0.0, mid_cut_db: 0.0, bass_swap_start, bass_swap_end }
}

pub fn smoothstep(value: f64, start: f64, end: f64) -> f64 {
    if end <= start {
        return if value >= end { 1.0 } else { 0.0 };
    }
    let normalized = ((value - start) / (end - start)).clamp(0.0, 1.0);
    normalized * normalized * (3.0 - 2.0 * normalized)
}

/// O volume de cada faixa quando a mistura andou `progress` (0 a 1).
pub fn mix_values(progress: f64, profile: Profile) -> MixValues {
    let settings = settings(profile);
    let progress = if progress.is_nan() { 0.0 } else { progress.clamp(0.0, 1.0) };
    let volume_progress = smoothstep(progress, settings.volume_fade_start, settings.volume_fade_end);
    let angle = std::f64::consts::FRAC_PI_2 * volume_progress;

    let bass_swap = smoothstep(progress, settings.bass_swap_start, settings.bass_swap_end);
    let mid_restore = smoothstep(progress, settings.bass_swap_start * 0.5, settings.bass_swap_end);
    let mid_cut = smoothstep(progress, settings.bass_swap_start, (settings.bass_swap_end + 0.2).min(1.0));
    MixValues {
        incoming_volume: angle.sin(),
        outgoing_volume: angle.cos(),
        incoming_bass_db: settings.bass_cut_db * (1.0 - bass_swap),
        outgoing_bass_db: settings.bass_cut_db * bass_swap,
        incoming_mid_db: settings.mid_cut_db * (1.0 - mid_restore),
        outgoing_mid_db: settings.mid_cut_db * mid_cut,
    }
}

/// Os filtros do equalizador da mistura; vazio quando os ganhos são nulos.
pub fn build_mix_filters(bass_gain_db: f64, mid_gain_db: f64) -> Vec<String> {
    if bass_gain_db.abs() < 0.01 && mid_gain_db.abs() < 0.01 {
        return Vec::new();
    }
    vec![
        format!("equalizer@autodj_bass_80=f=80:t=q:w=1:g={bass_gain_db:.2}"),
        format!("equalizer@autodj_bass_180=f=180:t=q:w=1:g={:.2}", bass_gain_db * 0.7),
        format!("equalizer@autodj_mid=f=1200:t=q:w=0.8:g={mid_gain_db:.2}"),
    ]
}

/// O ganho que a faixa que entra ainda tem de abater, em dB.
///
/// Ele some aos poucos na segunda metade da mistura, para as duas faixas
/// terminarem no mesmo volume.
pub fn incoming_gain_at(gain_db: f64, progress: f64) -> f64 {
    let recovery = ((progress - 0.5) * 2.0).clamp(0.0, 1.0);
    gain_db * (1.0 - smoothstep(recovery, 0.0, 1.0))
}

/// A duração da mistura em milissegundos: a janela marcada no plano ou, sem ela,
/// as batidas pedidas no andamento da faixa que sai. Zero se não há como saber.
pub fn mix_duration_ms(window: Option<(i64, i64)>, beats: i64, outgoing_bpm: f64) -> i64 {
    if let Some((start, end)) = window.filter(|(start, end)| end > start) {
        return (end - start).clamp(500, 30_000);
    }
    if outgoing_bpm <= 0.0 {
        return 0;
    }
    ((beats as f64 * 60_000.0 / outgoing_bpm).round() as i64).clamp(500, 30_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_use_complementary_constant_power_curves() {
        let smooth = mix_values(0.25, Profile::Smooth);
        let party = mix_values(0.25, Profile::Party);
        let electronic = mix_values(0.25, Profile::Electronic);
        assert_ne!(smooth.incoming_volume, party.incoming_volume);
        assert_ne!(party.incoming_volume, electronic.incoming_volume);
        for profile in Profile::ALL {
            let (mut previous_incoming, mut previous_outgoing) = (-1.0, 2.0);
            for progress in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let values = mix_values(progress, profile);
                assert!(values.incoming_volume >= previous_incoming);
                assert!(values.outgoing_volume <= previous_outgoing);
                assert!((values.incoming_volume.hypot(values.outgoing_volume) - 1.0).abs() < 1e-9);
                assert_eq!(values.incoming_bass_db, 0.0);
                assert_eq!(values.outgoing_bass_db, 0.0);
                assert_eq!(values.incoming_mid_db, 0.0);
                assert_eq!(values.outgoing_mid_db, 0.0);
                previous_incoming = values.incoming_volume;
                previous_outgoing = values.outgoing_volume;
            }
            let early = mix_values(0.25, profile);
            let late = mix_values(0.75, profile);
            assert!(early.outgoing_volume > early.incoming_volume);
            assert!(late.incoming_volume > late.outgoing_volume);
        }
        let middle = mix_values(0.5, Profile::Party);
        assert!((middle.incoming_volume - 2f64.powf(-0.5)).abs() < 1e-9);
        assert!((middle.outgoing_volume - 2f64.powf(-0.5)).abs() < 1e-9);
    }

    #[test]
    fn a_neutral_mix_adds_no_filters() {
        assert!(build_mix_filters(0.0, 0.0).is_empty());
    }

    #[test]
    fn filters_use_named_chain_entries() {
        let filters = build_mix_filters(-12.0, -3.0);
        assert!(filters.iter().any(|item| item.contains("f=80")));
        assert!(filters.iter().any(|item| item.contains("equalizer@autodj_bass_80")));
        assert_eq!(filters[1], "equalizer@autodj_bass_180=f=180:t=q:w=1:g=-8.40");
        assert_eq!(filters[2], "equalizer@autodj_mid=f=1200:t=q:w=0.8:g=-3.00");
    }

    #[test]
    fn the_gain_recovers_in_the_second_half() {
        assert_eq!(incoming_gain_at(-1.0, 0.0), -1.0);
        assert_eq!(incoming_gain_at(-1.0, 0.5), -1.0);
        assert!((incoming_gain_at(-1.0, 0.75) + 0.5).abs() < 1e-9);
        assert_eq!(incoming_gain_at(-1.0, 1.0), 0.0);
        assert_eq!(incoming_gain_at(0.0, 0.8), 0.0);
    }

    #[test]
    fn the_duration_comes_from_the_plan_or_the_beats() {
        // 120 BPM: uma batida a cada 500 ms.
        assert_eq!(mix_duration_ms(Some((10_000, 18_000)), 16, 120.0), 8_000);
        assert_eq!(mix_duration_ms(None, 16, 120.0), 8_000);
        assert_eq!(mix_duration_ms(Some((10_000, 10_100)), 8, 120.0), 500);
        assert_eq!(mix_duration_ms(Some((0, 120_000)), 16, 120.0), 30_000);
        // Sem janela o andamento é que decide; sem andamento, não há mistura.
        assert_eq!(mix_duration_ms(Some((10_000, 10_000)), 16, 120.0), 8_000);
        assert_eq!(mix_duration_ms(None, 16, 0.0), 0);
    }
}
