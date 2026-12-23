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
    fn name(&self) -> Option<String> {
        let name = match self.code {
            WXK_SPACE => "Space",
            WXK_LEFT | WXK_NUMPAD_LEFT => "Left",
            WXK_RIGHT | WXK_NUMPAD_RIGHT => "Right",
            WXK_UP | WXK_NUMPAD_UP => "Up",
            WXK_DOWN | WXK_NUMPAD_DOWN => "Down",
            WXK_HOME | WXK_NUMPAD_HOME => "Home",
            WXK_END | WXK_NUMPAD_END => "End",
            WXK_PAGEUP | WXK_NUMPAD_PAGEUP => "PageUp",
            WXK_PAGEDOWN | WXK_NUMPAD_PAGEDOWN => "PageDown",
            WXK_INSERT | WXK_NUMPAD_INSERT => "Insert",
            WXK_DELETE | WXK_NUMPAD_DELETE => "Delete",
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
}
