//! A escolha da transição entre duas faixas (`planner.py`).
//!
//! A mistura entra na frase musical: a que sai termina numa batida forte e a
//! que entra começa numa batida forte. Sem uma análise confiável, cai num
//! crossfade comum, dizendo o motivo.

use crate::analysis::AudioAnalysis;

const HALF_STEP: f64 = std::f64::consts::SQRT_2;
const LOUDNESS_DEADBAND_DB: f64 = 2.0;
const MAXIMUM_TRANSITION_ATTENUATION_DB: f64 = 1.0;
const MAX_TEMPO_ADJUSTMENT: f64 = 0.06;
const MINIMUM_CONFIDENCE: f64 = 0.18;
const KEYS: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];

/// Os motivos de um crossfade comum, como o Python os grava.
pub const REASON_CONFIDENCE: &str = "confiança insuficiente";
pub const REASON_TEMPO: &str = "ajuste de tempo excederia o limite";
pub const REASON_TRUNCATED: &str = "análise limitada pela duração";
pub const REASON_GRID: &str = "grade de batidas insuficiente";
pub const REASON_ENTRY: &str = "ponto de entrada indisponível";

/// Dobra um tempo para a oitava mais próxima da referência (metade e dobro).
pub fn normalize_bpm_to_reference(bpm: f64, reference_bpm: f64) -> f64 {
    if bpm <= 0.0 || reference_bpm <= 0.0 {
        return bpm;
    }
    let mut folded = bpm;
    while folded < reference_bpm / HALF_STEP {
        folded *= 2.0;
    }
    while folded > reference_bpm * HALF_STEP {
        folded /= 2.0;
    }
    folded
}

/// Quantas batidas dura a mistura: só 8, 16 ou 32; o resto vira 16.
pub fn normalize_beats(beats: i64) -> i64 {
    if matches!(beats, 8 | 16 | 32) { beats } else { 16 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Profile {
    #[default]
    Smooth,
    Party,
    Electronic,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::Smooth, Profile::Party, Profile::Electronic];

    pub fn id(self) -> &'static str {
        match self {
            Profile::Smooth => "smooth",
            Profile::Party => "party",
            Profile::Electronic => "electronic",
        }
    }

    /// O perfil de um identificador; desconhecido vira suave.
    pub fn from_id(id: &str) -> Self {
        match id.trim().to_lowercase().as_str() {
            "party" => Profile::Party,
            "electronic" => Profile::Electronic,
            _ => Profile::Smooth,
        }
    }

    /// Quanto a energia pode subir de uma faixa para a próxima.
    fn target_delta(self) -> f64 {
        match self {
            Profile::Smooth => 0.0,
            Profile::Party => 0.08,
            Profile::Electronic => 0.03,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransitionPlan {
    pub beat_count: i64,
    pub outgoing_start_ms: Option<i64>,
    pub incoming_start_ms: Option<i64>,
    pub tempo_ratio: f64,
    pub confidence: f64,
    pub fallback_crossfade: bool,
    pub reason: String,
    pub outgoing_end_ms: Option<i64>,
    pub incoming_beat_ms: f64,
    pub incoming_gain_db: f64,
    pub vocal_overlap: f64,
}

fn round_to(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round() / scale
}

/// O último valor que não passa de `position`; o primeiro se todos passam.
fn value_at_or_before(values: &[i64], position: Option<i64>) -> Option<i64> {
    let Some(&last) = values.last() else { return position };
    let Some(position) = position else { return Some(last) };
    Some(values.iter().rev().copied().find(|&value| value <= position).unwrap_or(values[0]))
}

/// O primeiro valor que não é menor que `position`; o último se todos são.
fn value_at_or_after(values: &[i64], position: Option<i64>) -> Option<i64> {
    let Some(&first) = values.first() else { return position };
    let Some(position) = position else { return Some(first) };
    Some(values.iter().copied().find(|&value| value >= position).unwrap_or(values[values.len() - 1]))
}

fn beat_index_at_or_before(beats_ms: &[i64], position_ms: Option<i64>) -> i64 {
    if beats_ms.is_empty() {
        return -1;
    }
    let Some(position) = position_ms else { return beats_ms.len() as i64 - 1 };
    beats_ms.iter().rposition(|&beat| beat <= position).unwrap_or(0) as i64
}

fn beat_index_at_or_after(beats_ms: &[i64], position_ms: Option<i64>) -> i64 {
    let Some(position) = position_ms else { return 0 };
    if beats_ms.is_empty() {
        return 0;
    }
    beats_ms.iter().position(|&beat| beat >= position).unwrap_or(beats_ms.len()) as i64
}

/// Quanto o volume da faixa que entra deve baixar para igualar a que sai.
pub fn incoming_gain_db(outgoing: &AudioAnalysis, incoming: &AudioAnalysis) -> f64 {
    let (mut outgoing_loudness, mut incoming_loudness) = (outgoing.exit_loudness_db, incoming.entry_loudness_db);
    if outgoing_loudness.is_none() || incoming_loudness.is_none() {
        outgoing_loudness = outgoing.loudness_db;
        incoming_loudness = incoming.loudness_db;
    }
    let (Some(outgoing_loudness), Some(incoming_loudness)) = (outgoing_loudness, incoming_loudness) else {
        return 0.0;
    };
    let difference = outgoing_loudness - incoming_loudness;
    if difference >= -LOUDNESS_DEADBAND_DB {
        return 0.0;
    }
    let attenuation = difference + LOUDNESS_DEADBAND_DB;
    round_to(attenuation.max(-MAXIMUM_TRANSITION_ATTENUATION_DB), 2)
}

fn fallback_plan(
    beats: i64,
    confidence: f64,
    incoming: &AudioAnalysis,
    outgoing: &AudioAnalysis,
    reason: &str,
) -> TransitionPlan {
    TransitionPlan {
        beat_count: beats,
        outgoing_start_ms: None,
        incoming_start_ms: incoming.entry_ms,
        tempo_ratio: 1.0,
        confidence,
        fallback_crossfade: true,
        reason: reason.to_owned(),
        outgoing_end_ms: None,
        incoming_beat_ms: 0.0,
        incoming_gain_db: incoming_gain_db(outgoing, incoming),
        vocal_overlap: 0.0,
    }
}

/// Planeja a passagem de `outgoing` para `incoming` em `beats` batidas.
pub fn plan(outgoing: &AudioAnalysis, incoming: &AudioAnalysis, beats: i64) -> TransitionPlan {
    let mut beats = normalize_beats(beats);
    let vocal_overlap = outgoing.exit_vocal_probability.min(incoming.entry_vocal_probability);
    if vocal_overlap >= 0.55 {
        beats = 8;
    }
    let confidence = outgoing.confidence.min(incoming.confidence);
    if outgoing.bpm == 0.0 || incoming.bpm == 0.0 || confidence < MINIMUM_CONFIDENCE {
        return fallback_plan(beats, confidence, incoming, outgoing, REASON_CONFIDENCE);
    }
    let compatible_incoming_bpm = normalize_bpm_to_reference(incoming.bpm, outgoing.bpm);
    let ratio = outgoing.bpm / compatible_incoming_bpm;
    if (ratio - 1.0).abs() > MAX_TEMPO_ADJUSTMENT {
        return fallback_plan(beats, confidence, incoming, outgoing, REASON_TEMPO);
    }
    if outgoing.analysis_truncated {
        return fallback_plan(beats, confidence, incoming, outgoing, REASON_TRUNCATED);
    }
    let outgoing_end_index = if outgoing.phrase_boundaries_ms.is_empty() {
        let index = beat_index_at_or_before(&outgoing.beats_ms, outgoing.exit_ms);
        index - index.rem_euclid(4)
    } else {
        let boundary = value_at_or_before(&outgoing.phrase_boundaries_ms, outgoing.exit_ms);
        beat_index_at_or_before(&outgoing.beats_ms, boundary)
    };
    let outgoing_start_index = outgoing_end_index - beats;
    if outgoing_start_index < 0 {
        return fallback_plan(beats, confidence, incoming, outgoing, REASON_GRID);
    }
    let incoming_start_index = if incoming.phrase_boundaries_ms.is_empty() {
        let index = beat_index_at_or_after(&incoming.beats_ms, incoming.entry_ms);
        index + (-index).rem_euclid(4)
    } else {
        let boundary = value_at_or_after(&incoming.phrase_boundaries_ms, incoming.entry_ms);
        beat_index_at_or_after(&incoming.beats_ms, boundary)
    };
    if incoming_start_index >= incoming.beats_ms.len() as i64 {
        return fallback_plan(beats, confidence, incoming, outgoing, REASON_ENTRY);
    }
    TransitionPlan {
        beat_count: beats,
        outgoing_start_ms: Some(outgoing.beats_ms[outgoing_start_index as usize]),
        incoming_start_ms: Some(incoming.beats_ms[incoming_start_index as usize]),
        tempo_ratio: round_to(ratio, 5),
        confidence,
        fallback_crossfade: false,
        reason: String::new(),
        outgoing_end_ms: outgoing.beats_ms.get(outgoing_end_index as usize).copied(),
        incoming_beat_ms: 60000.0 / incoming.bpm,
        incoming_gain_db: incoming_gain_db(outgoing, incoming),
        vocal_overlap,
    }
}

/// Uma faixa candidata a tocar depois da atual, com o que `choose_next` pondera.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Candidate {
    pub artist: String,
    pub energy: Option<f64>,
    pub entry_energy: Option<f64>,
    pub musical_key: Option<String>,
    pub musical_mode: Option<String>,
    pub key_confidence: f64,
    pub current_key: Option<String>,
    pub current_mode: Option<String>,
    pub tempo_delta: f64,
    pub loudness_delta: f64,
    pub analysis_confidence: f64,
    pub current_exit_vocal: f64,
    pub entry_vocal: f64,
    pub order_index: i64,
    pub fallback_crossfade: bool,
}

fn key_index(key: Option<&str>) -> Option<i64> {
    let key = key?;
    KEYS.iter().position(|name| *name == key).map(|index| index as i64)
}

/// Quão distante, na roda das quintas, está o tom candidato do tom atual (0 a 1).
fn key_distance(
    current_key: Option<&str>,
    current_mode: Option<&str>,
    candidate_key: Option<&str>,
    candidate_mode: Option<&str>,
) -> f64 {
    let (Some(current_root), Some(candidate_root)) = (key_index(current_key), key_index(candidate_key)) else {
        return 0.5;
    };
    let semitones = (candidate_root - current_root).rem_euclid(12);
    let (current_mode, candidate_mode) =
        (current_mode.filter(|m| !m.is_empty()), candidate_mode.filter(|m| !m.is_empty()));
    let (Some(current_mode), Some(candidate_mode)) = (current_mode, candidate_mode) else {
        let distance = semitones.min(12 - semitones);
        return if distance == 0 || distance == 5 { 0.0 } else { (distance as f64 / 3.0).min(1.0) };
    };
    if current_mode == candidate_mode && matches!(semitones, 0 | 5 | 7) {
        return if semitones == 0 { 0.0 } else { 0.12 };
    }
    if (current_mode == "major" && candidate_mode == "minor" && semitones == 9)
        || (current_mode == "minor" && candidate_mode == "major" && semitones == 3)
    {
        return 0.05;
    }
    if semitones == 0 {
        return 0.25;
    }
    let circle_steps = (semitones * 7).rem_euclid(12).min((-semitones * 7).rem_euclid(12));
    (0.25 + circle_steps as f64 / 6.0).min(1.0)
}

/// Escolhe a próxima faixa entre `candidates`: o índice, ou `None` sem candidatas.
///
/// Evita os artistas tocados há pouco, prefere quem tem transição de verdade e
/// pesa energia, tom, tempo, volume, confiança, vozes e a ordem de origem.
pub fn choose_next(
    candidates: &[Candidate],
    recent_artists: &[String],
    current_energy: Option<f64>,
    profile: Profile,
) -> Option<usize> {
    let recent: Vec<String> = recent_artists.iter().map(|artist| artist.to_lowercase()).collect();
    let mut eligible: Vec<usize> =
        (0..candidates.len()).filter(|&index| !recent.contains(&candidates[index].artist.to_lowercase())).collect();
    if eligible.is_empty() {
        eligible = (0..candidates.len()).collect();
    }
    if eligible.is_empty() {
        return None;
    }
    let compatible: Vec<usize> =
        eligible.iter().copied().filter(|&index| !candidates[index].fallback_crossfade).collect();
    if !compatible.is_empty() {
        eligible = compatible;
    }
    let current_energy = current_energy.unwrap_or_else(|| candidates[eligible[0]].energy.unwrap_or(0.5));
    let target_energy = (current_energy + profile.target_delta()).clamp(0.0, 1.0);
    let first_with = |pick: fn(&Candidate) -> &Option<String>| {
        eligible.iter().find_map(|&index| pick(&candidates[index]).as_deref().filter(|value| !value.is_empty()))
    };
    let current_key = first_with(|item| &item.current_key);
    let current_mode = first_with(|item| &item.current_mode);

    let score = |item: &Candidate| {
        let candidate_energy = item.entry_energy.or(item.energy).unwrap_or(current_energy);
        let energy_cost = (candidate_energy - target_energy).abs();
        let harmonic_cost =
            key_distance(current_key, current_mode, item.musical_key.as_deref(), item.musical_mode.as_deref());
        let key_uncertainty = 1.0 - item.key_confidence;
        let tempo_cost = (item.tempo_delta / 0.06).min(1.0);
        let loudness_cost = (item.loudness_delta / 8.0).min(1.0);
        let confidence_cost = 1.0 - item.analysis_confidence;
        let order_cost = (item.order_index as f64 / 8.0).min(1.0);
        let vocal_cost = item.current_exit_vocal.min(item.entry_vocal);
        energy_cost * 0.28
            + harmonic_cost * (0.23 - key_uncertainty * 0.08)
            + tempo_cost * 0.16
            + loudness_cost * 0.10
            + confidence_cost * 0.08
            + vocal_cost * 0.12
            + order_cost * 0.05
    };
    let mut best: Option<(usize, f64)> = None;
    for &index in &eligible {
        let value = score(&candidates[index]);
        if best.is_none_or(|(_, lowest)| value < lowest) {
            best = Some((index, value));
        }
    }
    best.map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(start: i64, end: i64, step: i64) -> Vec<i64> {
        (start..end).step_by(step as usize).collect()
    }

    fn track(bpm: f64, beats: &[i64], confidence: f64, energy: f64) -> AudioAnalysis {
        AudioAnalysis::new(bpm, beats.to_vec(), confidence, energy)
    }

    #[test]
    fn aligns_beats_and_falls_back() {
        let outgoing = track(120.0, &steps(0, 20000, 500), 0.9, 0.5);
        let incoming = track(122.0, &steps(100, 20000, 492), 0.8, 0.55);
        let planned = plan(&outgoing, &incoming, 16);
        assert!(!planned.fallback_crossfade);
        assert!((planned.tempo_ratio - 120.0 / 122.0).abs() < 1e-4);
        let weak = AudioAnalysis { confidence: 0.1, ..outgoing.clone() };
        assert!(plan(&outgoing, &weak, 16).fallback_crossfade);
    }

    #[test]
    fn accepts_half_time_and_double_time_tempos() {
        let slow = steps(0, 60000, 857);
        let fast = steps(0, 60000, 429);
        let slow_to_fast = plan(&track(70.0, &slow, 0.9, 0.5), &track(140.0, &fast, 0.9, 0.5), 16);
        let fast_to_slow = plan(&track(140.0, &fast, 0.9, 0.5), &track(70.0, &slow, 0.9, 0.5), 16);
        assert!(!slow_to_fast.fallback_crossfade);
        assert!(!fast_to_slow.fallback_crossfade);
        assert_eq!(slow_to_fast.tempo_ratio, 1.0);
        assert_eq!(fast_to_slow.tempo_ratio, 1.0);
    }

    #[test]
    fn falls_back_when_the_outgoing_analysis_was_truncated() {
        let outgoing = AudioAnalysis { analysis_truncated: true, ..track(120.0, &steps(0, 900000, 500), 0.9, 0.5) };
        let planned = plan(&outgoing, &track(120.0, &steps(0, 180000, 500), 0.9, 0.5), 16);
        assert!(planned.fallback_crossfade);
        assert_eq!(planned.reason, "análise limitada pela duração");
    }

    #[test]
    fn accepts_realistic_confidence() {
        let outgoing = track(136.0, &steps(673, 142455, 441), 0.433, 1.0);
        let incoming = track(129.2, &steps(93, 117796, 464), 0.319, 1.0);
        let planned = plan(&outgoing, &incoming, 16);
        assert!(!planned.fallback_crossfade);
        assert_eq!(planned.incoming_start_ms, Some(93));
        assert!((planned.tempo_ratio - 1.05263).abs() < 1e-5);
    }

    #[test]
    fn accepts_the_confidence_seen_on_youtube_music() {
        let outgoing = track(129.2, &steps(3715, 186109, 464), 0.31, 1.0);
        let incoming = track(123.05, &steps(139, 218756, 488), 0.257, 1.0);
        let planned = plan(&outgoing, &incoming, 16);
        assert!(!planned.fallback_crossfade);
        assert!(planned.outgoing_end_ms.is_some());
    }

    #[test]
    fn the_confidence_limit_sits_at_the_observed_value() {
        let beats = steps(0, 40000, 500);
        let accepted = plan(&track(120.0, &beats, 0.209, 0.5), &track(123.0, &beats, 0.20, 0.5), 16);
        let weak = AudioAnalysis { entry_ms: Some(4500), ..track(123.0, &beats, 0.17, 0.5) };
        let rejected = plan(&track(120.0, &beats, 0.209, 0.5), &weak, 16);
        assert!(!accepted.fallback_crossfade);
        assert!(rejected.fallback_crossfade);
        assert_eq!(rejected.reason, "confiança insuficiente");
        assert_eq!(rejected.incoming_start_ms, Some(4500));
    }

    #[test]
    fn keeps_the_analyzed_entry_when_tempos_require_a_fallback() {
        let outgoing = track(129.2, &steps(302, 305000, 464), 0.282, 0.7);
        let incoming = AudioAnalysis { entry_ms: Some(26564), ..track(80.75, &steps(2786, 134000, 743), 0.241, 0.7) };
        let planned = plan(&outgoing, &incoming, 16);
        assert!(planned.fallback_crossfade);
        assert_eq!(planned.reason, "ajuste de tempo excederia o limite");
        assert_eq!(planned.incoming_start_ms, Some(26564));
    }

    #[test]
    fn avoids_recent_artists_and_follows_the_energy_profile() {
        let candidates = vec![
            Candidate { artist: "Recente".into(), energy: Some(0.5), ..Candidate::default() },
            Candidate { artist: "Nova".into(), energy: Some(0.58), ..Candidate::default() },
        ];
        let chosen = choose_next(&candidates, &["recente".to_owned()], Some(0.5), Profile::Party);
        assert_eq!(chosen, Some(1));
    }

    #[test]
    fn uses_a_four_beat_phrase_boundary() {
        let beats = steps(0, 20500, 500);
        let planned = plan(&track(120.0, &beats, 0.9, 0.5), &track(120.0, &beats, 0.9, 0.5), 16);
        assert_eq!(planned.outgoing_start_ms, Some(beats[24]));
        assert_eq!(planned.outgoing_end_ms, Some(beats[40]));
    }

    #[test]
    fn uses_active_phrase_entry_and_exit_points() {
        let beats = steps(0, 40500, 500);
        let outgoing = AudioAnalysis { exit_ms: Some(beats[72]), ..track(120.0, &beats, 0.9, 0.5) };
        let incoming = AudioAnalysis { entry_ms: Some(beats[9]), ..track(120.0, &beats, 0.9, 0.5) };
        let planned = plan(&outgoing, &incoming, 16);
        assert!(!planned.fallback_crossfade);
        assert_eq!(planned.outgoing_start_ms, Some(beats[56]));
        assert_eq!(planned.outgoing_end_ms, Some(beats[72]));
        assert_eq!(planned.incoming_start_ms, Some(beats[12]));
    }

    #[test]
    fn uses_detected_four_bar_phrase_boundaries() {
        let beats = steps(0, 50500, 500);
        let boundaries = |first: usize| beats.iter().copied().skip(first).step_by(16).collect::<Vec<_>>();
        let outgoing = AudioAnalysis {
            exit_ms: Some(beats[75]),
            phrase_boundaries_ms: boundaries(8),
            ..track(120.0, &beats, 0.9, 0.5)
        };
        let incoming = AudioAnalysis {
            entry_ms: Some(beats[9]),
            phrase_boundaries_ms: boundaries(4),
            ..track(120.0, &beats, 0.9, 0.5)
        };
        let planned = plan(&outgoing, &incoming, 16);
        assert_eq!(planned.outgoing_start_ms, Some(beats[56]));
        assert_eq!(planned.outgoing_end_ms, Some(beats[72]));
        assert_eq!(planned.incoming_start_ms, Some(beats[20]));
    }

    #[test]
    fn prefers_a_compatible_key() {
        let candidate = |key: &str| Candidate {
            artist: key.into(),
            energy: Some(0.5),
            musical_key: Some(key.into()),
            current_key: Some("C".into()),
            ..Candidate::default()
        };
        let candidates = vec![candidate("D"), candidate("G")];
        assert_eq!(choose_next(&candidates, &[], Some(0.5), Profile::Smooth), Some(1));
    }

    #[test]
    fn shortens_a_vocal_overlap_and_attenuates_a_louder_incoming() {
        let beats = steps(0, 40500, 500);
        let outgoing = AudioAnalysis {
            musical_key: Some("C".into()),
            exit_ms: Some(beats[72]),
            musical_mode: Some("major".into()),
            loudness_db: Some(-14.0),
            exit_vocal_probability: 0.8,
            ..track(120.0, &beats, 0.9, 0.5)
        };
        let incoming = AudioAnalysis {
            musical_key: Some("G".into()),
            entry_ms: Some(beats[4]),
            musical_mode: Some("major".into()),
            loudness_db: Some(-8.0),
            entry_vocal_probability: 0.7,
            ..track(120.0, &beats, 0.9, 0.5)
        };
        let planned = plan(&outgoing, &incoming, 32);
        assert_eq!(planned.beat_count, 8);
        assert_eq!(planned.incoming_gain_db, -1.0);
        assert_eq!(planned.vocal_overlap, 0.7);
    }

    #[test]
    fn matches_the_loudness_at_the_transition_points() {
        let beats = steps(0, 40500, 500);
        let outgoing =
            AudioAnalysis { loudness_db: Some(-14.0), exit_loudness_db: Some(-11.0), ..track(120.0, &beats, 0.9, 0.5) };
        let incoming =
            AudioAnalysis { loudness_db: Some(-6.0), entry_loudness_db: Some(-8.2), ..track(120.0, &beats, 0.9, 0.5) };
        assert_eq!(plan(&outgoing, &incoming, 16).incoming_gain_db, -0.8);
    }

    #[test]
    fn uses_a_deadband_and_caps_the_attenuation() {
        let beats = steps(0, 40500, 500);
        let outgoing = AudioAnalysis { exit_loudness_db: Some(-12.0), ..track(120.0, &beats, 0.9, 0.5) };
        let within = AudioAnalysis { entry_loudness_db: Some(-10.1), ..track(120.0, &beats, 0.9, 0.5) };
        let louder = AudioAnalysis { entry_loudness_db: Some(-6.0), ..track(120.0, &beats, 0.9, 0.5) };
        assert_eq!(plan(&outgoing, &within, 16).incoming_gain_db, 0.0);
        assert_eq!(plan(&outgoing, &louder, 16).incoming_gain_db, -1.0);
    }

    #[test]
    fn an_empty_beat_grid_falls_back_with_its_reason() {
        let outgoing = track(120.0, &[], 0.9, 0.5);
        let incoming = track(120.0, &steps(0, 20000, 500), 0.9, 0.5);
        let planned = plan(&outgoing, &incoming, 16);
        assert!(planned.fallback_crossfade);
        assert_eq!(planned.reason, REASON_GRID);
    }

    #[test]
    fn an_entry_past_the_last_beat_falls_back() {
        let beats = steps(0, 40500, 500);
        let incoming = AudioAnalysis { entry_ms: Some(999_999), ..track(120.0, &beats[..4], 0.9, 0.5) };
        let planned = plan(&track(120.0, &beats, 0.9, 0.5), &incoming, 16);
        assert!(planned.fallback_crossfade);
        assert_eq!(planned.reason, REASON_ENTRY);
    }

    #[test]
    fn folds_tempos_into_the_reference_octave() {
        assert_eq!(normalize_bpm_to_reference(70.0, 140.0), 140.0);
        assert_eq!(normalize_bpm_to_reference(280.0, 140.0), 140.0);
        assert_eq!(normalize_bpm_to_reference(0.0, 140.0), 0.0);
        assert_eq!(normalize_bpm_to_reference(100.0, -1.0), 100.0);
    }

    #[test]
    fn key_distance_follows_the_circle_of_fifths() {
        assert_eq!(key_distance(Some("C"), Some("major"), Some("C"), Some("major")), 0.0);
        assert_eq!(key_distance(Some("C"), Some("major"), Some("G"), Some("major")), 0.12);
        assert_eq!(key_distance(Some("C"), Some("major"), Some("A"), Some("minor")), 0.05);
        assert_eq!(key_distance(Some("C"), None, Some("F"), None), 0.0);
        assert_eq!(key_distance(None, None, Some("F"), None), 0.5);
    }

    #[test]
    fn profile_ids_round_trip() {
        for profile in Profile::ALL {
            assert_eq!(Profile::from_id(profile.id()), profile);
        }
        assert_eq!(Profile::from_id("outro"), Profile::Smooth);
    }

    #[test]
    fn no_candidates_means_no_choice() {
        assert_eq!(choose_next(&[], &[], None, Profile::Smooth), None);
    }
}
