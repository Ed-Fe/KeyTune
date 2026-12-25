//! A janela de preferências e o que vale junto com ela.
//!
//! As páginas, as regras e a janela ficam em `preferences/`; aqui ficam o que as
//! preferências ligam no programa (saída de vídeo, tela cheia) e os documentos de
//! ajuda (manual e histórico de mudanças).

pub(crate) mod associations;
mod audio_output;
mod components;
mod pages;
mod restart;
mod rules;
mod window;

use std::path::PathBuf;

use keytune_core::i18n::tr;
use serde_json::Value;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;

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

    /// As notas de cada versão.
    pub fn show_changelog(&self) {
        let title = tr("&Histórico de mudanças").replace('&', "");
        let versions = versions();
        let mut selected = 0;
        while let Some(index) = dialogs::choose(&self.ui.frame, &title, &tr("&Conteúdo:"), &versions, selected) {
            selected = index;
            let sections = load_document(&format!("changelog/{}", versions[index])).unwrap_or_default();
            let text: Vec<String> = sections.iter().map(|(name, text)| format!("{name}\n{text}")).collect();
            dialogs::read_text(&self.ui.frame, &versions[index], &title, &text.join("\n\n"));
        }
    }

    /// O manual, uma seção de cada vez, numa janela de leitura.
    pub fn show_manual(&self) {
        let Some(sections) = load_document("manual") else {
            let text = tr("Não foi possível localizar o manual do KeyTune. Verifique a pasta docs da instalação.");
            dialogs::warn(&self.ui.frame, &tr("Manual do KeyTune"), &text);
            return;
        };
        let names: Vec<String> = sections.iter().map(|(title, _)| title.clone()).collect();
        let mut selected = 0;
        let title = tr("Manual do KeyTune");
        while let Some(index) = dialogs::choose(&self.ui.frame, &title, &tr("&Conteúdo:"), &names, selected) {
            let (name, text) = &sections[index];
            dialogs::read_text(&self.ui.frame, name, name, text);
            selected = index;
        }
    }
}

/// Onde os documentos podem estar: ao lado do programa ou no repositório.
fn document_folders() -> Vec<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("docs")));
    beside.into_iter().chain([PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs"))]).collect()
}

/// As versões com notas, da mais nova para a mais antiga.
fn versions() -> Vec<String> {
    let folder = document_folders().into_iter().map(|folder| folder.join("changelog")).find(|folder| folder.is_dir());
    let files = folder.and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    let mut found: Vec<(Vec<u32>, String)> = files
        .filter_map(|file| {
            let name = file.file_name().to_string_lossy().strip_suffix(".md")?.to_owned();
            // "2.1.0.en" é uma tradução; ela é escolhida na leitura.
            let numbers: Vec<u32> = name.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
            Some((numbers, name))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, name)| name).collect()
}

/// As seções de um documento de `docs`, no idioma da interface.
fn load_document(name: &str) -> Option<Vec<(String, String)>> {
    let folders = document_folders();
    let suffix = match keytune_core::i18n::language().get(..2) {
        Some(code @ ("en" | "es")) => format!(".{code}"),
        _ => String::new(),
    };
    let read = |file: String| folders.iter().find_map(|folder| std::fs::read_to_string(folder.join(&file)).ok());
    let text = read(format!("{name}{suffix}.md")).or_else(|| read(format!("{name}.md")))?;
    Some(split_sections(&text))
}

/// Separa um Markdown pelos títulos e tira as marcas que atrapalham a leitura.
fn split_sections(markdown: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut in_code = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        let level = line.chars().take_while(|c| *c == '#').count();
        if !in_code && (1..=2).contains(&level) && line[level..].starts_with(' ') {
            sections.push((plain(line[level..].trim()), String::new()));
            continue;
        }
        let line = if in_code { line.to_owned() } else { plain(line.trim_start_matches('#').trim_end()) };
        if sections.is_empty() {
            sections.push((String::new(), String::new()));
        }
        if let Some((_, text)) = sections.last_mut() {
            text.push_str(line.trim_start_matches(' '));
            text.push('\n');
        }
    }
    sections.retain(|(title, text)| !title.is_empty() && !text.trim().is_empty());
    for (_, text) in &mut sections {
        *text = text.trim().to_owned();
    }
    sections
}

/// "**`Ctrl+F`** abre [a busca](#busca)" vira "Ctrl+F abre a busca".
fn plain(line: &str) -> String {
    let mut text = line.replace("**", "").replace('`', "");
    let mut from = 0;
    while let Some(middle) = text[from..].find("](").map(|position| position + from) {
        let (Some(start), Some(end)) = (text[..middle].rfind('['), text[middle..].find(')')) else {
            from = middle + 2;
            continue;
        };
        let label = text[start + 1..middle].to_owned();
        let length = start + label.len();
        text.replace_range(start..=middle + end, &label);
        from = length;
    }
    text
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
                Field::Switch { list, .. } | Field::Member { list, .. } => {
                    assert!(settings.value(list).is_array(), "{list}");
                }
                Field::Gain { .. } | Field::Action { .. } | Field::Button { .. } | Field::Note { .. } => {}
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

    #[test]
    fn reads_the_manual() {
        let sections =
            split_sections("# Título\n\nUm **`Ctrl+F`** e [a busca](#x), [b](y).\n## Vazia\n## Outra\n- item\n");
        assert_eq!(
            sections,
            [("Título".to_owned(), "Um Ctrl+F e a busca, b.".to_owned()), ("Outra".to_owned(), "- item".to_owned())]
        );
        assert!(load_document(&format!("changelog/{}", versions()[0])).is_some());
        assert!(load_document("manual").unwrap().len() > 10);
    }
}
