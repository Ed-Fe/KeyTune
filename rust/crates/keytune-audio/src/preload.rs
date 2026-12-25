//! A faixa seguinte carregada parada e muda, à espera da passagem.
//!
//! Sem isto a faixa seguinte só começa a abrir quando a passagem já começou:
//! conectar, baixar o primeiro pedaço e abrir a saída de som do segundo player
//! acontecem juntos, enquanto a que sai está sendo misturada. Aqui só se guarda o
//! que se sabe dela; quem fala com o MPV é o [`crate::Deck`].

use std::time::{Duration, Instant};

/// Passado isto sem ficar pronta, a faixa pré-carregada é abandonada.
pub(crate) const READY_TIMEOUT: Duration = Duration::from_secs(20);

/// A faixa que foi pedida ao player livre.
#[derive(Debug)]
pub(crate) struct Preload {
    /// A carga no player livre, que os eventos dele repetem.
    pub load: u64,
    pub path: String,
    /// De quem é a faixa (a aba), para descartar se a seguinte mudar de dono.
    pub owner: usize,
    /// O MPV já abriu a faixa.
    pub ready: bool,
    requested: Instant,
}

impl Preload {
    pub fn new(load: u64, path: String, owner: usize) -> Self {
        Self { load, path, owner, ready: false, requested: Instant::now() }
    }

    /// Passou do tempo e a faixa ainda não abriu.
    pub fn is_late(&self, now: Instant) -> bool {
        !self.ready && now.saturating_duration_since(self.requested) > READY_TIMEOUT
    }

    /// Serve para a passagem de `path` que começa do início.
    pub fn serves(&self, path: &str, start_ms: i64) -> bool {
        self.ready && start_ms == 0 && self.path == path
    }
}

/// O par (faixa atual, faixa seguinte) cujo pré-carregamento falhou: não se tenta de novo.
#[derive(Debug, Default)]
pub(crate) struct Blocked(Option<(String, String)>);

impl Blocked {
    pub fn set(&mut self, current: &str, next: &str) {
        self.0 = Some((current.to_owned(), next.to_owned()));
    }

    pub fn contains(&self, current: &str, next: &str) -> bool {
        self.0
            .as_ref()
            .is_some_and(|(blocked_current, blocked_next)| blocked_current == current && blocked_next == next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preload_is_late_only_while_it_is_not_ready() {
        let mut preload = Preload::new(3, "b.mp3".into(), 0);
        let start = preload.requested;
        assert!(!preload.is_late(start + Duration::from_secs(19)));
        assert!(preload.is_late(start + Duration::from_secs(21)));
        preload.ready = true;
        assert!(!preload.is_late(start + Duration::from_secs(300)));
    }

    #[test]
    fn only_a_ready_preload_of_the_same_track_from_the_start_is_used() {
        let mut preload = Preload::new(3, "b.mp3".into(), 0);
        assert!(!preload.serves("b.mp3", 0), "ainda abrindo");
        preload.ready = true;
        assert!(preload.serves("b.mp3", 0));
        assert!(!preload.serves("c.mp3", 0));
        assert!(!preload.serves("b.mp3", 500), "a mistura do AutoDJ começa no meio");
    }

    #[test]
    fn a_failed_pair_is_not_tried_again_but_another_one_is() {
        let mut blocked = Blocked::default();
        assert!(!blocked.contains("a.mp3", "b.mp3"));
        blocked.set("a.mp3", "b.mp3");
        assert!(blocked.contains("a.mp3", "b.mp3"));
        assert!(!blocked.contains("a.mp3", "c.mp3"));
        assert!(!blocked.contains("z.mp3", "b.mp3"));
    }
}
