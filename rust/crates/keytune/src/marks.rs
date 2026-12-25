//! Os marcadores dentro da faixa.

use std::rc::Rc;

use keytune_core::bookmarks::{self, Bookmark};
use keytune_core::i18n::tr;
use keytune_core::tr;
use wxdragon::prelude::{WXK_DELETE, WXK_F2};

use crate::app::{App, Notice, clock};
use crate::dialogs::{self, ListAnswer};

fn label(bookmarks: &[Bookmark], index: usize) -> String {
    let position = clock(bookmarks[index].position_ms);
    tr!("{name}, {position}", name = bookmarks::display_name(bookmarks, index), position = position)
}

impl App {
    /// A mídia e a posição para um marcador, ou o aviso de que não dá.
    fn bookmark_target(&self) -> Option<(String, i64)> {
        let player = self.state.borrow().player();
        let Some(path) = player.path else {
            self.announce(tr("Nenhuma mídia carregada."), Notice::Errors);
            return None;
        };
        if player.live {
            self.announce(tr("Transmissões ao vivo não aceitam marcadores."), Notice::Errors);
            return None;
        }
        Some((path, player.position_ms.unwrap_or(0)))
    }

    fn bookmarks_of(&self, path: &str) -> Vec<Bookmark> {
        self.bookmarks.borrow().of(path).to_vec()
    }

    pub fn add_bookmark(&self) {
        let Some((path, position)) = self.bookmark_target() else { return };
        let known = self.bookmarks_of(&path);
        if let Some(index) = bookmarks::near(&known, position) {
            self.announce(tr!("Já existe um marcador aqui: {label}.", label = label(&known, index)), Notice::Errors);
            return;
        }
        let name = self.state.borrow().playing().current_label().unwrap_or_default().to_owned();
        let saved = self.bookmarks.borrow_mut().add(&path, position, &name);
        let position = clock(position);
        if saved.is_ok() {
            self.announce(tr!("Marcador criado em {position}.", position = position), Notice::Confirmations);
        } else {
            let text = tr!(
                "Marcador criado em {position}, mas não foi possível gravá-lo. Ele some ao fechar o KeyTune.",
                position = position
            );
            self.announce(text, Notice::Errors);
        }
    }

    pub fn step_bookmark(&self, forward: bool) {
        let Some((path, position)) = self.bookmark_target() else { return };
        let known = self.bookmarks_of(&path);
        if known.is_empty() {
            self.announce(tr("Esta mídia não tem marcadores."), Notice::Errors);
            return;
        }
        let target = if forward { bookmarks::next(&known, position) } else { bookmarks::previous(&known, position) };
        match target {
            Some(index) => self.go_to_bookmark(&known, index),
            None if forward => self.announce(tr("Não há marcador depois deste ponto."), Notice::Navigation),
            None => self.announce(tr("Não há marcador antes deste ponto."), Notice::Navigation),
        }
    }

    fn go_to_bookmark(&self, known: &[Bookmark], index: usize) {
        self.settle_before_seek();
        self.seek_to(known[index].position_ms);
        self.mark_chapter_announced_at(known[index].position_ms);
        self.announce(format!("{}.", label(known, index)), Notice::Playback);
    }

    /// Repete do marcador em que a mídia está até o seguinte.
    pub fn repeat_between_bookmarks(&self) {
        let Some((path, position)) = self.bookmark_target() else { return };
        let known = self.bookmarks_of(&path);
        if known.is_empty() {
            self.announce(tr("Esta mídia não tem marcadores."), Notice::Errors);
            return;
        }
        let Some(end) = known.iter().find(|bookmark| bookmark.position_ms > position) else {
            self.announce(tr("Não há marcador depois deste ponto."), Notice::Errors);
            return;
        };
        let start = known.iter().rev().find(|bookmark| bookmark.position_ms <= position).map_or(0, |b| b.position_ms);
        self.start_ab_loop(start, end.position_ms);
    }

    pub fn show_bookmarks(self: &Rc<Self>) {
        let Some((path, position)) = self.bookmark_target() else { return };
        let media = self.state.borrow().playing().current_label().unwrap_or_default().to_owned();
        let title = match media.is_empty() {
            true => tr("Marcadores da mídia atual"),
            false => tr!("Marcadores de {title}", title = media),
        };
        let mut selected = bookmarks::previous(&self.bookmarks_of(&path), position + 1500).unwrap_or(0);
        loop {
            let known = self.bookmarks_of(&path);
            let names: Vec<String> = (0..known.len()).map(|index| label(&known, index)).collect();
            let actions = ["&Novo marcador aqui", "&Renomear...", "&Apagar"].map(tr);
            let extras = dialogs::Extras {
                empty: tr("Esta mídia não tem marcadores."),
                confirm: tr("&Ir para o marcador"),
                // F2 renomeia e Delete apaga, como no botão de mesmo nome.
                keys: vec![(WXK_F2, 1), (WXK_DELETE, 2)],
                ..dialogs::Extras::default()
            };
            let caption = tr("&Marcadores:");
            let answer = dialogs::list_with(&self.ui.frame, &title, &caption, &names, selected, &actions, extras);
            if self.state.borrow().player().path.as_deref() != Some(path.as_str()) {
                if answer != ListAnswer::Cancelled {
                    self.announce(tr("A mídia mudou: feche a lista e abra de novo."), Notice::Errors);
                }
                return;
            }
            match answer {
                ListAnswer::Chosen(index) => return self.go_to_bookmark(&known, index),
                ListAnswer::Action(0, _) => {
                    self.add_bookmark();
                    let position = self.state.borrow().player().position_ms.unwrap_or(0);
                    selected = bookmarks::near(&self.bookmarks_of(&path), position).unwrap_or(selected);
                }
                ListAnswer::Action(1, Some(index)) => {
                    selected = index;
                    let prompt = tr("Nome do marcador (deixe vazio para voltar ao nome automático):");
                    let title = tr("Renomear marcador");
                    if let Some(name) = dialogs::ask_text(&self.ui.frame, &title, &prompt, &known[index].name) {
                        let _ = self.bookmarks.borrow_mut().rename(&path, &known[index].id, &name);
                        let text = label(&self.bookmarks_of(&path), index);
                        self.announce(tr!("Marcador renomeado: {label}.", label = text), Notice::Confirmations);
                    }
                }
                ListAnswer::Action(2, Some(index)) => {
                    let _ = self.bookmarks.borrow_mut().remove(&path, &known[index].id);
                    selected = index;
                    let text = if known.len() > 1 {
                        tr!("Marcador apagado: {label}.", label = names[index])
                    } else {
                        let label = &names[index];
                        tr!("Marcador apagado: {label}. Não há mais marcadores nesta mídia.", label = label)
                    };
                    self.announce(text, Notice::Confirmations);
                }
                ListAnswer::Action(..) => {}
                ListAnswer::Cancelled => return,
            }
        }
    }
}
