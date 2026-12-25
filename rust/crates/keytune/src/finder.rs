//! A janela com campo de texto, filtro e lista em colunas: a busca na biblioteca e o histórico
//! de reprodução (`search_dialog.py` e `history_dialog.py` do Python).
//!
//! A lista é uma lista de relatório, com as colunas do Python: o leitor de tela fala cada
//! coluna da linha e deixa percorrê-las. Cada controle é criado logo depois do rótulo dele:
//! no Windows é essa ordem que dá o nome ao controle.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wxdragon::prelude::*;

use crate::dialogs;

const MARGIN: i32 = 12;
/// O primeiro número dos botões de ação.
const FIRST_ACTION: i32 = 7000;
const SEARCH: i32 = 6999;

/// Uma coluna da lista: o título e a largura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub title: String,
    pub width: i32,
}

impl Column {
    pub fn new(title: String, width: i32) -> Self {
        Self { title, width }
    }
}

/// O que um botão de ação precisa para valer, como os botões desligados do Python.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// Uma linha escolhida na lista.
    Row,
    /// Pelo menos uma linha na lista, escolhida ou não.
    AnyRow,
}

impl Needs {
    /// Se o botão vale com `rows` linhas na lista e `chosen` delas escolhida.
    pub fn met(self, rows: usize, chosen: bool) -> bool {
        match self {
            Needs::Row => chosen,
            Needs::AnyRow => rows > 0,
        }
    }
}

/// Uma janela de busca: texto, filtro, lista e botões.
pub struct Finder {
    pub title: String,
    pub size: (i32, i32),
    /// O texto que a janela diz antes dos campos.
    pub description: String,
    pub query_label: String,
    pub query: String,
    /// Vazio quando não há filtro.
    pub choice_label: String,
    pub choices: Vec<String>,
    /// O filtro vem antes do campo de texto (o histórico) em vez de depois (a busca).
    pub choice_first: bool,
    /// O nome da lista: ela não tem rótulo visível.
    pub list_name: String,
    pub columns: Vec<Column>,
    pub status: String,
    /// Sem este botão, só o Enter no campo procura.
    pub search_button: Option<String>,
    /// A primeira é a do Enter na lista.
    pub actions: Vec<(String, Needs)>,
    /// O botão que fecha. Seu atalho não pode ser o de outro texto da janela.
    pub close: String,
    /// O foco começa na lista, e não no campo de texto.
    pub list_first: bool,
    /// Procura assim que a janela abre, mesmo sem texto.
    pub search_at_start: bool,
}

/// O que uma procura achou e como a janela deve ficar.
pub struct Found {
    /// Uma lista de textos por linha, um por coluna.
    pub rows: Vec<Vec<String>>,
    /// As colunas desta resposta, se a janela as muda (o histórico). Iguais às de agora, nada muda.
    pub columns: Option<Vec<Column>>,
    /// O texto novo do começo da janela.
    pub description: Option<String>,
    /// O texto novo de cada botão de ação, na ordem deles.
    pub action_labels: Option<Vec<String>>,
    pub status: String,
    /// Leva o foco à lista, para o leitor de tela já ler o primeiro item.
    pub focus_list: bool,
}

impl Found {
    /// Só linhas e a situação, com as colunas e os textos como estão.
    pub fn rows(rows: Vec<Vec<String>>, status: String, focus_list: bool) -> Self {
        Self { rows, columns: None, description: None, action_labels: None, status, focus_list }
    }
}

#[derive(Default)]
pub struct FinderAnswer {
    /// O botão que fechou a janela. `None` quando a pessoa desistiu.
    pub action: Option<usize>,
    pub row: Option<usize>,
    pub query: String,
}

/// Procurar de novo. Com uma posição, a lista volta a ela e recebe o foco (depois de remover algo);
/// sem, volta ao começo.
pub type Refresh = Rc<dyn Fn(Option<usize>)>;

fn fill_columns(list: &ListCtrl, columns: &[Column]) {
    for (index, column) in columns.iter().enumerate() {
        list.insert_column(index as i64, &column.title, ListColumnFormat::Left, column.width);
    }
}

/// Mostra a janela. `search` recebe o texto, o filtro e por onde mostrar o que achou, na hora ou
/// depois. `act` recebe a janela, o botão de ação, a linha escolhida e como procurar de novo; devolve `true`
/// para manter a janela aberta.
pub fn find(
    parent: &dyn WxWidget,
    finder: Finder,
    search: impl Fn(String, usize, Rc<dyn Fn(Found)>) + 'static,
    act: impl Fn(&Dialog, usize, Option<usize>, Refresh) -> bool + 'static,
) -> FinderAnswer {
    let dialog = dialogs::new_dialog(parent, &finder.title, finder.size.0, finder.size.1);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let side = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top;

    let description = StaticText::builder(&dialog).with_label(&finder.description).build();
    description.wrap(520);
    sizer.add(&description, 0, side | SizerFlag::Expand, MARGIN);

    let add_query = |sizer: &BoxSizer| {
        let caption = StaticText::builder(&dialog).with_label(&finder.query_label).build();
        let field =
            TextCtrl::builder(&dialog).with_value(&finder.query).with_style(TextCtrlStyle::ProcessEnter).build();
        field.set_accessibility_label(&crate::form::plain_label(&finder.query_label));
        sizer.add(&caption, 0, side, MARGIN);
        sizer.add(&field, 0, side | SizerFlag::Expand, MARGIN);
        field
    };
    let add_choice = |sizer: &BoxSizer| {
        (!finder.choices.is_empty()).then(|| {
            let caption = StaticText::builder(&dialog).with_label(&finder.choice_label).build();
            let choice = Choice::builder(&dialog).with_choices(finder.choices.clone()).build();
            choice.set_selection(0);
            choice.set_accessibility_label(&crate::form::plain_label(&finder.choice_label));
            sizer.add(&caption, 0, side, MARGIN);
            sizer.add(&choice, 0, side | SizerFlag::Expand, MARGIN);
            choice
        })
    };
    let (field, choice) = if finder.choice_first {
        let choice = add_choice(&sizer);
        (add_query(&sizer), choice)
    } else {
        let field = add_query(&sizer);
        (field, add_choice(&sizer))
    };

    let list = ListCtrl::builder(&dialog).with_style(ListCtrlStyle::Report | ListCtrlStyle::SingleSel).build();
    list.set_accessibility_label(&finder.list_name);
    fill_columns(&list, &finder.columns);
    let columns = Rc::new(RefCell::new(finder.columns.clone()));
    let status = StaticText::builder(&dialog).with_label(&finder.status).build();
    sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    sizer.add(&status, 0, side | SizerFlag::Expand, MARGIN);

    // A linha escolhida, se há uma.
    let row = move || usize::try_from(list.get_first_selected_item()).ok();

    let button_row = BoxSizer::builder(Orientation::Horizontal).build();
    let add_button = |id: i32, label: &str| {
        let button = Button::builder(&dialog).with_id(id).with_label(label).build();
        button_row.add(&button, 0, SizerFlag::Right, 8);
        button
    };
    let search_button = finder.search_button.as_deref().map(|label| add_button(SEARCH, label));
    let actions: Vec<(Button, Needs)> = finder
        .actions
        .iter()
        .enumerate()
        .map(|(index, (label, needs))| (add_button(FIRST_ACTION + index as i32, label), *needs))
        .collect();
    let close_button = add_button(ID_CANCEL, &finder.close);
    sizer.add_sizer(&button_row, 0, SizerFlag::All, MARGIN);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    let actions = Rc::new(actions);

    // Os botões que dependem da lista ficam desligados enquanto não valem.
    let update_buttons: Rc<dyn Fn()> = {
        let actions = actions.clone();
        Rc::new(move || {
            let rows = usize::try_from(list.get_item_count()).unwrap_or(0);
            let chosen = row().is_some();
            for (button, needs) in actions.iter() {
                button.enable(needs.met(rows, chosen));
            }
        })
    };
    update_buttons();

    // Só vale a resposta do último pedido.
    let ticket = Rc::new(Cell::new(0u32));
    let wanted = Rc::new(Cell::new(None::<usize>));
    let open = Rc::new(Cell::new(true));
    let search = Rc::new(search);
    let refresh: Refresh = {
        let (ticket, wanted, open) = (ticket.clone(), wanted.clone(), open.clone());
        let (update_buttons, actions, columns) = (update_buttons.clone(), actions.clone(), columns.clone());
        Rc::new(move |keep: Option<usize>| {
            // Uma resposta que chega com a janela fechada não precisa de outra procura.
            if !open.get() {
                return;
            }
            let mine = ticket.get() + 1;
            ticket.set(mine);
            wanted.set(keep);
            let (ticket, wanted, open) = (ticket.clone(), wanted.clone(), open.clone());
            let (update_buttons, actions, columns) = (update_buttons.clone(), actions.clone(), columns.clone());
            let show: Rc<dyn Fn(Found)> = Rc::new(move |found: Found| {
                if !open.get() || ticket.get() != mine {
                    return;
                }
                match found.columns.filter(|new| *new != *columns.borrow()) {
                    Some(new) => {
                        list.clear_all();
                        fill_columns(&list, &new);
                        *columns.borrow_mut() = new;
                    }
                    None => {
                        list.delete_all_items();
                    }
                }
                for (index, cells) in found.rows.iter().enumerate() {
                    let mut cells = cells.iter();
                    list.insert_item(index as i64, cells.next().map_or("", String::as_str), None);
                    for (column, text) in cells.enumerate() {
                        list.set_item_text_by_column(index as i64, column as i32 + 1, text);
                    }
                }
                if !found.rows.is_empty() {
                    let target = wanted.get().unwrap_or(0).min(found.rows.len() - 1) as i64;
                    let both = ListItemState::Selected | ListItemState::Focused;
                    list.set_item_state(target, both, both);
                    list.ensure_visible(target);
                }
                status.set_label(&found.status);
                if let Some(labels) = &found.action_labels {
                    for ((button, _), label) in actions.iter().zip(labels) {
                        button.set_label(label);
                    }
                }
                if let Some(text) = &found.description {
                    description.set_label(text);
                    description.wrap(520);
                }
                // O texto novo pode pedir mais (ou menos) espaço, no começo e nos botões.
                if found.description.is_some() || found.action_labels.is_some() {
                    dialog.layout();
                }
                update_buttons();
                if found.focus_list || wanted.get().is_some() {
                    list.set_focus();
                }
            });
            let filter = choice.and_then(|choice| choice.get_selection()).unwrap_or(0) as usize;
            search(field.get_value(), filter, show);
        })
    };
    let chosen = Rc::new(Cell::new(None));
    let run_action: Rc<dyn Fn(usize)> = {
        let (refresh, chosen) = (refresh.clone(), chosen.clone());
        Rc::new(move |action| {
            let row = row();
            if !act(&dialog, action, row, refresh.clone()) && row.is_some() {
                chosen.set(Some(action));
                dialog.end_modal(ID_OK);
            }
        })
    };
    // Cada botão faz o que o número dele diz.
    for (index, (button, _)) in actions.iter().enumerate() {
        let run_action = run_action.clone();
        button.on_click(move |_| run_action(index));
    }
    if let Some(button) = search_button {
        let refresh = refresh.clone();
        button.on_click(move |_| refresh(None));
    }
    close_button.on_click(move |_| dialog.end_modal(ID_CANCEL));

    list.on_item_selected({
        let update_buttons = update_buttons.clone();
        move |_| update_buttons()
    });
    list.on_item_deselected({
        let update_buttons = update_buttons.clone();
        move |_| update_buttons()
    });
    let act_on_activation = run_action.clone();
    // O Enter já é tratado como tecla; aqui chega o duplo clique.
    list.on_item_activated(move |_| act_on_activation(0));
    if let Some(choice) = choice {
        // Trocar o filtro procura de novo, como no Python.
        let refresh = refresh.clone();
        choice.on_selection_changed(move |_| refresh(None));
    }
    let search_now = refresh.clone();
    let enter_on_choice = run_action.clone();
    let enter_on_list = run_action.clone();
    dialog.on_char_hook(move |event| {
        let key = crate::keys::Key::from_event(&event).filter(|key| key.is_plain());
        match key.map(|key| key.code) {
            Some(WXK_RETURN | WXK_NUMPAD_ENTER) if list.has_focus() => enter_on_list(0),
            Some(WXK_RETURN | WXK_NUMPAD_ENTER) if field.has_focus() => search_now(None),
            // Num campo de escolha o Enter vale o botão de resposta da janela, o primeiro.
            Some(WXK_RETURN | WXK_NUMPAD_ENTER) if choice.is_some_and(|choice| choice.has_focus()) => {
                enter_on_choice(0)
            }
            _ => event.skip(true),
        }
    });
    if finder.search_at_start || !finder.query.is_empty() {
        refresh(None);
    }
    if finder.list_first {
        list.set_focus();
    } else {
        field.set_focus();
        field.select_all();
    }
    dialog.centre();
    dialog.show_modal();
    open.set(false);
    let answer = FinderAnswer { action: chosen.get(), row: row(), query: field.get_value() };
    dialog.destroy();
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_needs_a_chosen_row_or_any_row() {
        assert!(!Needs::Row.met(0, false) && !Needs::Row.met(3, false) && Needs::Row.met(3, true));
        assert!(!Needs::AnyRow.met(0, false) && Needs::AnyRow.met(3, false) && Needs::AnyRow.met(1, true));
    }
}
