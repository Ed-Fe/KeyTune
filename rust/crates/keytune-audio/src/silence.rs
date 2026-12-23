//! Pular silêncio (`src/player/silence_skip.py`).
//!
//! O MPV marca os silêncios nos metadados de um filtro. Enquanto um dura, o
//! player acelera; quando o som volta, a velocidade volta à escolhida.

use serde_json::Value;

/// Velocidade durante o silêncio.
pub const SKIP_SPEED: f64 = 4.0;

fn in_silence(metadata: &str) -> bool {
    let Ok(data) = serde_json::from_str::<Value>(metadata) else {
        return false;
    };
    let seconds = |key: &str| data.get(key).and_then(Value::as_str).and_then(|text| text.parse::<f64>().ok());
    // O fim do silêncio anterior continua nos metadados quando outro começa.
    match (seconds("lavfi.silence_start"), seconds("lavfi.silence_end")) {
        (Some(start), Some(end)) => end < start,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Decide se o player está num silêncio, sem acreditar em metadados velhos.
///
/// Depois de um salto o MPV repete os do trecho anterior. Os daquele momento
/// viram a referência, e só um relatório diferente dela conta.
#[derive(Debug, Default)]
pub struct SilenceTracker {
    pub active: bool,
    /// Segurado perto do fim de uma faixa que vai ter passagem.
    held: bool,
    last: Option<String>,
    stale: Option<String>,
}

impl SilenceTracker {
    pub fn feed(&mut self, metadata: Option<String>) {
        let fresh = metadata.is_some() && metadata != self.stale;
        self.active = !self.held && fresh && metadata.as_deref().is_some_and(in_silence);
        if metadata.is_some() {
            self.last = metadata;
        }
    }

    /// Salto ou mídia nova.
    pub fn discontinuity(&mut self) {
        self.stale.clone_from(&self.last);
        self.active = false;
    }

    pub fn hold(&mut self, held: bool) {
        if held != self.held {
            self.held = held;
            self.discontinuity();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_reports() {
        let mut tracker = SilenceTracker::default();
        let start = r#"{"lavfi.silence_start":"3.5"}"#.to_owned();
        tracker.feed(Some(start.clone()));
        assert!(tracker.active);
        tracker.feed(Some(r#"{"lavfi.silence_start":"3.5","lavfi.silence_end":"5"}"#.into()));
        assert!(!tracker.active);
        let second = r#"{"lavfi.silence_start":"8","lavfi.silence_end":"5"}"#.to_owned();
        tracker.feed(Some(second.clone()));
        assert!(tracker.active);
        tracker.discontinuity();
        tracker.feed(Some(second));
        assert!(!tracker.active, "metadados de antes do salto não valem");
        tracker.hold(true);
        tracker.feed(Some(start));
        assert!(!tracker.active);
    }
}
