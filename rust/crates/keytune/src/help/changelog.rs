//! A janela "Histórico de mudanças": as versões e os tópicos de cada uma, numa
//! árvore, e o texto do tópico escolhido. Igual a `changelog/dialog.py` e ao
//! `TopicReader` do Python.

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_help::changelog::{Topic, directories, list_entries, parse_topics};
use wxdragon::prelude::*;

use super::reading::MARGIN;
use crate::app::App;
use crate::background::Release;
use crate::dialogs;
use crate::updates::reader::TopicReader;

/// O que diz o campo quando não há nada a ler.
fn empty_text() -> String {
    tr("Nenhum histórico de mudanças foi encontrado nesta instalação.")
}

/// Uma versão por tópico, na ordem de `list_entries`. Lê arquivos: roda fora da tela.
fn load_topics() -> Vec<Topic> {
    let empty = empty_text();
    let entries = list_entries(&keytune_core::i18n::language(), &directories());
    entries
        .iter()
        .map(|entry| {
            let title = entry.label();
            let mut topic = match entry.read_markdown() {
                Ok(text) => parse_topics(&text),
                Err(_) => Topic { title: title.clone(), lines: vec![empty.clone()], children: Vec::new() },
            };
            topic.title = title;
            topic
        })
        .collect()
}

pub fn show(app: &Rc<App>) {
    thread_local! {
        static LOADING: Cell<bool> = const { Cell::new(false) };
    }
    if LOADING.with(|loading| loading.replace(true)) {
        return;
    }
    let release = Release::new(|| LOADING.with(|loading| loading.set(false)));
    app.in_background("changelog", load_topics, move |app, topics| {
        release.now();
        open(app, &topics);
    });
}

fn open(app: &Rc<App>, topics: &[Topic]) {
    let dialog = dialogs::new_dialog(&app.ui.frame, &tr("Histórico de mudanças"), 700, 420);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let reader = TopicReader::build(&dialog, &sizer, &empty_text());
    reader.set_topics(topics);

    let close = Button::builder(&dialog).with_id(ID_CLOSE).with_label(&tr("&Fechar")).build();
    close.set_default();
    close.on_click(move |_| dialog.end_modal(ID_CLOSE));
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&close, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&buttons, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, MARGIN);
    dialog.set_sizer_and_fit(sizer, true);
    dialog.set_min_size(dialog.get_size());
    dialog.set_escape_id(ID_CLOSE);
    dialog.centre();
    // Sem versões não há o que escolher na árvore: o foco vai direto para o aviso.
    if topics.is_empty() {
        reader.text.set_focus()
    } else {
        reader.tree.set_focus()
    }
    dialog.show_modal();
    dialog.destroy();
}
