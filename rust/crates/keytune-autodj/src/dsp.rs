//! Peças de processamento de sinal da análise: STFT, mel, filtros de mediana.
//!
//! Fazem o papel do `librosa` que o Python usa, só com o que a análise precisa.

use std::f32::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// O arredondamento do Python (`round`) e do NumPy (`rint`): meio vai para o par.
pub fn py_round(value: f64) -> f64 {
    value.round_ties_even()
}

/// `numpy.percentile` com interpolação linear. `q` de 0 a 100.
pub fn percentile(values: &[f64], q: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let position = (sorted.len() - 1) as f64 * q / 100.0;
    let (low, high) = (position.floor() as usize, position.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (position - low as f64)
}

pub fn mean(values: &[f64]) -> f64 {
    if values.is_empty() { 0.0 } else { values.iter().sum::<f64>() / values.len() as f64 }
}

/// O desvio padrão da população, como `numpy.std`.
pub fn std_dev(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let average = mean(values);
    (values.iter().map(|value| (value - average).powi(2)).sum::<f64>() / values.len() as f64).sqrt()
}

/// A janela de Hann periódica, a mesma do `librosa.stft`.
fn hann(size: usize) -> Vec<f32> {
    (0..size).map(|index| 0.5 - 0.5 * (2.0 * PI * index as f32 / size as f32).cos()).collect()
}

/// Uma STFT centrada: o quadro `t` olha para as amostras ao redor de `t * hop`.
pub struct Stft {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    pub n_fft: usize,
    pub hop: usize,
    buffer: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Stft {
    pub fn new(n_fft: usize, hop: usize) -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(n_fft);
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        Self { fft, window: hann(n_fft), n_fft, hop, buffer: vec![Complex::new(0.0, 0.0); n_fft], scratch }
    }

    pub fn bins(&self) -> usize {
        self.n_fft / 2 + 1
    }

    /// Quantos quadros há em `length` amostras.
    pub fn frame_count(&self, length: usize) -> usize {
        1 + length / self.hop
    }

    /// A potência (|X|²) do quadro `frame`, nos `bins()` primeiros canais.
    pub fn power(&mut self, samples: &[f32], frame: usize, out: &mut [f32]) {
        let start = (frame * self.hop) as i64 - (self.n_fft / 2) as i64;
        for (index, slot) in self.buffer.iter_mut().enumerate() {
            let position = start + index as i64;
            let value = if position >= 0 { samples.get(position as usize).copied().unwrap_or(0.0) } else { 0.0 };
            *slot = Complex::new(value * self.window[index], 0.0);
        }
        self.fft.process_with_scratch(&mut self.buffer, &mut self.scratch);
        for (slot, value) in out.iter_mut().zip(self.buffer.iter()) {
            *slot = value.norm_sqr();
        }
    }

    /// Os módulos de todos os quadros de `samples`.
    pub fn magnitudes(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        let bins = self.bins();
        let mut frames = Vec::with_capacity(self.frame_count(samples.len()));
        for frame in 0..self.frame_count(samples.len()) {
            let mut power = vec![0.0f32; bins];
            self.power(samples, frame, &mut power);
            for value in &mut power {
                *value = value.sqrt();
            }
            frames.push(power);
        }
        frames
    }
}

fn hz_to_mel(hz: f64) -> f64 {
    let (f_sp, min_log_hz) = (200.0 / 3.0, 1000.0);
    let min_log_mel = min_log_hz / f_sp;
    let log_step = 6.4f64.ln() / 27.0;
    if hz >= min_log_hz { min_log_mel + (hz / min_log_hz).ln() / log_step } else { hz / f_sp }
}

fn mel_to_hz(mel: f64) -> f64 {
    let (f_sp, min_log_hz) = (200.0 / 3.0, 1000.0);
    let min_log_mel = min_log_hz / f_sp;
    let log_step = 6.4f64.ln() / 27.0;
    if mel >= min_log_mel { min_log_hz * (log_step * (mel - min_log_mel)).exp() } else { mel * f_sp }
}

/// Um filtro triangular da escala mel: a partir de `start`, um peso por canal.
pub struct MelBand {
    pub start: usize,
    pub weights: Vec<f32>,
}

/// O banco de filtros mel de `librosa.filters.mel` (escala Slaney, norma Slaney).
pub fn mel_bands(sample_rate: f64, n_fft: usize, n_mels: usize) -> Vec<MelBand> {
    let bins = n_fft / 2 + 1;
    let frequencies: Vec<f64> = (0..bins).map(|bin| bin as f64 * sample_rate / n_fft as f64).collect();
    let (low, high) = (hz_to_mel(0.0), hz_to_mel(sample_rate / 2.0));
    let edges: Vec<f64> =
        (0..n_mels + 2).map(|index| mel_to_hz(low + (high - low) * index as f64 / (n_mels + 1) as f64)).collect();
    (0..n_mels)
        .map(|band| {
            let (left, center, right) = (edges[band], edges[band + 1], edges[band + 2]);
            let norm = 2.0 / (right - left);
            let mut start = None;
            let mut weights = Vec::new();
            for (bin, &frequency) in frequencies.iter().enumerate() {
                let rising = (frequency - left) / (center - left);
                let falling = (right - frequency) / (right - center);
                let weight = rising.min(falling).max(0.0) * norm;
                if weight > 0.0 {
                    start.get_or_insert(bin);
                    weights.push(weight as f32);
                } else if start.is_some() {
                    break;
                }
            }
            MelBand { start: start.unwrap_or(0), weights }
        })
        .collect()
}

/// A mediana dos valores em `window`, alterando a ordem deles.
fn median(window: &mut [f32]) -> f32 {
    let middle = window.len() / 2;
    let (_, value, _) = window.select_nth_unstable_by(middle, |a, b| a.total_cmp(b));
    *value
}

/// Separa o harmônico do percussivo (HPSS) e devolve o módulo só do harmônico.
///
/// A mediana no tempo realça o que se sustenta; a mediana na frequência, o que
/// é um estalo. A máscara suave dá ao harmônico só o que supera `margin` vezes
/// o percussivo, como em `librosa.effects.harmonic(margin=...)`.
pub fn harmonic_magnitudes(
    frames: &[Vec<f32>],
    time_kernel: usize,
    frequency_kernel: usize,
    margin: f32,
) -> Vec<Vec<f32>> {
    let count = frames.len();
    let Some(bins) = frames.first().map(Vec::len) else { return Vec::new() };
    let (half_time, half_frequency) = (time_kernel / 2, frequency_kernel / 2);
    let mut window = Vec::with_capacity(time_kernel.max(frequency_kernel));
    let mut harmonic = vec![vec![0.0f32; bins]; count];
    for bin in 0..bins {
        for frame in 0..count {
            window.clear();
            for offset in frame.saturating_sub(half_time)..(frame + half_time + 1).min(count) {
                window.push(frames[offset][bin]);
            }
            harmonic[frame][bin] = median(&mut window);
        }
    }
    let mut result = vec![vec![0.0f32; bins]; count];
    for frame in 0..count {
        for bin in 0..bins {
            window.clear();
            window.extend_from_slice(
                &frames[frame][bin.saturating_sub(half_frequency)..(bin + half_frequency + 1).min(bins)],
            );
            let percussive = median(&mut window) * margin;
            let h = harmonic[frame][bin];
            let (h2, p2) = (h * h, percussive * percussive);
            let mask = if h2 + p2 > 0.0 { h2 / (h2 + p2) } else { 0.0 };
            result[frame][bin] = frames[frame][bin] * mask;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_like_python() {
        assert_eq!(py_round(0.5), 0.0);
        assert_eq!(py_round(1.5), 2.0);
        assert_eq!(py_round(2.5), 2.0);
        assert_eq!(py_round(-0.5), 0.0);
    }

    #[test]
    fn percentile_interpolates_like_numpy() {
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 50.0), 2.5);
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 75.0), 3.25);
        assert_eq!(percentile(&[5.0], 95.0), 5.0);
        assert_eq!(percentile(&[], 50.0), 0.0);
    }

    #[test]
    fn a_pure_tone_peaks_at_its_bin() {
        let sample_rate = 22050.0f32;
        let tone: Vec<f32> = (0..22050).map(|n| (2.0 * PI * 1000.0 * n as f32 / sample_rate).sin()).collect();
        let mut stft = Stft::new(2048, 512);
        let mut power = vec![0.0f32; stft.bins()];
        stft.power(&tone, 10, &mut power);
        let peak = power.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        let expected = (1000.0 / (sample_rate / 2048.0)).round() as usize;
        assert!(peak.abs_diff(expected) <= 1, "{peak} != {expected}");
    }

    #[test]
    fn mel_bands_cover_the_spectrum_with_the_slaney_scale() {
        let bands = mel_bands(22050.0, 2048, 128);
        assert_eq!(bands.len(), 128);
        assert!(bands.iter().all(|band| !band.weights.is_empty()));
        assert!(bands.windows(2).all(|pair| pair[0].start <= pair[1].start));
        assert!((hz_to_mel(1000.0) - 15.0).abs() < 1e-9);
        assert!((mel_to_hz(hz_to_mel(4321.0)) - 4321.0).abs() < 1e-6);
    }

    #[test]
    fn hpss_keeps_a_sustained_tone_and_drops_a_click() {
        let mut frames = vec![vec![0.0f32; 64]; 40];
        for frame in &mut frames {
            frame[10] = 1.0;
        }
        frames[20] = vec![1.0; 64];
        let harmonic = harmonic_magnitudes(&frames, 9, 9, 4.0);
        assert!(harmonic[5][10] > 0.9);
        assert!(harmonic[20][40] < 0.1);
    }
}
