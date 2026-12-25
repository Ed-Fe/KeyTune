//! O planejamento da fila de uma sessão AutoDJ (`queue.py`).

use crate::analysis::AudioAnalysis;
use crate::planner::{self, Candidate, Profile, TransitionPlan};

/// Uma faixa que pode entrar na fila, já analisada.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueCandidate {
    pub path: String,
    pub artist: String,
    pub analysis: AudioAnalysis,
    pub source_index: i64,
}

/// Uma faixa escolhida, com a transição que a liga à anterior.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueSelection {
    pub path: String,
    pub artist: String,
    pub analysis: AudioAnalysis,
    pub plan: TransitionPlan,
}

/// Escolhe até `count` faixas em sequência, cada uma a melhor depois da anterior.
pub fn plan_queue(
    current: &AudioAnalysis,
    candidates: &[QueueCandidate],
    count: usize,
    recent_artists: &[String],
    beats: i64,
    profile: Profile,
) -> Vec<QueueSelection> {
    let mut current_analysis = current.clone();
    let mut recent: Vec<String> = recent_artists.iter().filter(|artist| !artist.is_empty()).cloned().collect();
    let mut remaining: Vec<&QueueCandidate> = candidates.iter().collect();
    let mut selections = Vec::new();

    while !remaining.is_empty() && selections.len() < count {
        let mut scored = Vec::with_capacity(remaining.len());
        let mut plans = Vec::with_capacity(remaining.len());
        for candidate in &remaining {
            let transition = planner::plan(&current_analysis, &candidate.analysis, beats);
            let loudness_delta = match (current_analysis.loudness_db, candidate.analysis.loudness_db) {
                (Some(from), Some(to)) => (from - to).abs(),
                _ => 0.0,
            };
            scored.push(Candidate {
                artist: candidate.artist.clone(),
                energy: Some(candidate.analysis.energy),
                entry_energy: candidate.analysis.entry_energy,
                musical_key: candidate.analysis.musical_key.clone(),
                musical_mode: candidate.analysis.musical_mode.clone(),
                key_confidence: candidate.analysis.key_confidence,
                current_key: current_analysis.musical_key.clone(),
                current_mode: current_analysis.musical_mode.clone(),
                tempo_delta: (transition.tempo_ratio - 1.0).abs(),
                loudness_delta,
                analysis_confidence: current_analysis.confidence.min(candidate.analysis.confidence),
                current_exit_vocal: current_analysis.exit_vocal_probability,
                entry_vocal: candidate.analysis.entry_vocal_probability,
                order_index: candidate.source_index,
                fallback_crossfade: transition.fallback_crossfade,
            });
            plans.push(transition);
        }
        let skip = recent.len().saturating_sub(3);
        let energy = current_analysis.exit_energy.unwrap_or(current_analysis.energy);
        let Some(chosen) = planner::choose_next(&scored, &recent[skip..], Some(energy), profile) else { break };
        let candidate = remaining[chosen];
        selections.push(QueueSelection {
            path: candidate.path.clone(),
            artist: candidate.artist.clone(),
            analysis: candidate.analysis.clone(),
            plan: plans.swap_remove(chosen),
        });
        current_analysis = candidate.analysis.clone();
        if !candidate.artist.is_empty() {
            recent.push(candidate.artist.clone());
        }
        let path = candidate.path.clone();
        remaining.retain(|item| item.path != path);
    }
    selections
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beats() -> Vec<i64> {
        (0..40500).step_by(500).collect()
    }

    fn candidate(path: &str, artist: &str, key: &str, energy: f64, index: i64) -> QueueCandidate {
        QueueCandidate {
            path: path.into(),
            artist: artist.into(),
            analysis: AudioAnalysis {
                musical_key: Some(key.into()),
                musical_mode: Some("major".into()),
                entry_energy: Some(energy),
                ..AudioAnalysis::new(120.0, beats(), 0.9, energy)
            },
            source_index: index,
        }
    }

    #[test]
    fn builds_multiple_compatible_steps() {
        let current = AudioAnalysis {
            musical_key: Some("C".into()),
            musical_mode: Some("major".into()),
            exit_energy: Some(0.5),
            ..AudioAnalysis::new(120.0, beats(), 0.9, 0.5)
        };
        let candidates = vec![
            candidate("f-sharp.mp3", "A", "F♯", 0.8, 0),
            candidate("g.mp3", "B", "G", 0.5, 1),
            candidate("d.mp3", "C", "D", 0.52, 2),
        ];
        let selections = plan_queue(&current, &candidates, 2, &[], 16, Profile::Smooth);
        let paths: Vec<&str> = selections.iter().map(|item| item.path.as_str()).collect();
        assert_eq!(paths, ["g.mp3", "d.mp3"]);
    }

    #[test]
    fn stops_when_the_candidates_run_out() {
        let current = AudioAnalysis::new(120.0, beats(), 0.9, 0.5);
        let candidates = vec![candidate("a.mp3", "A", "C", 0.5, 0)];
        assert_eq!(plan_queue(&current, &candidates, 5, &[], 16, Profile::Smooth).len(), 1);
        assert!(plan_queue(&current, &candidates, 0, &[], 16, Profile::Smooth).is_empty());
        assert!(plan_queue(&current, &[], 5, &[], 16, Profile::Smooth).is_empty());
    }

    #[test]
    fn skips_the_artists_heard_a_moment_ago() {
        let current = AudioAnalysis::new(120.0, beats(), 0.9, 0.5);
        let candidates = vec![candidate("a.mp3", "Mesmo", "C", 0.5, 0), candidate("b.mp3", "Outro", "C", 0.5, 1)];
        let recent = vec!["mesmo".to_owned()];
        let selections = plan_queue(&current, &candidates, 1, &recent, 16, Profile::Smooth);
        assert_eq!(selections[0].path, "b.mp3");
    }
}
