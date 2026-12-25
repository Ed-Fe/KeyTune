//! O manual do usuário numa janela do programa, sem navegador.
//!
//! Igual a `manual/dialog.py`: à esquerda a árvore do conteúdo, à direita o texto
//! do tópico. Ordem de Tab: a busca, a árvore, o texto e os botões **Abrir no
//! navegador** e **Fechar**. A janela não é modal: o player continua usável com
//! ela aberta, e Alt+F6 alterna entre as duas. Pedir o manual de novo traz a
//! janela que já está aberta.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use keytune_core::i18n::{tr, trn};
use keytune_core::tr;
use keytune_help::docs;
use keytune_help::manual::{
    ManualLink, ManualSection, find_anchor, first_match_line, link_in_line, load_manual, search_manual,
};
use wxdragon::prelude::*;

use super::reading::{self, MARGIN, failed};
use crate::app::{App, Notice, current};
use crate::background::Release;
use crate::keys::{Key, Modifiers};

thread_local! {
    /// A janela aberta, se houver.
    static WINDOW: RefCell<Option<Rc<Manual>>> = const { RefCell::new(None) };
    /// Se o manual está sendo lido do disco.
    static LOADING: Cell<bool> = const { Cell::new(false) };
}

/// O que a janela mostra agora: o manual inteiro ou o resultado de uma busca.
struct View {
    sections: Vec<ManualSection>,
    query: String,
    /// Os links do tópico em exibição.
    links: Vec<ManualLink>,
    /// (seção, tópico) -> nó da árvore; o tópico 0 de uma seção com abertura é o nó dela.
    /// O último dado vale (como num dicionário); `true` marca o filho de uma seção.
    items: Vec<((usize, usize), TreeItemId, bool)>,
}

struct Manual {
    dialog: Dialog,
    search: TextCtrl,
    tree: TreeCtrl,
    text: TextCtrl,
    all: Vec<ManualSection>,
    view: RefCell<View>,
    /// Enquanto a árvore se monta, as mudanças de seleção não valem.
    filling: Cell<bool>,
    /// O `manual.html` da instalação, se houver.
    html: Option<PathBuf>,
}

/// Fala algo, sempre: são respostas ao que a pessoa fez na janela.
fn say(text: String) {
    if let Some(app) = current() {
        app.announce(text, Notice::Answer);
    }
}

fn empty_text() -> String {
    tr("Não foi possível localizar o manual do KeyTune nesta instalação.")
}

/// Abre a janela do manual, ou traz a que já está aberta.
pub fn open(app: &Rc<App>) {
    if let Some(window) = existing() {
        return bring_to_front(&window.dialog);
    }
    if LOADING.with(|loading| loading.replace(true)) {
        return;
    }
    let language = keytune_core::i18n::language();
    let release = Release::new(|| LOADING.with(|loading| loading.set(false)));
    app.in_background(
        "manual",
        move || {
            let folders = docs::directories();
            (load_manual(language, &folders), docs::manual_html(language, &folders))
        },
        |app, (sections, html)| {
            release.now();
            if sections.is_empty() {
                let message =
                    tr("Não foi possível localizar o manual do KeyTune. Verifique a pasta docs da instalação.");
                return failed(&app.ui.frame, &message, &tr("Manual do KeyTune"));
            }
            create(app, sections, html);
        },
    );
}

/// A janela, se ainda existe.
fn existing() -> Option<Rc<Manual>> {
    WINDOW.with(|window| window.borrow().clone()).filter(|window| window.dialog.is_valid())
}

fn bring_to_front(dialog: &Dialog) {
    dialog.show(true);
    dialog.raise();
}

/// Liga o Alt+F6 na janela principal: vai para o manual aberto.
///
/// A janela principal tem outro `on_char_hook` (o das teclas do player, em `window.rs`). Os dois
/// convivem: o wxWidgets chama os tratadores ligados por último primeiro e só segue para o
/// anterior quando este chama `skip(true)` (`overviews/eventhandling.h`, passo 3), e aqui
/// qualquer tecla que não seja o Alt+F6 de um manual aberto passa adiante. Ligado antes ou
/// depois, o resultado é o mesmo, porque o Alt+F6 não é atalho do player.
pub fn start(app: &Rc<App>) {
    app.ui.frame.on_char_hook(|event| {
        let alt_f6 = Key::from_event(&event).is_some_and(is_switch_window);
        match existing() {
            Some(window) if alt_f6 => {
                bring_to_front(&window.dialog);
                event.skip(false);
            }
            _ => event.skip(true),
        }
    });
}

/// Ao fechar o programa, a janela do manual vai junto.
pub fn stop() {
    let window = WINDOW.with(|window| window.borrow_mut().take());
    if let Some(window) = window.filter(|window| window.dialog.is_valid()) {
        window.dialog.destroy();
    }
}

/// Alt+F6: o atalho do Windows para trocar de janela dentro do mesmo programa.
fn is_switch_window(key: Key) -> bool {
    key.code == WXK_F6 && key.modifiers == Modifiers { control: false, alt: true, shift: false }
}

fn create(app: &Rc<App>, sections: Vec<ManualSection>, html: Option<PathBuf>) {
    let dialog = Dialog::builder(&app.ui.frame, &tr("Manual do usuário"))
        .with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder | DialogStyle::MaximizeBox)
        .build();
    crate::window::tell_reader_on_return(&dialog);
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let side = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand;

    // Cada controle nasce logo depois do rótulo: é dele que o leitor de tela tira o nome.
    let search_label = StaticText::builder(&dialog).with_label(&tr("&Buscar no manual:")).build();
    let search = TextCtrl::builder(&dialog).with_style(TextCtrlStyle::ProcessEnter).build();
    let search_name = tr("Buscar no manual");
    search.set_name(&search_name);
    search.set_accessibility_label(&search_name);
    root.add(&search_label, 0, side, MARGIN);
    root.add(&search, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    let body = BoxSizer::builder(Orientation::Horizontal).build();
    let contents = BoxSizer::builder(Orientation::Vertical).build();
    let contents_label = StaticText::builder(&dialog).with_label(&tr("&Conteúdo:")).build();
    let tree = TreeCtrl::builder(&dialog)
        .with_style(
            TreeCtrlStyle::HasButtons | TreeCtrlStyle::LinesAtRoot | TreeCtrlStyle::HideRoot | TreeCtrlStyle::Single,
        )
        .build();
    let tree_name = tr("Conteúdo");
    tree.set_name(&tree_name);
    tree.set_accessibility_label(&tree_name);
    tree.set_min_size(Size::new(280, 400));
    contents.add(&contents_label, 0, side, MARGIN);
    contents.add(&tree, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);
    body.add_sizer(&contents, 0, SizerFlag::Expand, 0);

    let reading_side = BoxSizer::builder(Orientation::Vertical).build();
    let text = reading::add_field(&dialog, &reading_side, &tr("&Texto"), &empty_text());
    text.set_min_size(Size::new(520, 400));
    body.add_sizer(&reading_side, 1, SizerFlag::Expand, 0);
    root.add_sizer(&body, 1, SizerFlag::Expand, 0);

    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    let browser = Button::builder(&dialog).with_label(&tr("Abrir no &navegador")).build();
    // Desativado, não escondido, quando a instalação não traz o HTML.
    browser.enable(html.is_some());
    let close = Button::builder(&dialog).with_id(ID_CLOSE).with_label(&tr("&Fechar")).build();
    buttons.add(&browser, 0, SizerFlag::Right, 8);
    buttons.add(&close, 0, SizerFlag::Left, 0);
    root.add_sizer(&buttons, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, MARGIN);

    dialog.set_escape_id(ID_CLOSE);
    dialog.set_sizer_and_fit(root, true);
    dialog.set_min_size(dialog.get_size());
    dialog.centre();

    let view = View { sections: sections.clone(), query: String::new(), links: Vec::new(), items: Vec::new() };
    let manual = Rc::new(Manual {
        dialog,
        search,
        tree,
        text,
        all: sections,
        view: RefCell::new(view),
        filling: Cell::new(false),
        html,
    });
    bind(&manual, &browser, &close);
    manual.fill_tree(false);
    if !manual.view.borrow().sections.is_empty() {
        manual.select(0, 0);
    }
    WINDOW.with(|window| *window.borrow_mut() = Some(manual.clone()));
    manual.dialog.show(true);
    manual.tree.set_focus();
}

fn bind(manual: &Rc<Manual>, browser: &Button, close: &Button) {
    let this = manual.clone();
    manual.search.on_text_enter(move |_| this.search());
    let this = manual.clone();
    manual.tree.on_selection_changed(move |event| this.on_select(event.get_item()));
    let text = manual.text;
    manual.tree.on_item_activated(move |_| text.set_focus());
    let this = manual.clone();
    manual.text.on_key_down(move |event| {
        let enter = Key::from_event(&event)
            .is_some_and(|key| key.is_plain() && [WXK_RETURN, WXK_NUMPAD_ENTER].contains(&key.code));
        if enter {
            this.follow_link();
        } else {
            event.skip(true);
        }
    });
    let this = manual.clone();
    browser.on_click(move |_| this.open_in_browser());
    let dialog = manual.dialog;
    close.on_click(move |_| {
        dialog.close(false);
    });
    let this = manual.clone();
    manual.dialog.on_close(move |_| this.destroy());
    manual.dialog.on_char_hook(move |event| {
        let alt_f6 = Key::from_event(&event).is_some_and(is_switch_window);
        match current() {
            Some(app) if alt_f6 && app.ui.frame.is_enabled() => {
                app.ui.frame.raise();
                event.skip(false);
            }
            _ => event.skip(true),
        }
    });
}

impl Manual {
    /// Fecha: destrói a janela e devolve o foco à principal.
    fn destroy(&self) {
        WINDOW.with(|window| window.borrow_mut().take());
        self.dialog.destroy();
        call_after(Box::new(|| {
            // Aberto de dentro das boas-vindas, o manual fecha com a janela principal desabilitada: trazê-la
            // à frente o faria tentar pôr o foco nela, e o Windows recusa (erro 0x57, "SetFocus failed").
            let usable = |app: &Rc<App>| !app.active.get() && app.ui.frame.is_shown() && app.ui.frame.is_enabled();
            if let Some(app) = current().filter(usable) {
                app.ui.frame.raise();
            }
        }));
    }

    /// Monta a árvore com as seções em exibição; `expand` abre todas (busca).
    fn fill_tree(&self, expand: bool) {
        self.filling.set(true);
        self.tree.freeze();
        self.tree.delete_all_items();
        let mut items = Vec::new();
        let sections = self.view.borrow().sections.clone();
        if let Some(root) = self.tree.add_root("", None, None) {
            for (section_index, section) in sections.iter().enumerate() {
                let Some(node) =
                    self.tree.append_item_with_data(&root, &section.title, (section_index, 0usize), None, None)
                else {
                    continue;
                };
                items.push(((section_index, 0), node.clone(), false));
                for topic_index in section.child_topics() {
                    let title = &section.topics[topic_index].title;
                    let data = (section_index, topic_index);
                    if let Some(item) = self.tree.append_item_with_data(&node, title, data, None, None) {
                        items.push((data, item, true));
                    }
                }
                if expand && self.tree.item_has_children(&node) {
                    self.tree.expand(&node);
                }
            }
        }
        self.tree.thaw();
        self.filling.set(false);
        self.view.borrow_mut().items = items;
    }

    /// Seleciona o tópico na árvore (abrindo a seção dele) e mostra o texto.
    fn select(&self, section: usize, topic: usize) {
        let found = {
            let view = self.view.borrow();
            view.items
                .iter()
                .rev()
                .find(|(position, ..)| *position == (section, topic))
                .map(|(_, item, child)| (item.clone(), *child))
        };
        let Some((item, is_child)) = found else { return };
        if is_child && let Some(parent) = self.tree.get_item_parent(&item) {
            self.tree.expand(&parent);
        }
        self.filling.set(true);
        self.tree.select_item(&item);
        self.filling.set(false);
        self.tree.ensure_visible(&item);
        self.show_topic(section, topic);
    }

    fn on_select(&self, item: Option<TreeItemId>) {
        if self.filling.get() || !self.dialog.is_valid() {
            return;
        }
        let position = item
            .and_then(|item| self.tree.get_custom_data_direct(&item))
            .and_then(|data| data.downcast_ref::<(usize, usize)>().copied());
        if let Some((section, topic)) = position {
            self.show_topic(section, topic);
        }
    }

    fn show_topic(&self, section: usize, topic: usize) {
        let mut view = self.view.borrow_mut();
        let found = view.sections.get(section).and_then(|section| section.topics.get(topic)).cloned();
        match found {
            Some(topic) => {
                // Com uma busca ativa, o texto abre na linha em que a palavra aparece.
                let line = first_match_line(&topic.text, &view.query);
                reading::show(&self.text, &topic.text, line);
                view.links = topic.links;
            }
            None => {
                reading::show(&self.text, &empty_text(), 0);
                view.links.clear();
            }
        }
    }

    /// Enter numa linha do texto: segue o link dela.
    fn follow_link(&self) {
        let (line, column) = reading::line_at_cursor(&self.text);
        let link = {
            let view = self.view.borrow();
            link_in_line(&view.links, &line, column).cloned()
        };
        match link {
            Some(link) => self.activate(&link),
            None => say(tr("Não há link nesta linha.")),
        }
    }

    /// Um trecho do manual abre aqui mesmo; um endereço, no navegador.
    fn activate(&self, link: &ManualLink) {
        if link.is_internal() {
            return self.go_to_anchor(link.anchor(), &link.text);
        }
        let address = docs::resolve_link(&link.target, &docs::directories());
        if address.is_some_and(|address| launch_default_browser(&address, BrowserLaunchFlags::Default)) {
            say(tr!("Abrindo no navegador: {text}.", text = link.text));
        } else {
            say(tr!("Não foi possível abrir o link {text}.", text = link.text));
        }
    }

    fn go_to_anchor(&self, anchor: &str, text: &str) {
        let Some((section, topic)) = find_anchor(&self.all, anchor) else {
            return say(tr!("O trecho \"{text}\" não foi encontrado no manual.", text = text));
        };
        let narrowed = {
            let view = self.view.borrow();
            !view.query.is_empty() || view.sections.len() != self.all.len()
        };
        if narrowed {
            // O destino pode estar fora do resultado da busca: volta ao manual inteiro.
            self.search.change_value("");
            *self.view.borrow_mut() =
                View { sections: self.all.clone(), query: String::new(), links: Vec::new(), items: Vec::new() };
            self.fill_tree(false);
        }
        self.select(section, topic);
        let (topic_title, section_title) = {
            let view = self.view.borrow();
            (view.sections[section].topics[topic].title.clone(), view.sections[section].title.clone())
        };
        say(tr!("{topic}, em {section}.", topic = topic_title, section = section_title));
        self.text.set_focus();
    }

    /// Abre o `manual.html` da instalação no navegador padrão.
    fn open_in_browser(&self) {
        let opened = self
            .html
            .as_ref()
            .is_some_and(|path| path.is_file() && launch_default_application(&path.to_string_lossy()));
        say(if opened {
            tr("Abrindo o manual no navegador.")
        } else {
            tr("Não foi possível abrir o manual no navegador.")
        });
    }

    fn search(&self) {
        let query = self.search.get_value().trim().to_owned();
        let found = search_manual(&self.all, &query);
        *self.view.borrow_mut() =
            View { sections: found.clone(), query: query.clone(), links: Vec::new(), items: Vec::new() };
        // Com resultado, todas as seções achadas ficam abertas, mostrando os tópicos.
        self.fill_tree(!query.is_empty());
        if found.is_empty() {
            reading::show(&self.text, &tr("Nada foi encontrado para esta busca."), 0);
            return say(tr!("Nada foi encontrado para \"{query}\".", query = query));
        }
        self.select(0, 0);
        if query.is_empty() {
            return say(tr("Busca limpa. O manual inteiro está de volta."));
        }
        let topics: usize = found.iter().map(|section| section.topics.len()).sum();
        let found_topics = trn("{count} tópico encontrado.", "{count} tópicos encontrados.", topics as i64);
        let in_sections = trn("Em {count} seção.", "Em {count} seções.", found.len() as i64);
        say(format!(
            "{} {}",
            found_topics.replace("{count}", &topics.to_string()),
            in_sections.replace("{count}", &found.len().to_string())
        ));
        self.tree.set_focus();
    }
}
