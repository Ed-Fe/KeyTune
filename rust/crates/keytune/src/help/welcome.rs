//! A tela de boas-vindas: o tutorial da primeira abertura e o item do menu Ajuda.
//!
//! Igual a `welcome/dialog.py` e a `_show_welcome_screen_if_first_run` do Python.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use keytune_help::welcome::{Page, Step, Wizard, pages, shows_on_start, wait_after_sound};
use wxdragon::prelude::*;
use wxdragon::widgets::SimpleBook;

use super::reading::{self, MARGIN};
use crate::app::App;
use crate::dialogs;
use crate::sounds::Sound;

thread_local! {
    /// Quando a tela da primeira abertura deve aparecer.
    static DUE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Como redesenhar a página que a tela mostra; só existe enquanto ela está aberta.
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// O item do menu: o som e depois a tela.
pub fn show_from_menu(app: &Rc<App>) {
    app.play_sound(Sound::Welcome);
    show(app);
}

/// Na primeira abertura, o som toca inteiro e só então a tela aparece, para o
/// leitor de tela não falar por cima dele.
pub fn start(app: &Rc<App>) {
    if !shows_on_start(app.state.borrow().settings.bool("welcome_screen_completed")) {
        return;
    }
    let wait = wait_after_sound(app.play_sound(Sound::Welcome));
    DUE.with(|due| due.set(Some(Instant::now() + wait.max(Duration::from_millis(200)))));
    app.every(200, |app| {
        if DUE.with(Cell::get).is_some_and(|due| Instant::now() >= due) {
            DUE.with(|due| due.set(None));
            show(app);
        }
    });
}

/// A tela por cima da janela principal. Ao fechar, de qualquer jeito, conta como feita.
fn show(app: &Rc<App>) {
    let dialog = dialogs::new_dialog(&app.ui.frame, &tr("Bem-vindo ao KeyTune"), 640, 520);
    dialog.set_min_size(Size::new(640, 520));
    let panel = Panel::builder(&dialog).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();

    let page_title = StaticText::builder(&panel).with_label("").build();
    if let Some(mut font) = page_title.get_font() {
        font.make_bold();
        page_title.set_font(&font);
    }
    sizer.add(&page_title, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    let book = SimpleBook::builder(&panel).build();
    let book_name = tr("Conteúdo da página atual");
    book.set_name(&book_name);
    book.set_accessibility_label(&book_name);
    let found = pages();
    let built: Vec<Built> = found.iter().map(|page| add_page(&book, page)).collect();
    if let Some(last) = built.last() {
        add_help_buttons(last, &dialog);
    }
    let fields: Vec<TextCtrl> = built.iter().map(|page| page.field).collect();
    sizer.add(&book, 1, SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand, MARGIN);

    let indicator = StaticText::builder(&panel).with_label("").build();
    indicator.set_foreground_color(SystemSettings::get_colour(SystemColour::GrayText));
    sizer.add(&indicator, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);

    let skip = named_button(&panel, &tr("Pu&lar tutorial"), &tr("Pular tutorial"));
    let back = named_button(&panel, &tr("&Voltar"), &tr("Voltar"));
    let next = named_button(&panel, &tr("&Avançar"), &tr("Avançar"));
    next.set_default();
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add(&skip, 0, SizerFlag::Right, 20);
    row.add_stretch_spacer(1);
    row.add(&back, 0, SizerFlag::Right, 8);
    row.add(&next, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&row, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    panel.set_sizer(sizer, true);

    let outer = BoxSizer::builder(Orientation::Vertical).build();
    outer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer_and_fit(outer, true);
    dialog.set_min_size(Size::new(640, 520));
    dialog.set_escape_id(ID_CANCEL);

    let wizard = Rc::new(Cell::new(Wizard::new(found.len())));
    let titles: Vec<String> = found.iter().map(|page| page.title.clone()).collect();
    let refresh: Rc<dyn Fn()> = {
        let wizard = wizard.clone();
        Rc::new(move || {
            let current = wizard.get();
            let title = &titles[current.page()];
            page_title.set_label(title);
            indicator.set_label(&current.indicator(title));
            back.enable(current.can_go_back());
            let (label, name) =
                if current.is_last() { (tr("&Concluir"), tr("Concluir")) } else { (tr("&Avançar"), tr("Avançar")) };
            next.set_label(&label);
            next.set_name(&name);
            next.set_accessibility_label(&name);
            book.set_selection(current.page());
            panel.layout();
            if let Some(field) = fields.get(current.page()) {
                field.set_focus();
            }
        })
    };

    back.on_click({
        let (wizard, refresh) = (wizard.clone(), refresh.clone());
        move |_| {
            let mut current = wizard.get();
            current.back();
            wizard.set(current);
            refresh();
        }
    });
    next.on_click({
        let (wizard, refresh) = (wizard.clone(), refresh.clone());
        move |_| {
            let mut current = wizard.get();
            match current.next() {
                Step::Finished => dialog.end_modal(ID_OK),
                Step::Moved => {
                    wizard.set(current);
                    refresh();
                }
            }
        }
    });
    skip.on_click(move |_| dialog.end_modal(ID_OK));

    refresh();
    // O Windows devolve o foco ao primeiro controle quando a janela aparece: o campo da página o retoma.
    REFRESH.with(|slot| *slot.borrow_mut() = Some(refresh.clone()));
    call_after(Box::new(|| {
        let refresh = REFRESH.with(|slot| slot.borrow().clone());
        if let Some(refresh) = refresh {
            refresh();
        }
    }));
    dialog.centre();
    dialog.show_modal();
    REFRESH.with(|slot| slot.borrow_mut().take());
    dialog.destroy();
    // Sem isto o Windows deixa o foco na barra de abas, e o leitor de tela lê só o nome da aba.
    app.focus_visible_tab();
    app.set_setting("welcome_screen_completed", true);
}

/// Uma página do livro: o painel, o sizer dele e o campo de leitura com o texto.
struct Built {
    panel: Panel,
    sizer: BoxSizer,
    field: TextCtrl,
}

fn add_page(book: &SimpleBook, page: &Page) -> Built {
    let panel = Panel::builder(book).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let field = reading::add_field(&panel, &sizer, &page.name, &page.text);
    panel.set_sizer(sizer, true);
    book.add_page(&panel, &page.title, false, None);
    Built { panel, sizer, field }
}

/// Na última página, os botões da ajuda rápida de atalhos e do manual.
fn add_help_buttons(last: &Built, dialog: &Dialog) {
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    let shortcuts =
        named_button(&last.panel, &tr("Ver ajuda rápida de atalhos (&F1)"), &tr("Ver ajuda rápida de atalhos"));
    let manual = named_button(&last.panel, &tr("Abrir &manual do usuário"), &tr("Abrir manual do usuário"));
    row.add(&shortcuts, 0, SizerFlag::Right, 8);
    row.add(&manual, 0, SizerFlag::Left, 0);
    last.sizer.add_sizer(&row, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, MARGIN);
    last.panel.layout();
    let parent = *dialog;
    shortcuts.on_click(move |_| {
        if let Some(app) = crate::app::current() {
            super::keyboard::show_over(&app, &parent);
        }
    });
    manual.on_click(move |_| {
        if let Some(app) = crate::app::current() {
            super::manual::open(&app);
        }
    });
}

fn named_button(parent: &impl WxWidget, label: &str, name: &str) -> Button {
    let button = Button::builder(parent).with_label(label).build();
    button.set_name(name);
    button.set_accessibility_label(name);
    button
}
