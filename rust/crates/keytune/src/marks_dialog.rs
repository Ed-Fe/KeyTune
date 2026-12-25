//! A lista de marcadores da mídia atual (`bookmarks/dialog.py`).
//!
//! A janela fica aberta enquanto a pessoa cria, renomeia e apaga: cada ação
//! atualiza a lista na hora e o foco volta para ela. Só "Ir para o marcador" e
//! "Fechar" encerram a janela.

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

use crate::dialogs::new_dialog;

const MARGIN: i32 = 12;
/// Letras por linha de botões: mais que isto e os últimos sairiam da janela.
const ROW: usize = 48;

/// O que a janela pede ao programa. Os números são linhas da lista.
pub struct Callbacks {
    /// O texto de cada marcador, na ordem da faixa.
    pub labels: Box<dyn Fn() -> Vec<String>>,
    /// Cria um marcador na posição atual. Devolve a linha dele, ou `None` se não deu.
    pub add: Box<dyn Fn() -> Option<usize>>,
    /// Pergunta o novo nome do marcador da linha. Devolve a linha, ou `None` se a pessoa desistiu.
    pub rename: Box<dyn Fn(&Dialog, usize) -> Option<usize>>,
    /// Apaga o marcador da linha. Devolve a linha que fica em foco, ou `None` se não deu.
    pub remove: Box<dyn Fn(usize) -> Option<usize>>,
}

/// A lista e os botões que dependem de haver marcadores.
#[derive(Clone, Copy)]
struct View {
    choices: ListBox,
    needs_items: [Button; 3],
}

impl View {
    /// Mostra `labels` e deixa a linha `select` em foco. Sem marcadores, a lista diz isso.
    fn reload(&self, labels: &[String], select: usize, has_items: &Cell<bool>) {
        has_items.set(!labels.is_empty());
        self.choices.clear();
        if labels.is_empty() {
            // Uma lista sem linhas seria lida como "desconhecido".
            self.choices.append(&tr("Esta mídia não tem marcadores."));
        }
        labels.iter().for_each(|label| self.choices.append(label));
        self.choices.set_selection(select.min(labels.len().saturating_sub(1)) as u32, true);
        self.needs_items.iter().for_each(|button| button.enable(has_items.get()));
        self.choices.set_focus();
    }

    /// A linha em foco; a que avisa que a lista está vazia não conta.
    fn row(&self, has_items: &Cell<bool>) -> Option<usize> {
        self.choices.get_selection().filter(|_| has_items.get()).map(|row| row as usize)
    }
}

/// Mostra a lista. Devolve a linha em que a pessoa pediu para ir, se pediu.
pub fn show(parent: &dyn WxWidget, title: &str, selected: usize, callbacks: Callbacks) -> Option<usize> {
    let dialog = new_dialog(parent, title, 560, 460);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(&tr("&Marcadores:")).build();
    let choices = ListBox::builder(&dialog).build();
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&choices, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);

    // Os botões nascem na ordem do Tab: ir, novo, renomear, apagar, fechar.
    let go = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&Ir para o marcador")).build();
    let add = Button::builder(&dialog).with_label(&tr("&Novo marcador aqui")).build();
    let rename = Button::builder(&dialog).with_label(&tr("&Renomear...")).build();
    let remove = Button::builder(&dialog).with_label(&tr("&Apagar")).build();
    let close = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Fechar")).build();
    go.set_default();
    place_buttons(
        &sizer,
        &[
            (go, "&Ir para o marcador"),
            (add, "&Novo marcador aqui"),
            (rename, "&Renomear..."),
            (remove, "&Apagar"),
            (close, "&Fechar"),
        ],
    );
    dialog.set_sizer(sizer, true);
    dialog.set_affirmative_id(ID_OK);
    dialog.set_escape_id(ID_CANCEL);

    let view = View { choices, needs_items: [go, rename, remove] };
    let has_items = Rc::new(Cell::new(false));
    let callbacks = Rc::new(callbacks);
    let chosen = Rc::new(Cell::new(None));
    view.reload(&(callbacks.labels)(), selected, &has_items);

    let go_to_row = {
        let (has_items, chosen) = (has_items.clone(), chosen.clone());
        move || {
            if let Some(row) = view.row(&has_items) {
                chosen.set(Some(row));
                dialog.end_modal(ID_OK);
            }
        }
    };
    let add_here = {
        let (has_items, callbacks) = (has_items.clone(), callbacks.clone());
        move || {
            if let Some(row) = (callbacks.add)() {
                view.reload(&(callbacks.labels)(), row, &has_items);
            }
        }
    };
    let rename_row = {
        let (has_items, callbacks) = (has_items.clone(), callbacks.clone());
        move || {
            let Some(row) = view.row(&has_items) else { return };
            let row = (callbacks.rename)(&dialog, row).unwrap_or(row);
            view.reload(&(callbacks.labels)(), row, &has_items);
        }
    };
    let remove_row = {
        let (has_items, callbacks) = (has_items.clone(), callbacks.clone());
        move || {
            let Some(row) = view.row(&has_items) else { return };
            if let Some(next) = (callbacks.remove)(row) {
                view.reload(&(callbacks.labels)(), next, &has_items);
            }
        }
    };
    let (go_to_row, add_here, rename_row, remove_row) =
        (Rc::new(go_to_row), Rc::new(add_here), Rc::new(rename_row), Rc::new(remove_row));
    for (button, action) in [
        (go, go_to_row.clone() as Rc<dyn Fn()>),
        (add, add_here),
        (rename, rename_row.clone()),
        (remove, remove_row.clone()),
    ] {
        button.on_click(move |_| action());
    }
    close.on_click(move |_| dialog.end_modal(ID_CANCEL));
    choices.on_item_double_clicked({
        let go_to_row = go_to_row.clone();
        move |_| go_to_row()
    });
    // Enter vai, F2 renomeia e Delete apaga, como nos botões de mesmo nome.
    dialog.on_char_hook(move |event| {
        let plain = crate::keys::Key::from_event(&event).filter(|key| key.is_plain());
        match plain.map(|key| key.code).filter(|_| choices.has_focus()) {
            Some(WXK_RETURN | WXK_NUMPAD_ENTER) => go_to_row(),
            Some(WXK_DELETE | WXK_NUMPAD_DELETE) => remove_row(),
            Some(WXK_F2) => rename_row(),
            _ => event.skip(true),
        }
    });
    dialog.centre();
    let result = dialog.show_modal();
    dialog.destroy();
    chosen.get().filter(|_| result == ID_OK)
}

/// Põe os botões em linhas que cabem na janela, do último para a direita.
fn place_buttons(sizer: &BoxSizer, buttons: &[(Button, &str)]) {
    let new_row = || {
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        row.add_stretch_spacer(1);
        row
    };
    let finish = |row: BoxSizer| sizer.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::All, MARGIN / 2);
    let (mut row, mut used) = (new_row(), 0);
    for (button, label) in buttons {
        // Cada botão ocupa o texto e uma folga de umas cinco letras.
        let size = label.chars().count() + 5;
        if used > 0 && used + size > ROW {
            finish(std::mem::replace(&mut row, new_row()));
            used = 0;
        }
        used += size;
        row.add(button, 0, SizerFlag::Left, 8);
    }
    finish(row);
}
