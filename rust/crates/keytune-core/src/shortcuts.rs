//! Catálogo de atalhos e as regras para personalizá-los (`keyboard/shortcuts.py`).
//!
//! A lista de ações vem de `data/shortcuts.json`, gerado do catálogo do Python.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{Map, Value};

const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Win"];
const PUNCTUATION: &str = ",.;/\\[]'`-=+";

/// Atalhos de navegar e editar texto, que nenhuma ação pode receber.
const RESERVED: [&str; 13] = [
    "Tab",
    "Shift+Tab",
    "Ctrl+Tab",
    "Ctrl+Shift+Tab",
    "Escape",
    "Enter",
    "Shift+F10",
    "Ctrl+A",
    "Ctrl+C",
    "Ctrl+V",
    "Ctrl+X",
    "Ctrl+Z",
    "Ctrl+Shift+V",
];
/// Combinações que são do Windows.
const SYSTEM: [&str; 8] =
    ["Alt+F4", "Alt+Tab", "Alt+Shift+Tab", "Alt+Escape", "Ctrl+Escape", "Ctrl+Shift+Escape", "Ctrl+Alt+Delete", "F10"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Local,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Unknown,
    Reserved,
    System,
    GlobalNeedsModifier,
    WindowsKeyIsGlobalOnly,
}

#[derive(Debug, Deserialize)]
pub struct Action {
    pub id: String,
    pub category: String,
    pub label: String,
    pub default: String,
    pub handler: String,
    pub accelerator: bool,
}

#[derive(Deserialize)]
struct Catalog {
    local: Vec<Action>,
    global: Vec<Action>,
}

pub fn actions(scope: Scope) -> &'static [Action] {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../data/shortcuts.json")).expect("catálogo de atalhos embutido")
    });
    match scope {
        Scope::Local => &catalog.local,
        Scope::Global => &catalog.global,
    }
}

fn split_parts(text: &str) -> Vec<String> {
    // "Ctrl++" e "Ctrl+-" usam o próprio sinal como tecla.
    let mut parts = Vec::new();
    let mut current = String::new();
    for character in text.chars() {
        if character == '+' && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(character);
        }
    }
    parts.push(current);
    parts.iter().map(|part| part.trim().to_owned()).filter(|part| !part.is_empty()).collect()
}

fn modifier(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "ctrl" | "control" => "Ctrl",
        "alt" => "Alt",
        "shift" => "Shift",
        "win" | "windows" | "super" => "Win",
        _ => return None,
    })
}

fn function_key(name: &str) -> Option<String> {
    let number: u8 = name.strip_prefix('f')?.parse().ok()?;
    ((1..=24).contains(&number) && name == format!("f{number}")).then(|| format!("F{number}"))
}

fn key_name(name: &str) -> Option<String> {
    let lowered = name.to_lowercase();
    let named = match lowered.as_str() {
        "space" | "espaço" => "Space",
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "home" => "Home",
        "end" => "End",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "insert" | "ins" => "Insert",
        "delete" | "del" => "Delete",
        "back" | "backspace" => "Back",
        "enter" | "return" => "Enter",
        "tab" => "Tab",
        "escape" | "esc" => "Escape",
        "pause" => "Pause",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_owned());
    }
    if let Some(key) = function_key(&lowered) {
        return Some(key);
    }
    let mut characters = name.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return None;
    };
    if character.is_ascii_alphanumeric() {
        Some(character.to_ascii_uppercase().to_string())
    } else {
        PUNCTUATION.contains(character).then(|| character.to_string())
    }
}

/// Texto canônico do atalho ("ctrl+shift+p" vira "Ctrl+Shift+P"), ou vazio se for inválido.
pub fn normalize(text: &str) -> String {
    let mut modifiers = HashSet::new();
    let mut key = None;
    for part in split_parts(text.trim()) {
        if let Some(name) = modifier(&part) {
            modifiers.insert(name);
        } else if key.is_some() {
            return String::new();
        } else {
            match key_name(&part) {
                Some(name) => key = Some(name),
                None => return String::new(),
            }
        }
    }
    let Some(key) = key else {
        return String::new();
    };
    let mut parts: Vec<&str> = MODIFIERS.into_iter().filter(|name| modifiers.contains(name)).collect();
    parts.push(&key);
    parts.join("+")
}

fn parts(shortcut: &str) -> (Vec<String>, String) {
    let mut parts = split_parts(shortcut);
    let key = parts.pop().unwrap_or_default();
    (parts, key)
}

fn is_function_key(key: &str) -> bool {
    function_key(&key.to_lowercase()).is_some()
}

/// Atalho sem Ctrl, Alt nem Windows e que não é tecla de função.
///
/// Só vale com o foco no player: em outro controle a tecla é dele.
pub fn is_bare(shortcut: &str) -> bool {
    let (modifiers, key) = parts(shortcut);
    !is_function_key(&key) && !modifiers.iter().any(|name| name != "Shift")
}

/// Por que o atalho não pode ser usado, ou `None` se puder.
pub fn problem(shortcut: &str, scope: Scope) -> Option<Problem> {
    let normalized = normalize(shortcut);
    if normalized.is_empty() {
        return Some(Problem::Unknown);
    }
    if RESERVED.contains(&normalized.as_str()) {
        return Some(Problem::Reserved);
    }
    if SYSTEM.contains(&normalized.as_str()) {
        return Some(Problem::System);
    }
    let has_windows_key = parts(&normalized).0.iter().any(|name| name == "Win");
    match scope {
        Scope::Global if is_bare(&normalized) => Some(Problem::GlobalNeedsModifier),
        Scope::Local if has_windows_key => Some(Problem::WindowsKeyIsGlobalOnly),
        _ => None,
    }
}

/// Personalizações válidas do `settings.json`; texto vazio é "sem atalho".
pub fn normalize_overrides(value: Option<&Value>, scope: Scope) -> Map<String, Value> {
    let mut result = Map::new();
    let Some(Value::Object(overrides)) = value else {
        return result;
    };
    for (id, raw) in overrides {
        let (Some(action), Value::String(raw)) = (actions(scope).iter().find(|a| a.id == *id), raw) else {
            continue;
        };
        let shortcut = normalize(raw);
        if !raw.trim().is_empty() && problem(raw, scope).is_some() {
            continue;
        }
        if shortcut != action.default {
            result.insert(id.clone(), Value::String(shortcut));
        }
    }
    result
}

/// O que uma tecla faz agora, com as personalizações aplicadas.
#[derive(Debug, Default)]
pub struct Keymap {
    by_shortcut: HashMap<String, &'static str>,
    by_action: BTreeMap<&'static str, String>,
}

impl Keymap {
    pub fn new(scope: Scope, overrides: &Map<String, Value>) -> Self {
        let mut keymap = Self::default();
        let custom = |id: &str| overrides.get(id).and_then(Value::as_str);
        // As personalizadas entram primeiro: ficam com o atalho que era de outra ação.
        let (chosen, defaults): (Vec<_>, Vec<_>) = actions(scope).iter().partition(|a| custom(&a.id).is_some());
        for action in chosen.into_iter().chain(defaults) {
            let shortcut = custom(&action.id).unwrap_or(&action.default);
            if !shortcut.is_empty() {
                keymap.by_shortcut.entry(shortcut.to_owned()).or_insert(&action.id);
            }
            keymap.by_action.insert(&action.id, shortcut.to_owned());
        }
        keymap
    }

    /// O id da ação ligada ao atalho canônico.
    pub fn action(&self, shortcut: &str) -> Option<&'static str> {
        self.by_shortcut.get(shortcut).copied()
    }

    pub fn shortcut(&self, action: &str) -> &str {
        self.by_action.get(action).map_or("", String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_are_canonical_and_unique() {
        for scope in [Scope::Local, Scope::Global] {
            let mut seen = HashSet::new();
            for action in actions(scope).iter().filter(|a| !a.default.is_empty()) {
                assert_eq!(normalize(&action.default), action.default);
                assert!(seen.insert(&action.default), "{} repetido", action.default);
            }
        }
    }

    #[test]
    fn custom_shortcut_takes_the_key_from_its_old_owner() {
        let overrides = json!({"stop": "Space", "announce_time": ""});
        let keymap = Keymap::new(Scope::Local, overrides.as_object().unwrap());
        assert_eq!(keymap.action("Space"), Some("stop"));
        assert_eq!(keymap.action("Ctrl+."), None);
        assert_eq!(keymap.action("T"), None);
        assert_eq!(keymap.shortcut("next_track"), "Ctrl+PageDown");
    }
}
