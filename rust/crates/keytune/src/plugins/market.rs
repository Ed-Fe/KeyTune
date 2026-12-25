//! A janela do marketplace: busca, lista de plugins e detalhes de cada um.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_plugins::marketplace::MarketplaceEntry;
use keytune_plugins::portable_marketplace::plugin_matches;
use keytune_plugins::summary;
use wxdragon::prelude::*;

use crate::dialogs;

const MARGIN: i32 = 12;

/// Versões instaladas, por (runtime, id).
pub type Installed = HashMap<(String, String), String>;

struct Chooser {
    dialog: Dialog,
    search: TextCtrl,
    items: ListBox,
    details: TextCtrl,
    install: Button,
    all: Vec<MarketplaceEntry>,
    /// O que a lista mostra agora, na ordem.
    shown: RefCell<Vec<MarketplaceEntry>>,
    installed: Installed,
    runtime_available: bool,
    /// O último plugin escolhido: a busca tenta mantê-lo selecionado.
    wanted: RefCell<Option<(String, String)>>,
    refreshing: Cell<bool>,
}

impl Chooser {
    fn selected(&self) -> Option<MarketplaceEntry> {
        let row = usize::try_from(self.items.get_selection()?).ok()?;
        self.shown.borrow().get(row).cloned()
    }

    fn filter(&self) {
        let wanted = self.selected().map(|entry| (entry.runtime, entry.id)).or_else(|| self.wanted.borrow().clone());
        let query = self.search.get_value();
        let shown: Vec<MarketplaceEntry> =
            self.all.iter().filter(|entry| plugin_matches(entry, &query)).cloned().collect();
        let labels: Vec<String> = shown.iter().map(summary::entry_label).collect();
        // Vazia, a lista diz o mesmo que os detalhes: sem nada, o leitor de tela falaria "desconhecido".
        let placeholder = [self.empty_text()];
        let rows: Vec<&str> = if labels.is_empty() {
            placeholder.iter().map(String::as_str).collect()
        } else {
            labels.iter().map(String::as_str).collect()
        };
        self.refreshing.set(true);
        self.items.set_items(&rows);
        let row = wanted
            .and_then(|(runtime, id)| shown.iter().position(|entry| entry.runtime == runtime && entry.id == id))
            .unwrap_or(0);
        self.items.set_selection(row as u32, true);
        self.refreshing.set(false);
        *self.shown.borrow_mut() = shown;
        self.update_details();
    }

    fn empty_text(&self) -> String {
        if self.all.is_empty() {
            tr("Nenhum plugin disponível no catálogo.")
        } else {
            tr("Nenhum plugin corresponde à busca.")
        }
    }

    fn update_details(&self) {
        let entry = self.selected();
        let text = match &entry {
            Some(entry) => {
                let installed = self.installed.get(&(entry.runtime.clone(), entry.id.clone())).map(String::as_str);
                summary::marketplace_details(entry, installed, self.runtime_available)
            }
            None => self.empty_text(),
        };
        self.details.set_value(&text);
        self.details.set_insertion_point(0);
        let javascript = entry.as_ref().is_some_and(|entry| entry.runtime == "javascript");
        self.install.set_label(&if javascript { tr("&Instalar") } else { tr("&Instalar e ativar") });
        self.install.enable(entry.as_ref().is_some_and(|entry| summary::windows_entry_issue(entry).is_none()));
    }
}

/// Mostra o catálogo e devolve o plugin que a pessoa quer instalar.
///
/// `preferred` é o `(runtime, id)` que já vem selecionado, por exemplo ao voltar de uma
/// instalação cancelada.
pub fn choose(
    parent: &dyn WxWidget,
    entries: &[MarketplaceEntry],
    installed: Installed,
    preferred: Option<(String, String)>,
    warnings: &[String],
    runtime_available: bool,
) -> Option<MarketplaceEntry> {
    let dialog = dialogs::new_dialog(parent, &tr("Marketplace de plugins"), 680, 560);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let side = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand;
    for warning in warnings {
        let text = StaticText::builder(&dialog).with_label(warning).build();
        sizer.add(&text, 0, side, MARGIN);
    }
    let caption = StaticText::builder(&dialog).with_label(&tr("&Buscar plugins:")).build();
    let search = TextCtrl::builder(&dialog).build();
    search.set_accessibility_label(&tr("Buscar plugins no marketplace"));
    sizer.add(&caption, 0, side, MARGIN);
    sizer.add(&search, 0, side, MARGIN);
    let caption = StaticText::builder(&dialog).with_label(&tr("&Plugins disponíveis:")).build();
    let items = ListBox::builder(&dialog).build();
    items.set_accessibility_label(&tr("Plugins disponíveis no marketplace"));
    sizer.add(&caption, 0, side, MARGIN);
    sizer.add(&items, 1, side, MARGIN);
    let caption = StaticText::builder(&dialog).with_label(&tr("&Detalhes do plugin:")).build();
    let details = TextCtrl::builder(&dialog)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    details.set_accessibility_label(&tr("Detalhes do plugin selecionado"));
    details.set_min_size(Size::new(600, 130));
    sizer.add(&caption, 0, side, MARGIN);
    sizer.add(&details, 0, side | SizerFlag::Bottom, MARGIN);
    // O botão de instalar é o do Enter; o texto dele muda com o tipo de plugin.
    let install = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&Instalar e ativar")).build();
    install.set_default();
    install.enable(false);
    let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Cancelar")).build();
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&install, 0, SizerFlag::Right, 8);
    buttons.add(&cancel, 0, SizerFlag::Right, 8);
    sizer.add_sizer(&buttons, 0, SizerFlag::Expand | SizerFlag::All, MARGIN);
    install.on_click(move |_| dialog.end_modal(ID_OK));
    cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);

    let chooser = Rc::new(Chooser {
        dialog,
        search,
        items,
        details,
        install,
        all: entries.to_vec(),
        shown: RefCell::new(Vec::new()),
        installed,
        runtime_available,
        wanted: RefCell::new(preferred),
        refreshing: Cell::new(false),
    });
    let on_search = chooser.clone();
    search.on_text_updated(move |_| on_search.filter());
    let on_select = chooser.clone();
    items.on_selection_changed(move |_| {
        if !on_select.refreshing.get() {
            on_select.update_details();
        }
    });
    let on_enter = chooser.clone();
    items.on_item_double_clicked(move |_| {
        if on_enter.install.is_enabled() {
            on_enter.dialog.end_modal(ID_OK);
        }
    });
    chooser.filter();
    search.set_focus();
    dialog.centre();
    let accepted = dialog.show_modal() == ID_OK;
    let entry = chooser.selected().filter(|_| accepted);
    dialog.destroy();
    entry
}
