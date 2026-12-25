//! As caixas de texto do KeyTube: ler, escrever e perguntar.

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

use crate::dialogs::{add_buttons, new_dialog};
use crate::sounds::Sound;

const MARGIN: i32 = 12;
const FIRST_ACTION: i32 = 7100;

fn action_id(index: usize) -> i32 {
    FIRST_ACTION + i32::try_from(index).unwrap_or_default()
}

fn action_index(id: i32) -> Option<usize> {
    usize::try_from(id - FIRST_ACTION).ok()
}

/// O nome do campo, como o leitor de tela o fala: "Detalhes:".
fn caption_text(label: &str) -> String {
    format!("{}:", label.trim().trim_end_matches(':'))
}

/// Um texto para ler com as setas, com botões de ação antes de "Fechar".
///
/// Devolve a ação escolhida; a caixa já está fechada quando ela volta, e quem chamou
/// só então faz o que a ação pede.
pub fn read(parent: &dyn WxWidget, title: &str, label: &str, text: &str, actions: &[String]) -> Option<usize> {
    let dialog = new_dialog(parent, title, 640, 520);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    // O rótulo vem logo antes do campo: é dele que o leitor de tela tira o nome.
    let caption = StaticText::builder(&dialog).with_label(&caption_text(label)).build();
    let field = TextCtrl::builder(&dialog)
        .with_value(text)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&field, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    let close = tr("&Fechar");
    let mut buttons: Vec<(i32, &str)> =
        actions.iter().enumerate().map(|(index, action)| (action_id(index), action.as_str())).collect();
    buttons.push((ID_CANCEL, &close));
    add_buttons(&dialog, &sizer, &buttons);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    field.set_insertion_point(0);
    field.set_focus();
    dialog.centre();
    let result = dialog.show_modal();
    dialog.destroy();
    action_index(result).filter(|index| *index < actions.len())
}

/// Um campo de várias linhas para escrever. `None` se a pessoa desistir.
pub fn ask(parent: &dyn WxWidget, title: &str, label: &str, initial: &str) -> Option<String> {
    let dialog = new_dialog(parent, title, 560, 380);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(label).build();
    let field = TextCtrl::builder(&dialog).with_value(initial).with_style(TextCtrlStyle::MultiLine).build();
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&field, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&OK")), (ID_CANCEL, &tr("&Cancelar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    field.set_focus();
    field.set_insertion_point_end();
    dialog.centre();
    let result = dialog.show_modal();
    let text = field.get_value();
    dialog.destroy();
    (result == ID_OK).then_some(text)
}

/// Sim ou não, com "não" na frente: para o que não tem volta.
pub fn confirm_irreversible(parent: &dyn WxWidget, title: &str, message: &str) -> bool {
    if let Some(app) = crate::app::current() {
        app.play_sound(Sound::Question);
    }
    let style = MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion | MessageDialogStyle::NoDefault;
    MessageDialog::builder(parent, message, title).with_style(style).build().show_modal() == ID_YES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_have_their_own_ids() {
        assert_eq!(action_index(action_id(0)), Some(0));
        assert_eq!(action_index(action_id(2)), Some(2));
        assert_eq!(action_index(ID_CANCEL), None);
    }

    #[test]
    fn the_caption_ends_in_one_colon() {
        assert_eq!(caption_text("Detalhes"), "Detalhes:");
        assert_eq!(caption_text("Post:"), "Post:");
        assert_eq!(caption_text(" Sobre o canal "), "Sobre o canal:");
    }
}
