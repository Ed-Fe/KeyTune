//! O AutoDJ no menu de ações da lista (Shift+F10): iniciar a sessão, ajustar a
//! playlist e, numa sessão, as ações do painel (`browser_commands.py`).

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::playlist::Direction;

use super::{actions, session, settings};
use crate::app::App;

const FIRST: i32 = 7800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Start,
    Settings,
    ReplaceNext,
    Recalculate,
    AddMedia,
    TogglePreparation,
    Stop,
}

const ALL: [Entry; 7] = [
    Entry::Start,
    Entry::Settings,
    Entry::ReplaceNext,
    Entry::Recalculate,
    Entry::AddMedia,
    Entry::TogglePreparation,
    Entry::Stop,
];

/// Um item do AutoDJ no menu de ações da lista. O `id` é o que `selected` entende.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: i32,
    pub text: String,
    pub enabled: bool,
}

fn item(entry: Entry, text: String, enabled: bool) -> Item {
    Item { id: FIRST + ALL.iter().position(|other| *other == entry).unwrap_or(0) as i32, text, enabled }
}

/// "Reproduzir playlist com AutoDJ" e "AutoDJ desta playlist...", para a lista de `tab`.
pub fn start_items(app: &App, tab: usize) -> Vec<Item> {
    let state = app.state.borrow();
    let Some(found) = state.tabs.get(tab).filter(|found| found.screen.is_none()) else { return Vec::new() };
    let playlist = &found.playlist;
    let effective = settings::resolve(&state.settings, &playlist.autodj);
    vec![
        item(
            Entry::Start,
            tr("Reproduzir playlist com AutoDJ"),
            effective.enabled && playlist.len() > 1 && !session::is_session(playlist),
        ),
        item(Entry::Settings, tr("AutoDJ desta playlist..."), !playlist.is_folder_tab()),
    ]
}

/// Os itens de "Ações do AutoDJ" da lista de `tab`: vazio se a playlist não tem uma sessão.
pub fn session_items(app: &App, tab: usize) -> Vec<Item> {
    let state = app.state.borrow();
    let Some(found) = state.tabs.get(tab).filter(|found| found.screen.is_none()) else { return Vec::new() };
    let playlist = &found.playlist;
    if !session::is_session(playlist) {
        return Vec::new();
    }
    let remaining = session::remaining(playlist);
    let next = playlist.peek(Direction::Next, false);
    let can_replace = next.as_deref().is_some_and(|next| remaining.iter().any(|path| path != next));
    let can_recalculate = !remaining.is_empty() || !session::prepared(playlist).is_empty();
    let toggle = if session::is_paused(playlist) { tr("Retomar preparação") } else { tr("Pausar preparação") };
    vec![
        item(Entry::ReplaceNext, tr("Trocar próxima faixa"), can_replace),
        item(Entry::Recalculate, tr("Recalcular sequência"), can_recalculate),
        item(Entry::AddMedia, tr("Adicionar músicas à sessão"), true),
        item(Entry::TogglePreparation, toggle, true),
        item(Entry::Stop, tr("Encerrar AutoDJ e manter sequência"), true),
    ]
}

/// Trata a escolha de um item deste menu. `false` se o item não é daqui.
pub fn selected(app: &Rc<App>, id: i32) -> bool {
    let Some(entry) = usize::try_from(id - FIRST).ok().and_then(|index| ALL.get(index)) else { return false };
    match entry {
        Entry::Start => actions::start_session(app),
        Entry::Settings => actions::open_dialog(app),
        Entry::ReplaceNext => actions::replace_next(app),
        Entry::Recalculate => actions::recalculate(app),
        Entry::AddMedia => actions::add_media(app),
        Entry::TogglePreparation => actions::toggle_preparation(app),
        Entry::Stop => actions::stop_session(app),
    }
    super::update_menu(app);
    true
}
