//! A personalização do teclado e os atalhos globais.

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::shortcuts::{Keymap, Scope, actions};

use crate::app::App;

mod dialog;

impl App {
    /// Registra os atalhos globais em vigor, no lugar dos anteriores.
    ///
    /// Devolve os que o Windows não deixou registrar, por já serem de outro programa.
    pub fn apply_global_hotkeys(&self) -> Vec<String> {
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
        // Os antigos saem antes: as teclas deles precisam estar livres.
        self.hotkeys.release();
        if wanted.is_empty() {
            return Vec::new();
        }
        let Some((hotkeys, failed)) = platform::Hotkeys::register(wanted) else { return Vec::new() };
        self.hotkeys.replace(Some(hotkeys));
        failed
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    /// Um atalho global foi apertado, com o KeyTune em qualquer lugar.
    fn run_global(self: &Rc<Self>, action: &str) {
        match action {
            "minimize_restore" => self.toggle_minimized(),
            "bring_to_front" => self.bring_to_front(),
            // Com a janela escondida não há outro retorno: o volume novo é falado.
            "volume_up" | "volume_down" => {
                let step = self.state.borrow().settings.int("volume_step");
                self.change_volume(if action == "volume_up" { step } else { -step }, true);
            }
            action => self.run(action),
        }
    }
}

/// Os atalhos globais registrados agora.
#[derive(Default)]
pub struct HotkeySlot(RefCell<Option<platform::Hotkeys>>);

impl HotkeySlot {
    fn replace(&self, hotkeys: Option<platform::Hotkeys>) {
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

    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey, VkKeyScanW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT, WM_USER,
    };

    use crate::app::post;

    /// Os atalhos valem enquanto isto existir.
    pub struct Hotkeys {
        thread_id: u32,
        thread: Option<thread::JoinHandle<()>>,
    }

    /// O número de uma tecla de função ("F5" é 5). O Windows só conhece de F1 a F24; um número
    /// maior, vindo de um arquivo de configurações editado, não pode estourar a conta do código.
    fn function_key(key: &str) -> Option<u32> {
        let number = key.strip_prefix('F')?.parse::<u32>().ok()?;
        (1..=24).contains(&number).then_some(number)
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
            "Escape" => 0x1B,
            // VK_APPS, a tecla de menu de contexto.
            "Menu" => 0x5D,
            _ => {
                if let Some(number) = function_key(key) {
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
        /// Registra os atalhos e devolve os que não foi possível registrar.
        pub fn register(wanted: Vec<(&'static str, String)>) -> Option<(Self, Vec<String>)> {
            let (sender, receiver) = channel();
            let thread =
                thread::Builder::new().name("keytune-atalhos".into()).spawn(move || run(wanted, &sender)).ok()?;
            let (thread_id, failed) = receiver.recv().ok()?;
            Some((Self { thread_id, thread: Some(thread) }, failed))
        }
    }

    impl Drop for Hotkeys {
        fn drop(&mut self) {
            // SAFETY: o id é da thread criada em `register`, que ainda não terminou.
            let asked = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } != 0;
            // Sem o pedido entregue a thread nunca sairia, e esperar por ela travaria a janela.
            if let (true, Some(thread)) = (asked, self.thread.take()) {
                let _ = thread.join();
            }
        }
    }

    /// Os atalhos pertencem à thread que os registra, e é ela que recebe os avisos.
    fn run(wanted: Vec<(&'static str, String)>, ready: &std::sync::mpsc::Sender<(u32, Vec<String>)>) {
        let mut message = MSG::default();
        // O Windows só cria a fila de mensagens da thread quando ela a usa pela primeira vez. Sem a
        // fila, o `WM_QUIT` de quem libera os atalhos logo depois de registrá-los se perderia.
        // SAFETY: `message` vale durante a chamada, que não retira nada da fila.
        unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE) };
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
        let _ = ready.send((unsafe { GetCurrentThreadId() }, failed));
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
            assert_eq!(arguments("Ctrl+Alt+Escape"), Some((MOD_CONTROL | MOD_ALT, 0x1B)));
            assert_eq!(arguments("Ctrl+Alt+Menu"), Some((MOD_CONTROL | MOD_ALT, 0x5D)));
            assert!(arguments("Ctrl++").is_some_and(|(modifiers, _)| modifiers == MOD_CONTROL));
        }

        #[test]
        fn function_keys_stop_at_f24() {
            assert_eq!(arguments("F1"), Some((0, 0x70)));
            assert_eq!(arguments("Ctrl+F24"), Some((MOD_CONTROL, 0x87)));
            // Números de um settings.json estragado não são teclas, e a soma não pode estourar.
            for key in ["F0", "F25", "F4294967295", "F99999999999"] {
                assert_eq!(arguments(&format!("Ctrl+{key}")), None, "{key}");
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    /// Os atalhos globais só existem no Windows.
    pub struct Hotkeys;

    impl Hotkeys {
        pub fn register(_wanted: Vec<(&'static str, String)>) -> Option<(Self, Vec<String>)> {
            None
        }
    }
}
