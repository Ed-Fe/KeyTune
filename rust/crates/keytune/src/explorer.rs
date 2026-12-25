//! O explorador de pastas, ao lado das abas.
//!
//! Alimenta a playlist à vista: toca, adiciona, põe na fila, converte ou copia o
//! que está selecionado. O disco só é lido fora da thread da tela.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use keytune_core::i18n::{tr, trn};
use keytune_core::media::{Sort, collect_media, is_media, list_folder};
use keytune_core::paths::display_name;
use keytune_core::text::TypeAhead;
use keytune_core::tr;
use keytune_tasks::convert::kind_of;
use keytune_tasks::tags::is_taggable;
use serde_json::{Value, json};
use wxdragon::prelude::*;

use crate::app::{App, Notice, Rows, focused_row, select_row, selected_rows};
use crate::files::OpenMode;
use crate::keys::Key;
use crate::sounds::Sound;
use crate::tasks::Chosen;

const HINT: &str = "Enter entra na pasta ou toca o arquivo. Shift+Enter adiciona sem tocar. Ctrl+Shift+F põe na fila. Backspace volta. Shift+F10 abre ações. Tab vai para a playlist.";
const LETTERS_RESET: Duration = Duration::from_secs(1);

/// Uma linha da lista.
#[derive(Debug, Clone, PartialEq)]
struct Node {
    /// Vazio é a raiz: as pastas da pessoa e as unidades.
    path: String,
    label: String,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Parent,
    Folder,
    Media,
}

#[derive(Clone, Copy)]
pub struct Panels {
    pub panel: Panel,
    header: StaticText,
    pub list: ListCtrl,
}

#[derive(Default)]
pub struct Shown {
    path: String,
    nodes: Vec<Node>,
    rows: Rc<RefCell<Rows>>,
    sort: Sort,
    descending: bool,
    /// O pedido mais novo. Uma resposta antiga é descartada.
    ticket: u64,
    letters: TypeAhead,
    last_letter: Option<Instant>,
    /// Para onde o foco volta ao sair.
    from_list: bool,
}

pub fn build(parent: &Panel) -> (Panels, Shown) {
    let shown = Shown::default();
    let panel = Panel::builder(parent).build();
    panel.set_name(&tr("Explorador de pastas"));
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    // O rótulo vem logo antes da lista: é dele que o Windows tira o nome dela.
    let header = StaticText::builder(&panel).with_label(&tr("Explorador de pastas")).build();
    let list = ListCtrl::builder(&panel)
        .with_style(ListCtrlStyle::Report | ListCtrlStyle::Virtual | ListCtrlStyle::NoHeader)
        .build();
    list.set_accessibility_label(&tr("Explorador de pastas"));
    list.set_accessibility_description(&tr(HINT));
    list.insert_column(0, "", ListColumnFormat::Left, 260);
    let rows = shown.rows.clone();
    list.set_virtual_text_callback(move |row, _| rows.borrow().text(row));
    list.on_item_activated(|event| {
        // O Enter já foi tratado como tecla; aqui chega o duplo clique.
        if let (Some(app), Ok(row)) = (crate::app::current(), usize::try_from(event.get_item_index())) {
            app.activate_node(row);
        }
    });
    let hint = StaticText::builder(&panel).with_label(&tr(HINT)).build();
    hint.wrap(260);
    let side = SizerFlag::All | SizerFlag::Expand;
    sizer.add(&header, 0, side, 6);
    sizer.add(&list, 1, side, 6);
    sizer.add(&hint, 0, side, 6);
    panel.set_sizer(sizer, true);
    panel.set_min_size(Size::new(290, 320));
    panel.show(false);
    (Panels { panel, header, list }, shown)
}

/// A pasta acima. `None` já na raiz.
fn parent_of(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    Some(Path::new(path).parent().map(|parent| parent.to_string_lossy().into_owned()).unwrap_or_default())
}

fn shown_path(path: &str) -> String {
    if path.is_empty() { tr("Este computador") } else { path.to_owned() }
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// As pastas habituais da pessoa e depois as unidades.
fn root() -> Vec<Node> {
    let folder =
        |path: PathBuf, label: String| Node { path: path.to_string_lossy().into_owned(), label, kind: Kind::Folder };
    let names = [
        ("Music", "Músicas"),
        ("Videos", "Vídeos"),
        ("Downloads", "Downloads"),
        ("Desktop", "Área de trabalho"),
        ("Documents", "Documentos"),
    ];
    let usual = home().into_iter().flat_map(|home| names.map(|(name, label)| (home.join(name), tr(label))));
    let drives: Vec<PathBuf> = if cfg!(windows) {
        ('A'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\"))).collect()
    } else {
        vec![PathBuf::from("/")]
    };
    let drives = drives.into_iter().map(|path| (path.clone(), path.to_string_lossy().into_owned()));
    usual.chain(drives).filter(|(path, _)| path.is_dir()).map(|(path, label)| folder(path, label)).collect()
}

fn scan(path: &str, sort: Sort, descending: bool) -> io::Result<Vec<Node>> {
    if path.is_empty() {
        return Ok(root());
    }
    let mut nodes =
        vec![Node { path: parent_of(path).unwrap_or_default(), label: tr("[..] Pasta acima"), kind: Kind::Parent }];
    nodes.extend(list_folder(Path::new(path), sort, descending)?.into_iter().map(|entry| Node {
        path: entry.path.to_string_lossy().into_owned(),
        label: entry.name,
        kind: if entry.is_folder { Kind::Folder } else { Kind::Media },
    }));
    Ok(nodes)
}

/// As mídias do que foi escolhido, com as pastas abertas, sem repetir.
fn media_in(paths: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let open = |path: String| {
        if Path::new(&path).is_dir() {
            // Uma pasta sem permissão não impede as outras.
            collect_media(Path::new(&path)).unwrap_or_default()
        } else if is_media(&path) {
            vec![path]
        } else {
            Vec::new()
        }
    };
    paths.into_iter().flat_map(open).filter(|path| seen.insert(path.clone())).collect()
}

const SORTS: [(Sort, &str); 5] = [
    (Sort::Name, "Nome"),
    (Sort::Modified, "Data de modificação"),
    (Sort::Created, "Data de criação"),
    (Sort::Type, "Tipo"),
    (Sort::Size, "Tamanho"),
];

impl App {
    pub fn is_explorer_focused(&self) -> bool {
        self.ui.explorer.list.has_focus()
    }

    /// Ctrl+E: abre ou vai para o explorador; com o foco nele, fecha.
    pub fn toggle_explorer(self: &Rc<Self>) {
        if self.is_explorer_focused() { self.hide_explorer() } else { self.show_explorer(None, true) }
    }

    /// Mostra o explorador, numa pasta ou onde ele estava.
    pub fn show_explorer(self: &Rc<Self>, folder: Option<String>, focus: bool) {
        let ui = self.ui.explorer;
        let was_shown = ui.panel.is_shown();
        if focus && !ui.list.has_focus() {
            self.explorer.borrow_mut().from_list = self.is_list_focused();
        }
        ui.panel.show(true);
        self.ui.root.layout();
        let (path, is_empty) = {
            let shown = self.explorer.borrow();
            (shown.path.clone(), shown.nodes.is_empty())
        };
        if !was_shown || is_empty || folder.is_some() {
            let selected =
                focused_row(&ui.list).and_then(|row| Some(self.explorer.borrow().nodes.get(row)?.path.clone()));
            self.explore(folder.unwrap_or(path), selected);
        }
        if focus {
            ui.list.set_focus();
        }
    }

    fn hide_explorer(&self) {
        let had_focus = self.is_explorer_focused();
        self.ui.explorer.panel.show(false);
        self.ui.root.layout();
        if had_focus {
            self.leave_explorer();
        }
        self.announce(tr("Explorador de pastas fechado."), Notice::Navigation);
    }

    /// Devolve o foco para onde ele estava.
    fn leave_explorer(&self) {
        let Some(page) = self.page(self.visible_tab()) else { return };
        if self.focus_equalizer(self.visible_tab()) {
            return;
        }
        let is_screen = self.state.borrow().tabs[self.visible_tab()].is_screen();
        if is_screen || self.explorer.borrow().from_list { page.list.set_focus() } else { page.surface.set_focus() }
    }

    /// Entra numa pasta. O que está na lista fica até a nova chegar.
    fn explore(self: &Rc<Self>, path: String, selected: Option<String>) {
        self.explore_from(path, selected, false);
    }

    /// `returning`: volta de uma pasta que não abriu. Se esta também não abrir, vai para a raiz.
    fn explore_from(self: &Rc<Self>, path: String, selected: Option<String>, returning: bool) {
        let (ticket, sort, descending, before, is_empty) = {
            let mut shown = self.explorer.borrow_mut();
            shown.ticket += 1;
            let before = std::mem::replace(&mut shown.path, path.clone());
            (shown.ticket, shown.sort, shown.descending, before, shown.nodes.is_empty())
        };
        if is_empty {
            self.put_nodes(Vec::new(), None, "Carregando itens da pasta...");
        }
        let folder = path.clone();
        let work = move || scan(&folder, sort, descending);
        self.in_background("explorador", work, move |app, found| {
            if app.explorer.borrow().ticket != ticket {
                return;
            }
            match found {
                Ok(nodes) => app.put_nodes(nodes, selected, "Nenhuma pasta ou mídia nesta localização."),
                Err(error) => {
                    let text = if error.kind() == io::ErrorKind::NotFound {
                        tr("A pasta não está mais disponível.")
                    } else {
                        tr!("Não foi possível carregar a pasta selecionada: {error}.", error = error)
                    };
                    if !returning {
                        app.announce(text, Notice::Errors);
                    }
                    // Volta para onde se estava; se foi essa que sumiu, para a raiz.
                    let back = if returning || before == path { String::new() } else { before };
                    if path.is_empty() {
                        app.put_nodes(Vec::new(), None, "Nenhuma pasta ou mídia nesta localização.");
                    } else {
                        app.explore_from(back, Some(path), true);
                    }
                }
            }
        });
    }

    fn put_nodes(&self, nodes: Vec<Node>, selected: Option<String>, empty: &str) {
        let ui = self.ui.explorer;
        let (count, row, path) = {
            let mut shown = self.explorer.borrow_mut();
            let shown = &mut *shown;
            let labels: Vec<String> = nodes.iter().map(|node| node.label.clone()).collect();
            shown.letters.set_labels(labels.iter().map(String::as_str));
            let mut rows = shown.rows.borrow_mut();
            rows.placeholder = labels.is_empty().then(|| tr(empty));
            rows.labels = labels;
            let is_selected = |node: &Node| node.kind != Kind::Parent && Some(&node.path) == selected.as_ref();
            let row = nodes.iter().position(is_selected).unwrap_or(0);
            shown.nodes = nodes;
            (shown.nodes.len().max(1), row, shown_path(&shown.path))
        };
        ui.header.set_label(&tr!("{title} — {path}", title = tr("Explorador"), path = path));
        // Zerar antes faz a primeira linha nova ser um foco novo, que o leitor de tela lê.
        ui.list.set_item_count(0);
        ui.list.set_item_count(count as i64);
        ui.list.refresh(true, None);
        select_row(&ui.list, row);
    }

    fn explore_parent(self: &Rc<Self>) {
        let path = self.explorer.borrow().path.clone();
        match parent_of(&path) {
            None => self.announce(tr("Você já está na pasta raiz."), Notice::Errors),
            Some(parent) => {
                self.play_sound(Sound::Back);
                self.explore(parent, Some(path));
            }
        }
    }

    fn activate_node(self: &Rc<Self>, row: usize) {
        let Some(node) = self.explorer.borrow().nodes.get(row).cloned() else { return };
        match node.kind {
            Kind::Parent => self.explore_parent(),
            Kind::Folder => {
                self.play_sound(Sound::Open);
                self.explore(node.path, None);
            }
            Kind::Media => self.open_paths(vec![node.path], OpenMode::Alone),
        }
    }

    fn selected_nodes(&self) -> Vec<Node> {
        let rows = selected_rows(&self.ui.explorer.list);
        let shown = self.explorer.borrow();
        let nodes = rows.iter().filter_map(|row| shown.nodes.get(*row));
        nodes.filter(|node| node.kind != Kind::Parent).cloned().collect()
    }

    /// Entrega a `action` as mídias da seleção, com as pastas já abertas.
    fn with_media(self: &Rc<Self>, nodes: Vec<Node>, action: impl FnOnce(&Rc<App>, Vec<String>) + 'static) {
        if nodes.is_empty() {
            return self.announce(tr("Nenhum item selecionado no explorador."), Notice::Errors);
        }
        if nodes.iter().any(|node| node.kind == Kind::Folder && parent_of(&node.path) == Some(String::new())) {
            let text = "Uma unidade inteira não pode ser adicionada de uma vez. Entre nela e escolha uma pasta.";
            return self.announce(tr(text), Notice::Errors);
        }
        if nodes.iter().any(|node| node.kind == Kind::Folder) {
            self.announce(tr("Lendo as pastas selecionadas..."), Notice::Progress);
        }
        let paths = nodes.into_iter().map(|node| node.path).collect();
        self.in_background(
            "explorador",
            move || media_in(paths),
            |app, media| {
                if media.is_empty() {
                    app.announce(tr("Nenhuma mídia compatível foi encontrada na seleção."), Notice::Errors);
                } else {
                    action(app, media);
                }
            },
        );
    }

    fn enqueue_media(self: &Rc<Self>, paths: Vec<String>) {
        let (tab, added) = {
            let mut state = self.state.borrow_mut();
            let added: Vec<String> = paths.into_iter().filter(|path| state.playing_mut().enqueue(path, None)).collect();
            (state.playing_tab, added)
        };
        self.refresh_list(tab);
        let text = match added.as_slice() {
            [] => return self.announce(tr("Os itens selecionados já estão na fila de reprodução."), Notice::Errors),
            [path] => tr!("{item} adicionado à fila de reprodução.", item = display_name(path)),
            paths => tr!("{count} itens adicionados à fila de reprodução.", count = paths.len()),
        };
        self.play_sound(Sound::QueueAdded);
        self.announce(text, Notice::Confirmations);
    }

    fn copy_nodes(&self, as_text: bool) {
        let paths: Vec<String> = self.selected_nodes().into_iter().map(|node| node.path).collect();
        let count = paths.len();
        if count == 0 {
            return self.announce(tr("Nenhum item selecionado para copiar."), Notice::Errors);
        }
        let text = if as_text {
            trn("Caminho copiado.", "{count} caminhos copiados.", count as i64)
        } else {
            trn("Item copiado.", "{count} itens copiados.", count as i64)
        };
        let text = text.replace("{count}", &count.to_string());
        if as_text { self.copy_text(&paths.join("\n"), text) } else { self.copy_files(&paths, text) }
    }

    fn sort_explorer(self: &Rc<Self>, sort: Sort, descending: bool) {
        let path = {
            let mut shown = self.explorer.borrow_mut();
            (shown.sort, shown.descending) = (sort, descending);
            shown.path.clone()
        };
        let selected = self.selected_nodes().into_iter().next().map(|node| node.path);
        self.explore(path, selected);
        let criterion = SORTS.iter().find(|(id, _)| *id == sort).map_or("Nome", |(_, name)| name);
        let direction = tr(if descending { "decrescente" } else { "crescente" });
        let text = tr!(
            "Pasta classificada por {criterion}, em ordem {direction}.",
            criterion = tr(criterion),
            direction = direction
        );
        self.announce(text, Notice::Confirmations);
    }

    /// Ctrl+Espaço: só a classificação. Shift+F10: tudo o que se faz com a seleção.
    fn show_explorer_menu(self: &Rc<Self>, only_sort: bool) {
        let nodes = self.selected_nodes();
        let (path, sort, descending) = {
            let shown = self.explorer.borrow();
            (shown.path.clone(), shown.sort, shown.descending)
        };
        if only_sort && path.is_empty() {
            return self.announce(tr("A lista de unidades não pode ser classificada."), Notice::Errors);
        }
        let mut menu = Menu::builder().build();
        const FIRST: i32 = 7600;
        type Action = Box<dyn Fn(&Rc<App>)>;
        let actions: Rc<RefCell<Vec<Action>>> = Rc::default();
        let add = |menu: &Menu, label: &str, kind: ItemKind, action: Action| {
            let id = FIRST + actions.borrow().len() as i32;
            menu.append(id, &tr(label), "", kind);
            actions.borrow_mut().push(action);
            id
        };
        // Só entram as ações que valem para a seleção.
        let has_folder = nodes.iter().any(|node| node.kind == Kind::Folder);
        let any = |test: fn(&str) -> bool| has_folder || nodes.iter().any(|node| test(&node.path));
        if !only_sort {
            let on_nodes = |action: fn(&Rc<App>, Vec<Node>)| -> Action {
                let nodes = nodes.clone();
                Box::new(move |app| action(app, nodes.clone()))
            };
            let normal = ItemKind::Normal;
            if !nodes.is_empty() {
                add(&menu, "&Tocar agora", normal, on_nodes(App::play_nodes));
                add(&menu, "&Adicionar à playlist sem tocar\tShift+Enter", normal, on_nodes(App::add_nodes));
                add(&menu, "Adicionar à &fila de reprodução\tCtrl+Shift+F", normal, on_nodes(App::enqueue_nodes));
                add(&menu, "Abrir em &nova playlist", normal, on_nodes(App::open_nodes));
            }
            if !path.is_empty() {
                let whole = Node { path: path.clone(), label: String::new(), kind: Kind::Folder };
                let action: Action = Box::new(move |app| app.add_nodes(vec![whole.clone()]));
                add(&menu, "Adicionar a &pasta atual inteira à playlist", normal, action);
            }
            menu.append_separator();
            if any(|path| kind_of(path).is_some()) {
                add(&menu, "Con&verter seleção...\tCtrl+Shift+K", normal, on_nodes(App::convert_nodes));
            }
            if any(is_taggable) {
                add(&menu, "Editar ta&gs...\tCtrl+I", normal, on_nodes(App::edit_node_tags));
            }
            let folder = nodes.iter().find(|node| node.kind == Kind::Folder).map_or(&path, |node| &node.path);
            if !folder.is_empty() {
                let folder = folder.clone();
                let action: Action = Box::new(move |app| app.index_folder_at(folder.clone()));
                add(&menu, "&Indexar pasta na biblioteca", normal, action);
            }
            menu.append_separator();
            if !nodes.is_empty() {
                add(&menu, "&Copiar\tCtrl+C", normal, Box::new(|app| app.copy_nodes(false)));
                add(&menu, "Copiar ca&minho\tCtrl+Shift+C", normal, Box::new(|app| app.copy_nodes(true)));
            }
            if cfg!(windows) && !(path.is_empty() && nodes.is_empty()) {
                let chosen = nodes.first().map(|node| node.path.clone());
                let path = path.clone();
                let action: Action = Box::new(move |app| {
                    // As aspas vão à mão: o Explorador não lê o argumento do jeito comum.
                    let argument = match &chosen {
                        Some(chosen) => format!("/select,\"{chosen}\""),
                        None => format!("\"{path}\""),
                    };
                    if reveal(&argument).is_err() {
                        let text = "Não foi possível abrir o Explorador de Arquivos do Windows.";
                        app.announce(tr(text), Notice::Errors);
                    }
                });
                add(&menu, "Mostrar no &Explorador de Arquivos do Windows", normal, action);
            }
            menu.append_separator();
        }
        if !path.is_empty() {
            let (by, order) = (Menu::builder().build(), Menu::builder().build());
            for (choice, label) in SORTS {
                let action: Action = Box::new(move |app| app.sort_explorer(choice, descending));
                let id = add(&by, label, ItemKind::Radio, action);
                by.check_item(id, choice == sort);
            }
            for (choice, label) in [(false, "Crescente"), (true, "Decrescente")] {
                let id = add(&order, label, ItemKind::Radio, Box::new(move |app| app.sort_explorer(sort, choice)));
                order.check_item(id, choice == descending);
            }
            menu.append_submenu(by, &tr("Classificar por"), "");
            menu.append_submenu(order, &tr("Ordem"), "");
        }
        if !only_sort {
            add(&menu, "At&ualizar\tF5", ItemKind::Normal, Box::new(App::reload_explorer));
            add(&menu, "&Fechar explorador\tCtrl+E", ItemKind::Normal, Box::new(|app| app.hide_explorer()));
        }
        let app = self.clone();
        menu.on_selected(move |event| {
            let action = usize::try_from(event.get_id() - FIRST).ok();
            if let Some(action) = action
                && let Some(action) = actions.borrow().get(action)
            {
                action(&app);
            }
        });
        self.ui.explorer.list.popup_menu(&mut menu, None);
    }

    fn play_nodes(self: &Rc<Self>, nodes: Vec<Node>) {
        self.with_media(nodes, |app, media| app.open_paths(media, OpenMode::Alone));
    }

    fn add_nodes(self: &Rc<Self>, nodes: Vec<Node>) {
        self.with_media(nodes, |app, media| app.open_paths(media, OpenMode::Append));
    }

    fn open_nodes(self: &Rc<Self>, nodes: Vec<Node>) {
        self.with_media(nodes, |app, media| app.open_paths(media, OpenMode::Play));
    }

    fn enqueue_nodes(self: &Rc<Self>, nodes: Vec<Node>) {
        self.with_media(nodes, App::enqueue_media);
    }

    fn convert_nodes(self: &Rc<Self>, nodes: Vec<Node>) {
        self.with_media(nodes, |app, media| app.convert(chosen(media)));
    }

    fn edit_node_tags(self: &Rc<Self>, nodes: Vec<Node>) {
        self.with_media(nodes, |app, media| app.edit_tags_of(chosen(media)));
    }

    fn reload_explorer(self: &Rc<Self>) {
        let selected = self.selected_nodes().into_iter().next().map(|node| node.path);
        let path = self.explorer.borrow().path.clone();
        self.explore(path, selected);
    }

    /// As teclas com o foco no explorador. `None` deixa o resto do programa decidir.
    pub fn on_explorer_key(self: &Rc<Self>, key: Key, shortcut: &str) -> Option<bool> {
        let list = self.ui.explorer.list;
        if !list.has_focus() {
            return None;
        }
        match shortcut {
            "Enter" => {
                if let Some(row) = focused_row(&list) {
                    self.activate_node(row);
                }
            }
            "Shift+Enter" => self.add_nodes(self.selected_nodes()),
            "Back" => self.explore_parent(),
            "F5" => self.reload_explorer(),
            "Ctrl+Space" => self.show_explorer_menu(true),
            "Shift+F10" | "Menu" => self.show_explorer_menu(false),
            "Ctrl+Shift+F" => self.enqueue_nodes(self.selected_nodes()),
            "Ctrl+Shift+K" => self.convert_nodes(self.selected_nodes()),
            "Ctrl+I" => self.edit_node_tags(self.selected_nodes()),
            "Ctrl+C" => self.copy_nodes(false),
            "Ctrl+Shift+C" => self.copy_nodes(true),
            "Escape" => self.leave_explorer(),
            "Tab" | "Shift+Tab" => {
                if !self.focus_equalizer(self.visible_tab())
                    && let Some(page) = self.page(self.visible_tab())
                {
                    if shortcut == "Tab" || page.side.is_none() {
                        page.list.set_focus()
                    } else {
                        page.surface.set_focus()
                    }
                }
            }
            "Up" | "Down" => {
                self.play_edge_sound(&list, shortcut == "Down");
                return Some(false);
            }
            // Não há o que remover aqui: apagar arquivos não é trabalho do explorador.
            "Delete" => {}
            _ if key.modifiers.control || key.modifiers.alt => return None,
            _ => {
                let letter = u32::try_from(key.code).ok().and_then(char::from_u32);
                let Some(letter) = letter.filter(|letter| letter.is_alphanumeric() && key.code < WXK_START) else {
                    return None;
                };
                let found = {
                    let mut shown = self.explorer.borrow_mut();
                    let now = Instant::now();
                    let restart = shown.last_letter.is_none_or(|last| now - last > LETTERS_RESET);
                    shown.last_letter = Some(now);
                    shown.letters.type_char(letter, focused_row(&list), restart)
                };
                if let Some(row) = found {
                    select_row(&list, row);
                }
            }
        }
        Some(true)
    }

    /// Os nomes da lista, para a busca.
    pub fn explorer_labels(&self) -> Vec<String> {
        self.explorer.borrow().nodes.iter().map(|node| node.label.clone()).collect()
    }

    pub fn explorer_session(&self) -> Value {
        let shown = self.explorer.borrow();
        json!({
            "visible": self.ui.explorer.panel.is_shown(),
            "path": shown.path,
            "sort_by": shown.sort.id(),
            "sort_descending": shown.descending,
        })
    }

    pub fn restore_explorer(self: &Rc<Self>, saved: Option<Value>) {
        let Some(saved) = saved else { return };
        {
            let mut shown = self.explorer.borrow_mut();
            shown.path = saved["path"].as_str().unwrap_or_default().trim().to_owned();
            shown.sort = Sort::from_id(saved["sort_by"].as_str().unwrap_or_default());
            shown.descending = saved["sort_descending"].as_bool().unwrap_or(false);
        }
        if saved["visible"].as_bool().unwrap_or(false) {
            self.show_explorer(None, false);
        }
    }
}

fn chosen(paths: Vec<String>) -> Vec<Chosen> {
    let item = |path: String| Chosen { label: display_name(&path).to_owned(), path, position: 0 };
    paths.into_iter().map(item).collect()
}

#[cfg(windows)]
fn reveal(argument: &str) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer").raw_arg(argument).spawn().map(drop)
}

#[cfg(not(windows))]
fn reveal(_argument: &str) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_folders_up_to_the_root() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
        std::fs::create_dir(folder.path().join("b")).unwrap();
        for name in ["z.mp3", "a.flac", "texto.txt", "b/c.ogg"] {
            std::fs::write(folder.path().join(name), "").unwrap();
        }
        let nodes = scan(&folder.path().to_string_lossy(), Sort::Name, false).unwrap();
        let found: Vec<(Kind, &str)> = nodes.iter().skip(1).map(|node| (node.kind, node.label.as_str())).collect();
        assert_eq!(found, [(Kind::Folder, "b"), (Kind::Media, "a.flac"), (Kind::Media, "z.mp3")]);
        assert_eq!(nodes[0].kind, Kind::Parent);
        assert_eq!(
            media_in(vec![path("z.mp3"), path("b"), path("texto.txt"), path("z.mp3")]),
            [path("z.mp3"), folder.path().join("b").join("c.ogg").to_string_lossy().into_owned()]
        );
        assert!(scan(&path("nada"), Sort::Name, false).is_err());
        assert_eq!(parent_of(""), None);
        assert!(!scan("", Sort::Name, false).unwrap().is_empty());
        let mut path = folder.path().to_string_lossy().into_owned();
        while let Some(parent) = parent_of(&path) {
            path = parent;
        }
        assert_eq!(path, "");
    }
}
