//! A janela «Personalizar teclado»: atalhos do player e atalhos globais, lado a lado.
//!
//! Como na versão em Python, nada vale até a pessoa apertar Salvar.

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::shortcuts::{Action, Problem, Scope, actions, normalize, normalize_overrides, problem};
use keytune_core::tr;
use serde_json::{Map, Value};
use wxdragon::event::WindowEventData;
use wxdragon::prelude::*;

use crate::app::{App, Notice, focused_row, select_row};
use crate::dialogs;
use crate::keys::Key;

/// Nome e atalho de cada ação de uma aba, na ordem do catálogo.
#[derive(Debug, Clone, PartialEq)]
struct Bindings {
    scope: Scope,
    shortcuts: Vec<(String, String)>,
}

impl Bindings {
    /// O que vale com as personalizações: o padrão, ou o que a pessoa escolheu (vazio é «sem atalho»).
    fn new(scope: Scope, overrides: &Map<String, Value>) -> Self {
        let shortcuts = actions(scope)
            .iter()
            .map(|action| {
                let chosen = overrides.get(&action.id).and_then(Value::as_str);
                (action.id.clone(), chosen.map_or_else(|| normalize(&action.default), normalize))
            })
            .collect();
        Self { scope, shortcuts }
    }

    fn get(&self, id: &str) -> &str {
        self.shortcuts.iter().find(|(name, _)| name == id).map_or("", |(_, shortcut)| shortcut)
    }

    fn set(&mut self, id: &str, shortcut: &str) {
        if let Some((_, current)) = self.shortcuts.iter_mut().find(|(name, _)| name == id) {
            *current = shortcut.to_owned();
        }
    }

    /// Os ids das ações que já usam o atalho, menos `exclude`.
    fn conflicts(&self, shortcut: &str, exclude: Option<&str>) -> Vec<String> {
        let shortcut = normalize(shortcut);
        if shortcut.is_empty() {
            return Vec::new();
        }
        let same = |(id, bound): &&(String, String)| *bound == shortcut && Some(id.as_str()) != exclude;
        self.shortcuts.iter().filter(same).map(|(id, _)| id.clone()).collect()
    }

    /// O que precisa ser gravado: só o que difere do padrão.
    fn overrides(&self) -> Map<String, Value> {
        let changed: Map<String, Value> = actions(self.scope)
            .iter()
            .filter(|action| self.get(&action.id) != normalize(&action.default))
            .map(|action| (action.id.clone(), Value::from(self.get(&action.id))))
            .collect();
        normalize_overrides(Some(&Value::Object(changed)), self.scope)
    }

    fn reset(&mut self) {
        *self = Self::new(self.scope, &Map::new());
    }
}

/// Quem já usa o atalho, nas duas abas.
///
/// Um atalho global é do KeyTune em qualquer programa, então a mesma combinação numa ação do
/// player nunca chegaria a ela.
fn owners(
    local: &Bindings,
    global: &Bindings,
    scope: Scope,
    shortcut: &str,
    exclude: Option<&str>,
) -> Vec<(Scope, String)> {
    let (here, other) = if scope == Scope::Global { (global, local) } else { (local, global) };
    let mut found: Vec<(Scope, String)> =
        here.conflicts(shortcut, exclude).into_iter().map(|id| (here.scope, id)).collect();
    found.extend(other.conflicts(shortcut, None).into_iter().map(|id| (other.scope, id)));
    found
}

/// O modificadores e a tecla do atalho: `"Ctrl++"` é Ctrl e a tecla `+`.
fn split(shortcut: &str) -> (Vec<&str>, &str) {
    match shortcut.strip_suffix('+') {
        Some(rest) => (rest.trim_end_matches('+').split('+').filter(|name| !name.is_empty()).collect(), "+"),
        None => match shortcut.rsplit_once('+') {
            Some((modifiers, key)) => (modifiers.split('+').collect(), key),
            None => (Vec::new(), shortcut),
        },
    }
}

fn key_name(key: &str) -> String {
    match key {
        "Space" => tr("Espaço"),
        "Left" => tr("Seta esquerda"),
        "Right" => tr("Seta direita"),
        "Up" => tr("Seta acima"),
        "Down" => tr("Seta abaixo"),
        "PageUp" => tr("Page Up"),
        "PageDown" => tr("Page Down"),
        "Back" => tr("Backspace"),
        "Escape" => tr("Esc"),
        other => other.to_owned(),
    }
}

/// O atalho como é lido e mostrado; vazio para «nenhum».
fn format_shortcut(shortcut: &str) -> String {
    let normalized = normalize(shortcut);
    if normalized.is_empty() {
        return String::new();
    }
    let (modifiers, key) = split(&normalized);
    let mut parts: Vec<String> = modifiers.into_iter().map(str::to_owned).collect();
    parts.push(key_name(key));
    parts.join("+")
}

fn shown(shortcut: &str) -> String {
    let text = format_shortcut(shortcut);
    if text.is_empty() { tr("Nenhum") } else { text }
}

fn category_label(category: &str) -> String {
    match category {
        "playback" => tr("Reprodução"),
        "navigation" => tr("Navegação na mídia"),
        "announce" => tr("Anúncios"),
        "files" => tr("Arquivos e playlists"),
        "view" => tr("Exibir e ferramentas"),
        "library" => tr("Biblioteca"),
        "window" => tr("Janela"),
        other => other.to_owned(),
    }
}

/// Se todas as palavras da busca estão no nome, na categoria ou no atalho da ação.
fn matches(action: &Action, shortcut: &str, query: &str) -> bool {
    let haystack = format!("{} {} {}", tr(&action.label), category_label(&action.category), format_shortcut(shortcut));
    let haystack = haystack.to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| haystack.contains(word))
}

/// O Alt+letra de um menu da barra, a partir do título com `&`.
fn menu_shortcut(title: &str) -> Option<String> {
    let title = title.replace("&&", "");
    let (_, after) = title.split_once('&')?;
    let letter = after.chars().next()?;
    Some(normalize(&format!("Alt+{letter}"))).filter(|shortcut| !shortcut.is_empty())
}

/// Os Alt+letra dos menus: abrem o menu, então não podem virar atalho.
fn menu_shortcuts() -> Vec<String> {
    crate::menu::titles().iter().filter_map(|title| menu_shortcut(title)).collect()
}

pub(super) fn problem_text(problem: Problem, shortcut: &str) -> String {
    let shortcut = format_shortcut(shortcut);
    match problem {
        Problem::Unknown => tr("Esta combinação de teclas não é reconhecida."),
        Problem::Reserved => tr!("{shortcut} é reservado para navegar e editar texto.", shortcut = shortcut),
        Problem::System => tr!("{shortcut} é usado pelo Windows.", shortcut = shortcut),
        Problem::GlobalNeedsModifier => tr(
            "Um atalho global precisa de Ctrl, Alt ou Windows, senão a tecla deixaria de funcionar nos outros programas.",
        ),
        Problem::WindowsKeyIsGlobalOnly => tr("A tecla Windows só pode ser usada em atalhos globais."),
    }
}

/// Por que o atalho capturado não serve, ou `None` se servir.
fn capture_problem(shortcut: &str, scope: Scope, menus: &[String]) -> Option<String> {
    if shortcut.is_empty() {
        return Some(tr("Pressione uma combinação de teclas."));
    }
    if menus.iter().any(|menu| menu == shortcut) {
        return Some(tr!("{shortcut} abre um menu do KeyTune.", shortcut = format_shortcut(shortcut)));
    }
    problem(shortcut, scope).map(|problem| problem_text(problem, shortcut))
}

/// Teclas que sozinhas só preparam a combinação.
fn is_modifier(code: i32) -> bool {
    [
        WXK_SHIFT,
        WXK_CONTROL,
        WXK_ALT,
        WXK_WINDOWS_LEFT,
        WXK_WINDOWS_RIGHT,
        WXK_WINDOWS_MENU,
        WXK_CAPITAL,
        WXK_NUMLOCK,
        WXK_SCROLL,
    ]
    .contains(&code)
}

/// O texto de uma ação que mudou de atalho.
fn changed_text(action: &str, shortcut: &str) -> String {
    if shortcut.is_empty() {
        tr!("{action}: sem atalho", action = action)
    } else {
        tr!("{action}: {shortcut}", action = action, shortcut = format_shortcut(shortcut))
    }
}

/// A janela que espera a pessoa apertar o atalho novo. `None` se ela desistir.
fn capture(
    app: &Rc<App>,
    parent: &Dialog,
    action: &str,
    current: &str,
    scope: Scope,
    menus: &[String],
) -> Option<String> {
    let dialog = dialogs::new_dialog(parent, &tr("Alterar atalho"), 480, 260);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let label = tr!("Pressione o novo atalho para «{action}»:", action = action);
    let caption = StaticText::builder(&dialog).with_label(&label).build();
    // Sem somente leitura: no Windows um campo de uma linha assim sai da ordem do Tab.
    // A digitação é barrada em `on_char`.
    let field = TextCtrl::builder(&dialog).with_value(&shown(current)).build();
    let help = tr("Tab sai do campo, Enter confirma e Esc cancela.");
    field.set_accessibility_label(&tr("Novo atalho"));
    field.set_accessibility_description(&help);
    let status = StaticText::builder(&dialog).with_label("").build();
    let flags = SizerFlag::All | SizerFlag::Expand;
    sizer.add(&caption, 0, flags, 8);
    sizer.add(&field, 0, flags, 8);
    sizer.add(&status, 0, flags, 8);
    let confirm = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&Confirmar")).build();
    let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("Ca&ncelar")).build();
    confirm.set_default();
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add_stretch_spacer(1);
    row.add(&confirm, 0, SizerFlag::Left, 8);
    row.add(&cancel, 0, SizerFlag::Left, 8);
    sizer.add_sizer(&row, 0, flags, 8);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);

    let chosen = Rc::new(RefCell::new(normalize(current)));
    let menus: Rc<Vec<String>> = Rc::new(menus.to_vec());
    // Mostra o que está certo ou errado com o atalho; `speak` também fala.
    let refresh = {
        let (chosen, menus, app) = (chosen.clone(), menus.clone(), app.clone());
        Rc::new(move |speak: bool| {
            let shortcut = chosen.borrow().clone();
            let problem = capture_problem(&shortcut, scope, &menus);
            let text = problem
                .clone()
                .unwrap_or_else(|| tr!("{shortcut}. Enter confirma.", shortcut = format_shortcut(&shortcut)));
            confirm.enable(problem.is_none());
            status.set_label(&text);
            status.wrap(420);
            dialog.layout();
            if speak {
                app.announce(text, Notice::Answer);
            }
        })
    };
    refresh(false);
    let accept = {
        let (chosen, menus, app) = (chosen.clone(), menus.clone(), app.clone());
        move || match capture_problem(&chosen.borrow(), scope, &menus) {
            Some(problem) => app.announce(problem, Notice::Answer),
            None => dialog.end_modal(ID_OK),
        }
    };
    let accepted = accept.clone();
    confirm.on_click(move |_| accepted());
    cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));
    field.on_char(|event| {
        // O campo mostra o atalho capturado; nada é digitado nele.
        if Key::from_event(&event).is_some_and(|key| key.code == WXK_TAB) {
            event.skip(true);
        }
    });
    let (found, show, app) = (chosen.clone(), refresh.clone(), app.clone());
    dialog.on_char_hook(move |event| {
        let Some(key) = Key::from_event(&event).filter(|_| field.has_focus()) else { return event.skip(true) };
        // Tab nunca é atalho, com qualquer modificador: quem sai do campo ainda soltando o Ctrl
        // ou o Alt da combinação que acabou de capturar não pode trocá-la por «Ctrl+Tab».
        if key.code == WXK_TAB || is_modifier(key.code) {
            return event.skip(true);
        }
        let windows = matches!(&event, WindowEventData::Keyboard(keyboard) if keyboard.meta_down());
        if key.is_plain() && !windows {
            match key.code {
                WXK_ESCAPE => return event.skip(true),
                WXK_RETURN | WXK_NUMPAD_ENTER => return accept(),
                _ => {}
            }
        }
        let Some(mut shortcut) = key.shortcut() else {
            // Teclado numérico, mídia, acentos: não servem, e a pessoa precisa saber.
            return app.announce(tr("Esta tecla não pode ser usada em atalhos."), Notice::Answer);
        };
        if windows && scope == Scope::Global {
            shortcut = normalize(&format!("Win+{shortcut}"));
        }
        field.change_value(&format_shortcut(&shortcut));
        field.select_all();
        found.replace(shortcut);
        show(true);
    });
    field.set_focus();
    dialog.centre();
    let confirmed = dialog.show_modal() == ID_OK;
    dialog.destroy();
    let shortcut = chosen.take();
    (confirmed && !shortcut.is_empty()).then_some(shortcut)
}

/// A lista de ações de uma aba, com o filtro que fica acima dela.
struct Page {
    scope: Scope,
    filter: TextCtrl,
    list: ListCtrl,
    bindings: RefCell<Bindings>,
    /// Os ids das linhas que a lista mostra agora.
    visible: RefCell<Vec<String>>,
}

impl Page {
    fn selected(&self) -> Option<String> {
        let row = usize::try_from(self.list.get_first_selected_item()).ok().or_else(|| focused_row(&self.list))?;
        self.visible.borrow().get(row).cloned()
    }

    /// Mostra de novo as ações que passam pelo filtro, mantendo a escolhida (ou a de `select`).
    fn refresh(&self, select: Option<String>) {
        let select = select.or_else(|| self.selected());
        let query = self.filter.get_value();
        self.list.delete_all_items();
        let mut visible = Vec::new();
        {
            let bindings = self.bindings.borrow();
            for action in actions(self.scope) {
                let shortcut = bindings.get(&action.id);
                if !matches(action, shortcut, &query) {
                    continue;
                }
                let row = visible.len() as i64;
                self.list.insert_item(row, &tr(&action.label), None);
                self.list.set_item_text_by_column(row, 1, &shown(shortcut));
                self.list.set_item_text_by_column(row, 2, &category_label(&action.category));
                visible.push(action.id.clone());
            }
        }
        let row = select.and_then(|id| visible.iter().position(|known| *known == id)).unwrap_or(0);
        let has_rows = !visible.is_empty();
        self.visible.replace(visible);
        if has_rows {
            select_row(&self.list, row);
        }
    }
}

/// Tudo o que a janela precisa para reagir aos botões.
struct Customizer {
    app: Rc<App>,
    dialog: Dialog,
    notebook: Notebook,
    local: Page,
    global: Page,
    menus: Vec<String>,
}

impl Customizer {
    fn current(&self) -> &Page {
        if self.notebook.selection() == 1 { &self.global } else { &self.local }
    }

    fn page(&self, scope: Scope) -> &Page {
        if scope == Scope::Global { &self.global } else { &self.local }
    }

    fn say(&self, text: String) {
        self.app.announce(text, Notice::Answer);
    }

    /// A aba atual e a ação escolhida nela.
    fn selected(&self) -> Option<(&Page, &'static Action)> {
        let page = self.current();
        let action = page.selected().and_then(|id| actions(page.scope).iter().find(|action| action.id == id));
        if action.is_none() {
            self.say(tr("Nenhuma ação selecionada."));
        }
        action.map(|action| (page, action))
    }

    fn owners(&self, scope: Scope, shortcut: &str, exclude: Option<&str>) -> Vec<(Scope, String)> {
        owners(&self.local.bindings.borrow(), &self.global.bindings.borrow(), scope, shortcut, exclude)
    }

    /// Os nomes de quem usa o atalho; os da outra aba dizem de qual são.
    fn owner_labels(&self, scope: Scope, owners: &[(Scope, String)]) -> String {
        let labels: Vec<String> = owners
            .iter()
            .filter_map(|(owner, id)| {
                let label = tr(&actions(*owner).iter().find(|action| action.id == *id)?.label);
                Some(match (*owner == scope, *owner) {
                    (true, _) => label,
                    (false, Scope::Global) => tr!("{action} (atalho global)", action = label),
                    (false, Scope::Local) => tr!("{action} (atalho do player)", action = label),
                })
            })
            .collect();
        labels.join(", ")
    }

    /// Deixa sem atalho quem o tinha, e mostra de novo a outra aba, se mudou.
    fn release(&self, scope: Scope, owners: &[(Scope, String)]) {
        for (owner, id) in owners {
            self.page(*owner).bindings.borrow_mut().set(id, "");
        }
        for owner in [Scope::Local, Scope::Global] {
            if owner != scope && owners.iter().any(|(known, _)| *known == owner) {
                self.page(owner).refresh(None);
            }
        }
    }

    fn assign(&self, page: &Page, action: &Action, shortcut: &str) {
        page.bindings.borrow_mut().set(&action.id, shortcut);
        page.refresh(Some(action.id.clone()));
        page.list.set_focus();
    }

    fn change(&self) {
        let Some((page, action)) = self.selected() else { return };
        let name = tr(&action.label);
        let current = page.bindings.borrow().get(&action.id).to_owned();
        let Some(shortcut) = capture(&self.app, &self.dialog, &name, &current, page.scope, &self.menus) else {
            return page.list.set_focus();
        };
        if shortcut == current {
            return page.list.set_focus();
        }
        let conflicts = self.owners(page.scope, &shortcut, Some(&action.id));
        if !conflicts.is_empty() {
            let question = tr!(
                "{shortcut} já é usado por «{other}». Passar o atalho para «{action}» e deixar «{other}» sem atalho?",
                shortcut = format_shortcut(&shortcut),
                other = self.owner_labels(page.scope, &conflicts),
                action = name
            );
            if !dialogs::confirm_no_default(&self.dialog, &tr("Atalho em uso"), &question) {
                return page.list.set_focus();
            }
            self.release(page.scope, &conflicts);
        }
        self.assign(page, action, &shortcut);
        self.say(changed_text(&name, &shortcut));
    }

    fn remove(&self) {
        let Some((page, action)) = self.selected() else { return };
        self.assign(page, action, "");
        self.say(changed_text(&tr(&action.label), ""));
    }

    fn restore(&self) {
        let Some((page, action)) = self.selected() else { return };
        let default = normalize(&action.default);
        let conflicts = self.owners(page.scope, &default, Some(&action.id));
        self.release(page.scope, &conflicts);
        self.assign(page, action, &default);
        let shortcut = if default.is_empty() { tr("sem atalho") } else { format_shortcut(&default) };
        let mut text = tr!("{action}: {shortcut}", action = tr(&action.label), shortcut = shortcut);
        if !conflicts.is_empty() {
            text += &format!(". {}", tr!("Removido de: {others}", others = self.owner_labels(page.scope, &conflicts)));
        }
        self.say(text);
    }

    fn restore_all(&self) {
        let page = self.current();
        let question = tr("Voltar todos os atalhos desta aba ao padrão?");
        if !dialogs::confirm_no_default(&self.dialog, &tr("Restaurar todos"), &question) {
            return;
        }
        page.bindings.borrow_mut().reset();
        // Um padrão desta aba que a outra pegou volta a ser só desta.
        let defaults: Vec<String> =
            page.bindings.borrow().shortcuts.iter().map(|(_, shortcut)| shortcut.clone()).collect();
        let mut taken: Vec<(Scope, String)> = Vec::new();
        for shortcut in defaults.iter().filter(|shortcut| !shortcut.is_empty()) {
            let found = self.owners(page.scope, shortcut, None);
            taken.extend(found.into_iter().filter(|(owner, _)| *owner != page.scope));
        }
        taken.dedup();
        self.release(page.scope, &taken);
        page.refresh(None);
        let mut text = tr("Atalhos restaurados ao padrão.");
        if !taken.is_empty() {
            text += &format!(" {}", tr!("Removido de: {others}", others = self.owner_labels(page.scope, &taken)));
        }
        self.say(text);
    }
}

/// Uma aba: o filtro, a lista e o que acontece com as teclas dela.
fn build_page(
    notebook: &Notebook,
    scope: Scope,
    overrides: &Map<String, Value>,
    extra: impl FnOnce(&Panel, &BoxSizer),
) -> (Panel, Page) {
    let panel = Panel::builder(notebook).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    extra(&panel, &sizer);
    let (filter_label, list_label) = match scope {
        Scope::Local => (tr("&Filtrar ações:"), tr("Atalhos do player:")),
        Scope::Global => (tr("Filtrar ações glo&bais:"), tr("Atalhos globais:")),
    };
    let edge = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand;
    // O rótulo vem logo antes do campo: é dele que o Windows tira o nome e a letra de acesso.
    let caption = StaticText::builder(&panel).with_label(&filter_label).build();
    let filter = TextCtrl::builder(&panel).build();
    filter.set_accessibility_label(filter_label.replace('&', "").trim_end_matches(':'));
    filter.set_accessibility_description(&tr("Procura pelo nome da ação, pela categoria ou pelo atalho."));
    sizer.add(&caption, 0, edge, 10);
    sizer.add(&filter, 0, SizerFlag::All | SizerFlag::Expand, 10);
    let list_caption = StaticText::builder(&panel).with_label(&list_label).build();
    let list = ListCtrl::builder(&panel).with_style(ListCtrlStyle::Report | ListCtrlStyle::SingleSel).build();
    list.set_accessibility_label(list_label.trim_end_matches(':'));
    list.insert_column(0, &tr("Ação"), ListColumnFormat::Left, 300);
    list.insert_column(1, &tr("Atalho"), ListColumnFormat::Left, 170);
    list.insert_column(2, &tr("Categoria"), ListColumnFormat::Left, 170);
    sizer.add(&list_caption, 0, edge, 10);
    sizer.add(&list, 1, SizerFlag::All | SizerFlag::Expand, 10);
    panel.set_sizer(sizer, true);
    let page = Page {
        scope,
        filter,
        list,
        bindings: RefCell::new(Bindings::new(scope, overrides)),
        visible: RefCell::new(Vec::new()),
    };
    page.refresh(None);
    (panel, page)
}

/// O que a pessoa escolheu ao salvar.
struct Saved {
    local: Map<String, Value>,
    global: Map<String, Value>,
    enabled: bool,
}

impl App {
    /// «Personalizar teclado»: o que muda só vale ao salvar.
    pub fn customize_keyboard(self: &Rc<Self>) {
        let (local, global, enabled) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            (
                settings.object("custom_shortcuts"),
                settings.object("global_hotkeys"),
                settings.bool("global_hotkeys_enabled"),
            )
        };
        let available = cfg!(windows);
        let dialog = dialogs::new_dialog(&self.ui.frame, &tr("Personalizar teclado"), 720, 560);
        dialog.set_min_size(Size::new(560, 420));
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let notebook = Notebook::builder(&dialog).build();
        notebook.set_accessibility_label(&tr("Tipos de atalho"));
        let (local_panel, local_page) = build_page(&notebook, Scope::Local, &local, |_, _| {});
        notebook.add_page(&local_panel, &tr("Atalhos do player"), true, None);
        let checkbox: Rc<RefCell<Option<CheckBox>>> = Rc::default();
        let slot = checkbox.clone();
        let (global_panel, global_page) = build_page(&notebook, Scope::Global, &global, |panel, sizer| {
            let label = tr("Ativar atalhos &globais");
            let control = CheckBox::builder(panel).with_label(&label).build();
            let help = if available {
                tr("Funcionam mesmo com o KeyTune minimizado, na bandeja ou com outro programa em foco.")
            } else {
                tr("Disponível apenas no Windows.")
            };
            control.set_accessibility_label(&label.replace('&', ""));
            control.set_accessibility_description(&help);
            control.set_value(enabled && available);
            control.enable(available);
            sizer.add(&control, 0, SizerFlag::All, 10);
            slot.replace(Some(control));
        });
        notebook.add_page(&global_panel, &tr("Atalhos globais"), false, None);
        sizer.add(&notebook, 1, SizerFlag::All | SizerFlag::Expand, 10);

        let row = BoxSizer::builder(Orientation::Horizontal).build();
        let buttons = [
            ("&Alterar atalho...", "Enter na lista faz o mesmo."),
            ("&Remover atalho", "Delete na lista faz o mesmo."),
            ("Restaurar &padrão", ""),
            ("Restaurar t&odos", "Volta todos os atalhos da aba atual ao padrão."),
        ]
        .map(|(label, help)| {
            let button = Button::builder(&dialog).with_label(&tr(label)).build();
            if !help.is_empty() {
                button.set_accessibility_description(&tr(help));
            }
            row.add(&button, 0, SizerFlag::Right, 6);
            button
        });
        sizer.add_sizer(&row, 0, SizerFlag::Left | SizerFlag::Right, 10);
        dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Salvar")), (ID_CANCEL, &tr("&Cancelar"))]);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);

        let customizer = Rc::new(Customizer {
            app: self.clone(),
            dialog,
            notebook,
            local: local_page,
            global: global_page,
            menus: menu_shortcuts(),
        });
        let [change, remove, restore, restore_all] = buttons;
        let on = |button: Button, run: fn(&Customizer)| {
            let customizer = customizer.clone();
            button.on_click(move |_| run(&customizer));
        };
        on(change, Customizer::change);
        on(remove, Customizer::remove);
        on(restore, Customizer::restore);
        on(restore_all, Customizer::restore_all);
        for page in [&customizer.local, &customizer.global] {
            let (filtering, scope) = (customizer.clone(), page.scope);
            page.filter.on_text_updated(move |_| filtering.page(scope).refresh(None));
            let activating = customizer.clone();
            page.list.on_item_activated(move |_| activating.change());
        }
        let keys = customizer.clone();
        customizer.dialog.on_char_hook(move |event| {
            let key = Key::from_event(&event).filter(|key| key.is_plain());
            let on_list = keys.local.list.has_focus() || keys.global.list.has_focus();
            match key.map(|key| key.code) {
                Some(WXK_DELETE | WXK_BACK) if on_list => keys.remove(),
                Some(WXK_RETURN | WXK_NUMPAD_ENTER) if on_list => keys.change(),
                _ => event.skip(true),
            }
        });
        customizer.notebook.set_focus();
        customizer.dialog.centre();
        let saved = customizer.dialog.show_modal() == ID_OK;
        let result = saved.then(|| Saved {
            local: customizer.local.bindings.borrow().overrides(),
            global: customizer.global.bindings.borrow().overrides(),
            enabled: checkbox.borrow().is_some_and(|control| control.get_value()),
        });
        customizer.dialog.destroy();
        if let Some(saved) = result {
            self.save_shortcuts(saved);
        }
    }

    /// Grava o que a janela devolveu e põe os atalhos para valer.
    fn save_shortcuts(self: &Rc<Self>, saved: Saved) {
        self.set_setting("custom_shortcuts", Value::Object(saved.local));
        self.set_setting("global_hotkeys", Value::Object(saved.global));
        self.set_setting("global_hotkeys_enabled", saved.enabled);
        self.rebuild_menu();
        let failed = self.apply_global_hotkeys();
        if failed.is_empty() {
            self.announce(tr("Atalhos salvos."), Notice::Confirmations);
        } else {
            let shortcuts: Vec<String> = failed.iter().map(|shortcut| format_shortcut(shortcut)).collect();
            let text = tr!(
                "Atalhos salvos. Não foi possível registrar {shortcuts}: já estão em uso por outro programa.",
                shortcuts = shortcuts.join(", ")
            );
            self.announce(text, Notice::Errors);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn custom(pairs: &[(&str, &str)]) -> Map<String, Value> {
        pairs.iter().map(|(id, shortcut)| ((*id).to_owned(), Value::from(*shortcut))).collect()
    }

    fn first_id(scope: Scope) -> String {
        actions(scope).iter().find(|action| !action.default.is_empty()).expect("há uma ação com atalho").id.clone()
    }

    #[test]
    fn what_differs_from_the_default_is_what_is_saved() {
        let id = first_id(Scope::Local);
        let mut bindings = Bindings::new(Scope::Local, &Map::new());
        assert!(bindings.overrides().is_empty());
        let default = bindings.get(&id).to_owned();
        bindings.set(&id, "");
        assert_eq!(bindings.overrides().get(&id), Some(&json!("")));
        bindings.set(&id, "Ctrl+Alt+Shift+F9");
        assert_eq!(bindings.overrides().get(&id), Some(&json!("Ctrl+Alt+Shift+F9")));
        bindings.set(&id, &default);
        assert!(bindings.overrides().is_empty());
        bindings.set(&id, "Ctrl+Alt+Shift+F9");
        bindings.reset();
        assert_eq!(bindings.get(&id), default);
    }

    #[test]
    fn saved_customizations_come_back_as_they_were() {
        let id = first_id(Scope::Local);
        let saved = custom(&[(&id, "ctrl+alt+shift+f9")]);
        let bindings = Bindings::new(Scope::Local, &saved);
        assert_eq!(bindings.get(&id), "Ctrl+Alt+Shift+F9");
        assert_eq!(Bindings::new(Scope::Local, &bindings.overrides()), bindings);
    }

    #[test]
    fn a_shortcut_in_use_is_found_in_both_tabs() {
        let (local, global) = (Bindings::new(Scope::Local, &Map::new()), Bindings::new(Scope::Global, &Map::new()));
        let global_id = first_id(Scope::Global);
        let shortcut = global.get(&global_id).to_owned();
        let found = owners(&local, &global, Scope::Local, &shortcut, None);
        assert!(found.contains(&(Scope::Global, global_id.clone())));
        // A própria ação não conta contra si mesma, mas a outra aba conta.
        let own = owners(&local, &global, Scope::Global, &shortcut, Some(&global_id));
        assert!(own.iter().all(|(owner, id)| *owner != Scope::Global || *id != global_id));
        assert!(owners(&local, &global, Scope::Local, "", None).is_empty());
        assert!(local.conflicts("Ctrl+Alt+Shift+F12", None).is_empty());
    }

    #[test]
    fn shortcuts_are_shown_with_readable_key_names() {
        assert_eq!(format_shortcut("Space"), "Espaço");
        assert_eq!(format_shortcut("ctrl+left"), "Ctrl+Seta esquerda");
        assert_eq!(format_shortcut("Ctrl+PageDown"), "Ctrl+Page Down");
        assert_eq!(format_shortcut("Ctrl++"), "Ctrl++");
        assert_eq!(format_shortcut("Ctrl+Shift+P"), "Ctrl+Shift+P");
        assert_eq!(format_shortcut("bobagem+"), "");
        assert_eq!(shown(""), "Nenhum");
    }

    #[test]
    fn the_filter_looks_at_name_category_and_shortcut() {
        let action = actions(Scope::Local).iter().find(|action| action.id == "play_pause").expect("existe");
        assert!(matches(action, "Space", ""));
        assert!(matches(action, "Space", "pausar"));
        assert!(matches(action, "Space", "REPRODUÇÃO espaço"));
        assert!(!matches(action, "Space", "pausar volume"));
        assert!(matches(action, "", "   "));
    }

    #[test]
    fn menu_letters_cannot_become_shortcuts() {
        assert_eq!(menu_shortcut("&Arquivo").as_deref(), Some("Alt+A"));
        assert_eq!(menu_shortcut("A&bas").as_deref(), Some("Alt+B"));
        assert_eq!(menu_shortcut("Sem letra"), None);
        assert_eq!(menu_shortcut("Dois && três"), None, "o && é um & de verdade, sem letra de acesso");
        let menus = vec!["Alt+A".to_owned()];
        assert!(capture_problem("Alt+A", Scope::Local, &menus).is_some_and(|text| text.contains("menu")));
        assert!(capture_problem("Alt+B", Scope::Local, &menus).is_none());
    }

    #[test]
    fn the_captured_shortcut_must_be_usable() {
        assert!(capture_problem("", Scope::Local, &[]).is_some());
        assert!(capture_problem("Ctrl+Shift+F9", Scope::Local, &[]).is_none());
        assert!(capture_problem("F9", Scope::Global, &[]).is_none(), "tecla de função vale sozinha");
        assert!(capture_problem("P", Scope::Global, &[]).is_some(), "global precisa de Ctrl, Alt ou Windows");
        assert!(capture_problem("Win+P", Scope::Local, &[]).is_some());
        assert!(capture_problem("Win+Shift+P", Scope::Global, &[]).is_none());
        assert!(capture_problem("Alt+F4", Scope::Local, &[]).is_some_and(|text| text.contains("Windows")));
    }

    #[test]
    fn every_category_has_a_name() {
        for scope in [Scope::Local, Scope::Global] {
            for action in actions(scope) {
                assert_ne!(category_label(&action.category), action.category, "{}", action.id);
            }
        }
    }

    #[test]
    fn modifiers_alone_wait_for_the_key() {
        assert!(is_modifier(WXK_CONTROL) && is_modifier(WXK_SHIFT) && is_modifier(WXK_WINDOWS_LEFT));
        assert!(!is_modifier(i32::from(b'A')));
    }

    #[test]
    fn spoken_changes_say_what_happened() {
        assert_eq!(changed_text("Parar", ""), "Parar: sem atalho");
        assert_eq!(changed_text("Parar", "Ctrl+."), "Parar: Ctrl+.");
    }
}
