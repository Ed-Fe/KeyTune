//! O campo só de leitura da ajuda, igual a `reading_dialog.py`.
//!
//! Todo texto longo e fixo da ajuda nasce aqui, para se ler do mesmo jeito:
//! o rótulo visível logo antes do campo (é dele que o leitor de tela tira o
//! nome), sem quebra automática de linha e com o cursor no começo.

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

/// A folga em volta dos controles.
pub const MARGIN: i32 = 10;

/// O nome de um rótulo sem o atalho: "&Texto" vira "Texto".
pub fn plain_label(label: &str) -> String {
    label.replace("&&", "\u{0}").replace('&', "").replace('\u{0}', "&")
}

/// Cria o campo, sem o pôr em nenhum sizer. Crie o rótulo logo antes.
pub fn create_field(parent: &impl WxWidget, name: &str, text: &str) -> TextCtrl {
    let field = TextCtrl::builder(parent)
        .with_value(text)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    let name = plain_label(name);
    field.set_name(&name);
    field.set_accessibility_label(&name);
    field.set_insertion_point(0);
    field
}

/// O rótulo ("Texto:") seguido do campo, os dois no sizer. Devolve o campo.
pub fn add_field(parent: &impl WxWidget, sizer: &BoxSizer, label: &str, text: &str) -> TextCtrl {
    let caption = StaticText::builder(parent).with_label(&format!("{label}:")).build();
    let field = create_field(parent, label, text);
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);
    sizer.add(&field, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);
    field
}

/// Uma mensagem de erro que se fecha com Enter.
pub fn failed(parent: &impl WxWidget, message: &str, title: &str) {
    MessageDialog::builder(parent, message, title)
        .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconError)
        .build()
        .show_modal();
}

/// Uma caixa só de leitura com o cursor no começo, igual a `show_reading_dialog` do Python.
///
/// Cada ação é um botão que fecha a caixa; devolve a que foi escolhida (a primeira é a 0),
/// para quem chamou fazê-la depois que a caixa sumiu. Fechar ou Esc devolve `None`.
pub fn show_dialog(parent: &impl WxWidget, title: &str, label: &str, text: &str, actions: &[String]) -> Option<usize> {
    const FIRST_ACTION: i32 = 7000;
    let dialog = Dialog::builder(parent, title)
        .with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
        .with_size(640, 420)
        .build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let field = add_field(&dialog, &sizer, label, text);
    field.set_min_size(Size::new(520, 260));
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add_stretch_spacer(1);
    for (index, action) in actions.iter().enumerate() {
        let id = FIRST_ACTION + index as i32;
        let button = Button::builder(&dialog).with_id(id).with_label(action).build();
        button.on_click(move |_| dialog.end_modal(id));
        row.add(&button, 0, SizerFlag::Right, 8);
    }
    let close = Button::builder(&dialog).with_id(ID_CLOSE).with_label(&tr("&Fechar")).build();
    close.on_click(move |_| dialog.end_modal(ID_CLOSE));
    row.add(&close, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&row, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, MARGIN);
    dialog.set_sizer_and_fit(sizer, true);
    dialog.set_escape_id(ID_CLOSE);
    dialog.centre();
    field.set_focus();
    let chosen = dialog.show_modal();
    dialog.destroy();
    usize::try_from(chosen - FIRST_ACTION).ok().filter(|index| *index < actions.len())
}

/// Troca o texto do campo e leva o cursor a `line` (a primeira é a 0).
pub fn show(field: &TextCtrl, text: &str, line: usize) {
    field.change_value(text);
    field.set_insertion_point(if line == 0 { 0 } else { field.xy_to_position(0, line as i64) });
}

/// A linha e a coluna do cursor, e o texto da linha.
pub fn line_at_cursor(field: &TextCtrl) -> (String, usize) {
    match field.position_to_xy(field.get_insertion_point()) {
        Some((column, line)) => (field.get_line_text(line), usize::try_from(column).unwrap_or(0)),
        None => (String::new(), 0),
    }
}

#[cfg(test)]
mod tests {
    use super::plain_label;

    #[test]
    fn labels_lose_their_shortcut_mark() {
        assert_eq!(plain_label("&Texto"), "Texto");
        assert_eq!(plain_label("Abrir no &navegador"), "Abrir no navegador");
        assert_eq!(plain_label("Pesquisa && busca"), "Pesquisa & busca");
    }
}
