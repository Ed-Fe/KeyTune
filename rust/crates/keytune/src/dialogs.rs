//! Diálogos simples, só com controles nativos: o leitor de tela já os conhece.
//!
//! Cada campo é criado logo depois do rótulo dele. No Windows é essa ordem que
//! dá o nome ao controle.

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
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

pub fn open_subtitle(parent: &dyn WxWidget, folder: &str) -> Option<String> {
    let extensions = "*.srt;*.ass;*.ssa;*.vtt";
    let dialog = FileDialog::builder(parent)
        .with_message(&tr("Escolha o arquivo de legenda"))
        .with_default_dir(folder)
        .with_wildcard(&tr!("Arquivos de legenda ({extensions})|{extensions}", extensions = extensions))
        .with_style(FileDialogStyle::Open | FileDialogStyle::FileMustExist)
        .build();
    (dialog.show_modal() == ID_OK).then(|| dialog.get_path()).flatten()
}

pub fn open_file(parent: &dyn WxWidget, title: &str, wildcard: &str) -> Option<String> {
    let dialog = FileDialog::builder(parent)
        .with_message(title)
        .with_wildcard(wildcard)
        .with_style(FileDialogStyle::Open | FileDialogStyle::FileMustExist)
        .build();
    (dialog.show_modal() == ID_OK).then(|| dialog.get_path()).flatten()
}

pub fn save_file(parent: &dyn WxWidget, title: &str, name: &str, wildcard: &str) -> Option<String> {
    let dialog = FileDialog::builder(parent)
        .with_message(title)
        .with_default_file(name)
        .with_wildcard(wildcard)
        .with_style(FileDialogStyle::Save | FileDialogStyle::OverwritePrompt)
        .build();
    (dialog.show_modal() == ID_OK).then(|| dialog.get_path()).flatten()
}

/// Uma mensagem com um botão OK, que a pessoa fecha com Enter.
pub fn message(parent: &dyn WxWidget, title: &str, message: &str, icon: MessageDialogStyle) {
    MessageDialog::builder(parent, message, title).with_style(MessageDialogStyle::OK | icon).build().show_modal();
}

/// Um aviso que a pessoa fecha com Enter.
pub fn warn(parent: &dyn WxWidget, title: &str, message: &str) {
    self::message(parent, title, message, MessageDialogStyle::IconWarning);
}

/// Um erro que a pessoa fecha com Enter.
pub fn error(parent: &dyn WxWidget, title: &str, message: &str) {
    self::message(parent, title, message, MessageDialogStyle::IconError);
}

pub fn choose_folder(parent: &dyn WxWidget, message: &str, folder: &str) -> Option<String> {
    let dialog = DirDialog::builder(parent, message, folder).build();
    (dialog.show_modal() == ID_OK).then(|| dialog.get_path()).flatten()
}

pub fn new_dialog(parent: &dyn WxWidget, title: &str, width: i32, height: i32) -> Dialog {
    let dialog = Dialog::builder(parent, title)
        .with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
        .with_size(width, height)
        .build();
    // Quando algo por cima dele fecha, o leitor de tela precisa saber onde o foco voltou.
    crate::window::tell_reader_on_return(&dialog);
    dialog
}

/// Os botões do rodapé. O primeiro é o do Enter; Esc fecha.
pub fn add_buttons(dialog: &Dialog, sizer: &BoxSizer, buttons: &[(i32, &str)]) {
    add_buttons_with_default(dialog, sizer, buttons, 0);
}

/// Como [`add_buttons`], com o botão do Enter à escolha (a posição dele na fileira).
pub fn add_buttons_with_default(dialog: &Dialog, sizer: &BoxSizer, buttons: &[(i32, &str)], default: usize) {
    // Letras por linha: mais que isto e os últimos botões sairiam da janela.
    const ROW: usize = 48;
    let new_row = || {
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        row.add_stretch_spacer(1);
        row
    };
    let finish = |row: BoxSizer| sizer.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::All, MARGIN / 2);
    let (mut row, mut used) = (new_row(), 0);
    for (index, (id, label)) in buttons.iter().enumerate() {
        // Cada botão ocupa o texto e uma folga de umas cinco letras.
        let size = label.chars().count() + 5;
        if used > 0 && used + size > ROW {
            finish(std::mem::replace(&mut row, new_row()));
            used = 0;
        }
        used += size;
        let button = Button::builder(dialog).with_id(*id).with_label(label).build();
        if index == default {
            // Enter num campo vale por este botão.
            button.set_default();
        }
        let (dialog, id) = (*dialog, *id);
        button.on_click(move |_| dialog.end_modal(id));
        row.add(&button, 0, SizerFlag::Left, 8);
    }
    finish(row);
    if let Some((id, _)) = buttons.get(default).or(buttons.first()) {
        dialog.set_affirmative_id(*id);
    }
}

/// A tecla de atalho de um texto: a letra depois do primeiro `&` (`&&` é um `&` de verdade).
pub(crate) fn mnemonic(text: &str) -> Option<char> {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('&') => {}
                Some(next) => return next.to_lowercase().next(),
                None => return None,
            }
        }
    }
    None
}

fn run(dialog: &Dialog) -> i32 {
    dialog.centre();
    let result = dialog.show_modal();
    dialog.destroy();
    result
}

/// Uma lista para escolher um item, como o `SingleChoiceDialog` do Python: OK e Cancelar.
/// Enter confirma, Esc desiste.
pub fn choose(parent: &dyn WxWidget, title: &str, label: &str, items: &[String], selected: usize) -> Option<usize> {
    match list_with(parent, title, label, items, selected, &[], Extras::default()) {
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

/// Caixas de marcar que valem na hora, sem fechar a janela.
pub struct Checks {
    pub labels: Vec<String>,
    pub values: Vec<bool>,
    /// Recebe a caixa, o valor novo e o item em foco. Devolve como todas ficaram.
    pub change: Box<dyn Fn(usize, bool, Option<usize>) -> Vec<bool>>,
}

#[derive(Default)]
pub struct Extras {
    /// O que a lista diz quando está vazia. Sem nada, o leitor de tela falaria "desconhecido".
    pub empty: String,
    pub checks: Option<Checks>,
    /// O texto do botão principal; sem ele, "&OK".
    pub confirm: String,
    /// O texto do botão que fecha; sem ele, "&Cancelar" (ou "&Fechar", se não há botão principal).
    pub close: String,
    /// Um texto que a janela diz antes do rótulo da lista.
    pub intro: String,
    /// Uma janela sem botão principal: só os botões extras e o que fecha, que é o do Enter.
    pub only_close: bool,
    /// Teclas da lista que valem por um botão extra: o código da tecla e o número do botão.
    pub keys: Vec<(i32, usize)>,
    /// Como `keys`, para as teclas apertadas com o Alt.
    pub alt_keys: Vec<(i32, usize)>,
}

/// O botão extra que uma tecla da lista aperta: `keys` sozinhas e `alt_keys` com o Alt.
fn key_action(key: crate::keys::Key, keys: &[(i32, usize)], alt_keys: &[(i32, usize)]) -> Option<usize> {
    let table = if key.is_plain() {
        keys
    } else if key.modifiers == (crate::keys::Modifiers { control: false, alt: true, shift: false }) {
        alt_keys
    } else {
        return None;
    };
    table.iter().find(|(code, _)| *code == key.code).map(|(_, action)| *action)
}

/// Tira o `&` do atalho de um texto: a letra continua, só não vale mais como atalho.
fn without_mnemonic(text: &str) -> String {
    let mut found = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, chars.clone().next()) {
            ('&', Some('&')) => {
                found.push('&');
                chars.next();
            }
            ('&', _) => {}
            _ => found.push(c),
        }
    }
    found
}

/// Um texto de botão que não toma o atalho do rótulo da lista: se a letra é a mesma, vira texto
/// simples, para o Alt+letra levar sempre à lista.
fn clear_of(text: String, caption: &str) -> String {
    match (mnemonic(&text), mnemonic(caption)) {
        (Some(button), Some(label)) if button == label => without_mnemonic(&text),
        _ => text,
    }
}

/// Os botões do rodapé de uma lista, na ordem da tela, e a posição do botão do Enter.
/// Com botão principal: ele vem primeiro e é o do Enter. Sem ele (`only_close`): o que fecha vem
/// por último, depois dos extras, e é o do Enter.
pub(crate) fn list_buttons(extras: &Extras, actions: &[String], caption: &str) -> (Vec<(i32, String)>, usize) {
    let named =
        |text: &str, default: String| if text.is_empty() { clear_of(default, caption) } else { text.to_owned() };
    let extra = actions.iter().enumerate().map(|(index, label)| (FIRST_ACTION + index as i32, label.clone()));
    if extras.only_close {
        let mut buttons: Vec<(i32, String)> = extra.collect();
        buttons.push((ID_CANCEL, named(&extras.close, tr("&Fechar"))));
        let default = buttons.len() - 1;
        return (buttons, default);
    }
    let mut buttons = vec![(ID_OK, named(&extras.confirm, tr("&OK")))];
    buttons.extend(extra);
    buttons.push((ID_CANCEL, named(&extras.close, tr("&Cancelar"))));
    (buttons, 0)
}

/// O primeiro número dos botões extras de uma lista.
const FIRST_ACTION: i32 = 7000;

pub fn list_with(
    parent: &dyn WxWidget,
    title: &str,
    label: &str,
    items: &[String],
    selected: usize,
    actions: &[String],
    extras: Extras,
) -> ListAnswer {
    let dialog = new_dialog(parent, title, 560, 460);
    let (buttons, default) = list_buttons(&extras, actions, label);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    if !extras.intro.is_empty() {
        let intro = StaticText::builder(&dialog).with_label(&extras.intro).build();
        sizer.add(&intro, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    }
    let caption = StaticText::builder(&dialog).with_label(label).build();
    let has_items = !items.is_empty();
    let shown = if has_items || extras.empty.is_empty() { items.to_vec() } else { vec![extras.empty.clone()] };
    let count = shown.len();
    let choices = ListBox::builder(&dialog).with_choices(shown).build();
    if count > 0 {
        choices.set_selection(selected.min(count - 1) as u32, true);
    }
    // A linha que diz que a lista está vazia não é um item.
    let row = move || choices.get_selection().filter(|_| has_items).map(|row| row as usize);
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&choices, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    let only_close = extras.only_close;
    if !only_close {
        choices.on_item_double_clicked(move |_| dialog.end_modal(ID_OK));
    }
    if let Some(Checks { labels, values, change }) = extras.checks {
        let boxes: Rc<Vec<CheckBox>> =
            Rc::new(labels.iter().map(|label| CheckBox::builder(&dialog).with_label(label).build()).collect());
        let change = Rc::new(change);
        for (index, control) in boxes.iter().enumerate() {
            control.set_value(values[index]);
            sizer.add(control, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, MARGIN);
            let (control, boxes, change) = (*control, boxes.clone(), change.clone());
            control.on_toggled(move |_| {
                for (other, value) in boxes.iter().zip(change(index, control.get_value(), row())) {
                    other.set_value(value);
                }
            });
        }
    }

    let (keys, alt_keys) = (extras.keys, extras.alt_keys);
    let buttons: Vec<(i32, &str)> = buttons.iter().map(|(id, label)| (*id, label.as_str())).collect();
    add_buttons_with_default(&dialog, &sizer, &buttons, default);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    dialog.on_char_hook(move |event| {
        let key = crate::keys::Key::from_event(&event);
        let is_enter = key.is_some_and(|key| key.is_plain() && [WXK_RETURN, WXK_NUMPAD_ENTER].contains(&key.code));
        // Num botão, Enter é do botão. Sem botão principal, Enter na lista fecha a janela.
        if is_enter && choices.has_focus() {
            dialog.end_modal(if only_close { ID_CANCEL } else { ID_OK })
        } else if let Some(action) =
            key.filter(|_| choices.has_focus()).and_then(|key| key_action(key, &keys, &alt_keys))
        {
            dialog.end_modal(FIRST_ACTION + action as i32)
        } else {
            event.skip(true)
        }
    });
    choices.set_focus();
    dialog.centre();
    let result = dialog.show_modal();
    let row = row();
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
    add_buttons(&dialog, &sizer, &[(ID_CANCEL, &tr("&Fechar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    field.set_insertion_point(0);
    field.set_focus();
    run(&dialog);
}

fn play_question() {
    if let Some(app) = crate::app::current() {
        app.play_sound(crate::sounds::Sound::Question);
    }
}

/// Os textos dos botões de uma pergunta, sempre em português e com a letra de atalho. Sem isto o
/// Windows usa o idioma dele, e "Yes" e "No" apareciam numa pergunta de um programa em português.
/// São os mesmos textos da versão em Python (`&Sim`, `&Não`, `&OK`, `&Cancelar`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ButtonLabels {
    pub yes: String,
    pub no: String,
    pub ok: String,
    pub cancel: String,
}

impl ButtonLabels {
    pub(crate) fn portuguese() -> Self {
        Self { yes: tr("&Sim"), no: tr("&Não"), ok: tr("&OK"), cancel: tr("&Cancelar") }
    }
}

/// A única porta de entrada das perguntas com Sim, Não ou Cancelar: o estilo escolhe os botões que
/// aparecem (e qual vale com o Enter), e os textos vêm sempre de [`ButtonLabels`].
fn question(parent: &dyn WxWidget, title: &str, message: &str, style: MessageDialogStyle) -> i32 {
    let dialog = MessageDialog::builder(parent, message, title).with_style(style).build();
    let labels = ButtonLabels::portuguese();
    dialog.set_yes_no_labels(&labels.yes, &labels.no);
    dialog.set_ok_cancel_labels(&labels.ok, &labels.cancel);
    dialog.show_modal()
}

pub fn confirm(parent: &dyn WxWidget, title: &str, message: &str) -> bool {
    play_question();
    let style = MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion;
    question(parent, title, message, style) == ID_YES
}

/// Como [`confirm`], com o Não como resposta do Enter: para o que descarta algo.
pub fn confirm_no(parent: &dyn WxWidget, title: &str, message: &str) -> bool {
    confirm_no_with_icon(parent, title, message, MessageDialogStyle::IconQuestion)
}

/// Como [`confirm_no`], com o ícone à escolha (`IconWarning` para o que não tem volta).
pub fn confirm_no_with_icon(parent: &dyn WxWidget, title: &str, message: &str, icon: MessageDialogStyle) -> bool {
    play_question();
    let style = MessageDialogStyle::YesNo | MessageDialogStyle::NoDefault | icon;
    question(parent, title, message, style) == ID_YES
}

/// Sim, não ou desistir (`None`).
pub fn confirm_or_cancel(parent: &dyn WxWidget, title: &str, message: &str) -> Option<bool> {
    play_question();
    let style = MessageDialogStyle::YesNo | MessageDialogStyle::Cancel | MessageDialogStyle::IconQuestion;
    match question(parent, title, message, style) {
        ID_YES => Some(true),
        ID_NO => Some(false),
        _ => None,
    }
}

/// Uma janela de busca: texto, filtro, lista e botões.
pub struct Finder {
    pub title: String,
    pub query_label: String,
    pub query: String,
    pub choice_label: String,
    /// Vazio quando não há filtro.
    pub choices: Vec<String>,
    pub list_label: String,
    pub status: String,
    /// Sem este botão, a lista se atualiza enquanto a pessoa digita.
    pub search_button: Option<String>,
    /// A primeira é a do Enter na lista.
    pub actions: Vec<String>,
    /// O botão que fecha. Seu atalho não pode ser o de outro texto da janela.
    pub close: String,
}

pub struct Found {
    pub rows: Vec<String>,
    pub status: String,
    /// Leva o foco à lista, para o leitor de tela já ler o primeiro item.
    pub focus_list: bool,
}

#[derive(Default)]
pub struct FinderAnswer {
    /// O botão que fechou a janela. `None` quando a pessoa desistiu.
    pub action: Option<usize>,
    pub row: Option<usize>,
    pub query: String,
}

/// Mostra a busca. `search` recebe o texto, o filtro e por onde mostrar o que
/// achou, na hora ou depois. `act` devolve `true` para manter a janela aberta.
pub fn find(
    parent: &dyn WxWidget,
    finder: Finder,
    search: impl Fn(String, usize, Rc<dyn Fn(Found)>) + 'static,
    act: impl Fn(usize, Option<usize>, Rc<dyn Fn()>) -> bool + 'static,
) -> FinderAnswer {
    const SEARCH: i32 = 6999;
    const FIRST_ACTION: i32 = 7000;
    let dialog = new_dialog(parent, &finder.title, 640, 560);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let side = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top;

    let caption = StaticText::builder(&dialog).with_label(&finder.query_label).build();
    let field = TextCtrl::builder(&dialog).with_value(&finder.query).with_style(TextCtrlStyle::ProcessEnter).build();
    sizer.add(&caption, 0, side, MARGIN);
    sizer.add(&field, 0, side | SizerFlag::Expand, MARGIN);
    let choice = (!finder.choices.is_empty()).then(|| {
        let caption = StaticText::builder(&dialog).with_label(&finder.choice_label).build();
        let choice = Choice::builder(&dialog).with_choices(finder.choices.clone()).build();
        choice.set_selection(0);
        sizer.add(&caption, 0, side, MARGIN);
        sizer.add(&choice, 0, side | SizerFlag::Expand, MARGIN);
        choice
    });
    let caption = StaticText::builder(&dialog).with_label(&finder.list_label).build();
    // Vazia, a lista diz o mesmo que o aviso embaixo dela: sem nada, o leitor de tela falaria "desconhecido".
    let list = ListBox::builder(&dialog).with_choices(vec![finder.status.clone()]).build();
    list.set_selection(0, true);
    let has_rows = Rc::new(Cell::new(false));
    let row = {
        let has_rows = has_rows.clone();
        move || list.get_selection().filter(|_| has_rows.get()).map(|row| row as usize)
    };
    let status = StaticText::builder(&dialog).with_label(&finder.status).build();
    sizer.add(&caption, 0, side, MARGIN);
    sizer.add(&list, 1, side | SizerFlag::Expand, MARGIN);
    sizer.add(&status, 0, side | SizerFlag::Expand, MARGIN);

    let button_row = BoxSizer::builder(Orientation::Horizontal).build();
    let mut buttons = Vec::new();
    if let Some(label) = &finder.search_button {
        buttons.push((SEARCH, label.clone()));
    }
    buttons
        .extend(finder.actions.iter().enumerate().map(|(index, label)| (FIRST_ACTION + index as i32, label.clone())));
    buttons.push((ID_CANCEL, finder.close.clone()));

    // Só vale a resposta do último pedido.
    let ticket = Rc::new(Cell::new(0u32));
    let open = Rc::new(Cell::new(true));
    let search = Rc::new(search);
    let refresh: Rc<dyn Fn()> = {
        let (ticket, open, has_rows) = (ticket.clone(), open.clone(), has_rows.clone());
        Rc::new(move || {
            let mine = ticket.get() + 1;
            ticket.set(mine);
            let (ticket, open, has_rows) = (ticket.clone(), open.clone(), has_rows.clone());
            let show: Rc<dyn Fn(Found)> = Rc::new(move |found: Found| {
                if !open.get() || ticket.get() != mine {
                    return;
                }
                let kept = list.get_selection().unwrap_or(0);
                let mut rows: Vec<&str> = found.rows.iter().map(String::as_str).collect();
                has_rows.set(!rows.is_empty());
                if rows.is_empty() {
                    rows.push(&found.status);
                }
                list.set_items(&rows);
                let row = if found.focus_list { 0 } else { kept.min(rows.len() as u32 - 1) };
                list.set_selection(row, true);
                status.set_label(&found.status);
                if found.focus_list {
                    list.set_focus();
                }
            });
            let filter = choice.and_then(|choice| choice.get_selection()).unwrap_or(0) as usize;
            search(field.get_value(), filter, show);
        })
    };
    let chosen = Rc::new(Cell::new(None));
    let run_action: Rc<dyn Fn(usize)> = {
        let (refresh, chosen, row) = (refresh.clone(), chosen.clone(), row.clone());
        Rc::new(move |action| {
            let row = row();
            if !act(action, row, refresh.clone()) && row.is_some() {
                chosen.set(Some(action));
                dialog.end_modal(ID_OK);
            }
        })
    };
    for (id, label) in &buttons {
        let button = Button::builder(&dialog).with_id(*id).with_label(label).build();
        let (id, refresh, run_action) = (*id, refresh.clone(), run_action.clone());
        button.on_click(move |_| match id {
            ID_CANCEL => dialog.end_modal(ID_CANCEL),
            id if id >= FIRST_ACTION => run_action((id - FIRST_ACTION) as usize),
            _ => refresh(),
        });
        button_row.add(&button, 0, SizerFlag::Right, 8);
    }
    sizer.add_sizer(&button_row, 0, SizerFlag::All, MARGIN);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);

    let live = finder.search_button.is_none();
    if live {
        let refresh = refresh.clone();
        field.on_text_updated(move |_| refresh());
    }
    if let Some(choice) = choice.filter(|_| live) {
        let refresh = refresh.clone();
        choice.on_selection_changed(move |_| refresh());
    }
    let act_on_enter = run_action.clone();
    list.on_item_double_clicked(move |_| act_on_enter(0));
    let search_now = refresh.clone();
    dialog.on_char_hook(move |event| {
        let key = crate::keys::Key::from_event(&event).filter(|key| key.is_plain());
        match key.map(|key| key.code) {
            Some(WXK_RETURN | WXK_NUMPAD_ENTER) if list.has_focus() => run_action(0),
            Some(WXK_RETURN | WXK_NUMPAD_ENTER)
                if field.has_focus() || choice.is_some_and(|choice| choice.has_focus()) =>
            {
                search_now();
            }
            _ => event.skip(true),
        }
    });
    if live || !finder.query.is_empty() {
        refresh();
    }
    field.set_focus();
    field.select_all();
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
    use crate::keys::{Key, Modifiers};

    fn key(code: i32, alt: bool, control: bool) -> Key {
        Key { code, modifiers: Modifiers { control, alt, shift: false } }
    }

    #[test]
    fn list_keys_press_the_extra_buttons() {
        let (keys, alt_keys) = ([(WXK_DELETE, 2)], [(WXK_UP, 0), (WXK_DOWN, 1)]);
        assert_eq!(key_action(key(WXK_DELETE, false, false), &keys, &alt_keys), Some(2));
        assert_eq!(key_action(key(WXK_UP, true, false), &keys, &alt_keys), Some(0));
        assert_eq!(key_action(key(WXK_DOWN, true, false), &keys, &alt_keys), Some(1));
        // A seta sozinha anda pela lista, e com Ctrl ou com o Alt trocado não aperta nada.
        assert_eq!(key_action(key(WXK_UP, false, false), &keys, &alt_keys), None);
        assert_eq!(key_action(key(WXK_DELETE, true, false), &keys, &alt_keys), None);
        assert_eq!(key_action(key(WXK_UP, true, true), &keys, &alt_keys), None);
    }

    fn extras(confirm: &str, close: &str, only_close: bool) -> Extras {
        Extras { confirm: confirm.into(), close: close.into(), only_close, ..Extras::default() }
    }

    fn texts(buttons: &[(i32, String)]) -> Vec<&str> {
        buttons.iter().map(|(_, text)| text.as_str()).collect()
    }

    #[test]
    fn a_choice_list_has_ok_and_cancel_like_the_python_dialog() {
        let (buttons, default) = list_buttons(&Extras::default(), &[], "Faixa de áudio:");
        assert_eq!(texts(&buttons), ["&OK", "&Cancelar"]);
        assert_eq!((buttons[0].0, buttons[1].0, default), (ID_OK, ID_CANCEL, 0));
    }

    #[test]
    fn a_list_with_only_close_has_no_ok_and_closes_with_enter() {
        let actions = ["&Subir".to_owned(), "&Descer".to_owned()];
        let (buttons, default) = list_buttons(&extras("", "", true), &actions, "&Itens na fila:");
        assert_eq!(texts(&buttons), ["&Subir", "&Descer", "&Fechar"]);
        assert_eq!(buttons[default].0, ID_CANCEL);
        assert!(buttons.iter().all(|(id, _)| *id != ID_OK));
        assert_eq!([buttons[0].0, buttons[1].0], [FIRST_ACTION, FIRST_ACTION + 1]);
    }

    #[test]
    fn a_list_can_name_its_main_and_closing_buttons() {
        let actions = ["&Nova...".to_owned(), "&Editar...".to_owned(), "&Remover".to_owned()];
        let (buttons, default) =
            list_buttons(&extras("&Abrir", "F&echar", false), &actions, "Playlists inteligentes salvas");
        assert_eq!(texts(&buttons), ["&Abrir", "&Nova...", "&Editar...", "&Remover", "F&echar"]);
        assert_eq!(default, 0);
    }

    #[test]
    fn the_default_buttons_never_take_the_shortcut_of_the_list_label() {
        // "Capítulos" e "Cancelar" brigariam pelo Alt+C: o botão perde o atalho.
        let (buttons, _) = list_buttons(&Extras::default(), &[], "&Capítulos:");
        assert_eq!(texts(&buttons), ["&OK", "Cancelar"]);
        let (buttons, _) = list_buttons(&Extras::default(), &[], "&Opções:");
        assert_eq!(texts(&buttons), ["OK", "&Cancelar"]);
        // Um texto dado de propósito fica como veio.
        let (buttons, _) = list_buttons(&extras("&Abrir", "F&echar", false), &[], "&Fila:");
        assert_eq!(texts(&buttons), ["&Abrir", "F&echar"]);
    }

    #[test]
    fn the_mnemonic_marker_is_removed_but_a_real_ampersand_stays() {
        assert_eq!(without_mnemonic("&Cancelar"), "Cancelar");
        assert_eq!(without_mnemonic("Tom && &volume"), "Tom & volume");
        assert_eq!(without_mnemonic("Sem atalho"), "Sem atalho");
        assert_eq!(mnemonic("F&echar"), Some('e'));
    }

    #[test]
    fn question_buttons_say_sim_nao_ok_and_cancelar() {
        let labels = ButtonLabels::portuguese();
        assert_eq!((labels.yes.as_str(), labels.no.as_str()), ("&Sim", "&Não"));
        assert_eq!((labels.ok.as_str(), labels.cancel.as_str()), ("&OK", "&Cancelar"));
        // São os textos que a versão em Python usa: o que não está no catálogo ficaria sem tradução.
        let pot = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../locale/keytune.pot")).unwrap();
        for text in [&labels.yes, &labels.no, &labels.ok, &labels.cancel] {
            assert!(pot.contains(&format!("msgid \"{text}\"")), "{text}");
        }
        // O "Não" não pode tomar o atalho do "Cancelar", nem o "Sim" o do "OK".
        let letters: Vec<_> = [&labels.yes, &labels.no, &labels.cancel].iter().map(|text| mnemonic(text)).collect();
        assert_eq!(letters, [Some('s'), Some('n'), Some('c')]);
    }

    /// Uma pergunta feita fora de `question` sairia com os botões no idioma do Windows ("Yes", "No").
    #[test]
    fn every_message_dialog_is_built_by_this_file() {
        fn rust_files(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    rust_files(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }
        let needle = ["MessageDialog", "::builder"].concat();
        let mut files = Vec::new();
        rust_files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        assert!(files.len() > 50, "a pasta dos fontes não foi encontrada");
        for file in files {
            let count = std::fs::read_to_string(&file).unwrap().matches(&needle).count();
            let allowed = if file.file_name().is_some_and(|name| name == "dialogs.rs") { 2 } else { 0 };
            assert_eq!(count, allowed, "{}", file.display());
        }
    }
}
