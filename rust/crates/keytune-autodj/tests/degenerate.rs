//! O AutoDJ analisa o que o FFmpeg entregar, inclusive áudio que não é música:
//! nada disso pode derrubar o programa nem devolver números sem sentido.

use keytune_autodj::analyzer::{SAMPLE_RATE, analyze_samples};
use keytune_autodj::mixing::mix_duration_ms;
use keytune_autodj::{AudioAnalysis, plan};

const NEVER: &dyn Fn() -> bool = &|| false;

fn analyze(samples: &[f32]) -> AudioAnalysis {
    analyze_samples(samples, false, NEVER).unwrap_or_else(|_| panic!("cancelada sem pedido"))
}

fn seconds(count: f64) -> usize {
    (count * SAMPLE_RATE as f64) as usize
}

/// Todos os números da análise têm de ser finitos, e as batidas em ordem.
fn check(label: &str, analysis: &AudioAnalysis) {
    let reals = [
        analysis.bpm,
        analysis.confidence,
        analysis.energy,
        analysis.key_confidence,
        analysis.entry_vocal_probability,
        analysis.exit_vocal_probability,
    ];
    assert!(reals.iter().all(|value| value.is_finite()), "{label}: número sem sentido em {analysis:?}");
    let optional = [analysis.entry_energy, analysis.exit_energy, analysis.loudness_db];
    assert!(optional.iter().flatten().all(|value| value.is_finite()), "{label}: {analysis:?}");
    assert!(analysis.beats_ms.windows(2).all(|pair| pair[0] <= pair[1]), "{label}: batidas fora de ordem");
    assert!(analysis.beats_ms.iter().all(|beat| *beat >= 0), "{label}: batida negativa");
    assert!((0.0..=1.0).contains(&analysis.energy), "{label}: energia {}", analysis.energy);
}

#[test]
fn very_short_audio_does_not_panic() {
    for count in [0usize, 1, 2, 100, 511, 512, 513, 1023, 2047, 2048, 2049, 4096, 10_000, 22_050] {
        let samples: Vec<f32> = (0..count).map(|index| ((index * 7) % 13) as f32 / 13.0 - 0.5).collect();
        check(&format!("{count} amostras"), &analyze(&samples));
    }
}

#[test]
fn silence_has_no_rhythm() {
    for length in [1.0, 4.0] {
        let analysis = analyze(&vec![0.0; seconds(length)]);
        check("silêncio", &analysis);
        assert_eq!(analysis.bpm, 0.0, "{analysis:?}");
        assert!(analysis.beats_ms.is_empty() || analysis.confidence < 0.5);
    }
}

#[test]
fn constant_and_extreme_levels_stay_finite() {
    let length = seconds(3.0);
    let cases: Vec<(&str, Vec<f32>)> = vec![
        ("contínuo", vec![0.5; length]),
        ("estourado", (0..length).map(|index| if index % 2 == 0 { 1.0 } else { -1.0 }).collect()),
        ("acima do máximo", (0..length).map(|index| if index % 3 == 0 { 50.0 } else { -50.0 }).collect()),
        ("minúsculo", (0..length).map(|index| ((index % 5) as f32 - 2.0) * 1e-20).collect()),
        ("um estalo", (0..length).map(|index| if index == length / 2 { 1.0 } else { 0.0 }).collect()),
    ];
    for (label, samples) in cases {
        check(label, &analyze(&samples));
    }
}

#[test]
fn broken_samples_do_not_panic() {
    let length = seconds(2.0);
    let nan: Vec<f32> = vec![f32::NAN; length];
    let infinite: Vec<f32> =
        (0..length).map(|index| if index % 2 == 0 { f32::INFINITY } else { f32::NEG_INFINITY }).collect();
    let mixed: Vec<f32> = (0..length).map(|index| if index % 1000 == 0 { f32::NAN } else { 0.25 }).collect();
    for (label, samples) in [("NaN", nan), ("infinito", infinite), ("NaN esparso", mixed)] {
        // O que importa aqui é não cair: os números de um áudio quebrado não têm valor.
        let _ = analyze(&samples);
        let _ = label;
    }
}

#[test]
fn a_degenerate_analysis_plans_a_fallback_instead_of_panicking() {
    let empty = AudioAnalysis::default();
    let odd = AudioAnalysis::new(120.0, vec![], 0.9, 0.5);
    let one = AudioAnalysis::new(120.0, vec![0], 0.9, 0.5);
    let negative =
        AudioAnalysis { entry_ms: Some(-500), exit_ms: Some(-1), ..AudioAnalysis::new(120.0, vec![-500, 0], 0.9, 0.5) };
    let silent = AudioAnalysis::new(0.0, vec![], 0.0, 0.0);
    for outgoing in [&empty, &odd, &one, &negative, &silent] {
        for incoming in [&empty, &odd, &one, &negative, &silent] {
            for beats in [-5, 0, 1, 16, 1000] {
                let transition = plan(outgoing, incoming, beats);
                if !transition.fallback_crossfade {
                    assert!(transition.outgoing_start_ms.is_some() && transition.incoming_start_ms.is_some());
                }
                assert!(transition.tempo_ratio.is_finite() && transition.tempo_ratio > 0.0, "{transition:?}");
            }
        }
    }
}

#[test]
fn the_mix_duration_never_divides_by_nothing() {
    for bpm in [0.0, -120.0, 1e-9, 120.0, f64::NAN, f64::INFINITY] {
        for window in [None, Some((0, 0)), Some((10, 5)), Some((0, 8000))] {
            let duration = mix_duration_ms(window, 16, bpm);
            assert!((0..=30_000).contains(&duration), "{window:?} {bpm}: {duration}");
        }
    }
}
