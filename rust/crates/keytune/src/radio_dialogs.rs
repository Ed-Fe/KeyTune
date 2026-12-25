//! As janelas de cadastro de rádios: a manual, que vai às favoritas, e a do
//! diretório público (`radio/manual_dialog.py` e `radio/directory_dialog.py` do Python).

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::radio_directory::{self, Field, Submission};
use wxdragon::prelude::*;

use crate::dialogs;

const MARGIN: i32 = 8;

/// A mensagem do campo que faltou, para a janela manual.
fn manual_problem(name: &str, address: &str) -> Option<(bool, String, String)> {
    if name.trim().is_empty() {
        return Some((false, tr("Nome em branco"), tr("Digite um nome para a rádio.")));
    }
    if address.trim().is_empty() {
        return Some((true, tr("Endereço em branco"), tr("Digite o endereço do stream ou do arquivo M3U.")));
    }
    None
}

/// Nome e endereço de uma rádio que não está no diretório. `None` se a pessoa desistir.
pub fn ask_manual_station(parent: &dyn WxWidget) -> Option<(String, String)> {
    let (mut name, mut address, mut focus_address) = (String::new(), String::new(), false);
    loop {
        let (new_name, new_address) = manual_pass(parent, &name, &address, focus_address)?;
        match manual_problem(&new_name, &new_address) {
            None => return Some((new_name.trim().to_owned(), new_address.trim().to_owned())),
            Some((at_address, title, message)) => {
                dialogs::warn(parent, &title, &message);
                (name, address, focus_address) = (new_name, new_address, at_address);
            }
        }
    }
}

fn manual_pass(parent: &dyn WxWidget, name: &str, address: &str, focus_address: bool) -> Option<(String, String)> {
    let dialog = dialogs::new_dialog(parent, &tr("Adicionar rádio manualmente"), 480, 320);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let intro = tr(
        "Use quando não achar a rádio na busca: digite um nome para ela e o endereço direto do stream ou de um arquivo M3U. Ao confirmar, ela vai para as rádios favoritas.",
    );
    let intro = StaticText::builder(&dialog).with_label(&intro).build();
    intro.wrap(420);
    sizer.add(&intro, 0, SizerFlag::All | SizerFlag::Expand, 12);

    let name_label = StaticText::builder(&dialog).with_label(&tr("&Nome da rádio")).build();
    let name_field = TextCtrl::builder(&dialog).with_value(name).build();
    name_field.set_accessibility_label(&tr("Nome da rádio"));
    let address_label = StaticText::builder(&dialog).with_label(&tr("&Endereço do stream ou M3U")).build();
    let address_field = TextCtrl::builder(&dialog).with_value(address).with_style(TextCtrlStyle::ProcessEnter).build();
    address_field.set_accessibility_label(&tr("Endereço do stream ou M3U da rádio"));
    let side = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top;
    sizer.add(&name_label, 0, side, 12);
    sizer.add(&name_field, 0, side | SizerFlag::Expand, 12);
    sizer.add(&address_label, 0, side, 12);
    sizer.add(&address_field, 0, side | SizerFlag::Expand, 12);
    dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&OK")), (ID_CANCEL, &tr("&Cancelar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    address_field.on_text_enter(move |_| dialog.end_modal(ID_OK));
    if focus_address {
        address_field.set_focus()
    } else {
        name_field.set_focus()
    }
    dialog.centre();
    let accepted = dialog.show_modal() == ID_OK;
    let answer = (name_field.get_value(), address_field.get_value());
    dialog.destroy();
    accepted.then_some(answer)
}

/// Relê, linha a linha, o que será publicado. Não é o padrão: Enter no texto não publica.
pub fn confirm_publish(parent: &dyn WxWidget, text: &str) -> bool {
    let dialog = dialogs::new_dialog(parent, &tr("Publicar no diretório"), 520, 380);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let question = StaticText::builder(&dialog).with_label(&tr("Publicar no diretório?")).build();
    sizer.add(&question, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, 12);
    let label = tr("&Dados do cadastro");
    let caption = StaticText::builder(&dialog).with_label(&label).build();
    let style = TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap;
    let reading = TextCtrl::builder(&dialog).with_value(text).with_style(style).build();
    reading.set_accessibility_label(&label.replace('&', ""));
    reading.set_min_size(Size::new(480, 220));
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 12);
    sizer.add(&reading, 1, SizerFlag::Expand | SizerFlag::All, 12);

    let yes = Button::builder(&dialog).with_id(ID_YES).with_label(&tr("&Sim")).build();
    let no = Button::builder(&dialog).with_id(ID_NO).with_label(&tr("&Não")).build();
    no.set_default();
    yes.on_click(move |_| dialog.end_modal(ID_YES));
    no.on_click(move |_| dialog.end_modal(ID_NO));
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&yes, 0, SizerFlag::Right, 8);
    buttons.add(&no, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&buttons, 0, SizerFlag::Expand | SizerFlag::All, 12);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_NO);
    reading.set_insertion_point(0);
    reading.set_focus();
    dialog.centre();
    let answer = dialog.show_modal() == ID_YES;
    dialog.destroy();
    answer
}

/// Um texto para ler com as setas, com botões de ação que fecham a caixa
/// (`show_reading_dialog` do Python). Devolve o botão escolhido, se foi um.
pub fn read_with_actions(
    parent: &dyn WxWidget,
    title: &str,
    label: &str,
    text: &str,
    actions: &[String],
) -> Option<usize> {
    const FIRST_ACTION: i32 = 7100;
    let dialog = dialogs::new_dialog(parent, title, 600, 420);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(&format!("{label}:")).build();
    let style = TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap;
    let reading = TextCtrl::builder(&dialog).with_value(text).with_style(style).build();
    reading.set_accessibility_label(label);
    reading.set_min_size(Size::new(520, 260));
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);
    sizer.add(&reading, 1, SizerFlag::Expand | SizerFlag::All, 10);
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    for (index, action) in actions.iter().enumerate() {
        let id = FIRST_ACTION + index as i32;
        let button = Button::builder(&dialog).with_id(id).with_label(action).build();
        button.on_click(move |_| dialog.end_modal(id));
        buttons.add(&button, 0, SizerFlag::Right, 8);
    }
    let close = Button::builder(&dialog).with_id(ID_CLOSE).with_label(&tr("&Fechar")).build();
    close.on_click(move |_| dialog.end_modal(ID_CLOSE));
    buttons.add(&close, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&buttons, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 10);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CLOSE);
    reading.set_insertion_point(0);
    reading.set_focus();
    dialog.centre();
    let answer = dialog.show_modal();
    dialog.destroy();
    usize::try_from(answer - FIRST_ACTION).ok().filter(|index| *index < actions.len())
}

/// Os campos da janela do diretório.
#[derive(Clone, Copy)]
struct Fields {
    name: TextCtrl,
    url: TextCtrl,
    country: TextCtrl,
    languages: TextCtrl,
    tags: TextCtrl,
    homepage: TextCtrl,
    favicon: TextCtrl,
}

impl Fields {
    fn entered(&self) -> Submission {
        Submission {
            name: self.name.get_value(),
            url: self.url.get_value(),
            country_code: self.country.get_value(),
            language_codes: self.languages.get_value(),
            tags: self.tags.get_value(),
            homepage: self.homepage.get_value(),
            favicon: self.favicon.get_value(),
        }
    }

    fn field(&self, field: Field) -> TextCtrl {
        match field {
            Field::Name => self.name,
            Field::Url => self.url,
            Field::CountryCode => self.country,
            Field::Homepage => self.homepage,
            Field::Favicon => self.favicon,
        }
    }
}

/// Um rótulo com o campo logo depois dele: é essa ordem que dá o nome ao campo.
/// O rótulo já traz os dois-pontos; o nome do campo é igual a ele, porque, se
/// diferir, o leitor de tela fala o rótulo também na descrição.
fn add_field(section: &StaticBoxSizer, parent: &StaticBox, label: &str, help: &str, value: &str) -> TextCtrl {
    let side = SizerFlag::All | SizerFlag::Expand;
    let caption = StaticText::builder(parent).with_label(label).build();
    section.add(&caption, 0, side, 6);
    let control = TextCtrl::builder(parent).with_value(value).build();
    control.set_accessibility_label(&label.replace('&', ""));
    control.set_accessibility_description(help);
    control.set_tooltip(help);
    section.add(&control, 0, side, 6);
    control
}

/// Um campo cujo rótulo ainda não tem os dois-pontos.
fn add_text(section: &StaticBoxSizer, parent: &StaticBox, label: &str, help: &str, value: &str) -> TextCtrl {
    add_field(section, parent, &format!("{label}:"), help, value)
}

fn add_section(parent: &impl WxWidget, sizer: &BoxSizer, title: &str) -> Option<(StaticBoxSizer, StaticBox)> {
    let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, parent, title).build();
    // Os controles são filhos do grupo: é assim que o leitor de tela fala o nome dele.
    let inside = section.get_static_box()?;
    sizer.add_sizer(&section, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    Some((section, inside))
}

/// Nome, stream e os dados opcionais de uma rádio a publicar. `None` se a pessoa desistir.
/// O cadastro só sai da janela depois de conferido e confirmado.
pub fn ask_directory_submission(parent: &dyn WxWidget, initial: &Submission) -> Option<Submission> {
    let dialog = dialogs::new_dialog(parent, &tr("Adicionar rádio ao diretório"), 500, 600);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let intro =
        StaticText::builder(&dialog).with_label(&tr("O cadastro é público e o KeyTune não pode desfazê-lo.")).build();
    intro.wrap(440);
    sizer.add(&intro, 0, SizerFlag::All | SizerFlag::Expand, 12);

    let page = ScrolledWindow::builder(&dialog).build();
    page.set_scroll_rate(0, 16);
    let form = BoxSizer::builder(Orientation::Vertical).build();
    let (station, inside) = add_section(&page, &form, &tr("Estação"))?;
    let limit = radio_directory::NAME_LIMIT;
    let name = add_text(&station, &inside, &tr("&Nome"), &tr!("Até {limit} caracteres.", limit = limit), &initial.name);
    let url =
        add_text(&station, &inside, &tr("&Endereço do stream"), &tr("Começa com http:// ou https://."), &initial.url);
    let (classification, inside) = add_section(&page, &form, &tr("Classificação"))?;
    let country = add_field(
        &classification,
        &inside,
        &tr("Código do &país:"),
        &tr("Duas letras, como BR, ou em branco."),
        &initial.country_code.trim().to_uppercase(),
    );
    let languages = add_text(
        &classification,
        &inside,
        &tr("Códigos de &idioma"),
        &tr("Separados por vírgula, como pt,en."),
        &initial.language_codes,
    );
    let tags = add_text(
        &classification,
        &inside,
        &tr("&Gêneros"),
        &tr("Separados por vírgula, como rock, jazz."),
        &initial.tags,
    );
    let (links, inside) = add_section(&page, &form, &tr("Site e ícone"))?;
    let homepage =
        add_text(&links, &inside, &tr("&Site"), &tr("Página http ou https. Pode ficar em branco."), &initial.homepage);
    let favicon = add_text(
        &links,
        &inside,
        &tr("En&dereço do ícone"),
        &tr("Imagem http ou https. Pode ficar em branco."),
        &initial.favicon,
    );
    page.set_sizer(form, true);
    sizer.add(&page, 1, SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand, 12);
    let fields = Fields { name, url, country, languages, tags, homepage, favicon };

    let ok = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&OK")).build();
    let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Cancelar")).build();
    ok.set_default();
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&ok, 0, SizerFlag::Right, 8);
    buttons.add(&cancel, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&buttons, 0, SizerFlag::Expand | SizerFlag::All, 12);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);

    let chosen: Rc<RefCell<Option<Submission>>> = Rc::default();
    let result = chosen.clone();
    ok.on_click(move |_| match radio_directory::validate(&fields.entered()) {
        Err((field, message)) => {
            dialogs::warn(&dialog, &tr("Cadastro incompleto"), &message);
            fields.field(field).set_focus();
        }
        Ok(submission) => {
            if confirm_publish(&dialog, &radio_directory::preview(&submission)) {
                *result.borrow_mut() = Some(submission);
                dialog.end_modal(ID_OK);
            }
        }
    });
    cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));
    name.set_focus();
    dialog.centre();
    let accepted = dialog.show_modal() == ID_OK;
    dialog.destroy();
    let submission = chosen.borrow_mut().take();
    submission.filter(|_| accepted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manual_station_needs_a_name_and_an_address() {
        let (at_address, title, _) = manual_problem("Rádio", "").unwrap();
        assert!(at_address);
        assert_eq!(title, "Endereço em branco");
        let (at_address, title, message) = manual_problem("  ", "http://x/y").unwrap();
        assert!(!at_address);
        assert_eq!((title.as_str(), message.as_str()), ("Nome em branco", "Digite um nome para a rádio."));
        assert!(manual_problem("Rádio", "http://x/y").is_none());
    }
}
