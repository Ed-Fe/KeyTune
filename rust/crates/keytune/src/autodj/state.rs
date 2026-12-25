//! O que o AutoDJ lembra enquanto o programa roda: o serviço de análise, as
//! transições preparadas e o trabalho de cada sessão.
//!
//! Fica numa `thread_local` própria, só da thread da tela. Quem usa [`with`]
//! não pode chamar a janela de dentro: pegue o que precisa, saia e então aja.

use std::cell::RefCell;
use std::collections::HashMap;

use keytune_autodj::{AudioAnalysis, Request, Service, TransitionPlan};
use keytune_net::youtube::Stop;
use wxdragon::prelude::*;

use super::settings::Effective;

/// A faixa que sai e a que entra.
pub type Pair = (String, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Pending,
    Ready,
    Failed,
}

/// O pedido de preparar a transição de uma dupla de faixas.
pub struct Transition {
    pub id: u64,
    pub state: JobState,
    pub cancel: Request,
    pub plan: Option<TransitionPlan>,
    pub outgoing: Option<AudioAnalysis>,
    pub incoming: Option<AudioAnalysis>,
    pub error: Option<String>,
}

/// A transição que o AutoDJ já preparou e que a passagem pode usar.
#[derive(Debug, Clone)]
pub struct Ready {
    pub pair: Pair,
    pub plan: TransitionPlan,
    pub outgoing: AudioAnalysis,
}

/// O trabalho de uma sessão: a escolha das próximas faixas.
pub struct Fill {
    pub id: u64,
    pub cancel: Request,
}

/// Uma passagem do AutoDJ já pedida ao player, esperando para começar.
#[derive(Debug, Clone, Copy)]
pub struct Mixing {
    pub effective: Effective,
    /// Duração da mistura, para o locutor esperar.
    pub duration_ms: i64,
    /// Já passou o momento de tocar o efeito.
    pub effect_played: bool,
}

#[derive(Default)]
pub struct Shared {
    pub service: Option<Service>,
    pub transitions: HashMap<Pair, Transition>,
    /// Por aba (veja `panel::key`).
    pub fills: HashMap<usize, Fill>,
    /// A última faixa vista em cada sessão, para o histórico.
    pub last_current: HashMap<usize, Option<String>>,
    pub next_id: u64,
    pub mixing: Option<Mixing>,
    /// A dupla cuja passagem não deu para pedir: não insiste.
    pub unmixable: Option<Pair>,
    /// A faixa seguinte que não abriu para a passagem: não insiste nela.
    pub failed_next: Option<super::failed::Failure>,
    pub timer: Option<Timer<Frame>>,
    /// A instalação do FFmpeg em curso.
    pub installing: Option<Stop>,
}

impl Shared {
    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::new(Shared::default());
}

pub fn with<R>(action: impl FnOnce(&mut Shared) -> R) -> R {
    SHARED.with(|shared| action(&mut shared.borrow_mut()))
}

/// O serviço de análise, assim que o cache abriu.
pub fn service() -> Option<Service> {
    with(|shared| shared.service.clone())
}

/// Cancela e esquece todos os pedidos de transição, menos o de `keep`.
pub fn discard_transitions(keep: Option<&Pair>) {
    with(|shared| {
        shared.transitions.retain(|pair, transition| {
            let keeps = Some(pair) == keep;
            if !keeps {
                transition.cancel.cancel();
            }
            keeps
        });
    });
}

/// Cancela a escolha de faixas da sessão da aba `key`.
pub fn cancel_fill(key: usize) {
    with(|shared| {
        if let Some(fill) = shared.fills.remove(&key) {
            fill.cancel.cancel();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transition(state: JobState) -> Transition {
        Transition { id: 1, state, cancel: Request::new(), plan: None, outgoing: None, incoming: None, error: None }
    }

    #[test]
    fn discarding_cancels_everything_but_the_pair_to_keep() {
        let keep: Pair = ("a".into(), "b".into());
        let other: Pair = ("b".into(), "c".into());
        let (kept, dropped) = (transition(JobState::Ready), transition(JobState::Pending));
        let (kept_request, dropped_request) = (kept.cancel.clone(), dropped.cancel.clone());
        with(|shared| {
            shared.transitions.insert(keep.clone(), kept);
            shared.transitions.insert(other, dropped);
        });
        discard_transitions(Some(&keep));
        assert!(!kept_request.was_stopped() && dropped_request.was_stopped());
        assert_eq!(with(|shared| shared.transitions.len()), 1);
        discard_transitions(None);
        assert!(kept_request.was_stopped());
        assert!(with(|shared| shared.transitions.is_empty()));
    }

    #[test]
    fn cancelling_a_fill_stops_its_request() {
        let request = Request::new();
        let id = with(|shared| {
            let id = shared.new_id();
            shared.fills.insert(7, Fill { id, cancel: request.clone() });
            id
        });
        assert!(id > 0);
        cancel_fill(7);
        assert!(request.was_stopped());
        assert!(with(|shared| shared.fills.is_empty()));
    }
}
