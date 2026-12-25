//! A faixa seguinte que não abriu para a passagem: não se insiste nela.
//!
//! Sem isto, a cada meio segundo até o fim da faixa que toca o programa pedia
//! de novo a mesma faixa que falha, abrindo o arquivo ou a rede à toa. Quem
//! avança sozinho no fim da faixa já trata a falha (pula para a seguinte).

use keytune_audio::Slot;

use crate::app::State;

/// A faixa que falhou e de que faixa em curso ela ia entrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// O player e a carga da faixa que tocava: outra carga, outra faixa.
    outgoing: (Slot, u64),
    incoming: String,
}

impl Failure {
    pub fn new(slot: Slot, load: u64, incoming: &str) -> Self {
        Self { outgoing: (slot, load), incoming: incoming.to_owned() }
    }

    fn is(&self, slot: Slot, load: u64, incoming: &str) -> bool {
        self.outgoing == (slot, load) && self.incoming == incoming
    }
}

/// Anota a falha da faixa que a playlist já aponta como a seguinte.
pub fn remember(state: &State) {
    let (Some(deck), Some(path)) = (&state.deck, state.playing().current_path()) else { return };
    let failure = Failure::new(deck.active_slot(), state.player().load, path);
    super::state::with(|shared| shared.failed_next = Some(failure));
}

/// A faixa que a playlist já aponta como a seguinte já falhou como seguinte desta.
pub fn is_failed(state: &State) -> bool {
    let (Some(deck), Some(path)) = (&state.deck, state.playing().current_path()) else { return false };
    let (slot, load) = (deck.active_slot(), state.player().load);
    super::state::with(|shared| shared.failed_next.as_ref().is_some_and(|failure| failure.is(slot, load, path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_next_track_of_the_same_playing_track_is_remembered() {
        let failure = Failure::new(Slot::First, 4, "b.mp3");
        assert!(failure.is(Slot::First, 4, "b.mp3"));
    }

    #[test]
    fn another_track_playing_or_another_next_track_starts_clean() {
        let failure = Failure::new(Slot::First, 4, "b.mp3");
        assert!(!failure.is(Slot::First, 5, "b.mp3"), "a faixa que toca mudou");
        assert!(!failure.is(Slot::Second, 4, "b.mp3"), "o outro player tem as próprias cargas");
        assert!(!failure.is(Slot::First, 4, "c.mp3"), "a seguinte mudou");
    }
}
