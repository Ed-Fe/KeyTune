//! O diálogo de baixar (`download/dialog.py` do Python): as opções do download,
//! o nome do arquivo com a prévia dele e a pergunta de sempre mostrar a janela.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_tasks::download::{self, Choice, Item};
use keytune_tasks::names::{self, MAX_PATTERN_LENGTH, Rules};
use serde_json::Value;
use wxdragon::prelude::*;

use crate::dialogs;
use crate::form::{Form, Group};

const MARGIN: i32 = 8;
/// Onde os ids do menu de campos começam.
const FIRST_FIELD: i32 = 7700;

/// O que o diálogo precisa saber para abrir.
pub struct Request<'a> {
    pub title: String,
    pub intro: String,
    /// As opções do download: tipo, qualidades, taxa e pasta.
    pub groups: &'a [Group<'a>],
    /// Liga e desliga as opções conforme a escolha das outras.
    pub refresh: fn(&Form),
    /// O item que a prévia do nome mostra.
    pub sample: Item,
    /// Se a numeração já vem marcada (ao baixar a playlist inteira).
    pub number_by_default: bool,
    /// O modelo salvo, ou vazio.
    pub pattern: String,
    pub always_ask: bool,
}

/// O que a pessoa escolheu.
pub struct Answer {
    pub values: Vec<(&'static str, Value)>,
    pub rules: Rules,
    pub always_ask: bool,
}

/// O que a prévia precisa do formulário: o tipo e a qualidade do áudio decidem a extensão.
fn choice_of(form: &Form) -> Choice {
    Choice {
        video: form.value("download_kind") == "video",
        audio_quality: form.value("download_audio_quality").as_str().unwrap_or("original").to_owned(),
        video_quality: "best".to_owned(),
        sample_rate: 0,
    }
}

/// Os campos que o modelo aceita para este item, com o texto do menu e o que se escreve.
fn fields_for(sample: &Item) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    if sample.position != 0 {
        fields.push((tr("Número"), tr("número")));
    }
    fields.push((tr("Artista"), tr("artista")));
    fields.push((tr("Título"), tr("título")));
    if !sample.playlist.is_empty() {
        fields.push((tr("Playlist"), "playlist".to_owned()));
    }
    fields
}

/// Os controles do grupo "Nome do arquivo".
#[derive(Clone, Copy)]
struct Naming {
    number: CheckBox,
    personalize: CheckBox,
    pattern: TextCtrl,
    insert: Button,
    preview: TextCtrl,
}

impl Naming {
    fn rules(&self) -> Rules {
        let pattern = if self.personalize.get_value() { self.pattern.get_value() } else { String::new() };
        Rules { number: self.number.get_value(), pattern }
    }
}

/// Cria o grupo. Os controles são filhos dele, e cada campo vem logo depois do rótulo.
fn add_naming_group(parent: &impl WxWidget, sizer: &BoxSizer, request: &Request) -> Option<Naming> {
    let title = tr("Nome do arquivo");
    let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, parent, &title).build();
    let inside = section.get_static_box()?;
    let side = SizerFlag::All | SizerFlag::Expand;

    let number_label = tr("Numerar na ordem da playlist");
    let number = CheckBox::builder(&inside).with_label(&number_label).build();
    number.set_accessibility_label(&number_label);
    number.enable(request.sample.position != 0);
    number.set_value(request.sample.position != 0 && request.number_by_default);
    section.add(&number, 0, side, 6);

    let personalize_label = tr("Personalizar nome do arquivo");
    let personalize = CheckBox::builder(&inside).with_label(&personalize_label).build();
    personalize.set_accessibility_label(&personalize_label);
    personalize.set_value(!request.pattern.is_empty());
    section.add(&personalize, 0, side, 6);

    let label = tr("Modelo do nome do arquivo");
    let caption = StaticText::builder(&inside).with_label(&format!("{label}:")).build();
    section.add(&caption, 0, side, 6);
    let text = if request.pattern.is_empty() { names::default_pattern() } else { request.pattern.clone() };
    let pattern = TextCtrl::builder(&inside).with_value(&text).build();
    pattern.set_max_length(MAX_PATTERN_LENGTH);
    let help = tr("A extensão do arquivo é escolhida automaticamente.");
    pattern.set_accessibility_label(&label);
    pattern.set_accessibility_description(&help);
    pattern.set_tooltip(&help);
    section.add(&pattern, 0, side, 6);

    let insert = Button::builder(&inside).with_label(&tr("Inserir campo")).build();
    insert.set_accessibility_label(&tr("Inserir campo"));
    section.add(&insert, 0, SizerFlag::All, 6);

    let preview_label = tr("Prévia");
    let caption = StaticText::builder(&inside).with_label(&format!("{preview_label}:")).build();
    section.add(&caption, 0, side, 6);
    // Sem quebra de linha, como todo campo de leitura: a seta lê o nome inteiro, não um pedaço.
    let style = TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap;
    let preview = TextCtrl::builder(&inside).with_style(style).build();
    preview.set_accessibility_label(&preview_label);
    preview.set_min_size(Size::new(320, 60));
    section.add(&preview, 0, side, 6);

    sizer.add_sizer(&section, 0, side, MARGIN);
    Some(Naming { number, personalize, pattern, insert, preview })
}

/// O menu de "Inserir campo": põe o campo escolhido no modelo, onde está o cursor.
fn show_field_menu(naming: Naming, sample: &Item) {
    let fields = fields_for(sample);
    let mut menu = Menu::builder().build();
    for (index, (label, _)) in fields.iter().enumerate() {
        menu.append(FIRST_FIELD + index as i32, label, "", ItemKind::Normal);
    }
    menu.on_selected(move |event| {
        let chosen = usize::try_from(event.get_id() - FIRST_FIELD).ok().and_then(|index| fields.get(index));
        if let Some((_, token)) = chosen {
            naming.pattern.write_text(&format!("{{{token}}}"));
            naming.pattern.set_focus();
        }
    });
    naming.insert.popup_menu(&mut menu, None);
}

/// Mostra o diálogo. `None` se a pessoa desistir.
pub fn ask(parent: &dyn WxWidget, request: &Request, read: &dyn Fn(&str) -> Value) -> Option<Answer> {
    let dialog = dialogs::new_dialog(parent, &request.title, 620, 720);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    if !request.intro.is_empty() {
        let intro = StaticText::builder(&dialog).with_label(&request.intro).build();
        sizer.add(&intro, 0, SizerFlag::All | SizerFlag::Expand, 12);
    }
    let page = ScrolledWindow::builder(&dialog).build();
    page.set_scroll_rate(0, 12);
    let page_sizer = BoxSizer::builder(Orientation::Vertical).build();
    let mut form = Form::default();
    form.add_groups(&page, &page_sizer, request.groups, read);
    let naming = add_naming_group(&page, &page_sizer, request)?;

    let always_label = tr("Sempre &mostrar este diálogo ao baixar");
    let always_ask = CheckBox::builder(&page).with_label(&always_label).build();
    let help =
        tr("Desmarcado, o download começa direto com as opções da guia Download das Preferências, sem perguntar.");
    always_ask.set_accessibility_label(&always_label.replace('&', ""));
    always_ask.set_accessibility_description(&help);
    always_ask.set_tooltip(&help);
    always_ask.set_value(request.always_ask);
    page_sizer.add(&always_ask, 0, SizerFlag::All | SizerFlag::Expand, 10);
    page.set_sizer(page_sizer, true);
    sizer.add(&page, 1, SizerFlag::Expand, 0);

    let download_button = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&Baixar")).build();
    let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Cancelar")).build();
    download_button.set_default();
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&download_button, 0, SizerFlag::Left, 8);
    buttons.add(&cancel, 0, SizerFlag::Left, 8);
    sizer.add_sizer(&buttons, 0, SizerFlag::Expand | SizerFlag::All, MARGIN);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    dialog.set_affirmative_id(ID_OK);

    // Um modelo inválido não fecha a janela: o aviso diz o motivo e o foco volta ao campo.
    download_button.on_click(move |_| {
        if naming.personalize.get_value() {
            if let Err(reason) = names::parse_pattern(&naming.pattern.get_value()) {
                dialogs::warn(&dialog, &tr("Baixar mídia"), &reason);
                naming.pattern.set_focus();
                return;
            }
        }
        dialog.end_modal(ID_OK);
    });
    cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));

    let (refresh, sample, shown) = (request.refresh, request.sample.clone(), form.clone());
    let update: Rc<dyn Fn()> = Rc::new(move || {
        refresh(&shown);
        let on = naming.personalize.get_value();
        naming.pattern.enable(on);
        naming.insert.enable(on);
        let text = download::preview(&sample, &choice_of(&shown), &naming.rules());
        if naming.preview.get_value() != text {
            naming.preview.change_value(&text);
            naming.preview.set_insertion_point(0);
        }
    });
    form.on_change(update.clone());
    let again = update.clone();
    naming.number.on_toggled(move |_| again());
    let again = update.clone();
    naming.personalize.on_toggled(move |_| again());
    let again = update.clone();
    naming.pattern.on_text_updated(move |_| again());
    let sample = request.sample.clone();
    naming.insert.on_click(move |_| show_field_menu(naming, &sample));
    update();

    page.set_focus();
    dialog.centre();
    let accepted = dialog.show_modal() == ID_OK;
    let answer =
        accepted.then(|| Answer { values: form.values(), rules: naming.rules(), always_ask: always_ask.get_value() });
    dialog.destroy();
    answer
}
