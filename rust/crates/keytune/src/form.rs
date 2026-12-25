//! Formulários: os campos descritos numa lista viram controles nativos, com nome,
//! descrição e grupo que o leitor de tela fala.

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use serde_json::{Value, json};
use wxdragon::prelude::*;

use crate::app::{App, current};
use crate::dialogs;

pub enum Field<'a> {
    Check {
        key: &'static str,
        label: &'a str,
        help: &'a str,
    },
    Number {
        key: &'static str,
        label: &'a str,
        help: &'a str,
        range: (i32, i32),
    },
    Text {
        key: &'static str,
        label: &'a str,
        help: &'a str,
    },
    /// Um caminho, com um botão para escolher a pasta.
    Folder {
        key: &'static str,
        label: &'a str,
        help: &'a str,
        /// O título da janela de escolha.
        choose: &'static str,
        /// O texto do botão. Como no Python, o atalho dele não pode ser o de outro controle da janela.
        browse: &'static str,
    },
    /// O valor gravado e o texto de cada opção.
    Choice {
        key: &'static str,
        label: &'a str,
        help: &'a str,
        options: fn() -> Vec<(Value, String)>,
    },
    /// Um ganho em decibéis.
    Gain {
        key: &'static str,
        label: &'a str,
        help: &'a str,
    },
    /// Um item que se desliga guardando o nome dele na lista `list`.
    Switch {
        list: &'static str,
        id: &'static str,
        label: &'a str,
    },
    /// Um item que se liga guardando o nome dele na lista `list`.
    Member {
        list: &'static str,
        id: &'static str,
        label: &'a str,
    },
    /// Um botão que faz algo na hora, sem fechar a janela.
    Action {
        label: &'a str,
        help: &'a str,
        run: fn(&Rc<App>, &dyn WxWidget),
    },
    /// Como [`Field::Action`], mas com uma chave, para ligar e desligar o botão.
    Button {
        key: &'static str,
        label: &'a str,
        help: &'a str,
        run: fn(&Rc<App>, &dyn WxWidget),
    },
    /// Um texto solto, que pode ser mostrado ou escondido pela chave.
    Note {
        key: &'static str,
        text: &'a str,
    },
}

/// O texto de um rótulo sem o atalho: `&Texto` vira `Texto`, e `&&` volta a ser `&`.
/// É o nome que o leitor de tela fala, como `strip_mnemonic` do Python.
pub fn plain_label(label: &str) -> String {
    label.replace("&&", "\u{0}").replace('&', "").replace('\u{0}', "&")
}

pub struct Group<'a> {
    pub title: &'static str,
    pub fields: &'a [Field<'a>],
}

pub const fn check<'a>(key: &'static str, label: &'a str, help: &'a str) -> Field<'a> {
    Field::Check { key, label, help }
}

pub const fn number<'a>(key: &'static str, label: &'a str, help: &'a str, range: (i32, i32)) -> Field<'a> {
    Field::Number { key, label, help, range }
}

/// De -12 a 12 dB, de meio em meio. As setas nativas da lista dizem cada valor,
/// o que o campo decimal do Windows não faz. Um valor fora da grade entra nela.
fn gains(current: f64) -> Vec<(Value, String)> {
    let mut values: Vec<f64> = (-24..=24).rev().map(|half| f64::from(half) / 2.0).collect();
    if !values.contains(&current) {
        values.push(current);
        values.sort_by(|a, b| b.total_cmp(a));
    }
    let text = |gain: f64| if gain == 0.0 { "0 dB".to_owned() } else { format!("{gain:+.1} dB") };
    values.into_iter().map(|gain| (json!(gain), text(gain))).collect()
}

/// Um controle na tela e como ler o valor dele.
#[derive(Clone)]
enum Control {
    Check(CheckBox),
    Number(SpinCtrl),
    Text(TextCtrl, Option<Button>),
    Choice(Choice, Rc<RefCell<Vec<Value>>>),
    Switch(&'static str, CheckBox),
    Member(&'static str, CheckBox),
    Button(Button),
    Note(StaticText),
}

/// Os controles de um formulário, cada um com a chave do que guarda.
#[derive(Clone, Default)]
pub struct Form(Vec<(&'static str, Control)>);

impl Form {
    /// Cria os grupos e os campos. `read` dá o valor atual de cada chave.
    pub fn add_groups(
        &mut self,
        parent: &impl WxWidget,
        sizer: &BoxSizer,
        groups: &[Group],
        read: &dyn Fn(&str) -> Value,
    ) {
        for group in groups {
            let title = plain_label(&tr(group.title));
            let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, parent, &title).build();
            // Os controles são filhos do grupo: é assim que o leitor de tela fala o nome dele.
            let Some(inside) = section.get_static_box() else { continue };
            for field in group.fields {
                let control = add_field(field, &inside, &section, read);
                self.0.extend(control);
            }
            sizer.add_sizer(&section, 0, SizerFlag::All | SizerFlag::Expand, 8);
        }
    }

    /// O que está em cada campo. Os itens de lista saem em [`Self::switched_off`].
    pub fn values(&self) -> Vec<(&'static str, Value)> {
        let read = |control: &Control| match control {
            Control::Check(control) => Some(control.get_value().into()),
            Control::Number(control) => Some(control.value().into()),
            Control::Text(control, _) => Some(control.get_value().trim().into()),
            Control::Choice(control, values) => {
                values.borrow().get(control.get_selection().unwrap_or(0) as usize).cloned()
            }
            Control::Switch(..) | Control::Member(..) | Control::Button(_) | Control::Note(_) => None,
        };
        self.0.iter().filter_map(|(key, control)| Some((*key, read(control)?))).collect()
    }

    pub fn value(&self, key: &str) -> Value {
        self.values().into_iter().find(|(name, _)| *name == key).map(|(_, value)| value).unwrap_or_default()
    }

    /// Os itens desligados da lista `list`.
    pub fn switched_off(&self, list: &str) -> Vec<String> {
        let off = |control: &Control| matches!(control, Control::Switch(name, control) if *name == list && !control.get_value());
        self.0.iter().filter(|(_, control)| off(control)).map(|(id, _)| (*id).to_owned()).collect()
    }

    /// Se uma caixa de marcar, ou um item de lista, está ligada. `None` para outros campos.
    pub fn is_checked(&self, key: &str) -> Option<bool> {
        self.0.iter().find(|(name, _)| *name == key).and_then(|(_, control)| match control {
            Control::Check(control) | Control::Switch(_, control) | Control::Member(_, control) => {
                Some(control.get_value())
            }
            _ => None,
        })
    }

    /// Os itens ligados da lista `list`, na ordem da tela.
    pub fn members(&self, list: &str) -> Vec<String> {
        let on = |control: &Control| matches!(control, Control::Member(name, control) if *name == list && control.get_value());
        self.0.iter().filter(|(_, control)| on(control)).map(|(id, _)| (*id).to_owned()).collect()
    }

    /// Se o formulário tem os itens da lista `list`, para as que guardam o que está ligado.
    pub fn has_members(&self, list: &str) -> bool {
        self.0.iter().any(|(_, control)| matches!(control, Control::Member(name, _) if *name == list))
    }

    /// Se o formulário tem os itens da lista `list`.
    pub fn has_switches(&self, list: &str) -> bool {
        self.0.iter().any(|(_, control)| matches!(control, Control::Switch(name, _) if *name == list))
    }

    /// Leva o foco ao campo `key`. `false` se não há um campo com essa chave.
    pub fn focus(&self, key: &str) -> bool {
        let Some((_, control)) = self.0.iter().find(|(known, _)| *known == key) else { return false };
        match control {
            Control::Check(control) => control.set_focus(),
            Control::Number(control) => control.set_focus(),
            Control::Text(control, _) => control.set_focus(),
            Control::Choice(control, _) => control.set_focus(),
            Control::Member(_, control) => control.set_focus(),
            Control::Button(control) => control.set_focus(),
            Control::Switch(..) | Control::Note(_) => return false,
        }
        true
    }

    /// Um campo que não se aplica fica desligado, nunca some.
    pub fn enable(&self, key: &str, enabled: bool) {
        for (_, control) in self.0.iter().filter(|(name, _)| *name == key) {
            match control {
                Control::Check(control) | Control::Switch(_, control) | Control::Member(_, control) => {
                    control.enable(enabled)
                }
                Control::Number(control) => control.enable(enabled),
                Control::Choice(control, _) => control.enable(enabled),
                Control::Button(control) => control.enable(enabled),
                Control::Note(control) => control.enable(enabled),
                Control::Text(control, button) => {
                    control.enable(enabled);
                    if let Some(button) = button {
                        button.enable(enabled);
                    }
                }
            }
        }
    }

    pub fn on_change(&self, action: Rc<dyn Fn()>) {
        self.on_changed(Rc::new(move |_| action()));
    }

    /// Chama `action` com a chave do campo que a pessoa mudou.
    pub fn on_changed(&self, action: Rc<dyn Fn(&str)>) {
        for (key, control) in &self.0 {
            let (action, key) = (action.clone(), *key);
            match control {
                Control::Check(control) | Control::Switch(_, control) | Control::Member(_, control) => {
                    control.on_toggled(move |_| action(key));
                }
                Control::Choice(control, _) => {
                    control.on_selection_changed(move |_| action(key));
                }
                _ => {}
            }
        }
    }

    /// Troca as opções de uma lista de escolha, ficando em `selected` se ele existir.
    pub fn set_choices(&self, key: &str, options: Vec<(Value, String)>, selected: &Value) {
        for (_, control) in self.0.iter().filter(|(name, _)| *name == key) {
            let Control::Choice(control, values) = control else { continue };
            let (new_values, labels): (Vec<Value>, Vec<String>) = options.iter().cloned().unzip();
            let position = new_values.iter().position(|value| value == selected).unwrap_or(0);
            control.clear();
            for label in &labels {
                control.append(label);
            }
            control.set_selection(position as u32);
            *values.borrow_mut() = new_values;
        }
    }

    /// Mostra ou esconde um campo. Só vale antes de a janela ser medida.
    pub fn show(&self, key: &str, shown: bool) {
        for (_, control) in self.0.iter().filter(|(name, _)| *name == key) {
            match control {
                Control::Note(control) => {
                    control.show(shown);
                }
                Control::Button(control) => {
                    control.show(shown);
                }
                _ => {}
            }
        }
    }
}

fn add_field(
    field: &Field,
    parent: &StaticBox,
    sizer: &StaticBoxSizer,
    read: &dyn Fn(&str) -> Value,
) -> Option<(&'static str, Control)> {
    let side = SizerFlag::All | SizerFlag::Expand;
    let describe = |widget: &dyn WxWidget, label: &str, help: &str| {
        if !help.is_empty() {
            widget.set_tooltip(&tr(help));
            widget.set_accessibility_description(&tr(help));
        }
        widget.set_accessibility_label(&plain_label(&tr(label)));
    };
    // O rótulo é criado logo antes do controle: é essa ordem que dá o nome a ele.
    let caption = |label: &str| {
        let caption = StaticText::builder(parent).with_label(&tr(label)).build();
        sizer.add(&caption, 0, side, 6);
    };
    Some(match field {
        Field::Check { key, label, help } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            control.set_value(read(key).as_bool().unwrap_or(false));
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            (key, Control::Check(control))
        }
        Field::Switch { list, id, label } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            let off = read(list);
            control.set_value(!off.as_array().is_some_and(|names| names.iter().any(|name| name == id)));
            describe(&control, label, "");
            sizer.add(&control, 0, side, 4);
            (id, Control::Switch(list, control))
        }
        Field::Member { list, id, label } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            let on = read(list);
            control.set_value(on.as_array().is_some_and(|names| names.iter().any(|name| name == id)));
            describe(&control, label, "");
            sizer.add(&control, 0, side, 4);
            (id, Control::Member(list, control))
        }
        Field::Number { key, label, help, range } => {
            caption(label);
            let control = SpinCtrl::builder(parent)
                .with_min_value(range.0)
                .with_max_value(range.1)
                .with_initial_value(read(key).as_i64().unwrap_or(0) as i32)
                .build();
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            (key, Control::Number(control))
        }
        Field::Choice { key, label, help, options } => {
            let (values, labels): (Vec<Value>, Vec<String>) = options().into_iter().unzip();
            caption(label);
            let control = Choice::builder(parent).with_choices(labels).build();
            let current = read(key);
            control.set_selection(values.iter().position(|value| *value == current).unwrap_or(0) as u32);
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            (key, Control::Choice(control, Rc::new(RefCell::new(values))))
        }
        Field::Gain { key, label, help } => {
            let current = read(key).as_f64().unwrap_or(0.0);
            let (values, labels): (Vec<Value>, Vec<String>) = gains(current).into_iter().unzip();
            caption(label);
            let control = Choice::builder(parent).with_choices(labels).build();
            control.set_selection(values.iter().position(|value| value.as_f64() == Some(current)).unwrap_or(0) as u32);
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            (key, Control::Choice(control, Rc::new(RefCell::new(values))))
        }
        Field::Action { label, help, run } => {
            add_button(label, help, *run, parent, sizer, &describe);
            return None;
        }
        Field::Button { key, label, help, run } => {
            let button = add_button(label, help, *run, parent, sizer, &describe);
            (key, Control::Button(button))
        }
        Field::Note { key, text } => {
            let note = StaticText::builder(parent).with_label(&tr(text)).build();
            note.wrap(520);
            sizer.add(&note, 0, side, 6);
            (key, Control::Note(note))
        }
        Field::Text { key, label, help } => {
            caption(label);
            let control = TextCtrl::builder(parent).with_value(read(key).as_str().unwrap_or_default()).build();
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            (key, Control::Text(control, None))
        }
        Field::Folder { key, label, help, choose, browse } => {
            caption(label);
            let control = TextCtrl::builder(parent).with_value(read(key).as_str().unwrap_or_default()).build();
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            let button = Button::builder(parent).with_label(&tr(browse)).build();
            let (parent, choose) = (*parent, tr(choose));
            button.on_click(move |_| {
                if let Some(folder) = dialogs::choose_folder(&parent, &choose, &control.get_value()) {
                    control.set_value(&folder);
                }
            });
            sizer.add(&button, 0, SizerFlag::All, 6);
            (key, Control::Text(control, Some(button)))
        }
    })
}

fn add_button(
    label: &str,
    help: &str,
    run: fn(&Rc<App>, &dyn WxWidget),
    parent: &StaticBox,
    sizer: &StaticBoxSizer,
    describe: &dyn Fn(&dyn WxWidget, &str, &str),
) -> Button {
    let button = Button::builder(parent).with_label(&tr(label)).build();
    describe(&button, label, help);
    let parent = *parent;
    button.on_click(move |_| {
        if let Some(app) = current() {
            run(&app, &parent);
        }
    });
    sizer.add(&button, 0, SizerFlag::All, 6);
    button
}

/// Uma janela com um formulário só.
pub struct Question<'a> {
    pub title: String,
    pub intro: String,
    pub groups: &'a [Group<'a>],
    pub confirm: String,
    /// Liga e desliga campos conforme a escolha dos outros.
    pub refresh: fn(&Form),
}

/// Mostra a janela. `None` se a pessoa desistir.
pub fn ask(
    parent: &dyn WxWidget,
    question: &Question,
    read: &dyn Fn(&str) -> Value,
) -> Option<Vec<(&'static str, Value)>> {
    ask_focused(parent, question, read, "")
}

/// Como [`ask`], com o foco no campo `focus` (a chave dele); vazia, no primeiro.
pub fn ask_focused(
    parent: &dyn WxWidget,
    question: &Question,
    read: &dyn Fn(&str) -> Value,
    focus: &str,
) -> Option<Vec<(&'static str, Value)>> {
    let dialog = dialogs::new_dialog(parent, &question.title, 620, 640);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    if !question.intro.is_empty() {
        let intro = StaticText::builder(&dialog).with_label(&question.intro).build();
        sizer.add(&intro, 0, SizerFlag::All | SizerFlag::Expand, 12);
    }
    let page = ScrolledWindow::builder(&dialog).build();
    page.set_scroll_rate(0, 12);
    let page_sizer = BoxSizer::builder(Orientation::Vertical).build();
    let mut form = Form::default();
    form.add_groups(&page, &page_sizer, question.groups, read);
    page.set_sizer(page_sizer, true);
    sizer.add(&page, 1, SizerFlag::Expand, 0);
    dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &question.confirm), (ID_CANCEL, &tr("&Cancelar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    let refresh = question.refresh;
    let shown = form.clone();
    form.on_change(Rc::new(move || refresh(&shown)));
    refresh(&form);
    if !form.focus(focus) {
        page.set_focus();
    }
    dialog.centre();
    let values = (dialog.show_modal() == ID_OK).then(|| form.values());
    dialog.destroy();
    values
}

#[cfg(test)]
mod tests {
    use super::{gains, plain_label};

    #[test]
    fn the_spoken_name_drops_the_shortcut_but_keeps_a_real_ampersand() {
        assert_eq!(plain_label("&Salvar"), "Salvar");
        assert_eq!(plain_label("Con&verter"), "Converter");
        // O "&&" é um "&" de verdade: o nome de um preset como "Rock & Roll" chega inteiro.
        assert_eq!(plain_label("Equalizador: Rock && Roll"), "Equalizador: Rock & Roll");
    }

    #[test]
    fn gains_keep_a_value_outside_the_steps() {
        assert_eq!((gains(0.0).len(), gains(0.0)[0].1.as_str(), gains(0.0)[24].1.as_str()), (49, "+12.0 dB", "0 dB"));
        let found = gains(1.3);
        assert_eq!((found.len(), found.iter().filter(|(_, text)| text == "+1.3 dB").count()), (50, 1));
    }
}
