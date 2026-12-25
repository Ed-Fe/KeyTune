//! O AutoDJ no menu de ações da lista (Shift+F10): iniciar a sessão, ajustar a
//! playlist e, numa sessão, as ações do painel (`browser_commands.py`).

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::playlist::Direction;
use wxdragon::prelude::*;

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

/// Acrescenta os itens do AutoDJ ao fim do menu da lista de `tab`.
pub fn extend(app: &App, tab: usize, menu: &Menu) {
    let state = app.state.borrow();
    let Some(found) = state.tabs.get(tab).filter(|found| found.screen.is_none()) else { return };
    let playlist = &found.playlist;
    let is_session = session::is_session(playlist);
    let effective = settings::resolve(&state.settings, &playlist.autodj);
    menu.append_separator();
    let add = |menu: &Menu, entry: Entry, label: String, enabled: bool| {
        let id = FIRST + ALL.iter().position(|other| *other == entry).unwrap_or(0) as i32;
        menu.append(id, &label, "", ItemKind::Normal);
        menu.enable_item(id, enabled);
    };
    add(
        menu,
        Entry::Start,
        tr("Reproduzir playlist com AutoDJ"),
        effective.enabled && playlist.len() > 1 && !is_session,
    );
    add(menu, Entry::Settings, tr("AutoDJ desta playlist..."), !playlist.is_folder_tab());
    if !is_session {
        return;
    }
    let remaining = session::remaining(playlist);
    let next = playlist.peek(Direction::Next, false);
    let can_replace = next.as_deref().is_some_and(|next| remaining.iter().any(|path| path != next));
    let can_recalculate = !remaining.is_empty() || !session::prepared(playlist).is_empty();
    let actions_menu = Menu::builder().build();
    add(&actions_menu, Entry::ReplaceNext, tr("Trocar próxima faixa"), can_replace);
    add(&actions_menu, Entry::Recalculate, tr("Recalcular sequência"), can_recalculate);
    add(&actions_menu, Entry::AddMedia, tr("Adicionar músicas à sessão"), true);
    let toggle = if session::is_paused(playlist) { tr("Retomar preparação") } else { tr("Pausar preparação") };
    add(&actions_menu, Entry::TogglePreparation, toggle, true);
    add(&actions_menu, Entry::Stop, tr("Encerrar AutoDJ e manter sequência"), true);
    menu.append_submenu(actions_menu, &tr("Ações do AutoDJ"), "");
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
