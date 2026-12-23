//! A personalização do teclado e os atalhos globais.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::shortcuts::{Action, Keymap, Problem, Scope, actions, normalize_overrides, problem};
use keytune_core::tr;
use serde_json::{Map, Value};
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs::{self, ListAnswer};
use crate::keys::Key;

fn problem_text(problem: Problem, shortcut: &str) -> String {
    match problem {
        Problem::Unknown => tr("Esta tecla não pode ser usada em atalhos."),
        Problem::Reserved => tr!("{shortcut} é reservado para navegar e editar texto.", shortcut = shortcut),
        Problem::System => tr!("{shortcut} é usado pelo Windows.", shortcut = shortcut),
        Problem::GlobalNeedsModifier => tr(
            "Um atalho global precisa de Ctrl, Alt ou Windows, senão a tecla deixaria de funcionar nos outros programas.",
        ),
        Problem::WindowsKeyIsGlobalOnly => tr("A tecla Windows só pode ser usada em atalhos globais."),
    }
}

fn shown(shortcut: &str) -> String {
    if shortcut.is_empty() { tr("Nenhum") } else { shortcut.to_owned() }
}

impl App {
    /// Espera a pessoa apertar o atalho novo. `None` se ela desistir.
    fn capture_shortcut(self: &Rc<Self>, action: &str, current: &str, scope: Scope) -> Option<String> {
        let dialog = dialogs::new_dialog(&self.ui.frame, &tr("Alterar atalho"), 480, 200);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let label = tr!("Pressione o novo atalho para «{action}»:", action = action);
        let caption = StaticText::builder(&dialog).with_label(&label).build();
        let field = TextCtrl::builder(&dialog).with_value(&shown(current)).with_style(TextCtrlStyle::ReadOnly).build();
        let help = tr("Tab sai do campo, Enter confirma e Esc cancela.");
        field.set_accessibility_description(&help);
        let hint = StaticText::builder(&dialog).with_label(&help).build();
        let flags = SizerFlag::All | SizerFlag::Expand;
        sizer.add(&caption, 0, flags, 8);
        sizer.add(&field, 0, flags, 8);
        sizer.add(&hint, 0, flags, 8);
        dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Confirmar")), (ID_CANCEL, &tr("Ca&ncelar"))]);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);
        let chosen = Rc::new(RefCell::new(None::<String>));
        let (app, found) = (self.clone(), chosen.clone());
        dialog.on_char_hook(move |event| {
            let Some(key) = Key::from_event(&event).filter(|_| field.has_focus()) else { return event.skip(true) };
            if key.is_plain() && matches!(key.code, WXK_TAB | WXK_ESCAPE | WXK_RETURN | WXK_NUMPAD_ENTER) {
                if key.code == WXK_RETURN || key.code == WXK_NUMPAD_ENTER {
                    dialog.end_modal(ID_OK);
                } else {
                    event.skip(true);
                }
                return;
            }
            let Some(shortcut) = key.shortcut() else { return event.skip(true) };
            let text = match problem(&shortcut, scope) {
                Some(problem) => {
                    found.replace(None);
                    problem_text(problem, &shortcut)
                }
                None => {
                    field.set_value(&shortcut);
                    let text = tr!("{shortcut}. Enter confirma.", shortcut = shortcut);
                    found.replace(Some(shortcut));
                    text
                }
            };
            app.announce(text, Notice::Answer);
        });
        field.set_focus();
        dialog.centre();
        let confirmed = dialog.show_modal() == ID_OK;
        dialog.destroy();
        chosen.take().filter(|_| confirmed)
    }

    pub fn customize_keyboard(self: &Rc<Self>) {
        let names = [tr("Atalhos do player"), tr("Atalhos globais")];
        let title = tr("Personalizar teclado");
        match dialogs::choose(&self.ui.frame, &title, &tr("Tipos de atalho"), &names, 0) {
            Some(0) => self.customize(Scope::Local, "custom_shortcuts", &names[0]),
            Some(_) => {
                let enabled = self.state.borrow().settings.bool("global_hotkeys_enabled");
                let question = tr("Ativar atalhos &globais").replace('&', "");
                let wanted = enabled || dialogs::confirm(&self.ui.frame, &names[1], &format!("{question}?"));
                self.set_setting("global_hotkeys_enabled", wanted);
                self.customize(Scope::Global, "global_hotkeys", &names[1]);
            }
            None => {}
        }
    }

    fn customize(self: &Rc<Self>, scope: Scope, key: &str, title: &str) {
        let mut overrides = self.state.borrow().settings.object(key);
        let mut selected = 0;
        let catalog: Vec<&Action> = actions(scope).iter().collect();
        loop {
            let keymap = Keymap::new(scope, &overrides);
            let rows: Vec<String> = catalog
                .iter()
                .map(|action| format!("{}: {}", tr(&action.label), shown(keymap.shortcut(&action.id))))
                .collect();
            let buttons = ["&Remover atalho", "Restaurar &padrão", "Restaurar t&odos"].map(tr);
            let label = if scope == Scope::Local { "Atalhos do player:" } else { "Atalhos globais:" };
            let answer = dialogs::list(&self.ui.frame, title, &tr(label), &rows, selected, &buttons);
            let (index, change) = match answer {
                ListAnswer::Chosen(index) => {
                    let action = catalog[index];
                    let current = keymap.shortcut(&action.id).to_owned();
                    selected = index;
                    let Some(shortcut) = self.capture_shortcut(&tr(&action.label), &current, scope) else { continue };
                    (index, Some(shortcut))
                }
                ListAnswer::Action(0, Some(index)) => (index, Some(String::new())),
                ListAnswer::Action(1, Some(index)) => (index, None),
                ListAnswer::Action(2, _) => {
                    let question = tr("Voltar todos os atalhos desta aba ao padrão?");
                    if dialogs::confirm(&self.ui.frame, &tr("Restaurar todos"), &question) {
                        overrides.clear();
                        self.save_shortcuts(key, &overrides);
                        self.announce(tr("Atalhos restaurados ao padrão."), Notice::Confirmations);
                    }
                    continue;
                }
                _ => return,
            };
            selected = index;
            let action = catalog[index];
            let name = tr(&action.label);
            let shortcut = change.clone().unwrap_or_else(|| action.default.clone());
            let owner = catalog
                .iter()
                .find(|other| other.id != action.id && !shortcut.is_empty() && keymap.shortcut(&other.id) == shortcut);
            if let Some(owner) = owner {
                let other = tr(&owner.label);
                let question = tr!(
                    "{shortcut} já é usado por «{other}». Passar o atalho para «{action}» e deixar «{other}» sem atalho?",
                    shortcut = shortcut,
                    other = other,
                    action = name
                );
                if !dialogs::confirm(&self.ui.frame, &tr("Atalho em uso"), &question) {
                    continue;
                }
                overrides.insert(owner.id.clone(), Value::from(""));
            }
            match change {
                Some(shortcut) => overrides.insert(action.id.clone(), Value::from(shortcut)),
                None => overrides.remove(&action.id),
            };
            self.save_shortcuts(key, &overrides);
            let text = if shortcut.is_empty() {
                tr!("{action}: sem atalho", action = name)
            } else {
                tr!("{action}: {shortcut}", action = name, shortcut = shortcut)
            };
            self.announce(text, Notice::Confirmations);
        }
    }

    fn save_shortcuts(self: &Rc<Self>, key: &str, overrides: &Map<String, Value>) {
        let scope = if key == "global_hotkeys" { Scope::Global } else { Scope::Local };
        let clean = normalize_overrides(Some(&Value::Object(overrides.clone())), scope);
        self.set_setting(key, Value::Object(clean));
        if scope == Scope::Global {
            self.apply_global_hotkeys();
        } else {
            self.rebuild_menu();
        }
    }

    /// Registra os atalhos globais em vigor, no lugar dos anteriores.
    pub fn apply_global_hotkeys(&self) {
        let wanted: Vec<(&'static str, String)> = {
            let state = self.state.borrow();
            if state.settings.bool("global_hotkeys_enabled") {
                let keymap = Keymap::new(Scope::Global, &state.settings.object("global_hotkeys"));
                let pairs = actions(Scope::Global).iter().map(|a| (a.id.as_str(), keymap.shortcut(&a.id).to_owned()));
                pairs.filter(|(_, shortcut)| !shortcut.is_empty()).collect()
            } else {
                Vec::new()
            }
        };
        self.hotkeys.replace(None);
        if !wanted.is_empty() {
            self.hotkeys.replace(platform::Hotkeys::register(wanted));
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    /// Um atalho global foi apertado, com o KeyTune em qualquer lugar.
    fn run_global(self: &Rc<Self>, action: &str) {
        match action {
            "minimize_restore" | "toggle_tray" => {
                if self.ui.frame.is_iconized() {
                    self.bring_to_front()
                } else {
                    self.ui.frame.iconize(true)
                }
            }
            "bring_to_front" => self.bring_to_front(),
            action => self.run(action),
        }
    }

    pub fn bring_to_front(&self) {
        self.ui.frame.show(true);
        self.ui.frame.iconize(false);
        self.ui.frame.raise();
    }
}

/// Uma ação de cada vez: segurar a tecla não pode encher a fila da tela.
#[derive(Default)]
pub struct HotkeySlot(RefCell<Option<platform::Hotkeys>>, Cell<bool>);

impl HotkeySlot {
    fn replace(&self, hotkeys: Option<platform::Hotkeys>) {
        // O antigo sai antes: os atalhos dele precisam estar livres.
        drop(self.0.take());
        self.1.set(hotkeys.is_some());
        *self.0.borrow_mut() = hotkeys;
    }

    pub fn release(&self) {
        self.replace(None);
    }
}

#[cfg(windows)]
mod platform {
    use std::sync::mpsc::channel;
    use std::thread;

    use keytune_core::i18n::tr;
    use keytune_core::tr;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey, VkKeyScanW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT};

    use crate::app::{Notice, post};

    /// Os atalhos valem enquanto isto existir.
    pub struct Hotkeys {
        thread_id: u32,
        thread: Option<thread::JoinHandle<()>>,
    }

    /// Os modificadores e a tecla como o Windows os conhece.
    fn arguments(shortcut: &str) -> Option<(u32, u32)> {
        let mut modifiers = 0;
        let (names, key) = match shortcut.strip_suffix('+') {
            Some(rest) => (rest.trim_end_matches('+'), "+"),
            None => shortcut.rsplit_once('+').unwrap_or(("", shortcut)),
        };
        for name in names.split('+').filter(|name| !name.is_empty()) {
            modifiers |= match name {
                "Ctrl" => MOD_CONTROL,
                "Alt" => MOD_ALT,
                "Shift" => MOD_SHIFT,
                "Win" => MOD_WIN,
                _ => return None,
            };
        }
        let code = match key {
            "Space" => 0x20,
            "PageUp" => 0x21,
            "PageDown" => 0x22,
            "End" => 0x23,
            "Home" => 0x24,
            "Left" => 0x25,
            "Up" => 0x26,
            "Right" => 0x27,
            "Down" => 0x28,
            "Insert" => 0x2D,
            "Delete" => 0x2E,
            "Back" => 0x08,
            "Enter" => 0x0D,
            "Tab" => 0x09,
            "Pause" => 0x13,
            _ => {
                if let Some(number) = key.strip_prefix('F').and_then(|number| number.parse::<u32>().ok()) {
                    0x6F + number
                } else {
                    let mut characters = key.encode_utf16();
                    let (Some(character), None) = (characters.next(), characters.next()) else { return None };
                    // SAFETY: a função só consulta o layout do teclado.
                    let code = unsafe { VkKeyScanW(character) };
                    if code == -1 {
                        return None;
                    }
                    (code & 0xFF) as u32
                }
            }
        };
        Some((modifiers, code))
    }

    impl Hotkeys {
        pub fn register(wanted: Vec<(&'static str, String)>) -> Option<Self> {
            let (sender, receiver) = channel();
            let thread =
                thread::Builder::new().name("keytune-atalhos".into()).spawn(move || run(wanted, &sender)).ok()?;
            let thread_id = receiver.recv().ok()?;
            Some(Self { thread_id, thread: Some(thread) })
        }
    }

    impl Drop for Hotkeys {
        fn drop(&mut self) {
            // SAFETY: o id é da thread criada em `register`, que ainda não terminou.
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// Os atalhos pertencem à thread que os registra, e é ela que recebe os avisos.
    fn run(wanted: Vec<(&'static str, String)>, ready: &std::sync::mpsc::Sender<u32>) {
        let mut message = MSG::default();
        let mut failed = Vec::new();
        for (index, (_, shortcut)) in wanted.iter().enumerate() {
            let registered = arguments(shortcut).is_some_and(|(modifiers, key)| {
                // SAFETY: sem janela, o aviso vai para a fila desta thread.
                unsafe { RegisterHotKey(std::ptr::null_mut(), index as i32, modifiers, key) != 0 }
            });
            if !registered {
                failed.push(shortcut.clone());
            }
        }
        // SAFETY: a chamada não tem argumentos.
        let _ = ready.send(unsafe { GetCurrentThreadId() });
        if !failed.is_empty() {
            post(move |app| {
                let text = tr!(
                    "Atalhos salvos. Não foi possível registrar {shortcuts}: já estão em uso por outro programa.",
                    shortcuts = failed.join(", ")
                );
                app.announce(text, Notice::Errors);
            });
        }
        // SAFETY: `message` vale durante a chamada; WM_QUIT encerra o laço.
        while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
            if message.message == WM_HOTKEY
                && let Some((action, _)) = wanted.get(message.wParam)
            {
                let action = *action;
                post(move |app| app.run_global(action));
            }
        }
        for index in 0..wanted.len() {
            // SAFETY: desfaz os registros desta mesma thread.
            unsafe { UnregisterHotKey(std::ptr::null_mut(), index as i32) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn reads_shortcuts() {
            assert_eq!(arguments("Ctrl+Alt+Shift+P"), Some((MOD_CONTROL | MOD_ALT | MOD_SHIFT, 0x50)));
            assert_eq!(arguments("Win+F5"), Some((MOD_WIN, 0x74)));
            assert_eq!(arguments("Ctrl+Right"), Some((MOD_CONTROL, 0x27)));
            assert!(arguments("Ctrl++").is_some_and(|(modifiers, _)| modifiers == MOD_CONTROL));
        }
    }
}

#[cfg(not(windows))]
mod platform {
    /// Os atalhos globais só existem no Windows.
    pub struct Hotkeys;

    impl Hotkeys {
        pub fn register(_wanted: Vec<(&'static str, String)>) -> Option<Self> {
            None
        }
    }
}
