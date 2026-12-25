//! Da tecla do wxWidgets para o texto canônico dos atalhos.

use wxdragon::event::WindowEventData;
use wxdragon::keycode::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub code: i32,
    pub modifiers: Modifiers,
}

/// Se é a repetição de uma tecla que continua apertada.
pub fn is_held(event: &WindowEventData) -> bool {
    const ALREADY_DOWN: u32 = 1 << 30;
    let WindowEventData::Keyboard(key) = event else { return false };
    key.get_raw_key_flags().is_some_and(|flags| flags & ALREADY_DOWN != 0)
}

/// Se o código é de uma tecla do teclado numérico: números, operações e as setas,
/// o Home e os outros que o Windows entrega assim com o NumLock desligado.
fn is_keypad(code: i32) -> bool {
    (WXK_NUMPAD0..=WXK_DIVIDE).contains(&code) || (WXK_NUMPAD_SPACE..=WXK_NUMPAD_DIVIDE).contains(&code)
}

impl Key {
    pub fn from_event(event: &WindowEventData) -> Option<Self> {
        let WindowEventData::Keyboard(key) = event else {
            return None;
        };
        let modifiers = Modifiers { control: key.control_down(), alt: key.alt_down(), shift: key.shift_down() };
        let code = key.get_key_code()?;
        // Para os testes automáticos verem o que o Windows entregou.
        if std::env::var_os("KEYTUNE_PRINT_KEYS").is_some() {
            eprintln!("TECLA: {code}");
        }
        Some(Self { code, modifiers })
    }

    /// Só a tecla, sem Ctrl, Alt nem Shift.
    pub fn is_plain(&self) -> bool {
        self.modifiers == Modifiers::default()
    }

    /// O nome no texto dos atalhos, ou `None` para teclas que não podem ter um.
    ///
    /// Como no programa em Python, só o Enter, o Page Up e o Page Down do teclado
    /// numérico valem como os da fileira normal; as setas, o Home e os outros dele
    /// não são atalhos, e a lista ou o campo em foco ficam com eles.
    fn name(&self) -> Option<String> {
        if is_keypad(self.code) && ![WXK_NUMPAD_ENTER, WXK_NUMPAD_PAGEUP, WXK_NUMPAD_PAGEDOWN].contains(&self.code) {
            return None;
        }
        let name = match self.code {
            WXK_SPACE => "Space",
            WXK_LEFT => "Left",
            WXK_RIGHT => "Right",
            WXK_UP => "Up",
            WXK_DOWN => "Down",
            WXK_HOME => "Home",
            WXK_END => "End",
            WXK_PAGEUP | WXK_NUMPAD_PAGEUP => "PageUp",
            WXK_PAGEDOWN | WXK_NUMPAD_PAGEDOWN => "PageDown",
            WXK_INSERT => "Insert",
            WXK_DELETE => "Delete",
            WXK_BACK => "Back",
            WXK_RETURN | WXK_NUMPAD_ENTER => "Enter",
            WXK_TAB => "Tab",
            WXK_ESCAPE => "Escape",
            WXK_PAUSE => "Pause",
            WXK_WINDOWS_MENU => "Menu",
            WXK_F1..=WXK_F24 => return Some(format!("F{}", self.code - WXK_F1 + 1)),
            code => {
                let character = char::from_u32(u32::try_from(code).ok()?)?;
                let valid = character.is_ascii_alphanumeric() || ",.;/\\[]'`-=+".contains(character);
                return valid.then(|| character.to_ascii_uppercase().to_string());
            }
        };
        Some(name.to_owned())
    }

    pub fn shortcut(&self) -> Option<String> {
        let name = self.name()?;
        let mut text = String::new();
        for (held, modifier) in
            [(self.modifiers.control, "Ctrl+"), (self.modifiers.alt, "Alt+"), (self.modifiers.shift, "Shift+")]
        {
            if held {
                text.push_str(modifier);
            }
        }
        Some(text + &name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(code: i32, control: bool, alt: bool, shift: bool) -> Option<String> {
        Key { code, modifiers: Modifiers { control, alt, shift } }.shortcut()
    }

    #[test]
    fn names_match_the_catalog() {
        assert_eq!(shortcut(i32::from(b'P'), true, false, true).as_deref(), Some("Ctrl+Shift+P"));
        assert_eq!(shortcut(WXK_SPACE, false, false, false).as_deref(), Some("Space"));
        assert_eq!(shortcut(i32::from(b'.'), true, true, false).as_deref(), Some("Ctrl+Alt+."));
        assert_eq!(shortcut(WXK_F1 + 2, false, false, true).as_deref(), Some("Shift+F3"));
        assert_eq!(shortcut(WXK_NUMPAD_PAGEUP, false, false, false).as_deref(), Some("PageUp"));
        assert_eq!(shortcut(0, false, false, false), None);
    }

    #[test]
    fn keypad_keys_are_shortcuts_only_where_the_python_player_has_them() {
        assert_eq!(shortcut(WXK_NUMPAD_ENTER, false, false, false).as_deref(), Some("Enter"));
        assert_eq!(shortcut(WXK_NUMPAD_PAGEDOWN, false, false, true).as_deref(), Some("Shift+PageDown"));
        for code in [WXK_NUMPAD_LEFT, WXK_NUMPAD_RIGHT, WXK_NUMPAD_UP, WXK_NUMPAD_DOWN, WXK_NUMPAD_HOME, WXK_NUMPAD_END]
        {
            assert_eq!(shortcut(code, false, false, false), None, "{code}");
        }
        assert_eq!(shortcut(WXK_NUMPAD_DELETE, false, false, false), None);
        assert_eq!(shortcut(WXK_NUMPAD_INSERT, false, false, false), None);
        assert_eq!(shortcut(WXK_NUMPAD5, false, false, false), None);
        assert_eq!(shortcut(WXK_NUMPAD_ADD, true, false, false), None);
    }

    #[test]
    fn keypad_keys_are_told_apart_from_the_normal_row() {
        for code in [WXK_NUMPAD0, WXK_NUMPAD9, WXK_ADD, WXK_DIVIDE, WXK_NUMPAD_ADD, WXK_NUMPAD_DIVIDE, WXK_NUMPAD_ENTER]
        {
            assert!(is_keypad(code), "{code}");
        }
        for code in [WXK_NUMPAD_LEFT, WXK_NUMPAD_PAGEDOWN, WXK_NUMPAD_DELETE] {
            assert!(is_keypad(code), "{code}");
        }
        for code in [WXK_LEFT, WXK_RETURN, WXK_PAGEUP, i32::from(b'5'), i32::from(b'+'), WXK_F1, WXK_F24, WXK_NUMLOCK] {
            assert!(!is_keypad(code), "{code}");
        }
    }
}
