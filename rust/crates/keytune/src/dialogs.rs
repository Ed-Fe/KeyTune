//! Diálogos simples, só com controles nativos: o leitor de tela já os conhece.
//!
//! Cada campo é criado logo depois do rótulo dele. No Windows é essa ordem que
//! dá o nome ao controle.

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

const MARGIN: i32 = 12;

fn media_wildcard() -> String {
    use keytune_core::constants::{AUDIO_EXTENSIONS, VIDEO_EXTENSIONS};
    let mut patterns: Vec<String> =
        AUDIO_EXTENSIONS.iter().chain(&VIDEO_EXTENSIONS).map(|extension| format!("*.{extension}")).collect();
    patterns.extend(["*.m3u".to_owned(), "*.m3u8".to_owned()]);
    format!("{}|{}|{}|*.*", tr("Playlists e mídias suportadas"), patterns.join(";"), tr("Todos os arquivos"))
}

pub fn open_files(parent: &dyn WxWidget, message: &str, folder: &str) -> Vec<String> {
    let dialog = FileDialog::builder(parent)
        .with_message(message)
        .with_default_dir(folder)
        .with_wildcard(&media_wildcard())
        .with_style(FileDialogStyle::Open | FileDialogStyle::Multiple | FileDialogStyle::FileMustExist)
        .build();
    if dialog.show_modal() == ID_OK { dialog.get_paths() } else { Vec::new() }
}

pub fn save_playlist(parent: &dyn WxWidget, folder: &str, title: &str) -> Option<String> {
    let name: String = title.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let dialog = FileDialog::builder(parent)
        .with_message(&tr("Salvar playlist"))
        .with_default_dir(folder)
        .with_default_file(&format!("{name}.m3u8"))
        .with_wildcard(&format!("{}|*.m3u8|{}|*.m3u", tr("Playlist M3U8"), tr("Playlist M3U")))
        .with_style(FileDialogStyle::Save | FileDialogStyle::OverwritePrompt)
        .build();
    (dialog.show_modal() == ID_OK).then(|| dialog.get_path()).flatten()
}

pub fn choose_folder(parent: &dyn WxWidget, message: &str, folder: &str) -> Option<String> {
    let dialog = DirDialog::builder(parent, message, folder).build();
    (dialog.show_modal() == ID_OK).then(|| dialog.get_path()).flatten()
}

fn new_dialog(parent: &dyn WxWidget, title: &str, width: i32, height: i32) -> Dialog {
    Dialog::builder(parent, title)
        .with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
        .with_size(width, height)
        .build()
}

/// Os botões do rodapé. O primeiro é o do Enter; Esc fecha.
fn add_buttons(dialog: &Dialog, sizer: &BoxSizer, buttons: &[(i32, &str)]) {
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add_stretch_spacer(1);
    for (id, label) in buttons {
        let button = Button::builder(dialog).with_id(*id).with_label(label).build();
        let (dialog, id) = (*dialog, *id);
        button.on_click(move |_| dialog.end_modal(id));
        row.add(&button, 0, SizerFlag::Left, 8);
    }
    sizer.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::All, MARGIN);
    if let Some((id, _)) = buttons.first() {
        dialog.set_affirmative_id(*id);
    }
}

fn run(dialog: &Dialog) -> i32 {
    dialog.centre();
    let result = dialog.show_modal();
    dialog.destroy();
    result
}

/// Uma lista para escolher um item. Enter confirma, Esc desiste.
pub fn choose(parent: &dyn WxWidget, title: &str, label: &str, items: &[String], selected: usize) -> Option<usize> {
    match list(parent, title, label, items, selected, &[]) {
        ListAnswer::Chosen(index) => Some(index),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListAnswer {
    Cancelled,
    /// Enter, ou o botão principal, num item.
    Chosen(usize),
    /// Um dos botões extras, com o item em foco, se houver.
    Action(usize, Option<usize>),
}

/// Uma lista com botões extras (remover, mover...).
pub fn list(
    parent: &dyn WxWidget,
    title: &str,
    label: &str,
    items: &[String],
    selected: usize,
    actions: &[String],
) -> ListAnswer {
    const FIRST_ACTION: i32 = 7000;
    let dialog = new_dialog(parent, title, 560, 460);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(label).build();
    let choices = ListBox::builder(&dialog).with_choices(items.to_vec()).build();
    if !items.is_empty() {
        choices.set_selection(selected.min(items.len() - 1) as u32, true);
    }
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&choices, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    choices.on_item_double_clicked(move |_| dialog.end_modal(ID_OK));

    let mut buttons = vec![(ID_OK, tr("&OK"))];
    buttons.extend(actions.iter().enumerate().map(|(index, label)| (FIRST_ACTION + index as i32, label.clone())));
    buttons.push((ID_CANCEL, tr("&Fechar")));
    let buttons: Vec<(i32, &str)> = buttons.iter().map(|(id, label)| (*id, label.as_str())).collect();
    add_buttons(&dialog, &sizer, &buttons);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    dialog.on_char_hook(move |event| {
        let key = crate::keys::Key::from_event(&event);
        let is_enter = key.is_some_and(|key| key.is_plain() && [WXK_RETURN, WXK_NUMPAD_ENTER].contains(&key.code));
        // Num botão, Enter é do botão.
        if is_enter && choices.has_focus() { dialog.end_modal(ID_OK) } else { event.skip(true) }
    });
    choices.set_focus();
    dialog.centre();
    let result = dialog.show_modal();
    let row = choices.get_selection().map(|row| row as usize);
    dialog.destroy();
    match (result, row) {
        (ID_OK, Some(row)) => ListAnswer::Chosen(row),
        (id, row) if id >= FIRST_ACTION => ListAnswer::Action((id - FIRST_ACTION) as usize, row),
        _ => ListAnswer::Cancelled,
    }
}

/// Pede um texto. `None` se a pessoa desistir.
pub fn ask_text(parent: &dyn WxWidget, title: &str, label: &str, value: &str) -> Option<String> {
    let dialog = new_dialog(parent, title, 460, 180);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(label).build();
    let field = TextCtrl::builder(&dialog).with_value(value).with_style(TextCtrlStyle::ProcessEnter).build();
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&field, 0, SizerFlag::Expand | SizerFlag::All, MARGIN);
    add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&OK")), (ID_CANCEL, &tr("&Cancelar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    field.on_text_enter(move |_| dialog.end_modal(ID_OK));
    field.set_focus();
    field.select_all();
    dialog.centre();
    let result = dialog.show_modal();
    let text = field.get_value();
    dialog.destroy();
    (result == ID_OK).then_some(text)
}

/// Um texto para ler com as setas, sem quebra de linha artificial.
pub fn read_text(parent: &dyn WxWidget, title: &str, label: &str, text: &str) {
    let dialog = new_dialog(parent, title, 640, 520);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(label).build();
    let field = TextCtrl::builder(&dialog)
        .with_value(text)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&field, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    add_buttons(&dialog, &sizer, &[(ID_CANCEL, &tr("F&echar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    field.set_insertion_point(0);
    field.set_focus();
    run(&dialog);
}

pub fn confirm(parent: &dyn WxWidget, title: &str, message: &str) -> bool {
    let style = MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion;
    MessageDialog::builder(parent, message, title).with_style(style).build().show_modal() == ID_YES
}

/// Um número de minutos para o temporizador.
pub fn ask_minutes(parent: &dyn WxWidget, title: &str) -> Option<i64> {
    let text = ask_text(parent, title, &tr("&Minutos personalizados"), "30")?;
    text.trim().parse().ok().map(|minutes: i64| minutes.clamp(1, 720))
}
