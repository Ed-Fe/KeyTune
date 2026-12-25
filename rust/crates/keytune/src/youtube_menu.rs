//! Os itens do menu que o YouTube Music liga e desliga (`_refresh_youtube_music_menu_state`).
//!
//! As regras de `menu_state` desligam um item só enquanto o menu está aberto. Estas valem o tempo
//! todo: com o YouTube Music ocupado (uma busca, a biblioteca ou a atualização dos recursos
//! adicionais) os itens de faixa e de mídia ficam desligados até a operação acabar, e o "KeyTube
//! por aba" também fica desligado, e diz para ativar a integração nas Preferências, enquanto ela
//! estiver desligada. Como no resto do menu, as teclas seguem o contexto na hora de apertar.

use std::cell::RefCell;

use keytune_core::i18n::tr;

use crate::app::{App, Notice, State};
use crate::online::Kind;

/// O comando do item que abre a aba do KeyTube.
const OPEN_TAB: &str = "open_youtube_music";

/// Os itens que o Python desliga enquanto uma operação do YouTube Music está em andamento.
const OFF_WHILE_BUSY: [&str; 13] = [
    "previous_track",
    "next_track",
    "toggle_shuffle",
    "cycle_repeat",
    "start_radio",
    "add_to_youtube_playlist",
    "media_comments",
    "media_details",
    "media_live_chat",
    "media_chapters",
    "media_transcript",
    "choose_audio_track",
    "close_media",
];

/// Como o menu fica para um estado do YouTube Music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    /// O "KeyTube por aba" manda ativar a integração nas Preferências, em vez de abrir a aba.
    pub open_tab_needs_preferences: bool,
    pub open_tab_enabled: bool,
    /// Os itens de `OFF_WHILE_BUSY`.
    pub busy_items_enabled: bool,
}

/// `integration_enabled`: a pessoa ligou a integração nas Preferências. `operation_in_progress`:
/// há uma operação do YouTube Music em andamento ou os recursos adicionais estão sendo atualizados.
pub fn rules(integration_enabled: bool, operation_in_progress: bool) -> Rules {
    Rules {
        open_tab_needs_preferences: !integration_enabled,
        open_tab_enabled: integration_enabled && !operation_in_progress,
        busy_items_enabled: !operation_in_progress,
    }
}

/// O que pedir a aba do KeyTube faz (`on_open_youtube_music`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    Open,
    IntegrationOff,
    UpdatingResources,
}

pub fn opening(integration_enabled: bool, resources_updating: bool) -> Opening {
    if !integration_enabled {
        Opening::IntegrationOff
    } else if resources_updating {
        Opening::UpdatingResources
    } else {
        Opening::Open
    }
}

thread_local! {
    /// O texto que o "KeyTube por aba" mostra agora, para só mexer no item quando ele muda.
    static SHOWN_LABEL: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// O menu foi refeito: o item voltou ao texto de fábrica.
pub fn menu_rebuilt() {
    SHOWN_LABEL.with(|shown| shown.take());
}

/// Se há uma operação do YouTube Music em andamento: uma leitura da central do KeyTube ou a
/// atualização dos recursos adicionais (`_is_youtube_music_operation_in_progress` e
/// `_youtube_music_dependency_update_in_progress`).
fn operation_in_progress(state: &State) -> bool {
    crate::preferences::resources_updating()
        || state
            .tabs
            .iter()
            .filter_map(|tab| tab.screen.as_ref())
            .any(|screen| screen.kind == Kind::Youtube && screen.is_loading())
}

impl App {
    /// Põe os itens do menu de acordo com o YouTube Music, sem esperar um menu abrir.
    pub fn sync_youtube_menu(&self) {
        let Ok(state) = self.state.try_borrow() else { return };
        let integration = state.settings.bool("youtube_music_manage_dependencies");
        let custom = state.settings.object("custom_shortcuts");
        let busy = operation_in_progress(&state);
        drop(state);
        let Some(bar) = self.ui.frame.get_menu_bar() else { return };
        let rules = rules(integration, busy);

        let wanted = crate::menu::youtube_tab_label(rules.open_tab_needs_preferences, &|command| {
            custom.get(command).and_then(|shortcut| shortcut.as_str()).map(str::to_owned)
        });
        let changed = SHOWN_LABEL.with(|shown| shown.borrow().as_deref() != Some(wanted.as_str()));
        if changed && let Some(item) = crate::menu::id_for(OPEN_TAB).and_then(|id| bar.find_item(id)) {
            item.set_label(&wanted);
            SHOWN_LABEL.with(|shown| shown.replace(Some(wanted)));
        }
        let set = |command: &str, enabled: bool| {
            let Some(id) = crate::menu::id_for(command) else { return };
            // Um item que o menu aberto desligou pelo contexto volta ao fechar, já com a regra daqui.
            if !crate::menu_state::is_suspended(id) && bar.is_item_enabled(id) != enabled {
                bar.enable_item(id, enabled);
            }
        };
        set(OPEN_TAB, rules.open_tab_enabled);
        for command in OFF_WHILE_BUSY {
            set(command, rules.busy_items_enabled);
        }
    }

    /// Pedir a aba do KeyTube: sem a integração ligada, ou com os recursos sendo atualizados, só
    /// diz por que não abre.
    pub fn open_youtube_music(self: &std::rc::Rc<Self>) {
        self.open_youtube_tab();
    }

    /// Abre a aba do KeyTube, ou diz por que não pode. Todo caminho que precisa dela passa por aqui,
    /// como no Python, onde todos chamam `on_open_youtube_music`. Devolve se a aba abriu.
    pub fn open_youtube_tab(self: &std::rc::Rc<Self>) -> bool {
        let integration = self.state.borrow().settings.bool("youtube_music_manage_dependencies");
        let message = match opening(integration, crate::preferences::resources_updating()) {
            Opening::Open => {
                self.open_screen(Kind::Youtube);
                return true;
            }
            Opening::IntegrationOff => tr(
                "A integração com YouTube Music e YouTube está desativada. Ative essa opção em Preferências, na aba Recursos adicionais.",
            ),
            Opening::UpdatingResources => tr(
                "Os recursos adicionais do YouTube Music ainda estão sendo atualizados. Aguarde a conclusão para abrir a central.",
            ),
        };
        self.status(&message);
        self.announce(message, Notice::Errors);
        false
    }

    /// "Abrir o KeyTube ao iniciar": só com a integração ligada e sem os recursos em atualização
    /// (`_open_keytube_on_startup_if_enabled`); nos outros casos, sem dizer nada.
    pub fn open_youtube_on_startup(self: &std::rc::Rc<Self>) {
        let state = self.state.borrow();
        let wanted = state.settings.bool("open_keytube_on_startup");
        let open =
            opening(state.settings.bool("youtube_music_manage_dependencies"), crate::preferences::resources_updating());
        drop(state);
        if wanted && open == Opening::Open {
            self.open_screen(Kind::Youtube);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_the_integration_on_and_nothing_running_everything_is_on() {
        let rules = rules(true, false);
        assert!(rules.open_tab_enabled && rules.busy_items_enabled && !rules.open_tab_needs_preferences);
    }

    #[test]
    fn a_running_operation_turns_off_the_tab_item_and_the_track_and_media_items() {
        let rules = rules(true, true);
        assert!(!rules.open_tab_enabled && !rules.busy_items_enabled && !rules.open_tab_needs_preferences);
    }

    #[test]
    fn without_the_integration_the_tab_item_asks_for_the_preferences_and_stays_off() {
        let rules = rules(false, false);
        assert!(rules.open_tab_needs_preferences && !rules.open_tab_enabled);
        // Os outros itens não dependem da integração, só de haver uma operação.
        assert!(rules.busy_items_enabled);
        let busy = super::rules(false, true);
        assert!(busy.open_tab_needs_preferences && !busy.open_tab_enabled && !busy.busy_items_enabled);
    }

    #[test]
    fn asking_for_the_tab_follows_the_integration_and_the_resources_update() {
        assert_eq!(opening(true, false), Opening::Open);
        assert_eq!(opening(false, false), Opening::IntegrationOff);
        // Sem a integração, a primeira resposta é sempre a de ativá-la.
        assert_eq!(opening(false, true), Opening::IntegrationOff);
        assert_eq!(opening(true, true), Opening::UpdatingResources);
    }

    #[test]
    fn every_item_is_a_command_of_the_menu_and_none_repeats() {
        for command in OFF_WHILE_BUSY.iter().chain([&OPEN_TAB]) {
            assert!(crate::menu::id_for(command).is_some(), "{command} não está no menu");
        }
        let mut sorted = OFF_WHILE_BUSY.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), OFF_WHILE_BUSY.len());
        assert!(!OFF_WHILE_BUSY.contains(&OPEN_TAB));
    }

    /// Os mesmos itens que `_refresh_youtube_music_menu_state` mexe no menu de reprodução e no de arquivo.
    #[test]
    fn the_items_are_the_ones_the_python_function_names() {
        let python = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../src/player/frames/youtube_music/state.py"
        ))
        .unwrap();
        for id in [
            "menu_previous_track_id",
            "menu_next_track_id",
            "menu_toggle_shuffle_id",
            "menu_cycle_repeat_id",
            "menu_start_radio_id",
            "menu_add_to_youtube_playlist_id",
            "menu_show_media_comments_id",
            "menu_show_media_details_id",
            "menu_show_media_live_chat_id",
            "menu_show_media_chapters_id",
            "menu_show_media_transcript_id",
            "menu_choose_audio_track_id",
            "menu_close_media_id",
        ] {
            assert!(python.contains(id), "{id}");
        }
    }

    #[test]
    fn the_texts_are_the_python_ones() {
        let pot = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../locale/keytune.pot")).unwrap();
        for text in [
            "A integração com YouTube Music e YouTube está desativada. Ative essa opção em Preferências, na aba Recursos adicionais.",
            "Os recursos adicionais do YouTube Music ainda estão sendo atualizados. Aguarde a conclusão para abrir a central.",
        ] {
            assert!(pot.contains(&format!("msgid \"{text}\"")), "{text}");
        }
    }
}
