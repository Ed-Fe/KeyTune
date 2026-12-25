//! A tela "Sobre", igual a `about/dialog.py`.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_help::{about, docs};
use wxdragon::prelude::*;

use super::reading::{MARGIN, failed};
use crate::app::App;
use crate::dialogs;

pub fn show(app: &Rc<App>) {
    let texts = about::texts();
    let dialog = dialogs::new_dialog(&app.ui.frame, &texts.window_title, 520, 320);
    dialog.set_min_size(Size::new(520, 320));
    let panel = Panel::builder(&dialog).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();

    let heading = StaticText::builder(&panel).with_label(&texts.heading).build();
    if let Some(mut font) = heading.get_font() {
        font.make_bold();
        heading.set_font(&font);
    }
    name(&heading, &texts.heading_name);
    let description = StaticText::builder(&panel).with_label(&texts.description).build();
    description.wrap(480);
    name(&description, &texts.description_name);
    let license = StaticText::builder(&panel).with_label(&texts.license).build();
    name(&license, &texts.license_name);
    sizer.add(&heading, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    sizer.add(&description, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand, MARGIN);
    sizer.add(&license, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);

    let row = BoxSizer::builder(Orientation::Horizontal).build();
    let source = button(&panel, &tr("Ver código-fonte no &GitHub"), &tr("Ver código-fonte no GitHub"));
    let credits = button(&panel, &tr("Ver &créditos completos"), &tr("Ver créditos completos"));
    row.add(&source, 0, SizerFlag::Right, 8);
    row.add(&credits, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&row, 0, SizerFlag::All, MARGIN);

    let close = Button::builder(&panel).with_id(ID_OK).with_label(&tr("&Fechar")).build();
    close.set_default();
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&close, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&buttons, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    panel.set_sizer(sizer, true);

    let outer = BoxSizer::builder(Orientation::Vertical).build();
    outer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer_and_fit(outer, true);
    dialog.set_min_size(Size::new(520, 320));
    dialog.set_affirmative_id(ID_OK);
    dialog.set_escape_id(ID_OK);

    source.on_click(move |_| open_source(&dialog));
    credits.on_click(move |_| {
        if let Some(app) = crate::app::current() {
            open_credits(&app, &dialog);
        }
    });
    close.on_click(move |_| dialog.end_modal(ID_OK));
    dialog.centre();
    dialog.show_modal();
    dialog.destroy();
}

fn name(widget: &impl WxWidget, name: &str) {
    widget.set_name(name);
    widget.set_accessibility_label(name);
}

fn button(parent: &Panel, label: &str, name_of: &str) -> Button {
    let button = Button::builder(parent).with_label(label).build();
    name(&button, name_of);
    button
}

fn open_source(parent: &Dialog) {
    if !launch_default_browser(&about::repository_url(), BrowserLaunchFlags::Default) {
        let message = tr("Não foi possível abrir o repositório do GitHub no navegador padrão.");
        failed(parent, &message, &about::about_title());
    }
}

/// Abre os créditos no visualizador do sistema: o HTML da release ou, sem ele, o Markdown.
fn open_credits(app: &Rc<App>, parent: &Dialog) {
    let title = tr("Créditos do KeyTune");
    let language = keytune_core::i18n::language();
    let Some(path) = docs::find_document("credits", &language, &docs::directories()) else {
        let message = tr(
            "Não foi possível localizar os créditos do KeyTune. Gere a versão HTML da release ou verifique a pasta docs do projeto.",
        );
        return failed(parent, &message, &title);
    };
    if !launch_default_application(&path.to_string_lossy()) {
        let message = tr("Não foi possível abrir os créditos do KeyTune no visualizador padrão do sistema.");
        return failed(parent, &message, &title);
    }
    let file = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    app.status(&tr!("Abrindo créditos: {name}", name = file));
}
