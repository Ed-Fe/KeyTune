//! As janelas das playlists inteligentes: o gerenciador, com a lista das regras salvas, e o editor
//! de uma regra (`smart_playlist_dialog.py` do Python).
//!
//! Cada controle é criado logo depois do rótulo dele: no Windows é essa ordem que dá o nome ao
//! controle. As falas de dentro do gerenciador saem sem categoria, como no Python.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_library::SmartRule;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::form::{Form, plain_label};
use crate::smart::{
    MANAGER_BUTTONS, NAME_LABEL, RULE, manager_row, manager_status, rule_from_values, rule_values, summary_text,
    target_row, unique_name,
};

const MARGIN: i32 = 12;
const NEW: i32 = 7001;
const EDIT: i32 = 7002;
const REMOVE: i32 = 7003;

/// O que ficou do gerenciador quando ele fechou.
pub(crate) struct Managed {
    /// As regras, com o que foi criado, editado e removido.
    pub rules: Vec<SmartRule>,
    /// A linha da regra que a pessoa mandou abrir.
    pub open: Option<usize>,
}

/// O gerenciador: a lista das regras e os botões Abrir, Nova, Editar, Remover e Fechar. Fica aberto
/// depois de cada ação; só Abrir e Fechar saem dele.
pub(crate) fn manage(app: &Rc<App>, rules: Vec<SmartRule>) -> Managed {
    let dialog = dialogs::new_dialog(&app.ui.frame, &tr("Playlists inteligentes"), 760, 500);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let description =
        StaticText::builder(&dialog).with_label(&tr("Regras salvas. Enter abre a playlist selecionada.")).build();
    description.wrap(520);
    sizer.add(&description, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    let list = ListCtrl::builder(&dialog).with_style(ListCtrlStyle::Report | ListCtrlStyle::SingleSel).build();
    list.set_accessibility_label(&tr("Playlists inteligentes salvas"));
    list.insert_column(0, &tr("Nome"), ListColumnFormat::Left, 200);
    list.insert_column(1, &tr("Regra"), ListColumnFormat::Left, 420);
    sizer.add(&list, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);
    let status = StaticText::builder(&dialog).with_label("").build();
    sizer.add(&status, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand, MARGIN);

    let row = BoxSizer::builder(Orientation::Horizontal).build();
    let button = |id: i32, label: &str| {
        let button = Button::builder(&dialog).with_id(id).with_label(label).build();
        row.add(&button, 0, SizerFlag::Right, 8);
        button
    };
    let [open_text, new_text, edit_text, remove_text, close_text] = MANAGER_BUTTONS.map(tr);
    let open_button = button(ID_OK, &open_text);
    let new_button = button(NEW, &new_text);
    let edit_button = button(EDIT, &edit_text);
    let remove_button = button(REMOVE, &remove_text);
    let close_button = button(ID_CANCEL, &close_text);
    sizer.add_sizer(&row, 0, SizerFlag::All | SizerFlag::AlignRight, MARGIN);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    dialog.set_affirmative_id(ID_OK);
    open_button.set_default();

    let rules = Rc::new(RefCell::new(rules));
    let open_row = Rc::new(Cell::new(None::<usize>));
    let selected = move || usize::try_from(list.get_first_selected_item()).ok();

    // Abrir, Editar e Remover só valem com uma regra escolhida.
    let update_buttons = move || {
        let chosen = selected().is_some();
        for button in [open_button, edit_button, remove_button] {
            button.enable(chosen);
        }
    };
    let populate: Rc<dyn Fn(Option<usize>)> = {
        let rules = rules.clone();
        Rc::new(move |keep| {
            list.delete_all_items();
            let rules = rules.borrow();
            for (index, rule) in rules.iter().enumerate() {
                let [name, text] = manager_row(rule);
                list.insert_item(index as i64, &name, None);
                list.set_item_text_by_column(index as i64, 1, &text);
            }
            if let Some(target) = target_row(keep, rules.len()) {
                let both = ListItemState::Selected | ListItemState::Focused;
                list.set_item_state(target as i64, both, both);
                list.ensure_visible(target as i64);
            }
            status.set_label(&manager_status(rules.len()));
            update_buttons();
        })
    };
    populate(None);

    let say = {
        let app = app.clone();
        move |text: String| app.announce(text, Notice::Answer)
    };
    {
        let (rules, populate, say) = (rules.clone(), populate.clone(), say.clone());
        new_button.on_click(move |_| {
            let Some(mut rule) = edit(&dialog, &SmartRule::default()) else { return };
            let count = {
                let mut rules = rules.borrow_mut();
                rule.name = unique_name(&rule.name, &rules, None);
                rules.push(rule.clone());
                rules.len()
            };
            populate(Some(count - 1));
            say(tr!("Playlist inteligente {name} criada.", name = rule.name));
            list.set_focus();
        });
    }
    {
        let (rules, populate, say) = (rules.clone(), populate.clone(), say.clone());
        edit_button.on_click(move |_| {
            let Some(row) = selected() else { return };
            let Some(current) = rules.borrow().get(row).cloned() else { return };
            let Some(mut rule) = edit(&dialog, &current) else { return };
            rule.name = unique_name(&rule.name, &rules.borrow(), Some(row));
            rules.borrow_mut()[row] = rule.clone();
            populate(Some(row));
            say(tr!("Playlist inteligente {name} atualizada.", name = rule.name));
            list.set_focus();
        });
    }
    {
        let (rules, populate, say) = (rules.clone(), populate.clone(), say.clone());
        remove_button.on_click(move |_| {
            let Some(row) = selected() else { return };
            let Some(rule) = rules.borrow().get(row).cloned() else { return };
            let question = tr!("Deseja remover a playlist inteligente {name}?", name = rule.name);
            if !dialogs::confirm_no_quietly(&dialog, &tr("Remover playlist inteligente"), &question) {
                return;
            }
            rules.borrow_mut().remove(row);
            populate(Some(row));
            say(tr!("Playlist inteligente {name} removida.", name = rule.name));
            list.set_focus();
        });
    }
    let open = {
        let open_row = open_row.clone();
        move || {
            if let Some(row) = selected() {
                open_row.set(Some(row));
                dialog.end_modal(ID_OK);
            }
        }
    };
    let open_by_button = open.clone();
    open_button.on_click(move |_| open_by_button());
    list.on_item_activated(move |_| open());
    list.on_item_selected(move |_| update_buttons());
    list.on_item_deselected(move |_| update_buttons());
    close_button.on_click(move |_| dialog.end_modal(ID_CANCEL));

    list.set_focus();
    dialog.centre();
    dialog.show_modal();
    dialog.destroy();
    Managed { rules: rules.take(), open: open_row.get() }
}

/// O editor de uma regra. `None` se a pessoa desistir. O nome vem antes dos grupos, fora deles, e
/// o resumo da regra embaixo muda a cada campo que se mexe.
pub(crate) fn edit(parent: &dyn WxWidget, rule: &SmartRule) -> Option<SmartRule> {
    let dialog = dialogs::new_dialog(parent, &tr("Regra da playlist inteligente"), 620, 720);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let intro = tr(
        "A lista é montada toda vez que você abre a playlist, então ela acompanha as mudanças de avaliação e de histórico.",
    );
    let description = StaticText::builder(&dialog).with_label(&intro).build();
    description.wrap(520);
    sizer.add(&description, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    let caption = StaticText::builder(&dialog).with_label(&tr(NAME_LABEL)).build();
    let name = TextCtrl::builder(&dialog).with_value(&rule.name).build();
    name.set_accessibility_label(&plain_label(&tr(NAME_LABEL)));
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right, MARGIN);
    sizer.add(&name, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);

    // Os grupos rolam se a tela for baixa.
    let page = ScrolledWindow::builder(&dialog).build();
    page.set_scroll_rate(0, 12);
    let page_sizer = BoxSizer::builder(Orientation::Vertical).build();
    let shown = rule_values(rule);
    let mut form = Form::default();
    form.add_groups(&page, &page_sizer, RULE, &|key| shown.get(key).cloned().unwrap_or_default());
    page.set_sizer(page_sizer, true);
    sizer.add(&page, 1, SizerFlag::Expand, 0);

    let summary = StaticText::builder(&dialog).with_label("").build();
    sizer.add(&summary, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    let row = BoxSizer::builder(Orientation::Horizontal).build();
    let save = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&Salvar")).build();
    let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Cancelar")).build();
    row.add(&save, 0, SizerFlag::Right, 8);
    row.add(&cancel, 0, SizerFlag::Right, 0);
    sizer.add_sizer(&row, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::AlignRight, MARGIN);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    save.set_default();

    let refresh: Rc<dyn Fn()> = {
        let form = form.clone();
        Rc::new(move || {
            let rule = rule_from_values(&name.get_value(), form.values());
            summary.set_label(&summary_text(&rule));
            summary.wrap(520);
            dialog.layout();
        })
    };
    let again = refresh.clone();
    form.on_change(Rc::new(move || again()));
    let again = refresh.clone();
    form.on_edited(Rc::new(move || again()));
    refresh();

    // Sem nome a regra não vale: a janela continua aberta, com o foco no nome.
    save.on_click(move |_| {
        if name.get_value().trim().is_empty() {
            let text = tr("Dê um nome à playlist inteligente antes de salvar.");
            dialogs::message(&dialog, &tr("Nome obrigatório"), &text, MessageDialogStyle::IconInformation);
            name.set_focus();
        } else {
            dialog.end_modal(ID_OK);
        }
    });
    cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));

    name.set_focus();
    name.select_all();
    dialog.centre();
    let saved = (dialog.show_modal() == ID_OK).then(|| rule_from_values(&name.get_value(), form.values()));
    dialog.destroy();
    saved
}
