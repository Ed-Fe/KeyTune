//! Os submenus "Recentes" (`frames/recents.py` do Python): um item por arquivo, pasta ou
//! playlist aberta, e "Limpar ...". As listas ficam nas preferências e só valem enquanto o
//! que está nelas existe.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;

use keytune_core::constants::RECENT_ITEMS_LIMIT;
use keytune_core::i18n::tr;
use keytune_core::media::is_remote;
use keytune_core::paths::{absolute, basename, file_key};
use keytune_core::settings::Settings;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::files::OpenMode;

/// Os ids de menu dos itens daqui: acima dos que os plugins usam (9000 a 9499).
const FIRST_ID: i32 = 9500;
/// Os lugares de cada submenu: um por item recente, o "Limpar" e o aviso de lista vazia.
const SLOTS: usize = RECENT_ITEMS_LIMIT + 2;
const CLEAR_SLOT: usize = RECENT_ITEMS_LIMIT;
const EMPTY_SLOT: usize = RECENT_ITEMS_LIMIT + 1;

/// Qual das três listas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Files,
    Folders,
    Playlists,
}

const KINDS: [Kind; 3] = [Kind::Files, Kind::Folders, Kind::Playlists];

impl Kind {
    /// A chave da lista nas preferências.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Files => "recent_media_files",
            Kind::Folders => "recent_folders",
            Kind::Playlists => "recent_playlists",
        }
    }

    fn exists(self, path: &str) -> bool {
        match self {
            Kind::Files | Kind::Playlists => Path::new(path).is_file(),
            Kind::Folders => Path::new(path).is_dir(),
        }
    }

    fn empty(self) -> String {
        match self {
            Kind::Files => tr("Nenhum arquivo recente."),
            Kind::Folders => tr("Nenhuma pasta recente."),
            Kind::Playlists => tr("Nenhuma playlist recente."),
        }
    }

    fn clear(self) -> String {
        match self {
            Kind::Files => tr("Limpar arquivos recentes"),
            Kind::Folders => tr("Limpar pastas recentes"),
            Kind::Playlists => tr("Limpar playlists recentes"),
        }
    }

    fn cleared(self) -> String {
        match self {
            Kind::Files => tr("Arquivos recentes limpos."),
            Kind::Folders => tr("Pastas recentes limpas."),
            Kind::Playlists => tr("Playlists recentes limpas."),
        }
    }
}

/// O que um item de menu daqui faz.
#[derive(Debug, Clone)]
enum Action {
    Open(Kind, String),
    Clear(Kind),
}

thread_local! {
    /// A ação de cada id de menu, na ordem dos ids a partir de `FIRST_ID`.
    static ACTIONS: RefCell<Vec<Option<Action>>> = const { RefCell::new(Vec::new()) };
    static PRUNED: Cell<bool> = const { Cell::new(false) };
}

fn is_separator(character: char) -> bool {
    character == '/' || (cfg!(windows) && character == '\\')
}

/// `os.path.dirname`: o que vem antes do último separador.
fn parent(path: &str) -> String {
    let drive = if cfg!(windows) && path.as_bytes().get(1) == Some(&b':') && path.is_char_boundary(2) { 2 } else { 0 };
    let (drive, rest) = path.split_at(drive);
    let head = &rest[..rest.rfind(is_separator).map_or(0, |index| index + 1)];
    let trimmed = head.trim_end_matches(is_separator);
    format!("{drive}{}", if trimmed.is_empty() { head } else { trimmed })
}

/// O texto de um item: o nome e a pasta onde está ("música.mp3 — C:\Música"). O `&` é dobrado
/// para não virar tecla de acesso.
pub fn entry_label(path: &str) -> String {
    let path = path.trim_end_matches(['\\', '/']);
    let name = match basename(path) {
        "" => path,
        name => name,
    };
    let parent = parent(path).replace('&', "&&");
    let name = name.replace('&', "&&");
    if !parent.is_empty() && parent != path { format!("{name} — {parent}") } else { name }
}

/// O caminho completo e sem `.` nem `..`; vazio se não havia nada.
pub fn normalize(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() { String::new() } else { absolute(path).to_string_lossy().into_owned() }
}

/// A lista sem repetidos (no Windows, maiúsculas não contam) nem o que `exists` nega, até o limite.
pub fn clean(paths: &[String], exists: impl Fn(&str) -> bool) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut cleaned = Vec::new();
    for path in paths.iter().map(|path| normalize(path)) {
        let key = file_key(&path);
        if path.is_empty() || seen.contains(&key) || !exists(&path) {
            continue;
        }
        seen.insert(key);
        cleaned.push(path);
        if cleaned.len() >= RECENT_ITEMS_LIMIT {
            break;
        }
    }
    cleaned
}

/// A lista com `added` no começo, na ordem dada, e sem mais nenhuma cópia do que entrou.
pub fn merged(current: &[String], added: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result: Vec<String> = Vec::new();
    for path in added.iter().map(|path| normalize(path)).filter(|path| !path.is_empty()) {
        if seen.insert(file_key(&path)) {
            result.push(path);
        }
    }
    for path in current.iter().map(|path| normalize(path)).filter(|path| !path.is_empty()) {
        if !seen.contains(&file_key(&path)) {
            result.push(path);
        }
    }
    result.truncate(RECENT_ITEMS_LIMIT);
    result
}

/// A lista sem o caminho.
pub fn without(current: &[String], path: &str) -> Vec<String> {
    let key = file_key(&normalize(path));
    let others = current.iter().map(|path| normalize(path));
    others.filter(|other| file_key(other) != key).collect()
}

/// Põe o que existe no começo da lista, como se tivesse acabado de ser aberto.
pub fn remember(settings: &mut Settings, kind: Kind, paths: &[String]) {
    let existing: Vec<String> = paths
        .iter()
        .map(|path| normalize(path))
        .filter(|path| !path.is_empty() && kind.exists(path))
        .take(RECENT_ITEMS_LIMIT)
        .collect();
    if existing.is_empty() {
        return;
    }
    let updated = merged(&settings.list(kind.key()), &existing);
    settings.set(kind.key(), updated);
}

fn item_id(kind: Kind, slot: usize) -> i32 {
    let index = KINDS.iter().position(|other| *other == kind).unwrap_or_default();
    FIRST_ID + (index * SLOTS + slot) as i32
}

/// Os três submenus de "Recentes", na ordem das listas.
fn submenus(app: &App) -> Option<Vec<Menu>> {
    let bar = app.ui.frame.get_menu_bar()?;
    let (_, file) = bar.find_item_and_menu(crate::menu::id_for("open_folder")?)?;
    let recent = file.get_menu_items().into_iter().find_map(|item| item.get_sub_menu())?;
    let menus: Vec<Menu> = recent.get_menu_items().into_iter().filter_map(|item| item.get_sub_menu()).collect();
    (menus.len() == KINDS.len()).then_some(menus)
}

/// Refaz os três submenus com o que está nas preferências.
pub fn refresh(app: &App) {
    let Some(menus) = submenus(app) else { return };
    let mut actions = vec![None; KINDS.len() * SLOTS];
    for (kind, menu) in KINDS.into_iter().zip(menus) {
        for item in menu.get_menu_items() {
            menu.delete_item(&item);
        }
        let paths = app.state.borrow().settings.list(kind.key());
        if paths.is_empty() {
            let placeholder = menu.append(item_id(kind, EMPTY_SLOT), &kind.empty(), "", ItemKind::Normal);
            if let Some(placeholder) = placeholder {
                placeholder.enable(false);
            }
            continue;
        }
        for (slot, path) in paths.into_iter().take(RECENT_ITEMS_LIMIT).enumerate() {
            menu.append(item_id(kind, slot), &entry_label(&path), "", ItemKind::Normal);
            actions[(item_id(kind, slot) - FIRST_ID) as usize] = Some(Action::Open(kind, path));
        }
        menu.append_separator();
        menu.append(item_id(kind, CLEAR_SLOT), &kind.clear(), "", ItemKind::Normal);
        actions[(item_id(kind, CLEAR_SLOT) - FIRST_ID) as usize] = Some(Action::Clear(kind));
    }
    ACTIONS.with(|slot| *slot.borrow_mut() = actions);
    if !PRUNED.with(|pruned| pruned.replace(true)) {
        prune_later(app);
    }
}

/// Tira das listas o que sumiu do disco. Consultar o disco pode demorar (uma pasta de rede
/// fora do ar), então não é na thread da tela; ela só tira o que a outra encontrou faltando.
fn prune_later(app: &App) {
    let lists: Vec<Vec<String>> = {
        let state = app.state.borrow();
        KINDS.iter().map(|kind| state.settings.list(kind.key())).collect()
    };
    let search = move || {
        let missing = |kind: Kind, list: &[String]| -> HashSet<String> {
            let gone = list.iter().map(|path| normalize(path)).filter(|path| !path.is_empty() && !kind.exists(path));
            gone.map(|path| file_key(&path)).collect()
        };
        KINDS.iter().zip(&lists).map(|(kind, list)| missing(*kind, list)).collect::<Vec<_>>()
    };
    app.in_background("recentes", search, |app, missing| {
        let mut changed = false;
        {
            let mut state = app.state.borrow_mut();
            for (kind, missing) in KINDS.iter().zip(missing) {
                let current = state.settings.list(kind.key());
                let cleaned = clean(&current, |path| !missing.contains(&file_key(path)));
                if cleaned != current {
                    state.settings.set(kind.key(), cleaned);
                    changed = true;
                }
            }
        }
        if changed {
            app.save_settings();
            refresh(app);
        }
    });
}

/// Põe o caminho no começo da lista, grava e atualiza o menu.
pub fn add(app: &App, kind: Kind, path: &str) {
    remember(&mut app.state.borrow_mut().settings, kind, &[path.to_owned()]);
    app.save_settings();
    refresh(app);
}

fn remove(app: &App, kind: Kind, path: &str) {
    {
        let mut state = app.state.borrow_mut();
        let updated = without(&state.settings.list(kind.key()), path);
        state.settings.set(kind.key(), updated);
    }
    app.save_settings();
    refresh(app);
}

fn clear(app: &App, kind: Kind) {
    app.state.borrow_mut().settings.set(kind.key(), Vec::<String>::new());
    app.save_settings();
    refresh(app);
    app.announce(kind.cleared(), Notice::Confirmations);
}

fn open(app: &Rc<App>, kind: Kind, path: String) {
    let available = (kind == Kind::Files && is_remote(&path)) || kind.exists(&path);
    if !available {
        remove(app, kind, &path);
        app.announce(tr("O item recente selecionado não está mais disponível."), Notice::Errors);
        return;
    }
    if kind == Kind::Folders {
        add(app, kind, &path);
        app.show_explorer(Some(path), true);
    } else {
        // Abrir já põe o item no começo da lista.
        app.open_paths(vec![path], OpenMode::Here);
    }
}

/// O clique num item dos submenus. `false` se o id não é daqui.
pub fn menu_selected(app: &Rc<App>, id: i32) -> bool {
    let index = usize::try_from(id - FIRST_ID).ok();
    let action = index.and_then(|index| ACTIONS.with(|actions| actions.borrow().get(index).cloned().flatten()));
    match action {
        Some(Action::Open(kind, path)) => open(app, kind, path),
        Some(Action::Clear(kind)) => clear(app, kind),
        None => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| (*path).to_owned()).collect()
    }

    #[test]
    fn labels_show_the_name_and_where_it_is() {
        assert_eq!(entry_label("/musica/rock/faixa.mp3"), "faixa.mp3 — /musica/rock");
        // A barra no fim não esconde o nome da pasta.
        assert_eq!(entry_label("/musica/rock/"), "rock — /musica");
        // O "&" não pode virar tecla de acesso do menu.
        assert_eq!(entry_label("/a & b/c & d.mp3"), "c && d.mp3 — /a && b");
        assert_eq!(entry_label("faixa.mp3"), "faixa.mp3");
    }

    #[cfg(windows)]
    #[test]
    fn windows_labels_use_the_drive_and_backslashes() {
        assert_eq!(entry_label(r"C:\Música\Rock\faixa.mp3"), r"faixa.mp3 — C:\Música\Rock");
        assert_eq!(entry_label(r"C:\Música\"), r"Música — C:\");
        assert_eq!(entry_label(r"C:\Música"), r"Música — C:\");
        assert_eq!(entry_label(r"C:\"), "C:");
        assert_eq!(parent(r"C:\faixa.mp3"), r"C:\");
        assert_eq!(parent(r"C:faixa.mp3"), "C:");
    }

    #[test]
    fn cleaning_drops_repeated_and_missing_paths_up_to_the_limit() {
        let missing = |path: &str| !path.ends_with("sumiu.mp3");
        let paths = list(&["/a/um.mp3", "/a/sumiu.mp3", "/a/dois.mp3", "/a/./um.mp3", "", "/a/b/../tres.mp3"]);
        let cleaned = clean(&paths, missing);
        let names: Vec<&str> = cleaned.iter().map(|path| basename(path)).collect();
        assert_eq!(names, ["um.mp3", "dois.mp3", "tres.mp3"]);
        let many: Vec<String> = (0..30).map(|number| format!("/a/{number}.mp3")).collect();
        assert_eq!(clean(&many, |_| true).len(), RECENT_ITEMS_LIMIT);
    }

    #[test]
    fn adding_moves_to_the_top_without_a_copy() {
        let current = list(&["/a/um.mp3", "/a/dois.mp3", "/a/tres.mp3"]);
        let result = merged(&current, &list(&["/a/tres.mp3"]));
        let names: Vec<&str> = result.iter().map(|path| basename(path)).collect();
        assert_eq!(names, ["tres.mp3", "um.mp3", "dois.mp3"]);
    }

    #[test]
    fn several_opened_files_keep_the_order_they_were_opened() {
        // Abrir três arquivos de uma vez: o primeiro fica em cima, como no Python.
        let current = list(&["/a/velho.mp3", "/a/dois.mp3"]);
        let result = merged(&current, &list(&["/a/um.mp3", "/a/dois.mp3", "/a/um.mp3"]));
        let names: Vec<&str> = result.iter().map(|path| basename(path)).collect();
        assert_eq!(names, ["um.mp3", "dois.mp3", "velho.mp3"]);
    }

    #[test]
    fn the_list_never_passes_the_limit() {
        let current: Vec<String> = (0..RECENT_ITEMS_LIMIT).map(|number| format!("/a/{number}.mp3")).collect();
        let result = merged(&current, &list(&["/b/novo.mp3"]));
        assert_eq!(result.len(), RECENT_ITEMS_LIMIT);
        assert_eq!(basename(&result[0]), "novo.mp3");
        assert_eq!(basename(&result[RECENT_ITEMS_LIMIT - 1]), format!("{}.mp3", RECENT_ITEMS_LIMIT - 2));
    }

    #[test]
    fn removing_matches_the_same_file_written_differently() {
        let current = list(&["/a/um.mp3", "/a/dois.mp3"]);
        let result = without(&current, "/a/x/../um.mp3");
        let names: Vec<&str> = result.iter().map(|path| basename(path)).collect();
        assert_eq!(names, ["dois.mp3"]);
    }

    #[test]
    fn ids_do_not_overlap_the_plugin_menu_or_each_other() {
        assert!(FIRST_ID >= 9500);
        let mut seen = HashSet::new();
        for kind in KINDS {
            for slot in 0..SLOTS {
                assert!(seen.insert(item_id(kind, slot)));
            }
        }
        assert_eq!(item_id(Kind::Playlists, EMPTY_SLOT), FIRST_ID + (KINDS.len() * SLOTS) as i32 - 1);
    }

    #[test]
    fn only_existing_files_are_remembered() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("faixa.mp3");
        std::fs::write(&real, b"x").unwrap();
        let mut settings = Settings::from_value(&serde_json::json!({}));
        let paths = vec![real.to_string_lossy().into_owned(), "http://exemplo.com/a.mp3".to_owned()];
        remember(&mut settings, Kind::Files, &paths);
        assert_eq!(settings.list("recent_media_files").len(), 1);
        // Uma pasta não é arquivo, e o contrário também.
        remember(&mut settings, Kind::Folders, &[real.to_string_lossy().into_owned()]);
        assert!(settings.list("recent_folders").is_empty());
        remember(&mut settings, Kind::Folders, &[folder.path().to_string_lossy().into_owned()]);
        assert_eq!(settings.list("recent_folders").len(), 1);
    }
}
