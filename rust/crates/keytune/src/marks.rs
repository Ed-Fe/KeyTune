//! Os marcadores dentro da faixa.

use std::rc::Rc;

use keytune_core::bookmarks::{self, Bookmark};
use keytune_core::i18n::tr;
use keytune_core::tr;

use crate::app::{App, Notice, clock};
use crate::dialogs;
use crate::marks_dialog::{self, Callbacks};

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
        self.add_bookmark_at(&path, position);
    }

    /// Cria o marcador e avisa. Devolve a linha dele, ou a do que já estava ali.
    fn add_bookmark_at(&self, path: &str, position: i64) -> Option<usize> {
        let known = self.bookmarks_of(path);
        if let Some(index) = bookmarks::near(&known, position) {
            self.announce(tr!("Já existe um marcador aqui: {label}.", label = label(&known, index)), Notice::Errors);
            return Some(index);
        }
        let name = self.state.borrow().playing().current_label().unwrap_or_default().to_owned();
        let saved = self.bookmarks.borrow_mut().add(path, position, &name);
        let text = clock(position);
        if saved.is_ok() {
            self.announce(tr!("Marcador criado em {position}.", position = text), Notice::Confirmations);
        } else {
            let text = tr!(
                "Marcador criado em {position}, mas não foi possível gravá-lo. Ele some ao fechar o KeyTune.",
                position = text
            );
            self.announce(text, Notice::Errors);
        }
        bookmarks::near(&self.bookmarks_of(path), position)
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

    /// A lista de marcadores. Fica aberta enquanto a pessoa cria, renomeia e apaga.
    pub fn show_bookmarks(self: &Rc<Self>) {
        let Some((path, position)) = self.bookmark_target() else { return };
        let media = self.state.borrow().playing().current_label().unwrap_or_default().to_owned();
        let title = match media.is_empty() {
            true => tr("Marcadores da mídia atual"),
            false => tr!("Marcadores de {title}", title = media),
        };
        let selected = bookmarks::previous(&self.bookmarks_of(&path), position + 1500).unwrap_or(0);
        let callbacks = Callbacks {
            labels: {
                let (app, path) = (self.clone(), path.clone());
                Box::new(move || {
                    let known = app.bookmarks_of(&path);
                    (0..known.len()).map(|index| label(&known, index)).collect()
                })
            },
            add: {
                let (app, path) = (self.clone(), path.clone());
                Box::new(move || {
                    let player = app.state.borrow().player();
                    if player.path.as_deref() != Some(path.as_str()) {
                        app.announce(tr("A mídia mudou: feche a lista e abra de novo."), Notice::Errors);
                        return None;
                    }
                    app.add_bookmark_at(&path, player.position_ms.unwrap_or(0).max(0))
                })
            },
            rename: {
                let (app, path) = (self.clone(), path.clone());
                Box::new(move |dialog, index| {
                    let known = app.bookmarks_of(&path);
                    let prompt = tr("Nome do marcador (deixe vazio para voltar ao nome automático):");
                    let name = dialogs::ask_text(dialog, &tr("Renomear marcador"), &prompt, &known.get(index)?.name)?;
                    let _ = app.bookmarks.borrow_mut().rename(&path, &known.get(index)?.id, &name);
                    let text = label(&app.bookmarks_of(&path), index);
                    app.announce(tr!("Marcador renomeado: {label}.", label = text), Notice::Confirmations);
                    Some(index)
                })
            },
            remove: {
                let (app, path) = (self.clone(), path.clone());
                Box::new(move |index| {
                    let known = app.bookmarks_of(&path);
                    let id = known.get(index)?.id.clone();
                    let removed = label(&known, index);
                    let _ = app.bookmarks.borrow_mut().remove(&path, &id);
                    let text = if known.len() > 1 {
                        tr!("Marcador apagado: {label}.", label = removed)
                    } else {
                        tr!("Marcador apagado: {label}. Não há mais marcadores nesta mídia.", label = removed)
                    };
                    app.announce(text, Notice::Confirmations);
                    Some(index)
                })
            },
        };
        let Some(index) = marks_dialog::show(&self.ui.frame, &title, selected, callbacks) else { return };
        if self.state.borrow().player().path.as_deref() != Some(path.as_str()) {
            return;
        }
        let known = self.bookmarks_of(&path);
        if index < known.len() {
            self.go_to_bookmark(&known, index);
        }
    }
}
