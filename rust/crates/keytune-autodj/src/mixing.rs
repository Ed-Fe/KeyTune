//! O volume da mistura de cada perfil (`mixing.py`).
//!
//! As curvas somam potência constante: a que entra sobe com o seno e a que
//! sai desce com o cosseno. Os cortes de graves e médios do Python valem 0 dB
//! em todos os perfis, então o equalizador da mistura não muda o som. O código
//! que os move durante a passagem existe e vale no dia em que um perfil cortar.

use crate::planner::Profile;

/// Abaixo disto o ganho vale zero: não há o que filtrar.
const GAIN_THRESHOLD: f64 = 0.01;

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

/// O perfil corta graves ou médios durante a mistura. Hoje nenhum corta.
pub fn uses_mix_equalizer(profile: Profile) -> bool {
    let settings = settings(profile);
    settings.bass_cut_db.abs() >= GAIN_THRESHOLD || settings.mid_cut_db.abs() >= GAIN_THRESHOLD
}

/// O volume de cada faixa quando a mistura andou `progress` (0 a 1).
pub fn mix_values(progress: f64, profile: Profile) -> MixValues {
    values_for(progress, &settings(profile))
}

fn values_for(progress: f64, settings: &MixProfile) -> MixValues {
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
    if bass_gain_db.abs() < GAIN_THRESHOLD && mid_gain_db.abs() < GAIN_THRESHOLD {
        return Vec::new();
    }
    named_mix_filters(bass_gain_db, mid_gain_db)
}

/// Os mesmos filtros todos em 0 dB, que ficam na cadeia durante a mistura para o player
/// mover o ganho deles. Sem isto não há para onde mandar os comandos: no Python, o
/// filtro de ganhos nulos sai vazio e os comandos nunca chegam a ninguém.
pub fn neutral_mix_filters() -> Vec<String> {
    named_mix_filters(0.0, 0.0)
}

/// Como cada filtro é aberto, na ordem de [`mix_filter_gains`].
const MIX_FILTER_SHAPES: [&str; 3] = ["f=80:t=q:w=1", "f=180:t=q:w=1", "f=1200:t=q:w=0.8"];

fn named_mix_filters(bass_gain_db: f64, mid_gain_db: f64) -> Vec<String> {
    mix_filter_gains(bass_gain_db, mid_gain_db)
        .iter()
        .zip(MIX_FILTER_SHAPES)
        .map(|((target, gain), shape)| format!("{target}={shape}:g={gain:.2}"))
        .collect()
}

/// O ganho de cada filtro do grupo `autodj_mix` para os graves e médios dados:
/// (nome da entrada na cadeia, ganho em dB). Os graves mexem em duas bandas.
pub fn mix_filter_gains(bass_gain_db: f64, mid_gain_db: f64) -> [(&'static str, f64); 3] {
    [
        ("equalizer@autodj_bass_80", bass_gain_db),
        ("equalizer@autodj_bass_180", bass_gain_db * 0.7),
        ("equalizer@autodj_mid", mid_gain_db),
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
    fn the_neutral_group_has_the_three_named_entries_at_zero() {
        assert_eq!(
            neutral_mix_filters(),
            [
                "equalizer@autodj_bass_80=f=80:t=q:w=1:g=0.00",
                "equalizer@autodj_bass_180=f=180:t=q:w=1:g=0.00",
                "equalizer@autodj_mid=f=1200:t=q:w=0.8:g=0.00",
            ]
        );
    }

    #[test]
    fn the_gains_go_to_the_entries_of_the_filters() {
        let gains = mix_filter_gains(-10.0, -3.0);
        assert_eq!(gains[0], ("equalizer@autodj_bass_80", -10.0));
        assert_eq!(gains[1], ("equalizer@autodj_bass_180", -7.0));
        assert_eq!(gains[2], ("equalizer@autodj_mid", -3.0));
        // Os nomes são os mesmos dos filtros da cadeia.
        for (filter, (target, _)) in neutral_mix_filters().iter().zip(mix_filter_gains(0.0, 0.0)) {
            assert!(filter.starts_with(&format!("{target}=")), "{filter}");
        }
    }

    #[test]
    fn no_profile_cuts_the_mix_today() {
        for profile in Profile::ALL {
            assert!(!uses_mix_equalizer(profile));
        }
    }

    #[test]
    fn the_cuts_swap_between_the_tracks_as_the_mix_goes() {
        let cutting = MixProfile { bass_cut_db: -12.0, mid_cut_db: -3.0, ..settings(Profile::Smooth) };
        // No começo a faixa que entra está cortada e a que sai, inteira.
        let start = values_for(0.0, &cutting);
        assert_eq!((start.incoming_bass_db, start.outgoing_bass_db), (-12.0, 0.0));
        assert_eq!((start.incoming_mid_db, start.outgoing_mid_db), (-3.0, 0.0));
        // No fim é o contrário nos graves; os médios da que sai ficam cortados também.
        let end = values_for(1.0, &cutting);
        assert_eq!((end.incoming_bass_db, end.outgoing_bass_db), (0.0, -12.0));
        assert_eq!((end.incoming_mid_db, end.outgoing_mid_db), (0.0, -3.0));
        // Na troca dos graves (meio da faixa, no perfil suave) os cortes se cruzam.
        let middle = values_for(0.5, &cutting);
        assert!((middle.incoming_bass_db + 6.0).abs() < 1e-9, "{}", middle.incoming_bass_db);
        assert!((middle.outgoing_bass_db + 6.0).abs() < 1e-9, "{}", middle.outgoing_bass_db);
        // O corte da que entra só diminui; o da que sai só aumenta.
        let mut previous = values_for(0.0, &cutting);
        for step in 1..=20 {
            let now = values_for(f64::from(step) / 20.0, &cutting);
            assert!(now.incoming_bass_db >= previous.incoming_bass_db);
            assert!(now.outgoing_bass_db <= previous.outgoing_bass_db);
            previous = now;
        }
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

    /// Os volumes de `mix_values` do Python (`autodj/mixing.py`) para cada perfil: progresso,
    /// volume de quem entra e volume de quem sai.
    const PYTHON_CURVES: [(Profile, [(f64, f64, f64); 6]); 3] = [
        (
            Profile::Smooth,
            [
                (0.1, 0.04396811831786491, 0.9990329346781247),
                (0.25, 0.24298017990326387, 0.970031253194544),
                (0.4, 0.5251746299612958, 0.8509944817946917),
                (0.6, 0.8509944817946918, 0.5251746299612957),
                (0.75, 0.970031253194544, 0.24298017990326398),
                (0.9, 0.9990329346781247, 0.043968118317864895),
            ],
        ),
        (
            Profile::Party,
            [
                (0.1, 0.0, 1.0),
                (0.25, 0.08690228690520901, 0.9962168401159683),
                (0.4, 0.44211754460630875, 0.8969571209100737),
                (0.6, 0.8969571209100736, 0.4421175446063089),
                (0.75, 0.9962168401159683, 0.08690228690520878),
                (0.9, 1.0, 0.0),
            ],
        ),
        (
            Profile::Electronic,
            [
                (0.25, 0.0, 1.0),
                (0.4, 0.2429801799032641, 0.970031253194544),
                (0.5, 0.7071067811865477, 0.7071067811865474),
                (0.6, 0.970031253194544, 0.24298017990326398),
                (0.75, 1.0, 0.0),
                (1.0, 1.0, 0.0),
            ],
        ),
    ];

    #[test]
    fn the_volume_curves_are_the_ones_the_python_computes() {
        for (profile, points) in PYTHON_CURVES {
            for (progress, incoming, outgoing) in points {
                let values = mix_values(progress, profile);
                assert!((values.incoming_volume - incoming).abs() < 1e-12, "{profile:?} em {progress}");
                assert!((values.outgoing_volume - outgoing).abs() < 1e-12, "{profile:?} em {progress}");
            }
            let start = mix_values(0.0, profile);
            assert_eq!((start.incoming_volume, start.outgoing_volume), (0.0, 1.0));
            // Entre as pontas e fora delas o progresso é limitado a 0..1, como no Python.
            assert_eq!(mix_values(-3.0, profile), start);
            assert_eq!(mix_values(7.0, profile), mix_values(1.0, profile));
            // Um número que não é número não existe no Python; aqui ele conta como o começo da mistura.
            assert_eq!(mix_values(f64::NAN, profile), start);
        }
    }

    /// Os cortes de graves e médios que o Python calcularia se um perfil cortasse -12 dB de
    /// graves e -3 dB de médios (`mix_values` com `bass_cut_db` e `mid_cut_db` trocados):
    /// perfil, progresso, graves que entra, graves que sai, médios que entra, médios que sai.
    /// Hoje os perfis do Python valem 0 nos dois, então o som não muda; a conta é a mesma.
    const PYTHON_CUTS: [(Profile, f64, f64, f64, f64, f64); 9] = [
        (Profile::Smooth, 0.0, -12.0, 0.0, -3.0, 0.0),
        (Profile::Smooth, 0.2, -12.0, 0.0, -2.8807679999999998, 0.0),
        (Profile::Smooth, 0.5, -6.0, -6.0, -1.056, -0.8746355685131195),
        (Profile::Smooth, 0.8, 0.0, -12.0, 0.0, -2.645772594752187),
        (Profile::Smooth, 1.0, 0.0, -12.0, 0.0, -3.0),
        (Profile::Party, 0.5, -6.0, -6.0, -0.46875, -0.46874999999999983),
        (Profile::Party, 0.8, 0.0, -12.0, 0.0, -3.0),
        (Profile::Electronic, 0.5, -6.0000000000000036, -5.9999999999999964, -0.24730307347852676, -0.27685546875),
        (Profile::Electronic, 0.2, -12.0, 0.0, -3.0, 0.0),
    ];

    #[test]
    fn the_bass_and_mid_swap_is_the_one_the_python_computes() {
        for (profile, progress, incoming_bass, outgoing_bass, incoming_mid, outgoing_mid) in PYTHON_CUTS {
            let cutting = MixProfile { bass_cut_db: -12.0, mid_cut_db: -3.0, ..settings(profile) };
            let values = values_for(progress, &cutting);
            let close = |ours: f64, theirs: f64| (ours - theirs).abs() < 1e-9;
            assert!(close(values.incoming_bass_db, incoming_bass), "{profile:?} em {progress}");
            assert!(close(values.outgoing_bass_db, outgoing_bass), "{profile:?} em {progress}");
            assert!(close(values.incoming_mid_db, incoming_mid), "{profile:?} em {progress}");
            assert!(close(values.outgoing_mid_db, outgoing_mid), "{profile:?} em {progress}");
        }
    }

    #[test]
    fn the_filter_texts_round_like_the_python_ones() {
        // `build_mix_lavfi_filters` do Python.
        assert_eq!(
            build_mix_filters(3.456, -1.0),
            [
                "equalizer@autodj_bass_80=f=80:t=q:w=1:g=3.46",
                "equalizer@autodj_bass_180=f=180:t=q:w=1:g=2.42",
                "equalizer@autodj_mid=f=1200:t=q:w=0.8:g=-1.00",
            ]
        );
        // Qualquer ganho a partir de 0,01 dB já entra; abaixo disso a lista é vazia.
        assert_eq!(build_mix_filters(-0.01, 0.0)[1], "equalizer@autodj_bass_180=f=180:t=q:w=1:g=-0.01");
        assert!(build_mix_filters(0.005, -0.009).is_empty());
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
