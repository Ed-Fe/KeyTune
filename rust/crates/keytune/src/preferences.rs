//! A janela de preferências e o que vale junto com ela.
//!
//! As páginas, as regras e a janela ficam em `preferences/`; aqui ficam o que as
//! preferências ligam no programa (saída de vídeo, tela cheia).

pub(crate) mod associations;
mod audio_output;
mod components;
pub(crate) mod pages;
mod restart;
mod rules;
mod window;

use keytune_core::i18n::tr;
use serde_json::Value;
use wxdragon::prelude::*;

use crate::app::{App, Notice};

pub(crate) use components::resources_updating;

pub fn options(pairs: &[(&str, &str)]) -> Vec<(Value, String)> {
    pairs.iter().map(|(value, label)| (Value::from(*value), tr(label))).collect()
}

impl App {
    /// Mostra ou esconde a imagem do que está tocando.
    pub fn apply_video_output(&self) {
        let enabled = !self.state.borrow().settings.bool("disable_video_output");
        if let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.set_video(enabled);
        }
    }

    pub fn toggle_video_output(&self) {
        let disable = !self.state.borrow().settings.bool("disable_video_output");
        self.set_setting("disable_video_output", disable);
        self.apply_video_output();
        let text = if disable { "Saída de vídeo desativada." } else { "Saída de vídeo ativada." };
        self.announce(tr(text), Notice::State);
    }

    /// Tela cheia: some tudo o que não é o vídeo. `false` se já estava desligada.
    pub fn leave_fullscreen(&self) -> bool {
        let tab = self.playlist_tab();
        if !self.ui.frame.is_full_screen() {
            return false;
        }
        self.ui.frame.show_full_screen(false);
        self.ui.progress.show(true);
        let [explorer, lyrics] = self.docked.take();
        self.ui.explorer.panel.show(explorer);
        self.ui.lyrics.panel().show(lyrics);
        let sides: Vec<Panel> = self.state.borrow().tabs.iter().filter_map(|tab| tab.page.side).collect();
        for side in sides {
            side.show(true);
        }
        self.relayout(tab);
        self.announce(tr("Tela cheia desativada."), Notice::State);
        true
    }

    pub fn toggle_fullscreen(&self) {
        if self.leave_fullscreen() {
            return;
        }
        let tab = self.visible_tab();
        let Some((page, side)) = self.page(tab).and_then(|page| Some((page, page.side?))) else {
            self.announce(tr("Esta aba não tem área de vídeo."), Notice::Errors);
            return;
        };
        side.show(false);
        self.ui.progress.show(false);
        let panels = [self.ui.explorer.panel, self.ui.lyrics.panel()];
        self.docked.set(panels.map(|panel| panel.is_shown()));
        panels.iter().for_each(|panel| panel.show(false));
        self.ui.frame.show_full_screen(true);
        self.relayout(tab);
        page.surface.set_focus();
        self.announce(tr("Tela cheia ativada. Esc ou Alt+Enter para sair."), Notice::State);
    }

    fn relayout(&self, tab: usize) {
        if let Some(page) = self.page(tab) {
            page.panel.layout();
        }
        self.ui.root.layout();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::Field;

    #[test]
    fn every_field_has_a_setting() {
        let settings = keytune_core::settings::Settings::default();
        let pages = pages::PAGES.iter().flat_map(|page| page.parts.iter()).flat_map(|part| part.groups);
        let groups = pages.chain(crate::tasks::CONVERT.into_iter().flatten()).chain(crate::downloads::OPTIONS);
        for field in groups.flat_map(|group| group.fields) {
            match field {
                Field::Check { key, .. } => assert!(settings.value(key).is_boolean(), "{key}"),
                Field::Number { key: pages::MONITOR_VOLUME, .. } => {}
                Field::Number { key, .. } => assert!(settings.value(key).is_number(), "{key}"),
                Field::Choice { key, options, .. } => {
                    assert!(options().iter().any(|(value, _)| value == settings.value(key)), "{key}");
                }
                Field::Text { key, .. } | Field::Folder { key, .. } => {
                    assert!(settings.value(key).is_string(), "{key}");
                }
                Field::CheckList { key, items, .. } => {
                    assert!(settings.value(key).is_array(), "{key}");
                    assert!(!items.is_empty(), "{key}");
                }
                Field::Gain { .. }
                | Field::Action { .. }
                | Field::Button { .. }
                | Field::Buttons { .. }
                | Field::Note { .. } => {}
            }
        }
    }

    #[test]
    fn every_page_is_unique_and_not_empty() {
        let titles: Vec<&str> = pages::PAGES.iter().map(|page| page.title).collect();
        assert_eq!(titles.len(), 8);
        let mut sorted = titles.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), titles.len());
        assert!(pages::PAGES.iter().all(|page| page.shown().flatten().count() > 0));
    }
}
