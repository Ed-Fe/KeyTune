//! As ações que os plugins põem no submenu "Ações de plugins".
//!
//! O menu inteiro é refeito a cada mudança: é pequeno e assim a ordem fica sempre a
//! mesma, com ou sem a troca de atalhos que recria a barra de menus.

use keytune_plugins::service::Contribution;
use serde_json::json;
use wxdragon::prelude::*;

use super::{State, with_state};
use crate::app::App;

/// Os ids de menu dos plugins: acima dos comandos (6000...) e dos menus de contexto (7000...).
const FIRST_ITEM: i32 = 9000;
const MAX_ITEMS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub plugin_id: String,
    pub contribution: Contribution,
}

/// Um item, ou um submenu com os seus itens. Os números apontam para `Entry`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Item { label: String, entry: usize },
    Group { label: String, items: Vec<(String, usize)> },
}

/// A ordem do menu: na ordem em que chegaram, com cada submenu no lugar do primeiro item dele.
pub fn plan(entries: &[Entry]) -> Vec<Slot> {
    let mut slots: Vec<Slot> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let contribution = &entry.contribution;
        if contribution.submenu.is_empty() {
            slots.push(Slot::Item { label: contribution.label.clone(), entry: index });
            continue;
        }
        let existing = slots.iter_mut().find_map(|slot| match slot {
            Slot::Group { label, items } if *label == contribution.submenu => Some(items),
            _ => None,
        });
        match existing {
            Some(items) => items.push((contribution.label.clone(), index)),
            None => slots.push(Slot::Group {
                label: contribution.submenu.clone(),
                items: vec![(contribution.label.clone(), index)],
            }),
        }
    }
    slots
}

/// O submenu "Ações de plugins" da barra de menus.
fn extensions_menu(app: &App) -> Option<Menu> {
    let bar = app.ui.frame.get_menu_bar()?;
    let manage = crate::menu::id_for("manage_plugins")?;
    let (_, plugins) = bar.find_item_and_menu(manage)?;
    plugins.get_menu_items().into_iter().find_map(|item| item.get_sub_menu())
}

fn append(menu: &Menu, label: &str, entry: usize, actions: &mut Vec<usize>) {
    if actions.len() >= MAX_ITEMS {
        return;
    }
    menu.append(FIRST_ITEM + actions.len() as i32, label, "", ItemKind::Normal);
    actions.push(entry);
}

/// Refaz o submenu com as ações de todos os plugins em execução.
pub fn sync(app: &App) {
    let Some(menu) = extensions_menu(app) else { return };
    for item in menu.get_menu_items() {
        menu.delete_item(&item);
    }
    let entries = with_state(|state| state.entries.clone());
    let mut actions = Vec::new();
    for slot in plan(&entries) {
        match slot {
            Slot::Item { label, entry } => append(&menu, &label, entry, &mut actions),
            Slot::Group { label, items } => {
                let submenu = Menu::builder().build();
                for (item, entry) in items {
                    append(&submenu, &item, entry, &mut actions);
                }
                menu.append_submenu(submenu, &label, "");
            }
        }
    }
    with_state(|state| state.actions = actions);
}

pub fn add(state: &mut State, plugin_id: String, contribution: Contribution) {
    let duplicate =
        state.entries.iter().any(|entry| entry.plugin_id == plugin_id && entry.contribution.id == contribution.id);
    if !duplicate {
        state.entries.push(Entry { plugin_id, contribution });
    }
}

pub fn remove(state: &mut State, plugin_id: &str) {
    state.entries.retain(|entry| entry.plugin_id != plugin_id);
}

/// O clique num item do menu. `false` se o id não é de um plugin.
pub fn selected(app: &App, id: i32) -> bool {
    let Some(position) = usize::try_from(id - FIRST_ITEM).ok() else { return false };
    let target = with_state(|state| {
        let entry = state.actions.get(position).and_then(|index| state.entries.get(*index))?;
        Some((entry.plugin_id.clone(), entry.contribution.id.clone()))
    });
    let Some((plugin_id, action)) = target else { return false };
    let sent =
        super::service().is_some_and(|service| service.send_event(&plugin_id, "ui.action", json!({"id": action})));
    if !sent {
        app.announce(keytune_core::i18n::tr("O processo do plugin não está disponível."), crate::app::Notice::Errors);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(plugin: &str, id: &str, label: &str, submenu: &str) -> Entry {
        Entry {
            plugin_id: plugin.to_owned(),
            contribution: Contribution {
                kind: "menu".to_owned(),
                id: id.to_owned(),
                label: label.to_owned(),
                submenu: submenu.to_owned(),
            },
        }
    }

    #[test]
    fn submenus_appear_where_their_first_item_arrived() {
        let entries = [
            entry("a", "um", "Um", ""),
            entry("a", "dois", "Dois", "Grupo"),
            entry("b", "tres", "Três", ""),
            entry("b", "quatro", "Quatro", "Grupo"),
            entry("b", "cinco", "Cinco", "Outro"),
        ];
        assert_eq!(
            plan(&entries),
            vec![
                Slot::Item { label: "Um".into(), entry: 0 },
                Slot::Group { label: "Grupo".into(), items: vec![("Dois".into(), 1), ("Quatro".into(), 3)] },
                Slot::Item { label: "Três".into(), entry: 2 },
                Slot::Group { label: "Outro".into(), items: vec![("Cinco".into(), 4)] },
            ]
        );
        assert!(plan(&[]).is_empty());
    }

    #[test]
    fn contributions_are_added_once_and_removed_per_plugin() {
        let mut state = State::default();
        let first = entry("a", "um", "Um", "").contribution;
        add(&mut state, "a".into(), first.clone());
        add(&mut state, "a".into(), first);
        add(&mut state, "b".into(), entry("b", "um", "Um", "").contribution);
        assert_eq!(state.entries.len(), 2);
        remove(&mut state, "a");
        assert_eq!(state.entries.len(), 1);
        assert_eq!(state.entries[0].plugin_id, "b");
    }
}
