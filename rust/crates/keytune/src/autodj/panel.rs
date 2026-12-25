//! O painel da sessão AutoDJ, que fica acima da lista da aba (`autodj_panel.py`).
//!
//! Cada aba de playlist tem o seu, escondido até a aba virar uma sessão. A
//! ordem do Tab é: informações, trocar próxima, recalcular, pausar ou retomar,
//! encerrar.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

use crate::app::{Rows, current};

/// Os botões do painel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ReplaceNext,
    Recalculate,
    TogglePreparation,
    Stop,
}

/// O que o painel mostra.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub visible: bool,
    pub summary: String,
    pub details: String,
    pub preparation_paused: bool,
    pub can_replace_next: bool,
    pub can_recalculate: bool,
}

/// O texto do campo de informações: o resumo e, na linha de baixo, os detalhes.
pub fn information(summary: &str, details: &str) -> String {
    [summary, details].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\r\n")
}

#[derive(Clone, Copy)]
pub struct SessionPanel {
    panel: Panel,
    info: TextCtrl,
    replace: Button,
    recalculate: Button,
    toggle: Button,
    stop: Button,
}

struct Entry {
    rows: Weak<RefCell<Rows>>,
    panel: SessionPanel,
    shown: Option<View>,
}

thread_local! {
    static PANELS: RefCell<HashMap<usize, Entry>> = RefCell::new(HashMap::new());
}

/// Quem identifica a aba: as linhas da lista dela nascem e morrem com ela.
pub fn key(rows: &Rc<RefCell<Rows>>) -> usize {
    Rc::as_ptr(rows) as usize
}

fn describe(button: &Button, name: &str, help: &str) {
    button.set_tooltip(help);
    button.set_accessibility_label(name);
    button.set_accessibility_description(help);
}

fn toggle_texts(paused: bool) -> (String, String, String) {
    if paused {
        (
            tr("&Retomar preparação"),
            tr("Retomar preparação do AutoDJ"),
            tr("Retoma a análise e preparação de novas faixas."),
        )
    } else {
        (
            tr("&Pausar preparação"),
            tr("Pausar preparação do AutoDJ"),
            tr("Interrompe temporariamente a análise e preparação de novas faixas."),
        )
    }
}

/// Cria o painel da aba, escondido, no alto da coluna da lista. Deve ser
/// chamado antes de pôr o resto na coluna: o `sizer` só aceita itens no fim.
pub fn attach(side: &Panel, sizer: &BoxSizer, rows: &Rc<RefCell<Rows>>) {
    let panel = Panel::builder(side).with_style(PanelStyle::TabTraversal).build();
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let group = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, &panel, &tr("Sessão AutoDJ")).build();
    let Some(inside) = group.get_static_box() else { return };

    let caption = StaticText::builder(&inside).with_label(&tr("Informações da sessão AutoDJ")).build();
    let info = TextCtrl::builder(&inside)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    info.set_tooltip(&tr("Resume o estado da sessão e informa como será a próxima transição."));
    info.set_accessibility_label(&tr("Informações da sessão AutoDJ"));
    info.set_min_size(Size::new(-1, 88));

    let button = |label: &str, name: &str, help: &str| {
        let button = Button::builder(&inside).with_label(&tr(label)).build();
        describe(&button, &tr(name), &tr(help));
        button
    };
    let replace = button(
        "Trocar pró&xima",
        "Trocar próxima faixa do AutoDJ",
        "Escolhe outra faixa preparada para a próxima transição.",
    );
    let recalculate = button(
        "&Recalcular sequência",
        "Recalcular sequência do AutoDJ",
        "Descarta a sequência preparada e calcula uma nova ordem de reprodução.",
    );
    let (label, name, help) = toggle_texts(false);
    let toggle = Button::builder(&inside).with_label(&label).build();
    describe(&toggle, &name, &help);
    let stop = button(
        "&Encerrar AutoDJ",
        "Encerrar AutoDJ e manter sequência",
        "Encerra o AutoDJ sem remover as músicas que já foram preparadas.",
    );

    for (control, action) in [
        (replace, Action::ReplaceNext),
        (recalculate, Action::Recalculate),
        (toggle, Action::TogglePreparation),
        (stop, Action::Stop),
    ] {
        control.on_click(move |_| {
            if let Some(app) = current() {
                super::actions::press(&app, action);
            }
        });
    }

    let grid = GridSizer::builder(0, 2).with_vgap(4).with_hgap(4).build();
    for control in [&replace, &recalculate, &toggle, &stop] {
        grid.add(control, 0, SizerFlag::Expand, 0);
    }
    group.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 6);
    group.add(&info, 0, SizerFlag::All | SizerFlag::Expand, 6);
    group.add_sizer(&grid, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 6);
    root.add_sizer(&group, 0, SizerFlag::Expand, 0);
    panel.set_sizer(root, true);
    panel.show(false);
    sizer.add(&panel, 0, SizerFlag::Expand | SizerFlag::Bottom, 6);

    let entry = Entry {
        rows: Rc::downgrade(rows),
        panel: SessionPanel { panel, info, replace, recalculate, toggle, stop },
        shown: None,
    };
    PANELS.with(|panels| {
        let mut panels = panels.borrow_mut();
        // Abas fechadas já não têm linhas: o painel delas não serve mais.
        panels.retain(|_, entry| entry.rows.strong_count() > 0);
        panels.insert(key(rows), entry);
    });
}

/// O painel de uma aba, se ela tem um.
pub fn of(rows: &Rc<RefCell<Rows>>) -> Option<SessionPanel> {
    PANELS.with(|panels| panels.borrow().get(&key(rows)).map(|entry| entry.panel))
}

/// Mostra o que mudou. O foco nunca se mexe sozinho.
pub fn update(rows: &Rc<RefCell<Rows>>, view: &View) {
    let Some(panel) = PANELS.with(|panels| {
        let mut panels = panels.borrow_mut();
        let entry = panels.get_mut(&key(rows))?;
        if entry.shown.as_ref() == Some(view) {
            return None;
        }
        entry.shown = Some(view.clone());
        Some(entry.panel)
    }) else {
        return;
    };
    panel.show(view);
}

impl SessionPanel {
    fn show(&self, view: &View) {
        let text = information(&view.summary, &view.details);
        if self.info.get_value() != text {
            self.info.change_value(&text);
            if !self.info.has_focus() {
                self.info.set_insertion_point(0);
            }
        }
        self.replace.enable(view.can_replace_next);
        self.recalculate.enable(view.can_recalculate);
        let (label, name, help) = toggle_texts(view.preparation_paused);
        self.toggle.set_label(&label);
        describe(&self.toggle, &name, &help);
        let changed = self.panel.is_shown() != view.visible;
        self.panel.show(view.visible);
        if changed && let Some(parent) = self.panel.get_parent() {
            parent.layout();
        }
    }

    pub fn is_shown(&self) -> bool {
        self.panel.is_shown()
    }

    /// Os controles que o Tab alcança agora.
    fn reachable(&self) -> Vec<Box<dyn WxWidget>> {
        let all: [Box<dyn WxWidget>; 5] = [
            Box::new(self.info),
            Box::new(self.replace),
            Box::new(self.recalculate),
            Box::new(self.toggle),
            Box::new(self.stop),
        ];
        all.into_iter().filter(|control| control.is_enabled() && control.is_shown()).collect()
    }

    pub fn contains_focus(&self) -> bool {
        self.panel.is_shown() && self.reachable().iter().any(|control| control.has_focus())
    }

    pub fn focus_first(&self) -> bool {
        let controls = self.reachable();
        controls.first().is_some_and(|control| {
            control.set_focus();
            true
        })
    }

    pub fn focus_last(&self) -> bool {
        let controls = self.reachable();
        controls.last().is_some_and(|control| {
            control.set_focus();
            true
        })
    }

    /// Passa ao controle vizinho. `false` na ponta: quem chamou decide para onde ir.
    pub fn focus_adjacent(&self, backward: bool) -> bool {
        let controls = self.reachable();
        let Some(at) = controls.iter().position(|control| control.has_focus()) else { return false };
        let target = if backward { at.checked_sub(1) } else { Some(at + 1) };
        match target.and_then(|index| controls.get(index)) {
            Some(control) => {
                control.set_focus();
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_information_joins_the_summary_and_details_in_two_lines() {
        assert_eq!(information("Resumo.", "Detalhes."), "Resumo.\r\nDetalhes.");
        assert_eq!(information("Resumo.", ""), "Resumo.");
        assert_eq!(information("", ""), "");
    }

    #[test]
    fn the_toggle_says_what_it_will_do() {
        assert_eq!(toggle_texts(false).0, "&Pausar preparação");
        assert_eq!(toggle_texts(true).1, "Retomar preparação do AutoDJ");
    }
}
