//! A análise do áudio em Rust (`librosa_analyzer.py`, sem Python nem librosa).
//!
//! Recebe amostras mono a 22050 Hz e devolve ritmo, grade de batidas, tom,
//! energia, volume, vozes e os pontos de entrada e saída da mistura. Cada
//! passo repete o do Python; só o que o librosa trazia pronto (STFT, mel,
//! separação harmônica) vem de `dsp`.

use crate::analysis::AudioAnalysis;
use crate::dsp::{Stft, harmonic_magnitudes, mean, mel_bands, percentile, py_round, std_dev};

pub const SAMPLE_RATE: usize = 22_050;
pub const MAX_DURATION_SECONDS: usize = 15 * 60;
pub const HOP: usize = 512;
const N_FFT: usize = 2048;
const N_MELS: usize = 128;
const PHRASE_BEATS: usize = 16;
const MINIMUM_ENTRY_MS: i64 = 4_000;
const FEATURE_BLOCK_SECONDS: usize = 30;
const KEY_WINDOW_SECONDS: usize = 10;
const KEY_WINDOW_COUNT: usize = 3;
const TEMPO_HINT_SECONDS: usize = 30;
const KEY_N_FFT: usize = 4096;
const KEY_HOP: usize = 1024;

pub const KEY_NAMES: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
pub const MAJOR_PROFILE: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
pub const MINOR_PROFILE: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

/// A análise foi cancelada porque o resultado não é mais necessário.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

/// Tudo que se mede quadro a quadro.
pub struct Features {
    /// A força dos ataques (onset strength), um valor por quadro.
    pub onset: Vec<f64>,
    /// O nível (RMS) de cada quadro.
    pub rms: Vec<f64>,
    /// As 12 classes de nota de cada quadro, de 0 a 1.
    pub chroma: Vec<[f64; 12]>,
}

fn round_to(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    py_round(value * scale) / scale
}

fn db(value: f64) -> f64 {
    20.0 * value.max(1e-8).log10()
}

/// Ataques, níveis e notas ao longo da faixa, em blocos de 30 s.
pub fn rhythm_features(samples: &[f32], cancelled: &dyn Fn() -> bool) -> Result<Features, Cancelled> {
    let mut stft = Stft::new(N_FFT, HOP);
    let bins = stft.bins();
    let bands = mel_bands(SAMPLE_RATE as f64, N_FFT, N_MELS);
    let chroma_class: Vec<Option<usize>> = (0..bins)
        .map(|bin| {
            let frequency = bin as f64 * SAMPLE_RATE as f64 / N_FFT as f64;
            (200.0..=4000.0).contains(&frequency).then(|| {
                let pitch = 12.0 * (frequency / 440.0).log2() + 69.0;
                py_round(pitch).rem_euclid(12.0) as usize
            })
        })
        .collect();
    let frame_count = stft.frame_count(samples.len());
    let frames_per_block = (FEATURE_BLOCK_SECONDS * SAMPLE_RATE / HOP).max(1);
    let mut onset = Vec::with_capacity(frame_count);
    let mut rms = Vec::with_capacity(frame_count);
    let mut chroma = Vec::with_capacity(frame_count);
    let mut power = vec![0.0f32; bins];
    let mut previous: Option<Vec<f32>> = None;

    for block_start in (0..frame_count).step_by(frames_per_block) {
        if cancelled() {
            return Err(Cancelled);
        }
        let block_end = (block_start + frames_per_block).min(frame_count);
        let mut block_db = vec![0.0f32; (block_end - block_start) * N_MELS];
        for frame in block_start..block_end {
            stft.power(samples, frame, &mut power);
            let center = (frame * HOP) as i64;
            let (from, to) = (
                (center - (N_FFT / 2) as i64).max(0) as usize,
                ((center + (N_FFT / 2) as i64) as usize).min(samples.len()),
            );
            let energy: f64 =
                samples.get(from..to).unwrap_or_default().iter().map(|&value| f64::from(value).powi(2)).sum();
            rms.push((energy / N_FFT as f64).sqrt());

            let mut classes = [0.0f64; 12];
            for (bin, class) in chroma_class.iter().enumerate() {
                if let Some(class) = class {
                    classes[*class] += f64::from(power[bin]).sqrt();
                }
            }
            let peak = classes.iter().copied().fold(0.0, f64::max);
            if peak > 0.0 {
                classes.iter_mut().for_each(|value| *value /= peak);
            }
            chroma.push(classes);

            let row = &mut block_db[(frame - block_start) * N_MELS..(frame - block_start + 1) * N_MELS];
            for (slot, band) in row.iter_mut().zip(&bands) {
                let mel: f32 =
                    band.weights.iter().zip(&power[band.start..]).map(|(weight, value)| weight * value).sum();
                *slot = 10.0 * mel.max(1e-10).log10();
            }
        }
        // `power_to_db(top_db=80)`: nada abaixo de 80 dB do ponto mais alto do bloco.
        let floor = block_db.iter().copied().fold(f32::MIN, f32::max) - 80.0;
        block_db.iter_mut().for_each(|value| *value = value.max(floor));
        for frame in 0..block_end - block_start {
            let row = &block_db[frame * N_MELS..(frame + 1) * N_MELS];
            let strength = match &previous {
                Some(before) => {
                    row.iter().zip(before).map(|(now, then)| (now - then).max(0.0)).sum::<f32>() / N_MELS as f32
                }
                None => 0.0,
            };
            onset.push(f64::from(strength));
            previous = Some(row.to_vec());
        }
    }
    Ok(Features { onset, rms, chroma })
}

/// O tempo provável, olhando os 30 s do meio da faixa (`librosa.feature.tempo`).
///
/// Soma as autocorrelações de janelas do envelope de ataques e favorece, de
/// leve, os tempos perto de 120 BPM.
pub fn tempo_hint(onset: &[f64]) -> Option<f64> {
    let limit = TEMPO_HINT_SECONDS * SAMPLE_RATE / HOP;
    let start = onset.len().saturating_sub(limit) / 2;
    let section = &onset[start..(start + limit).min(onset.len())];
    let window_length = 384usize;
    if section.len() < 64 {
        return None;
    }
    let window_length = window_length.min(section.len());
    let window: Vec<f64> = (0..window_length)
        .map(|index| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * index as f64 / window_length as f64).cos())
        .collect();
    let maximum_lag = (8 * SAMPLE_RATE / HOP).min(window_length - 1);
    let mut total = vec![0.0f64; maximum_lag + 1];
    let step = (window_length / 3).max(1);
    let mut windows = 0.0;
    for from in (0..=section.len() - window_length).step_by(step) {
        let weighted: Vec<f64> =
            section[from..from + window_length].iter().zip(&window).map(|(value, w)| value * w).collect();
        let mut correlation = vec![0.0f64; maximum_lag + 1];
        for (lag, slot) in correlation.iter_mut().enumerate() {
            *slot = weighted.iter().zip(&weighted[lag..]).map(|(left, right)| left * right).sum();
        }
        let peak = correlation.iter().copied().fold(0.0, f64::max);
        if peak > 0.0 {
            correlation.iter().zip(total.iter_mut()).for_each(|(value, slot)| *slot += value / peak);
            windows += 1.0;
        }
    }
    if windows == 0.0 {
        return None;
    }
    let mut best: Option<(f64, f64)> = None;
    for (lag, &value) in total.iter().enumerate().skip(1) {
        let bpm = 60.0 * SAMPLE_RATE as f64 / (HOP as f64 * lag as f64);
        if bpm > 200.0 {
            continue;
        }
        let prior = -0.5 * (bpm.log2() - 120f64.log2()).powi(2);
        let score = (1.0 + 1e6 * value / windows).ln() + prior;
        if best.is_none_or(|(_, highest)| score > highest) {
            best = Some((bpm, score));
        }
    }
    best.map(|(bpm, _)| bpm).filter(|bpm| bpm.is_finite() && *bpm > 0.0)
}

fn lag_for_bpm(bpm: f64) -> f64 {
    60.0 * SAMPLE_RATE as f64 / (HOP as f64 * bpm)
}

/// Monta a grade de batidas pela autocorrelação dos ataques.
///
/// Devolve o tempo em BPM, os quadros das batidas e a confiança de 0 a 1.
pub fn estimate_beats_from_onsets(onset_envelope: &[f64], tempo_hint: Option<f64>) -> (f64, Vec<usize>, f64) {
    let onset: Vec<f64> = onset_envelope.iter().map(|value| if value.is_finite() { *value } else { 0.0 }).collect();
    let size = onset.len();
    let none = (0.0, Vec::new(), 0.0);
    if size < 4 || onset.iter().copied().fold(f64::MIN, f64::max) == 0.0 {
        return none;
    }
    let minimum_lag = (py_round(lag_for_bpm(200.0)) as usize).max(1);
    let maximum_lag = (size - 1).min(py_round(lag_for_bpm(60.0)) as usize);
    let average = mean(&onset);
    let centered: Vec<f64> = onset.iter().map(|value| value - average).collect();
    let norm = |values: &[f64]| values.iter().map(|value| value * value).sum::<f64>().sqrt();

    let mut scores: Vec<(f64, usize)> = Vec::new();
    for lag in minimum_lag..=maximum_lag {
        let (left, right) = (&centered[..size - lag], &centered[lag..]);
        let denominator = norm(left) * norm(right);
        if denominator != 0.0 {
            scores.push((left.iter().zip(right).map(|(a, b)| a * b).sum::<f64>() / denominator, lag));
        }
    }
    if scores.is_empty() {
        return none;
    }
    let score_at = |lag: usize| scores.iter().find(|(_, candidate)| *candidate == lag).map(|(score, _)| *score);
    let is_peak = |score: f64, lag: usize| {
        score >= lag.checked_sub(1).and_then(score_at).unwrap_or(f64::NEG_INFINITY)
            && score >= score_at(lag + 1).unwrap_or(f64::NEG_INFINITY)
    };

    let (mut best_score, mut integer_lag);
    if let Some(hint) = tempo_hint.filter(|hint| hint.is_finite() && *hint > 0.0) {
        let hinted = py_round(lag_for_bpm(hint));
        integer_lag = hinted.clamp(minimum_lag as f64, maximum_lag as f64) as usize;
        best_score = score_at(integer_lag).unwrap_or(0.0);
        let mut peaks = vec![(best_score, integer_lag)];
        for &(score, lag) in &scores {
            let ratio = integer_lag as f64 / lag as f64;
            let order = py_round(ratio);
            if order >= 2.0 && (ratio - order).abs() <= 0.08 && score >= best_score * 0.5 && is_peak(score, lag) {
                peaks.push((score, lag));
            }
        }
        (best_score, integer_lag) = *peaks.iter().min_by_key(|(_, lag)| *lag).unwrap_or(&(best_score, integer_lag));
    } else {
        let mut raw = scores[0];
        for &(score, lag) in &scores {
            if score > raw.0 || (score == raw.0 && lag > raw.1) {
                raw = (score, lag);
            }
        }
        let mut peaks = vec![raw];
        for &(score, lag) in &scores {
            let ratio = raw.1 as f64 / lag as f64;
            let order = py_round(ratio);
            let related = order >= 2.0 && (ratio - order).abs() <= 0.08;
            if score >= raw.0 * 0.5 && is_peak(score, lag) && related {
                peaks.push((score, lag));
            }
        }
        (best_score, integer_lag) = *peaks.iter().min_by_key(|(_, lag)| *lag).unwrap_or(&raw);
    }

    let left = integer_lag.checked_sub(1).and_then(score_at).unwrap_or(best_score);
    let right = score_at(integer_lag + 1).unwrap_or(best_score);
    let curvature = left - 2.0 * best_score + right;
    let fractional = if curvature.abs() > 1e-9 { 0.5 * (left - right) / curvature } else { 0.0 };
    let best_lag = (integer_lag as f64 + fractional.clamp(-0.5, 0.5)).clamp(minimum_lag as f64, maximum_lag as f64);

    let numbers = (size as f64 / best_lag).ceil() as usize + 1;
    let phases = (py_round(best_lag) as usize).max(1);
    let mut first_frame = 0;
    let mut highest = f64::NEG_INFINITY;
    for phase in 0..phases {
        let total: f64 = (0..numbers)
            .map(|number| py_round(phase as f64 + number as f64 * best_lag) as usize)
            .filter(|&frame| frame < size)
            .map(|frame| onset[frame])
            .sum();
        if total > highest {
            highest = total;
            first_frame = phase;
        }
    }
    let count = ((size - first_frame) as f64 / best_lag).ceil() as usize;
    let mut beat_frames: Vec<usize> = (0..count)
        .map(|number| py_round(first_frame as f64 + number as f64 * best_lag) as usize)
        .filter(|&frame| frame < size)
        .collect();
    beat_frames.dedup();
    let bpm = 60.0 * SAMPLE_RATE as f64 / (HOP as f64 * best_lag);
    let average_score = scores.iter().map(|(score, _)| score).sum::<f64>() / scores.len() as f64;
    let confidence = ((best_score - average_score) / (1.0 - average_score).max(1e-9)).clamp(0.0, 1.0);
    (bpm, beat_frames, confidence)
}

/// Junta a periodicidade com o quanto os ataques caem nas batidas.
pub fn beat_grid_confidence(onset_envelope: &[f64], beat_frames: &[usize], periodicity_confidence: f64) -> f64 {
    let onset: Vec<f64> =
        onset_envelope.iter().map(|value| if value.is_finite() { value.max(0.0) } else { 0.0 }).collect();
    if onset.is_empty() || beat_frames.is_empty() || onset.iter().copied().fold(0.0, f64::max) == 0.0 {
        return 0.0;
    }
    let strengths: Vec<f64> = beat_frames
        .iter()
        .filter(|&&frame| frame < onset.len())
        .map(|&frame| onset[frame.saturating_sub(2)..(frame + 3).min(onset.len())].iter().copied().fold(0.0, f64::max))
        .collect();
    if strengths.is_empty() {
        return 0.0;
    }
    let mut reference = percentile(&onset, 95.0);
    if reference <= 0.0 {
        let positive: Vec<f64> = onset.iter().copied().filter(|value| *value > 0.0).collect();
        reference = if positive.is_empty() { 0.0 } else { mean(&positive) };
    }
    let alignment = (mean(&strengths) / reference.max(1e-9)).min(1.0);
    if !periodicity_confidence.is_finite() {
        return 0.0;
    }
    (periodicity_confidence * alignment).clamp(0.0, 1.0)
}

/// O tom e o modo pelos perfis de Krumhansl. Devolve também a confiança.
pub fn estimate_key(chroma: &[[f64; 12]]) -> (Option<String>, Option<String>, f64) {
    if chroma.is_empty() {
        return (None, None, 0.0);
    }
    let mut vector = [0.0f64; 12];
    for frame in chroma {
        vector.iter_mut().zip(frame).for_each(|(total, value)| *total += value);
    }
    vector.iter_mut().for_each(|value| *value /= chroma.len() as f64);
    if vector.iter().copied().fold(f64::MIN, f64::max) == 0.0 {
        return (None, None, 0.0);
    }
    let average = mean(&vector);
    let spread = std_dev(&vector).max(1e-8);
    let vector: Vec<f64> = vector.iter().map(|value| (value - average) / spread).collect();
    let mut candidates: Vec<(f64, usize, &str)> = Vec::with_capacity(24);
    for (mode, raw) in [("major", MAJOR_PROFILE), ("minor", MINOR_PROFILE)] {
        let (profile_mean, profile_spread) = (mean(&raw), std_dev(&raw).max(1e-8));
        for root in 0..12 {
            let score: f64 =
                (0..12).map(|index| vector[(index + root) % 12] * (raw[index] - profile_mean) / profile_spread).sum();
            candidates.push((score, root, mode));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(a.2)));
    let (best, root, mode) = candidates[0];
    let confidence = ((best - candidates[1].0) / best.abs().max(1e-8)).clamp(0.0, 1.0);
    (Some(KEY_NAMES[root].to_owned()), Some(mode.to_owned()), confidence)
}

/// Onde começam as janelas do tom: início, meio e fim, sem repetir.
pub fn key_window_starts(sample_count: usize, sample_rate: usize) -> Vec<usize> {
    let window = KEY_WINDOW_SECONDS * sample_rate;
    if sample_count == 0 || window == 0 {
        return Vec::new();
    }
    if sample_count <= window || KEY_WINDOW_COUNT <= 1 {
        return vec![0];
    }
    let last = sample_count - window;
    let mut starts: Vec<usize> = (0..KEY_WINDOW_COUNT).map(|index| last * index / (KEY_WINDOW_COUNT - 1)).collect();
    starts.dedup();
    starts
}

/// As notas de uma janela: só a parte harmônica, projetada em 12 classes.
fn window_chroma(window: &[f32]) -> Vec<[f64; 12]> {
    let mut stft = Stft::new(KEY_N_FFT, KEY_HOP);
    let harmonic = harmonic_magnitudes(&stft.magnitudes(window), 15, 31, 4.0);
    let bins = stft.bins();
    let weights: Vec<Option<(usize, f64)>> = (0..bins)
        .map(|bin| {
            let frequency = bin as f64 * SAMPLE_RATE as f64 / KEY_N_FFT as f64;
            (110.0..=5000.0).contains(&frequency).then(|| {
                let pitch = 12.0 * (frequency / 440.0).log2() + 69.0;
                let nearest = py_round(pitch);
                // Canais entre duas notas não dizem qual é a nota.
                (nearest.rem_euclid(12.0) as usize, 0.5 + 0.5 * (2.0 * std::f64::consts::PI * (pitch - nearest)).cos())
            })
        })
        .collect();
    harmonic
        .iter()
        .map(|frame| {
            let mut classes = [0.0f64; 12];
            for (value, weight) in frame.iter().zip(&weights) {
                if let Some((class, weight)) = weight {
                    classes[*class] += f64::from(*value) * weight;
                }
            }
            let peak = classes.iter().copied().fold(0.0, f64::max);
            if peak > 0.0 {
                classes.iter_mut().for_each(|value| *value /= peak);
            }
            classes
        })
        .collect()
}

/// O tom da faixa, por três janelas de 10 s espalhadas por ela.
pub fn estimate_track_key(samples: &[f32], sample_rate: usize) -> (Option<String>, Option<String>, f64) {
    let window_samples = KEY_WINDOW_SECONDS * sample_rate;
    let mut chroma = Vec::new();
    for start in key_window_starts(samples.len(), sample_rate) {
        let window = &samples[start..(start + window_samples).min(samples.len())];
        if !window.is_empty() {
            chroma.extend(window_chroma(window));
        }
    }
    estimate_key(&chroma)
}

/// Qual das 4 batidas de um compasso é a mais acentuada (0 a 3).
pub fn downbeat_offset(beat_frames: &[usize], onset: &[f64], rms: &[f64]) -> usize {
    if beat_frames.len() < 8 {
        return 0;
    }
    let at =
        |values: &[f64], frame: usize| values.get(frame.min(values.len().saturating_sub(1))).copied().unwrap_or(0.0);
    let accents: Vec<f64> = beat_frames.iter().map(|&frame| at(onset, frame) + at(rms, frame)).collect();
    let mut best = (0, f64::NEG_INFINITY);
    for phase in 0..4 {
        let values: Vec<f64> = accents.iter().copied().skip(phase).step_by(4).collect();
        let score = mean(&values);
        if score > best.1 {
            best = (phase, score);
        }
    }
    best.0
}

/// Os pontos onde a música muda de seção, entre as fronteiras de frase.
pub fn structural_boundaries(
    beats_ms: &[i64],
    beat_frames: &[usize],
    downbeat_offset: usize,
    chroma: &[[f64; 12]],
    onset: &[f64],
    rms: &[f64],
) -> Vec<i64> {
    let candidates: Vec<usize> = (downbeat_offset..beats_ms.len()).step_by(PHRASE_BEATS).collect();
    if candidates.len() <= 2 {
        return candidates.iter().map(|&index| beats_ms[index]).collect();
    }
    let at =
        |values: &[f64], frame: usize| values.get(frame.min(values.len().saturating_sub(1))).copied().unwrap_or(0.0);
    let mut features: Vec<[f64; 14]> = beat_frames
        .iter()
        .map(|&frame| {
            let mut row = [0.0f64; 14];
            if let Some(last) = chroma.len().checked_sub(1) {
                row[..12].copy_from_slice(&chroma[frame.min(last)]);
            }
            row[12] = at(onset, frame);
            row[13] = at(rms, frame);
            row
        })
        .collect();
    for column in 0..14 {
        let values: Vec<f64> = features.iter().map(|row| row[column]).collect();
        let (average, spread) = (mean(&values), std_dev(&values));
        let spread = if spread < 1e-8 { 1.0 } else { spread };
        features.iter_mut().for_each(|row| row[column] = (row[column] - average) / spread);
    }
    let average_of = |rows: &[[f64; 14]]| -> Option<[f64; 14]> {
        if rows.is_empty() {
            return None;
        }
        let mut total = [0.0f64; 14];
        for row in rows {
            total.iter_mut().zip(row).for_each(|(sum, value)| *sum += value);
        }
        total.iter_mut().for_each(|value| *value /= rows.len() as f64);
        Some(total)
    };
    let scores: Vec<f64> = candidates
        .iter()
        .map(|&index| {
            let left = average_of(&features[index.saturating_sub(8)..index.min(features.len())]);
            let right = average_of(&features[index.min(features.len())..(index + 8).min(features.len())]);
            match (left, right) {
                (Some(left), Some(right)) => left.iter().zip(&right).map(|(a, b)| (b - a).powi(2)).sum::<f64>().sqrt(),
                _ => 0.0,
            }
        })
        .collect();
    let threshold = if scores.len() > 3 { percentile(&scores[1..scores.len() - 1], 60.0) } else { 0.0 };
    candidates
        .iter()
        .zip(&scores)
        .enumerate()
        .filter(|(position, (_, score))| *position == 0 || *position == candidates.len() - 1 || **score >= threshold)
        .map(|(_, (&index, _))| beats_ms[index])
        .collect()
}

/// Leva um ponto de mistura até a fronteira mais próxima, antes ou depois dele.
pub fn align_mix_point(position_ms: Option<i64>, boundaries_ms: &[i64], after: bool) -> Option<i64> {
    let position = position_ms?;
    if boundaries_ms.is_empty() {
        return position_ms;
    }
    Some(if after {
        boundaries_ms.iter().copied().find(|&value| value >= position).unwrap_or(boundaries_ms[boundaries_ms.len() - 1])
    } else {
        boundaries_ms.iter().rev().copied().find(|&value| value <= position).unwrap_or(boundaries_ms[0])
    })
}

/// O ponto de entrada: a primeira fronteira (ou batida) depois da introdução mínima.
pub fn select_entry_point(
    position_ms: Option<i64>,
    boundaries_ms: &[i64],
    beats_ms: &[i64],
    minimum_ms: i64,
) -> Option<i64> {
    let (Some(&first), Some(&last)) = (beats_ms.first(), beats_ms.last()) else { return position_ms };
    let original = position_ms.unwrap_or(0);
    let target = original.max(minimum_ms);
    let maximum = first.max((last as f64 * 0.4) as i64);
    if target > maximum {
        if original <= maximum {
            return Some(beats_ms.iter().copied().find(|&value| value >= original).unwrap_or(first));
        }
        return Some(beats_ms.iter().rev().copied().find(|&value| value <= maximum).unwrap_or(first));
    }
    let within = |value: &&i64| (target..=maximum).contains(*value);
    if let Some(&boundary) = boundaries_ms.iter().find(within) {
        return Some(boundary);
    }
    if let Some(&beat) = beats_ms.iter().find(within) {
        return Some(beat);
    }
    // Pontos muito curtos precisam continuar tocáveis.
    Some(first)
}

/// A energia (0 a 1) em 8 batidas a partir do ponto, ou até ele.
pub fn energy_around(
    position_ms: Option<i64>,
    beats_ms: &[i64],
    beat_frames: &[usize],
    rms: &[f64],
    forward: bool,
) -> Option<f64> {
    let position = position_ms?;
    if beats_ms.is_empty() || rms.is_empty() {
        return None;
    }
    let mut anchor = 0;
    for (index, beat) in beats_ms.iter().enumerate() {
        if (beat - position).abs() < (beats_ms[anchor] - position).abs() {
            anchor = index;
        }
    }
    let start = if forward { anchor } else { anchor.saturating_sub(7) };
    let end = beat_frames.len().min(if forward { anchor + 8 } else { anchor + 1 });
    let window: Vec<f64> = (start..end).map(|index| rms[beat_frames[index].min(rms.len() - 1)]).collect();
    if window.is_empty() {
        return None;
    }
    Some(round_to(((db(mean(&window)) + 35.0) / 30.0).clamp(0.0, 1.0), 4))
}

/// A janela, em amostras, ao redor de um ponto de mistura: `(início, fim, segundos)`.
fn transition_window(
    position_ms: i64,
    length: usize,
    sample_rate: usize,
    bpm: f64,
    forward: bool,
) -> (usize, usize, f64) {
    let seconds = (8.0 * 60.0 / bpm.max(60.0)).clamp(2.0, 8.0);
    let anchor = (py_round(position_ms as f64 * sample_rate as f64 / 1000.0).max(0.0) as usize).min(length);
    let size = (py_round(seconds * sample_rate as f64) as usize).max(1);
    let start = if forward { anchor } else { anchor.saturating_sub(size) };
    let end = if forward { (anchor + size).min(length) } else { anchor.min(length) };
    (start, end, seconds)
}

/// O volume médio (dB, RMS) na região da transição, sem normalizar a energia.
pub fn loudness_around(
    position_ms: Option<i64>,
    samples: &[f32],
    sample_rate: usize,
    bpm: f64,
    forward: bool,
) -> Option<f64> {
    let position = position_ms?;
    if samples.is_empty() || sample_rate == 0 {
        return None;
    }
    let (start, end, _) = transition_window(position, samples.len(), sample_rate, bpm, forward);
    let window = samples.get(start..end)?;
    if window.is_empty() {
        return None;
    }
    let rms = (window.iter().map(|&value| f64::from(value).powi(2)).sum::<f64>() / window.len() as f64).sqrt();
    rms.is_finite().then(|| round_to(db(rms), 2))
}

/// A chance de haver voz cantada na região: do quanto ela é harmônica e de médios.
pub fn vocal_probability_around(
    position_ms: Option<i64>,
    samples: &[f32],
    sample_rate: usize,
    bpm: f64,
    forward: bool,
) -> f64 {
    let Some(position) = position_ms else { return 0.0 };
    if samples.is_empty() {
        return 0.0;
    }
    let (start, end, _) = transition_window(position, samples.len(), sample_rate, bpm, forward);
    if end <= start {
        return 0.0;
    }
    let mixture = &samples[start..end];
    let mixture_rms =
        (mixture.iter().map(|&value| f64::from(value).powi(2)).sum::<f64>() / mixture.len() as f64).sqrt();
    if mixture_rms <= 1e-8 {
        return 0.0;
    }
    // Um pouco de contexto evita separar a voz na borda da janela da FFT.
    let clip_start = start.saturating_sub(sample_rate);
    let clip_end = (end + sample_rate).min(samples.len());
    let mut stft = Stft::new(N_FFT, HOP);
    let spectrum = stft.magnitudes(&samples[clip_start..clip_end]);
    let harmonic = harmonic_magnitudes(&spectrum, 31, 31, 4.0);
    let first = (start - clip_start) / HOP;
    let last = ((end - clip_start) / HOP + 1).min(spectrum.len());
    if first >= last {
        return 0.0;
    }
    let (mut total, mut kept, mut midband, mut harmonic_sum) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for frame in first..last {
        for (bin, (&all, &part)) in spectrum[frame].iter().zip(&harmonic[frame]).enumerate() {
            total += f64::from(all).powi(2);
            kept += f64::from(part).powi(2);
            harmonic_sum += f64::from(part);
            let frequency = bin as f64 * sample_rate as f64 / N_FFT as f64;
            if (150.0..=4000.0).contains(&frequency) {
                midband += f64::from(part);
            }
        }
    }
    if total <= 0.0 || harmonic_sum <= 0.0 {
        return 0.0;
    }
    let harmonic_ratio = (kept / total).sqrt().min(1.0);
    let midband_ratio = midband / harmonic_sum.max(1e-8);
    round_to(((harmonic_ratio * 0.55 + midband_ratio * 0.45 - 0.30) / 0.55).clamp(0.0, 1.0), 3)
}

/// As primeiras e últimas batidas com som de verdade: onde a música começa e termina.
pub fn mix_points(beats_ms: &[i64], beat_frames: &[usize], rms: &[f64]) -> (Option<i64>, Option<i64>) {
    let (Some(&first), Some(&last)) = (beats_ms.first(), beats_ms.last()) else { return (None, None) };
    if rms.is_empty() || rms.iter().copied().fold(0.0, f64::max) == 0.0 {
        return (Some(first), Some(last));
    }
    let levels: Vec<f64> = beat_frames.iter().map(|&frame| rms[frame.min(rms.len() - 1)]).collect();
    let reference = percentile(&levels, 75.0);
    if reference <= 0.0 {
        return (Some(first), Some(last));
    }
    let threshold = reference * 0.35;
    let is_active = |start: usize, end: usize| {
        let window = &levels[start.min(levels.len())..end.min(levels.len())];
        let needed = ((window.len() as f64 * 0.75).ceil() as usize).max(1);
        !window.is_empty()
            && mean(window) >= threshold
            && window.iter().filter(|&&value| value >= threshold).count() >= needed
    };
    let entry = (0..beats_ms.len()).step_by(4).find(|&index| is_active(index, index + 8)).unwrap_or(0);
    let exit = (0..=(beats_ms.len() - 1) / 4)
        .rev()
        .map(|step| step * 4)
        .find(|&index| is_active(index.saturating_sub(7), index + 1))
        .unwrap_or(beats_ms.len() - 1);
    (Some(beats_ms[entry]), Some(beats_ms[exit]))
}

/// Analisa amostras mono a 22050 Hz. `truncated` diz que o áudio foi cortado em 15 min.
pub fn analyze_samples(
    samples: &[f32],
    truncated: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<AudioAnalysis, Cancelled> {
    if samples.is_empty() {
        return Ok(AudioAnalysis::default());
    }
    let features = rhythm_features(samples, cancelled)?;
    let (onset, rms) = (&features.onset, &features.rms);
    let hint = tempo_hint(onset);
    let (tempo, beat_frames, beat_confidence) = estimate_beats_from_onsets(onset, hint);
    let beats_ms: Vec<i64> = beat_frames
        .iter()
        .map(|&frame| py_round(frame as f64 * HOP as f64 * 1000.0 / SAMPLE_RATE as f64) as i64)
        .collect();
    let valid_frames: Vec<usize> = beat_frames.iter().copied().filter(|&frame| frame < onset.len()).collect();
    let confidence = beat_grid_confidence(onset, &valid_frames, beat_confidence);
    let mean_rms_db = db(mean(rms));
    let energy = ((mean_rms_db + 35.0) / 30.0).clamp(0.0, 1.0);
    let (entry, exit) = mix_points(&beats_ms, &beat_frames, rms);
    let offset = downbeat_offset(&beat_frames, onset, rms);
    let phrase_boundaries_ms: Vec<i64> =
        (offset..beats_ms.len()).step_by(PHRASE_BEATS).map(|index| beats_ms[index]).collect();
    let section_boundaries_ms = structural_boundaries(&beats_ms, &beat_frames, offset, &features.chroma, onset, rms);
    let boundaries = if section_boundaries_ms.is_empty() { &phrase_boundaries_ms } else { &section_boundaries_ms };
    let entry_ms = select_entry_point(entry, boundaries, &beats_ms, MINIMUM_ENTRY_MS);
    let exit_ms = align_mix_point(exit, boundaries, false);
    if cancelled() {
        return Err(Cancelled);
    }
    let (musical_key, musical_mode, key_confidence) = estimate_track_key(samples, SAMPLE_RATE);
    let entry_energy = energy_around(entry_ms, &beats_ms, &beat_frames, rms, true);
    let exit_energy = energy_around(exit_ms, &beats_ms, &beat_frames, rms, false);
    let entry_loudness_db = loudness_around(entry_ms, samples, SAMPLE_RATE, tempo, true);
    let exit_loudness_db = loudness_around(exit_ms, samples, SAMPLE_RATE, tempo, false);
    if cancelled() {
        return Err(Cancelled);
    }
    let entry_vocal_probability = vocal_probability_around(entry_ms, samples, SAMPLE_RATE, tempo, true);
    let exit_vocal_probability = vocal_probability_around(exit_ms, samples, SAMPLE_RATE, tempo, false);
    Ok(AudioAnalysis {
        bpm: round_to(tempo, 2),
        beats_ms,
        confidence: round_to(confidence, 3),
        energy: round_to(energy, 4),
        musical_key,
        entry_ms,
        exit_ms,
        musical_mode,
        key_confidence: round_to(key_confidence, 3),
        downbeat_offset: offset as i64,
        phrase_boundaries_ms,
        section_boundaries_ms,
        entry_energy,
        exit_energy,
        loudness_db: Some(round_to(mean_rms_db, 2)),
        entry_vocal_probability,
        exit_vocal_probability,
        analysis_truncated: truncated,
        entry_loudness_db,
        exit_loudness_db,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const NEVER: &dyn Fn() -> bool = &|| false;

    /// Números de 0 a 1 que se repetem sempre iguais (no lugar de um gerador aleatório).
    fn noise(count: usize, seed: u64) -> Vec<f64> {
        let mut state = seed;
        (0..count)
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (state >> 33) as f64 / (1u64 << 31) as f64
            })
            .collect()
    }

    fn kick(samples: &mut [f32], start: usize, amplitude: f32) {
        for offset in 0..(SAMPLE_RATE / 8).min(samples.len().saturating_sub(start)) {
            let t = offset as f32 / SAMPLE_RATE as f32;
            let phase = 2.0 * PI * (50.0 * t + 100.0 * (1.0 - (-t * 30.0).exp()) / 30.0);
            samples[start + offset] += amplitude * phase.sin() * (-t * 28.0).exp();
        }
    }

    fn hat(samples: &mut [f32], start: usize, amplitude: f32, random: &[f64]) {
        for offset in 0..(SAMPLE_RATE / 40).min(samples.len().saturating_sub(start)) {
            let t = offset as f32 / SAMPLE_RATE as f32;
            let value = random[(start + offset) % random.len()] as f32 * 2.0 - 1.0;
            samples[start + offset] += amplitude * value * (-t * 250.0).exp();
        }
    }

    /// Um bumbo em cada batida e um chimbal entre elas.
    fn drum_track(bpm: f64, seconds: usize) -> Vec<f32> {
        let mut samples = vec![0.0f32; SAMPLE_RATE * seconds];
        let random = noise(4096, 7);
        let period = 60.0 * SAMPLE_RATE as f64 / bpm;
        let mut beat = 0.0;
        while (beat as usize) < samples.len() {
            kick(&mut samples, beat as usize, 0.8);
            hat(&mut samples, (beat + period / 2.0) as usize, 0.3, &random);
            beat += period;
        }
        samples
    }

    fn frames_per_beat(bpm: f64) -> f64 {
        60.0 * SAMPLE_RATE as f64 / (HOP as f64 * bpm)
    }

    #[test]
    fn beat_estimator_avoids_a_tracker() {
        let mut onset = vec![0.0; 440];
        onset.iter_mut().skip(3).step_by(22).for_each(|value| *value = 1.0);
        let (bpm, frames, confidence) = estimate_beats_from_onsets(&onset, None);
        assert!((bpm - 117.45).abs() < 0.01, "{bpm}");
        assert_eq!(&frames[..4], &[3, 25, 47, 69]);
        assert!(confidence > 0.5);
    }

    #[test]
    fn grid_confidence_survives_one_outlier() {
        let mut onset = vec![0.0; 440];
        let frames: Vec<usize> = (3..440).step_by(22).collect();
        frames.iter().for_each(|&frame| onset[frame] = 1.0);
        onset[201] = 30.0;
        assert!(beat_grid_confidence(&onset, &frames, 0.7) >= 0.6);
    }

    #[test]
    fn grid_confidence_rejects_non_finite_input() {
        assert_eq!(beat_grid_confidence(&[f64::NAN, f64::INFINITY, 1.0], &[2], f64::NAN), 0.0);
    }

    #[test]
    fn estimates_mode_and_downbeat_phase() {
        let chroma: Vec<[f64; 12]> = vec![MAJOR_PROFILE];
        let (key, mode, confidence) = estimate_key(&chroma);
        assert_eq!((key.as_deref(), mode.as_deref()), (Some("C"), Some("major")));
        assert!(confidence > 0.0);
        let onset: Vec<f64> = [0.1, 0.2, 1.0, 0.1].repeat(3);
        let frames: Vec<usize> = (0..12).collect();
        assert_eq!(downbeat_offset(&frames, &onset, &[0.0; 12]), 2);
    }

    #[test]
    fn resolves_half_tempo_harmonics() {
        for expected in [120.0, 140.0] {
            let mut onset = vec![0.0; 900];
            for beat in 0..40 {
                let frame = (3.0 + beat as f64 * frames_per_beat(expected)).round_ties_even() as usize;
                onset[frame] = 1.0;
            }
            let (bpm, _, confidence) = estimate_beats_from_onsets(&onset, None);
            assert!((bpm - expected).abs() <= 1.5, "{bpm} != {expected}");
            assert!(confidence > 0.2);
        }
    }

    #[test]
    fn keeps_confidence_for_a_weaker_harmonic() {
        let random = noise(900, 4951);
        let width: usize = 9;
        let mut onset: Vec<f64> = (0..900usize)
            .map(|index| {
                let from = index.saturating_sub(width / 2);
                random[from..(index + width / 2 + 1).min(900)].iter().sum::<f64>()
            })
            .collect();
        for (index, value) in onset.iter_mut().enumerate() {
            *value += 0.25 * (2.0 * std::f64::consts::PI * index as f64 / 40.0).sin();
        }
        let (_, _, confidence) = estimate_beats_from_onsets(&onset, None);
        assert!(confidence > 0.0);
    }

    #[test]
    fn uses_the_tempo_hint_within_safe_limits() {
        let mut onset = vec![0.0; 900];
        onset.iter_mut().skip(3).step_by(20).for_each(|value| *value = 1.0);
        let (bpm, _, confidence) = estimate_beats_from_onsets(&onset, Some(129.2));
        let (upper, _, _) = estimate_beats_from_onsets(&onset, Some(500.0));
        assert!((bpm - 129.2).abs() <= 1.0, "{bpm}");
        assert!(confidence > 0.5);
        assert!(upper <= 200.0);
    }

    #[test]
    fn resolves_a_half_tempo_hint() {
        let mut onset = vec![0.0; 1200];
        for beat in 0..100 {
            let frame = (3.0 + beat as f64 * frames_per_beat(140.0)).round_ties_even() as usize;
            if frame < onset.len() {
                onset[frame] = 1.0;
            }
        }
        let (bpm, _, confidence) = estimate_beats_from_onsets(&onset, Some(70.0));
        assert!((bpm - 140.0).abs() <= 1.5, "{bpm}");
        assert!(confidence > 0.2);
    }

    #[test]
    fn random_onsets_have_no_confidence() {
        let onset = noise(1200, 2026);
        let (_, _, confidence) = estimate_beats_from_onsets(&onset, Some(129.2));
        assert!(confidence < 0.18, "{confidence}");
    }

    #[test]
    fn too_short_or_silent_onsets_give_no_grid() {
        assert_eq!(estimate_beats_from_onsets(&[1.0, 0.0], None).1.len(), 0);
        assert_eq!(estimate_beats_from_onsets(&[0.0; 100], None).0, 0.0);
    }

    #[test]
    fn measures_loudness_without_energy_clipping() {
        let samples = vec![0.5f32; SAMPLE_RATE * 4];
        assert_eq!(loudness_around(Some(0), &samples, SAMPLE_RATE, 120.0, true), Some(-6.02));
        assert_eq!(loudness_around(Some(4000), &samples, SAMPLE_RATE, 120.0, false), Some(-6.02));
        assert_eq!(loudness_around(None, &samples, SAMPLE_RATE, 120.0, true), None);
    }

    #[test]
    fn mix_points_skip_a_weak_intro_and_outro() {
        let beats: Vec<i64> = (0..20000).step_by(500).collect();
        let frames: Vec<usize> = (0..beats.len()).collect();
        let levels: Vec<f64> = [vec![0.01; 8], vec![0.8; 24], vec![0.01; 8]].concat();
        let (entry, exit) = mix_points(&beats, &frames, &levels);
        assert_eq!(entry, Some(beats[8]));
        assert_eq!(exit, Some(beats[32]));
    }

    #[test]
    fn the_entry_uses_a_safe_beat_when_the_next_phrase_is_too_late() {
        let beats: Vec<i64> = (302..16000).step_by(465).collect();
        assert_eq!(select_entry_point(Some(302), &[302, 7733, 15164], &beats, MINIMUM_ENTRY_MS), Some(4022));
    }

    #[test]
    fn the_entry_keeps_the_cue_when_the_minimum_intro_is_too_late() {
        let beats = [500, 1500, 2500, 3500, 4500, 5500];
        assert_eq!(select_entry_point(Some(500), &[500, 3500], &beats, MINIMUM_ENTRY_MS), Some(500));
    }

    #[test]
    fn a_very_short_cue_stays_playable() {
        assert_eq!(select_entry_point(Some(0), &[0, 1000], &[0, 1000, 2000, 3000], MINIMUM_ENTRY_MS), Some(0));
    }

    #[test]
    fn the_entry_does_not_skip_most_of_a_short_track() {
        let beats: Vec<i64> = (0..10000).step_by(500).collect();
        let entry = select_entry_point(Some(0), &[0, 8000], &beats, MINIMUM_ENTRY_MS).unwrap();
        assert!(entry as f64 <= *beats.last().unwrap() as f64 * 0.4);
    }

    #[test]
    fn a_late_energy_cue_is_capped() {
        let beats: Vec<i64> = (0..180000).step_by(500).collect();
        assert_eq!(select_entry_point(Some(120000), &[0, 80000, 160000], &beats, MINIMUM_ENTRY_MS), Some(71500));
    }

    #[test]
    fn an_empty_grid_keeps_the_given_point() {
        assert_eq!(select_entry_point(Some(900), &[], &[], MINIMUM_ENTRY_MS), Some(900));
        assert_eq!(select_entry_point(None, &[], &[], MINIMUM_ENTRY_MS), None);
    }

    #[test]
    fn mix_points_align_to_the_nearest_boundary() {
        assert_eq!(align_mix_point(Some(5000), &[0, 4000, 8000], false), Some(4000));
        assert_eq!(align_mix_point(Some(5000), &[0, 4000, 8000], true), Some(8000));
        assert_eq!(align_mix_point(Some(5000), &[], true), Some(5000));
        assert_eq!(align_mix_point(None, &[0], true), None);
    }

    #[test]
    fn key_windows_are_spread_across_the_recording() {
        assert_eq!(key_window_starts(400, 10), vec![0, 150, 300]);
        assert_eq!(key_window_starts(50, 10), vec![0]);
        assert!(key_window_starts(0, 10).is_empty());
    }

    #[test]
    fn finds_a_phrase_aligned_structural_boundary() {
        let beats: Vec<i64> = (0..40000).step_by(500).collect();
        let frames: Vec<usize> = (0..beats.len()).collect();
        let mut chroma = vec![[0.0f64; 12]; beats.len()];
        for (index, frame) in chroma.iter_mut().enumerate() {
            if index < 40 {
                frame[0] = 1.0;
            } else {
                frame[7] = 1.0;
            }
        }
        let ones = vec![1.0; beats.len()];
        let boundaries = structural_boundaries(&beats, &frames, 0, &chroma, &ones, &ones);
        assert!(boundaries.contains(&beats[32]));
        assert!(boundaries.iter().all(|value| beats.iter().step_by(16).any(|beat| beat == value)));
    }

    #[test]
    fn a_section_change_between_phrases_is_kept() {
        let beats: Vec<i64> = (0..64000).step_by(500).collect();
        let frames: Vec<usize> = (0..beats.len()).collect();
        let mut chroma = vec![[0.0f64; 12]; beats.len()];
        for (index, frame) in chroma.iter_mut().enumerate() {
            frame[if index < 48 { 0 } else { 7 }] = 1.0;
        }
        let ones = vec![1.0; beats.len()];
        let boundaries = structural_boundaries(&beats, &frames, 0, &chroma, &ones, &ones);
        assert!(boundaries.contains(&beats[48]), "{boundaries:?}");
    }

    #[test]
    fn analyzes_a_drum_track_at_the_right_tempo() {
        for bpm in [120.0, 128.0] {
            let samples = drum_track(bpm, 40);
            let analysis = analyze_samples(&samples, false, NEVER).unwrap();
            assert!((analysis.bpm - bpm).abs() <= 2.0, "{} != {bpm}", analysis.bpm);
            assert!(analysis.confidence > 0.3, "{}", analysis.confidence);
            assert!(analysis.beats_ms.len() > 50);
            let spacing = (analysis.beats_ms[10] - analysis.beats_ms[2]) as f64 / 8.0;
            assert!((spacing - 60000.0 / bpm).abs() < 15.0, "{spacing}");
            assert!(analysis.energy > 0.0 && analysis.energy <= 1.0);
            assert!(analysis.entry_ms.is_some() && analysis.exit_ms.is_some());
            assert!(analysis.entry_ms.unwrap() >= 4000 - 600);
            assert!(analysis.loudness_db.is_some());
            assert!(analysis.entry_loudness_db.is_some() && analysis.exit_loudness_db.is_some());
            assert!(!analysis.analysis_truncated);
            assert!(!analysis.phrase_boundaries_ms.is_empty());
        }
    }

    #[test]
    fn the_beat_grid_lands_on_the_drum_hits() {
        let samples = drum_track(120.0, 30);
        let analysis = analyze_samples(&samples, false, NEVER).unwrap();
        // Bumbos e chimbais caem em múltiplos de 250 ms; os ataques aparecem até
        // 46 ms antes, pelo tamanho da janela, e a grade tem de acompanhá-los sem se afastar.
        for beat in analysis.beats_ms.iter().take(40) {
            let local = beat.rem_euclid(250);
            let local = local.min(250 - local);
            assert!(local < 60, "{beat} longe de uma batida");
        }
    }

    #[test]
    fn silence_has_no_beats() {
        let samples = vec![0.0f32; SAMPLE_RATE * 10];
        let analysis = analyze_samples(&samples, false, NEVER).unwrap();
        assert_eq!(analysis.bpm, 0.0);
        assert!(analysis.beats_ms.is_empty());
        assert_eq!(analysis.energy, 0.0);
    }

    #[test]
    fn empty_audio_gives_an_empty_analysis() {
        assert!(analyze_samples(&[], false, NEVER).unwrap().is_empty());
    }

    #[test]
    fn a_cancelled_analysis_stops() {
        let samples = drum_track(120.0, 5);
        assert_eq!(analyze_samples(&samples, false, &|| true), Err(Cancelled));
    }

    #[test]
    fn the_truncation_flag_is_passed_through() {
        let samples = drum_track(120.0, 12);
        assert!(analyze_samples(&samples, true, NEVER).unwrap().analysis_truncated);
    }

    fn chord(frequencies: &[f32], seconds: usize) -> Vec<f32> {
        (0..SAMPLE_RATE * seconds)
            .map(|index| {
                let t = index as f32 / SAMPLE_RATE as f32;
                frequencies
                    .iter()
                    .map(|frequency| {
                        (1..=4)
                            .map(|harmonic| (2.0 * PI * frequency * harmonic as f32 * t).sin() / harmonic as f32)
                            .sum::<f32>()
                    })
                    .sum::<f32>()
                    * 0.1
            })
            .collect()
    }

    #[test]
    fn a_c_major_chord_is_heard_as_c() {
        let samples = chord(&[130.81, 261.63, 329.63, 392.0, 523.25], 12);
        let (key, _, confidence) = estimate_track_key(&samples, SAMPLE_RATE);
        assert_eq!(key.as_deref(), Some("C"));
        assert!(confidence > 0.0);
    }

    #[test]
    fn a_g_major_chord_is_not_heard_as_c() {
        let samples = chord(&[98.0, 196.0, 246.94, 293.66, 392.0], 12);
        let (key, _, _) = estimate_track_key(&samples, SAMPLE_RATE);
        assert_eq!(key.as_deref(), Some("G"));
    }

    #[test]
    fn a_silent_track_has_no_key() {
        assert_eq!(estimate_track_key(&vec![0.0f32; SAMPLE_RATE * 3], SAMPLE_RATE).0, None);
    }

    #[test]
    fn a_sustained_tone_sounds_more_vocal_than_drums() {
        let tone = chord(&[220.0, 440.0], 10);
        let drums = drum_track(120.0, 10);
        let sung = vocal_probability_around(Some(1000), &tone, SAMPLE_RATE, 120.0, true);
        let struck = vocal_probability_around(Some(1000), &drums, SAMPLE_RATE, 120.0, true);
        assert!(sung > struck, "{sung} <= {struck}");
        assert_eq!(vocal_probability_around(None, &tone, SAMPLE_RATE, 120.0, true), 0.0);
        assert_eq!(vocal_probability_around(Some(0), &[0.0; 100], SAMPLE_RATE, 120.0, true), 0.0);
    }

    #[test]
    fn the_tempo_hint_follows_the_pulse() {
        let mut onset = vec![0.0; 2000];
        onset.iter_mut().skip(3).step_by(20).for_each(|value| *value = 1.0);
        let hint = tempo_hint(&onset).unwrap();
        // Pode vir a metade ou o dobro: a grade resolve a oitava.
        let folded = crate::planner::normalize_bpm_to_reference(hint, 129.2);
        assert!((folded - 129.2).abs() < 3.0, "{hint}");
        assert_eq!(tempo_hint(&[0.0; 10]), None);
    }
}
