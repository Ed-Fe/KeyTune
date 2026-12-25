//! O que a tela mostra da sessão AutoDJ: o painel e o estado de cada faixa da
//! lista (`_refresh_autodj_session_ui`).
//!
//! Só muda a tela quando o texto mudou: o foco fica onde está e o leitor de
//! tela não repete o que já disse.

use std::collections::HashMap;

use keytune_autodj::{AudioAnalysis, Service, TransitionPlan};
use keytune_core::playlist::Playlist;

use super::panel::{self, View};
use super::session;
use super::state::{self, JobState, Pair};
use super::text::{self, Analysis, Counts, Upcoming};
use crate::app::{App, State};

/// O que o pedido de transição de uma dupla diz agora.
struct Snapshot {
    state: JobState,
    plan: Option<TransitionPlan>,
    outgoing: Option<AudioAnalysis>,
    incoming: Option<AudioAnalysis>,
    error: Option<String>,
}

fn snapshot(pair: &Pair) -> Option<Snapshot> {
    state::with(|shared| {
        shared.transitions.get(pair).map(|job| Snapshot {
            state: job.state,
            plan: job.plan.clone(),
            outgoing: job.outgoing.clone(),
            incoming: job.incoming.clone(),
            error: job.error.clone(),
        })
    })
}

/// Os detalhes da próxima transição e como a faixa seguinte aparece na lista.
fn upcoming_text(pair: Option<&Pair>) -> (String, String) {
    let Some(pair) = pair else { return text::transition_description(Upcoming::Waiting) };
    let Some(found) = snapshot(pair) else { return text::transition_description(Upcoming::Analyzing) };
    match (found.state, &found.plan) {
        (JobState::Pending, _) | (JobState::Ready, None) => text::transition_description(Upcoming::Analyzing),
        (JobState::Failed, _) => text::transition_description(Upcoming::Failed(found.error.as_deref())),
        (JobState::Ready, Some(plan)) => text::transition_description(Upcoming::Ready {
            plan,
            outgoing: found.outgoing.as_ref(),
            incoming: found.incoming.as_ref(),
        }),
    }
}

fn analysis_of(service: Option<&Service>, path: &str) -> Analysis {
    service.map_or(Analysis::Unknown, |service| service.status(path).into())
}

/// O que o painel e a lista dizem de uma playlist.
pub struct Summary {
    pub view: View,
    pub statuses: Vec<String>,
}

pub fn summarize(playlist: &Playlist, state: &State, service: Option<&Service>, fetching: bool) -> Option<Summary> {
    if !session::is_session(playlist) {
        return None;
    }
    let current = playlist.current_index().unwrap_or(0);
    let prepared = session::prepared(playlist);
    let remaining = session::remaining(playlist);
    let paused = session::is_paused(playlist);
    let status_of = |path: &str| analysis_of(service, path);
    let analyzed = prepared.iter().filter(|path| status_of(path) == Analysis::Ready).count();
    let failed = prepared.iter().filter(|path| status_of(path) == Analysis::Failed).count();
    let current_failed = playlist.current_path().is_some_and(|path| status_of(path) == Analysis::Failed);
    let counts = Counts {
        paused,
        fetching,
        current_failed,
        source: session::source_title(playlist),
        queued: prepared.len(),
        analyzed,
        failed,
        remaining: remaining.len(),
    };
    let pair = super::jobs::pair_for(playlist, &state.settings);
    let (details, next_status) = upcoming_text(pair.as_ref());
    let items = playlist.items();
    let statuses = text::item_statuses(items.len(), current, &|index| status_of(&items[index]), &next_status);
    let next = playlist.peek(keytune_core::playlist::Direction::Next, false);
    let view = View {
        visible: true,
        summary: text::summary(&counts),
        details,
        preparation_paused: paused,
        can_replace_next: next.as_deref().is_some_and(|next| remaining.iter().any(|path| path != next)),
        can_recalculate: !prepared.is_empty() || !remaining.is_empty(),
    };
    Some(Summary { view, statuses })
}

/// Atualiza o painel e os estados da lista da aba `tab`.
pub fn refresh(app: &App, tab: usize) {
    let service = state::service();
    let (rows, list, summary) = {
        let state = app.state.borrow();
        let Some(found) = state.tabs.get(tab).filter(|found| found.screen.is_none()) else { return };
        let fetching = state::with(|shared| shared.fills.contains_key(&panel::key(&found.rows)));
        (found.rows.clone(), found.page.list, summarize(&found.playlist, &state, service.as_ref(), fetching))
    };
    let Some(summary) = summary else {
        panel::update(&rows, &View::default());
        set_statuses(&rows, &list, HashMap::new());
        return;
    };
    panel::update(&rows, &summary.view);
    set_statuses(&rows, &list, summary.statuses.into_iter().enumerate().collect());
}

/// Põe os estados na lista e redesenha só as linhas que mudaram.
fn set_statuses(
    rows: &std::rc::Rc<std::cell::RefCell<crate::app::Rows>>,
    list: &wxdragon::prelude::ListCtrl,
    wanted: HashMap<usize, String>,
) {
    let changed: Vec<usize> = {
        let mut rows = rows.borrow_mut();
        if rows.statuses == wanted {
            return;
        }
        let mut changed: Vec<usize> =
            wanted.iter().filter(|(row, text)| rows.statuses.get(*row) != Some(*text)).map(|(row, _)| *row).collect();
        changed.extend(rows.statuses.keys().filter(|row| !wanted.contains_key(row)));
        rows.statuses = wanted;
        let shown = rows.labels.len();
        changed.retain(|row| *row < shown);
        changed
    };
    for row in changed {
        list.refresh_item(row as i64);
    }
}

/// Atualiza todas as abas de playlist.
pub fn refresh_all(app: &App) {
    let count = app.state.borrow().tabs.len();
    for tab in 0..count {
        refresh(app, tab);
    }
}

#[cfg(test)]
mod tests {
    use crate::app::Rows;

    #[test]
    fn a_session_track_reads_its_name_then_its_status_then_its_marks() {
        let mut rows = Rows { labels: vec!["Artista - Faixa".into()], current: Some(0), ..Rows::default() };
        assert_eq!(rows.text(0), "▶ Artista - Faixa");
        rows.statuses.insert(0, "tocando".into());
        assert_eq!(rows.text(0), "▶ Artista - Faixa — tocando");
        rows.marks.insert(0, "favorito".into());
        assert_eq!(rows.text(0), "▶ Artista - Faixa — tocando — favorito");
    }
}
