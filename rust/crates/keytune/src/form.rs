//! Formulários: os campos descritos numa lista viram controles nativos, com nome,
//! descrição e grupo que o leitor de tela fala.

use std::rc::Rc;

use keytune_core::i18n::tr;
use serde_json::Value;
use wxdragon::prelude::*;

use crate::{dialogs, sounds};

pub enum Field {
    Check {
        key: &'static str,
        label: &'static str,
        help: &'static str,
    },
    Number {
        key: &'static str,
        label: &'static str,
        help: &'static str,
        range: (i32, i32),
    },
    Text {
        key: &'static str,
        label: &'static str,
        help: &'static str,
    },
    /// Um caminho, com um botão para escolher a pasta.
    Folder {
        key: &'static str,
        label: &'static str,
        help: &'static str,
        /// O título da janela de escolha.
        choose: &'static str,
    },
    /// O valor gravado e o texto de cada opção.
    Choice {
        key: &'static str,
        label: &'static str,
        help: &'static str,
        options: fn() -> Vec<(Value, String)>,
    },
    /// Um aviso da lista de avisos que falam. Marcado quer dizer ligado.
    Notice {
        id: &'static str,
        label: &'static str,
    },
    /// Um som da lista de sons que tocam. Ao ser marcado, ele toca.
    Sound {
        id: &'static str,
        label: &'static str,
    },
}
pub struct Group {
    pub title: &'static str,
    pub fields: &'static [Field],
}

pub const fn check(key: &'static str, label: &'static str, help: &'static str) -> Field {
    Field::Check { key, label, help }
}

pub const fn number(key: &'static str, label: &'static str, help: &'static str, range: (i32, i32)) -> Field {
    Field::Number { key, label, help, range }
}

/// Um controle na tela e como ler o valor dele.
#[derive(Clone)]
enum Control {
    Check(CheckBox),
    Number(SpinCtrl),
    Text(TextCtrl, Option<Button>),
    Choice(Choice, Vec<Value>),
    Notice(CheckBox),
    Sound(CheckBox),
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
            let title = tr(group.title).replace('&', "");
            let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, parent, &title).build();
            // Os controles são filhos do grupo: é assim que o leitor de tela fala o nome dele.
            let Some(inside) = section.get_static_box() else { continue };
            for field in group.fields {
                let control = add_field(field, &inside, &section, read);
                self.0.push(control);
            }
            sizer.add_sizer(&section, 0, SizerFlag::All | SizerFlag::Expand, 8);
        }
    }

    /// O que está em cada campo. Os avisos saem em [`Self::silenced`].
    pub fn values(&self) -> Vec<(&'static str, Value)> {
        let read = |control: &Control| match control {
            Control::Check(control) => Some(control.get_value().into()),
            Control::Number(control) => Some(control.value().into()),
            Control::Text(control, _) => Some(control.get_value().trim().into()),
            Control::Choice(control, values) => values.get(control.get_selection().unwrap_or(0) as usize).cloned(),
            Control::Notice(_) | Control::Sound(_) => None,
        };
        self.0.iter().filter_map(|(key, control)| Some((*key, read(control)?))).collect()
    }

    pub fn value(&self, key: &str) -> Value {
        self.values().into_iter().find(|(name, _)| *name == key).map(|(_, value)| value).unwrap_or_default()
    }

    /// Os avisos desligados.
    pub fn silenced(&self) -> Vec<String> {
        let off = |control: &Control| matches!(control, Control::Notice(control) if !control.get_value());
        self.0.iter().filter(|(_, control)| off(control)).map(|(id, _)| (*id).to_owned()).collect()
    }

    /// Os sons desligados.
    pub fn muted(&self) -> Vec<String> {
        let off = |control: &Control| matches!(control, Control::Sound(control) if !control.get_value());
        self.0.iter().filter(|(_, control)| off(control)).map(|(id, _)| (*id).to_owned()).collect()
    }

    /// Um campo que não se aplica fica desligado, nunca some.
    pub fn enable(&self, key: &str, enabled: bool) {
        for (_, control) in self.0.iter().filter(|(name, _)| *name == key) {
            match control {
                Control::Check(control) | Control::Notice(control) | Control::Sound(control) => {
                    control.enable(enabled);
                }
                Control::Number(control) => control.enable(enabled),
                Control::Choice(control, _) => control.enable(enabled),
                Control::Text(control, button) => {
                    control.enable(enabled);
                    if let Some(button) = button {
                        button.enable(enabled);
                    }
                }
            }
        }
    }

    fn on_change(&self, action: Rc<dyn Fn()>) {
        for (_, control) in &self.0 {
            let action = action.clone();
            match control {
                Control::Check(control) => {
                    control.on_toggled(move |_| action());
                }
                Control::Choice(control, _) => {
                    control.on_selection_changed(move |_| action());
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
) -> (&'static str, Control) {
    let side = SizerFlag::All | SizerFlag::Expand;
    let describe = |widget: &dyn WxWidget, label: &str, help: &str| {
        if !help.is_empty() {
            widget.set_tooltip(&tr(help));
            widget.set_accessibility_description(&tr(help));
        }
        widget.set_accessibility_label(&tr(label).replace('&', ""));
    };
    // O rótulo é criado logo antes do controle: é essa ordem que dá o nome a ele.
    let caption = |label: &str| {
        let caption = StaticText::builder(parent).with_label(&tr(label)).build();
        sizer.add(&caption, 0, side, 6);
    };
    match field {
        Field::Check { key, label, help } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            control.set_value(read(key).as_bool().unwrap_or(false));
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            (key, Control::Check(control))
        }
        Field::Notice { id, label } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            let off = read("announcements_disabled");
            control.set_value(!off.as_array().is_some_and(|names| names.iter().any(|name| name == id)));
            describe(&control, label, "");
            sizer.add(&control, 0, side, 4);
            (id, Control::Notice(control))
        }
        Field::Sound { id, label } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            let off = read("interface_sounds_disabled");
            control.set_value(!off.as_array().is_some_and(|names| names.iter().any(|name| name == id)));
            describe(&control, label, "");
            sizer.add(&control, 0, side, 4);
            let custom = read("interface_sounds_custom");
            let custom = custom.get(*id).and_then(Value::as_str).unwrap_or_default().to_owned();
            let (id, volume) = (*id, read("interface_sounds_volume").as_i64().unwrap_or(0));
            control.on_toggled(move |_| {
                if control.get_value() {
                    sounds::play(id, volume, &custom);
                }
            });
            (id, Control::Sound(control))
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
            (key, Control::Choice(control, values))
        }
        Field::Text { key, label, help } => {
            caption(label);
            let control = TextCtrl::builder(parent).with_value(read(key).as_str().unwrap_or_default()).build();
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            (key, Control::Text(control, None))
        }
        Field::Folder { key, label, help, choose } => {
            caption(label);
            let control = TextCtrl::builder(parent).with_value(read(key).as_str().unwrap_or_default()).build();
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            let button = Button::builder(parent).with_label(&tr("&Escolher pasta...")).build();
            let (parent, choose) = (*parent, tr(choose));
            button.on_click(move |_| {
                if let Some(folder) = dialogs::choose_folder(&parent, &choose, &control.get_value()) {
                    control.set_value(&folder);
                }
            });
            sizer.add(&button, 0, SizerFlag::All, 6);
            (key, Control::Text(control, Some(button)))
        }
    }
}

/// Uma janela com um formulário só.
pub struct Question<'a> {
    pub title: String,
    pub intro: String,
    pub groups: &'a [Group],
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
    page.set_focus();
    dialog.centre();
    let values = (dialog.show_modal() == ID_OK).then(|| form.values());
    dialog.destroy();
    values
}
