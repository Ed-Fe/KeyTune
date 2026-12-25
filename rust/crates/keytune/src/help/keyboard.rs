//! A ajuda rápida de atalhos (F1), igual a `_show_keyboard_help_dialog` do Python.

use std::rc::Rc;

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

use super::reading::{self, MARGIN};
use crate::app::App;
use crate::dialogs;

pub fn show(app: &Rc<App>) {
    show_over(app, &app.ui.frame);
}

/// Abre a ajuda sobre `parent`: a janela principal ou a tela de boas-vindas.
pub fn show_over(app: &Rc<App>, parent: &impl WxWidget) {
    let overrides = app.state.borrow().settings.object("custom_shortcuts");
    let text = keytune_help::shortcuts_help::keyboard_help_text(&overrides);
    let dialog = dialogs::new_dialog(parent, &tr("Ajuda rápida de atalhos"), 560, 460);
    dialog.set_min_size(Size::new(520, 420));
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(&tr("&Ajuda rápida de atalhos:")).build();
    let field = reading::create_field(&dialog, &tr("Ajuda rápida de atalhos"), &text);
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);
    sizer.add(&field, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);
    dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("F&echar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_OK);
    dialog.centre();
    field.set_focus();
    dialog.show_modal();
    dialog.destroy();
}
