//! A janela "Histórico de mudanças": as versões e os tópicos de cada uma, numa
//! árvore, e o texto do tópico escolhido. Igual a `changelog/dialog.py` e ao
//! `TopicReader` do Python.

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_help::changelog::{Topic, directories, list_entries, parse_topics};
use wxdragon::prelude::*;

use super::reading::{self, MARGIN};
use crate::app::App;
use crate::dialogs;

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
            let mut topic = match entry.read_text() {
                Ok(text) => parse_topics(&text),
                Err(_) => Topic::new(&title, &[empty.as_str()]),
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
    app.in_background("changelog", load_topics, |app, topics| {
        LOADING.with(|loading| loading.set(false));
        open(app, &topics);
    });
}

/// Os textos de cada tópico, na ordem em que a árvore os recebe (em profundidade).
fn flatten(topic: &Topic, empty: &str, texts: &mut Vec<String>) {
    texts.push(topic.display_text(empty));
    for child in &topic.children {
        flatten(child, empty, texts);
    }
}

/// Põe o tópico e os de dentro na árvore; o dado de cada item é o índice do texto dele.
fn append(tree: &TreeCtrl, parent: &TreeItemId, topic: &Topic, next: &mut usize) -> Option<TreeItemId> {
    let item = tree.append_item_with_data(parent, &topic.display_title(), *next, None, None)?;
    *next += 1;
    for child in &topic.children {
        append(tree, &item, child, next);
    }
    Some(item)
}

fn open(app: &Rc<App>, topics: &[Topic]) {
    let dialog = dialogs::new_dialog(&app.ui.frame, &tr("Histórico de mudanças"), 700, 420);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let empty = empty_text();

    let body = BoxSizer::builder(Orientation::Horizontal).build();
    let index = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(&tr("&Conteúdo:")).build();
    let tree = TreeCtrl::builder(&dialog)
        .with_style(
            TreeCtrlStyle::HasButtons | TreeCtrlStyle::LinesAtRoot | TreeCtrlStyle::HideRoot | TreeCtrlStyle::Single,
        )
        .build();
    let tree_name = tr("Conteúdo");
    tree.set_name(&tree_name);
    tree.set_accessibility_label(&tree_name);
    tree.set_min_size(Size::new(240, 230));
    index.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);
    index.add(&tree, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);
    body.add_sizer(&index, 1, SizerFlag::Expand, 0);

    let text_side = BoxSizer::builder(Orientation::Vertical).build();
    let field = reading::add_field(&dialog, &text_side, &tr("&Texto"), &empty);
    field.set_min_size(Size::new(380, 230));
    body.add_sizer(&text_side, 2, SizerFlag::Expand, 0);
    sizer.add_sizer(&body, 1, SizerFlag::Expand, 0);

    let mut texts = Vec::new();
    for topic in topics {
        flatten(topic, &empty, &mut texts);
    }
    let texts = Rc::new(texts);
    let mut first = None;
    if let Some(root) = tree.add_root("", None, None) {
        let mut next = 0;
        for topic in topics {
            let item = append(&tree, &root, topic, &mut next);
            first = first.or(item);
        }
    }
    let shown = texts.clone();
    let empty_shown = empty.clone();
    let show_text = move |index: usize| {
        let text = shown.get(index).filter(|text| !text.is_empty()).unwrap_or(&empty_shown);
        reading::show(&field, text, 0);
    };
    if let Some(item) = &first {
        tree.select_item(item);
    }
    show_text(0);
    {
        let show_text = show_text.clone();
        tree.on_selection_changed(move |event| {
            let index = event.get_item().and_then(|item| tree.get_custom_data_direct(&item));
            if let Some(index) = index.and_then(|data| data.downcast_ref::<usize>().copied()) {
                show_text(index);
            }
        });
    }
    tree.on_item_activated(move |_| field.set_focus());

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
        field.set_focus()
    } else {
        tree.set_focus()
    }
    dialog.show_modal();
    dialog.destroy();
}
