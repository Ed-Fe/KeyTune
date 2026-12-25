//! O resultado da análise de uma faixa (`analyzer.py`).
//!
//! Os nomes dos campos são os do Python: o cache guarda a mesma carga em JSON.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Aceita `4000` e `4000.0`: o Python às vezes grava inteiros como decimais.
fn whole(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_f64().filter(|number| number.is_finite()).map(|number| number.round() as i64))
}

fn lenient_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?.as_ref().and_then(whole).unwrap_or(0))
}

fn lenient_option<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?.as_ref().and_then(whole))
}

fn lenient_list<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<i64>, D::Error> {
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value
        .as_ref()
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(whole).collect())
        .unwrap_or_default())
}

fn lenient_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?.and_then(|value| value.as_str().map(str::to_owned)))
}

fn lenient_real<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?.and_then(|value| value.as_f64()).unwrap_or(0.0))
}

fn lenient_real_option<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?.and_then(|value| value.as_f64()))
}

fn lenient_flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?.is_some_and(|value| match value {
        Value::Bool(flag) => flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        _ => false,
    }))
}

/// O que o AutoDJ sabe de uma faixa: ritmo, tom, energia e pontos de mistura.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioAnalysis {
    #[serde(deserialize_with = "lenient_real")]
    pub bpm: f64,
    #[serde(deserialize_with = "lenient_list")]
    pub beats_ms: Vec<i64>,
    #[serde(deserialize_with = "lenient_real")]
    pub confidence: f64,
    #[serde(deserialize_with = "lenient_real")]
    pub energy: f64,
    #[serde(deserialize_with = "lenient_text")]
    pub musical_key: Option<String>,
    #[serde(deserialize_with = "lenient_option")]
    pub entry_ms: Option<i64>,
    #[serde(deserialize_with = "lenient_option")]
    pub exit_ms: Option<i64>,
    #[serde(deserialize_with = "lenient_text")]
    pub musical_mode: Option<String>,
    #[serde(deserialize_with = "lenient_real")]
    pub key_confidence: f64,
    #[serde(deserialize_with = "lenient_number")]
    pub downbeat_offset: i64,
    #[serde(deserialize_with = "lenient_list")]
    pub phrase_boundaries_ms: Vec<i64>,
    #[serde(deserialize_with = "lenient_list")]
    pub section_boundaries_ms: Vec<i64>,
    #[serde(deserialize_with = "lenient_real_option")]
    pub entry_energy: Option<f64>,
    #[serde(deserialize_with = "lenient_real_option")]
    pub exit_energy: Option<f64>,
    #[serde(deserialize_with = "lenient_real_option")]
    pub loudness_db: Option<f64>,
    #[serde(deserialize_with = "lenient_real")]
    pub entry_vocal_probability: f64,
    #[serde(deserialize_with = "lenient_real")]
    pub exit_vocal_probability: f64,
    #[serde(deserialize_with = "lenient_flag")]
    pub analysis_truncated: bool,
    #[serde(deserialize_with = "lenient_real_option")]
    pub entry_loudness_db: Option<f64>,
    #[serde(deserialize_with = "lenient_real_option")]
    pub exit_loudness_db: Option<f64>,
}

impl AudioAnalysis {
    /// `AudioAnalysis(bpm, beats, confidence, energy)` do Python.
    pub fn new(bpm: f64, beats_ms: Vec<i64>, confidence: f64, energy: f64) -> Self {
        Self { bpm, beats_ms, confidence, energy, ..Self::default() }
    }

    /// Sem ritmo nem batidas: a análise de um áudio vazio.
    pub fn is_empty(&self) -> bool {
        self.bpm <= 0.0 && self.beats_ms.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_python_wrote() {
        let text = r#"{"bpm": 120, "beats_ms": [0, 500.0, 1000], "confidence": 0.9, "energy": 0.5,
            "musical_key": "C", "entry_ms": 4000, "exit_ms": null, "musical_mode": "major",
            "key_confidence": 0.4, "downbeat_offset": 2, "phrase_boundaries_ms": [0, 8000],
            "section_boundaries_ms": [], "entry_energy": 0.4, "exit_energy": null, "loudness_db": -14.2,
            "entry_vocal_probability": 0.1, "exit_vocal_probability": 0.0, "analysis_truncated": false,
            "entry_loudness_db": null, "exit_loudness_db": -12}"#;
        let analysis: AudioAnalysis = serde_json::from_str(text).unwrap();
        assert_eq!(analysis.bpm, 120.0);
        assert_eq!(analysis.beats_ms, vec![0, 500, 1000]);
        assert_eq!(analysis.musical_key.as_deref(), Some("C"));
        assert_eq!(analysis.exit_ms, None);
        assert_eq!(analysis.entry_ms, Some(4000));
        assert_eq!(analysis.downbeat_offset, 2);
        assert_eq!(analysis.exit_loudness_db, Some(-12.0));
        assert!(!analysis.analysis_truncated);
    }

    #[test]
    fn missing_fields_take_the_defaults() {
        let analysis: AudioAnalysis = serde_json::from_str(r#"{"bpm": 90, "beats_ms": [1, 2]}"#).unwrap();
        assert_eq!(analysis.bpm, 90.0);
        assert_eq!(analysis.confidence, 0.0);
        assert!(analysis.phrase_boundaries_ms.is_empty());
        assert_eq!(analysis.entry_vocal_probability, 0.0);
    }

    #[test]
    fn an_empty_analysis_is_recognised() {
        assert!(AudioAnalysis::default().is_empty());
        assert!(!AudioAnalysis::new(120.0, vec![0], 0.5, 0.5).is_empty());
    }

    #[test]
    fn round_trips_through_json() {
        let analysis = AudioAnalysis {
            musical_key: Some("F♯".into()),
            entry_ms: Some(1200),
            loudness_db: Some(-9.5),
            ..AudioAnalysis::new(128.0, vec![100, 568], 0.7, 0.6)
        };
        let text = serde_json::to_string(&analysis).unwrap();
        assert_eq!(serde_json::from_str::<AudioAnalysis>(&text).unwrap(), analysis);
    }
}
