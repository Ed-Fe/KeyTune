//! A descrição de uma tela portátil: controles nativos limitados, nada de código.
//!
//! Este módulo só valida o JSON que o plugin devolveu e monta os eventos que a
//! tela manda de volta. Quem desenha os controles é o programa.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::util::utf16_units;

const MAX_CONTROLS: usize = 32;
const MAX_OPTIONS: usize = 30;
pub const MAX_LABEL: usize = 120;
pub const MAX_TEXT: usize = 512;
const MAX_TOTAL_TEXT: usize = 8192;

/// A tela ou um evento não segue o contrato. Nada dela deve ser desenhado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewContractError(pub String);

impl std::fmt::Display for ViewContractError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ViewContractError {}

type Result<T> = std::result::Result<T, ViewContractError>;

fn require(condition: bool, reason: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(ViewContractError(reason.to_owned())) }
}

/// `[A-Za-z][A-Za-z0-9_-]{0,47}`
pub fn is_identifier(text: &str) -> bool {
    let bytes = text.as_bytes();
    (1..=48).contains(&bytes.len())
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..].iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-')
}

fn identifier(value: Option<&Value>) -> Result<String> {
    match value.and_then(Value::as_str) {
        Some(text) if is_identifier(text) => Ok(text.to_owned()),
        _ => Err(ViewContractError("Invalid view identifier".to_owned())),
    }
}

/// Os caracteres de formatação invisíveis (categoria Unicode `Cf`).
fn is_format_char(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

fn is_hidden_control(c: char) -> bool {
    c.is_control() || matches!(c as u32, 0x2028 | 0x2029 | 0x202A..=0x202E | 0x2066..=0x2069)
}

/// Texto que a pessoa vai ver ou ouvir.
fn visible(value: Option<&Value>, maximum: usize, nonempty: bool) -> Result<String> {
    let text = match value {
        Some(Value::String(text)) if utf16_units(text) <= maximum && !text.chars().any(is_hidden_control) => text,
        _ => return Err(ViewContractError("Invalid visible text".to_owned())),
    };
    if nonempty {
        require(text.chars().any(|c| !c.is_whitespace() && !is_format_char(c)), "Missing accessible label")?;
    }
    Ok(text.clone())
}

/// O objeto tem todos os campos de `required` e nenhum fora de `required` e `allowed`.
fn shape<'a>(value: &'a Value, required: &[&str], allowed: &[&str]) -> Result<&'a Map<String, Value>> {
    let ok = value.as_object().filter(|map| {
        required.iter().all(|key| map.contains_key(*key))
            && map.keys().all(|key| required.contains(&key.as_str()) || allowed.contains(&key.as_str()))
    });
    ok.ok_or_else(|| ViewContractError("Unknown or missing view field".to_owned()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    Heading,
    Label,
    Text,
    Checkbox,
    Button,
    Select,
    List,
}

impl ControlKind {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "heading" => Self::Heading,
            "label" => Self::Label,
            "text" => Self::Text,
            "checkbox" => Self::Checkbox,
            "button" => Self::Button,
            "select" => Self::Select,
            "list" => Self::List,
            _ => return None,
        })
    }

    fn allowed_fields(self) -> &'static [&'static str] {
        match self {
            Self::Heading | Self::Label => &[],
            Self::Button => &["enabled"],
            Self::Checkbox | Self::Text => &["enabled", "value"],
            Self::Select | Self::List => &["enabled", "value", "options"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewOption {
    pub id: String,
    pub label: String,
}

/// O valor inicial de um controle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlValue {
    None,
    Text(String),
    Checked(bool),
    /// O id da opção marcada. A lista pode começar sem nenhuma.
    Choice(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub id: String,
    pub kind: ControlKind,
    pub label: String,
    pub enabled: bool,
    pub value: ControlValue,
    pub options: Vec<ViewOption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortableView {
    pub id: String,
    pub title: String,
    pub controls: Vec<Control>,
}

impl PortableView {
    pub fn control(&self, control_id: &str) -> Option<&Control> {
        self.controls.iter().find(|control| control.id == control_id)
    }

    /// Uma ação desta tela, em JSON, pronta para ir ao plugin.
    pub fn event(&self, control_id: &str, kind: &str, value: Option<&Value>) -> Result<Value> {
        let control = self.control(control_id).filter(|control| control.enabled);
        let Some(control) = control else { return Err(ViewContractError("Control is unavailable".to_owned())) };
        if kind == "activate" {
            require(control.kind == ControlKind::Button && value.is_none(), "Invalid activation")?;
            return Ok(json!({"viewId": self.id, "controlId": control.id, "type": kind}));
        }
        require(kind == "change", "Invalid event type")?;
        let value = match control.kind {
            ControlKind::Text => Value::String(visible(value, MAX_TEXT, false)?),
            ControlKind::Checkbox => {
                require(value.is_some_and(Value::is_boolean), "Invalid checkbox value")?;
                value.cloned().unwrap_or(Value::Null)
            }
            ControlKind::Select | ControlKind::List => {
                let known = value
                    .and_then(Value::as_str)
                    .is_some_and(|id| control.options.iter().any(|option| option.id == id));
                require(known, "Unknown option")?;
                value.cloned().unwrap_or(Value::Null)
            }
            _ => return Err(ViewContractError("Control does not accept changes".to_owned())),
        };
        Ok(json!({"viewId": self.id, "controlId": control.id, "type": kind, "value": value}))
    }
}

fn parse_options(item: &Map<String, Value>, budget: &mut usize) -> Result<Vec<ViewOption>> {
    let raw = match item.get("options") {
        Some(Value::Array(raw)) if !raw.is_empty() && raw.len() <= MAX_OPTIONS => raw,
        _ => return Err(ViewContractError("Invalid option count".to_owned())),
    };
    let mut seen = HashSet::new();
    let mut options = Vec::new();
    for entry in raw {
        let map = shape(entry, &["id", "label"], &[])?;
        let id = identifier(map.get("id"))?;
        require(seen.insert(id.clone()), "Duplicate option ID")?;
        let label = visible(map.get("label"), MAX_LABEL, true)?;
        *budget += utf16_units(&label);
        options.push(ViewOption { id, label });
    }
    Ok(options)
}

fn parse_control(item: &Value, seen: &mut HashSet<String>, budget: &mut usize) -> Result<Control> {
    let required = ["id", "kind", "label"];
    let map = shape(item, &required, &["enabled", "value", "options"])?;
    let kind = map.get("kind").and_then(Value::as_str).and_then(ControlKind::parse);
    let Some(kind) = kind else { return Err(ViewContractError("Unsupported control kind".to_owned())) };
    shape(item, &required, kind.allowed_fields())?;
    let id = identifier(map.get("id"))?;
    require(seen.insert(id.clone()), "Duplicate control ID")?;
    let label = visible(map.get("label"), MAX_LABEL, true)?;
    *budget += utf16_units(&label);
    let enabled = match map.get("enabled") {
        None => true,
        Some(Value::Bool(enabled)) => *enabled,
        Some(_) => return Err(ViewContractError("Invalid enabled state".to_owned())),
    };
    let mut options = Vec::new();
    let value = match kind {
        ControlKind::Text => {
            let text = visible(Some(map.get("value").unwrap_or(&Value::String(String::new()))), MAX_TEXT, false)?;
            *budget += utf16_units(&text);
            ControlValue::Text(text)
        }
        ControlKind::Checkbox => match map.get("value") {
            None => ControlValue::Checked(false),
            Some(Value::Bool(checked)) => ControlValue::Checked(*checked),
            Some(_) => return Err(ViewContractError("Invalid checkbox value".to_owned())),
        },
        ControlKind::Select | ControlKind::List => {
            options = parse_options(map, budget)?;
            let selected = match map.get("value") {
                None | Some(Value::Null) if kind == ControlKind::List => None,
                Some(Value::String(chosen)) if options.iter().any(|option| option.id == *chosen) => {
                    Some(chosen.clone())
                }
                _ => return Err(ViewContractError("Invalid selection".to_owned())),
            };
            ControlValue::Choice(selected)
        }
        _ => ControlValue::None,
    };
    require(*budget <= MAX_TOTAL_TEXT, "View text budget exceeded")?;
    Ok(Control { id, kind, label, enabled, value, options })
}

/// Valida a árvore JSON inteira antes de criar qualquer controle.
pub fn parse_view(raw: &Value) -> Result<PortableView> {
    let map = shape(raw, &["version", "id", "title", "controls"], &[])?;
    let version_ok =
        map.get("version").is_some_and(|version| version.as_i64() == Some(1) || version.as_u64() == Some(1));
    require(version_ok, "Unsupported view version")?;
    let id = identifier(map.get("id"))?;
    let title = visible(map.get("title"), MAX_LABEL, true)?;
    let mut budget = utf16_units(&title);
    let controls = match map.get("controls") {
        Some(Value::Array(items)) if !items.is_empty() && items.len() <= MAX_CONTROLS => items,
        _ => return Err(ViewContractError("Invalid control count".to_owned())),
    };
    let mut seen = HashSet::new();
    let mut parsed = Vec::new();
    for item in controls {
        parsed.push(parse_control(item, &mut seen, &mut budget)?);
    }
    Ok(PortableView { id, title, controls: parsed })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Value {
        json!([{"id": "first", "label": "Primeira faixa"}, {"id": "second", "label": "Segunda faixa"}])
    }

    fn screen(controls: Vec<Value>) -> Value {
        json!({"version": 1, "id": "search", "title": "Busca", "controls": controls})
    }

    fn control(kind: &str, id: &str, extra: Value) -> Value {
        let mut value = json!({"id": id, "kind": kind, "label": "Pesquisar mídia"});
        if let Some(map) = extra.as_object() {
            for (key, item) in map {
                value[key] = item.clone();
            }
        }
        value
    }

    fn field(kind: &str, extra: Value) -> Value {
        control(kind, "searchField", extra)
    }

    #[test]
    fn android_and_windows_share_the_view_contract() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../android/app/src/androidTest/assets/portable-view-parity.json");
        let fixture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let view = parse_view(&fixture["view"]).unwrap();
        let ids: Vec<&str> = view.controls.iter().map(|control| control.id.as_str()).collect();
        let expected: Vec<&str> =
            fixture["view"]["controls"].as_array().unwrap().iter().map(|item| item["id"].as_str().unwrap()).collect();
        assert_eq!(ids, expected);
        for event in fixture["events"].as_array().unwrap() {
            let produced = view
                .event(event["controlId"].as_str().unwrap(), event["type"].as_str().unwrap(), event.get("value"))
                .unwrap();
            assert_eq!(&produced, event);
        }
    }

    #[test]
    fn layout_order_and_typed_event_values() {
        let view = parse_view(&screen(vec![
            control("heading", "heading", json!({})),
            field("text", json!({})),
            control("checkbox", "filter", json!({})),
            control("select", "sort", json!({"value": "first", "options": options()})),
            control("list", "results", json!({"options": options()})),
            control("button", "go", json!({})),
        ]))
        .unwrap();
        let ids: Vec<&str> = view.controls.iter().map(|control| control.id.as_str()).collect();
        assert_eq!(ids, ["heading", "searchField", "filter", "sort", "results", "go"]);
        assert_eq!(
            view.event("go", "activate", None).unwrap(),
            json!({"viewId": "search", "controlId": "go", "type": "activate"})
        );
        assert_eq!(view.event("searchField", "change", Some(&json!("rádio"))).unwrap()["value"], "rádio");
        assert_eq!(view.event("filter", "change", Some(&json!(false))).unwrap()["value"], false);
        assert_eq!(view.event("sort", "change", Some(&json!("second"))).unwrap()["value"], "second");
        assert_eq!(view.controls[4].value, ControlValue::Choice(None));
        assert_eq!(view.controls[3].value, ControlValue::Choice(Some("first".to_owned())));
    }

    #[test]
    fn wrong_kind_unknown_control_and_disabled_action_are_refused() {
        let view = parse_view(&screen(vec![
            control("checkbox", "flag", json!({})),
            control("button", "go", json!({"enabled": false})),
        ]))
        .unwrap();
        assert!(view.event("flag", "change", Some(&json!(1))).is_err());
        assert!(view.event("flag", "activate", None).is_err());
        assert!(view.event("go", "activate", None).is_err());
        assert!(view.event("missing", "change", Some(&json!(false))).is_err());
        assert!(view.event("flag", "other", None).is_err());
    }

    #[test]
    fn native_access_unknown_fields_and_bad_labels_are_refused() {
        let invalid = [
            field("html", json!({})),
            field("external", json!({"url": "https://example.invalid"})),
            field("button", json!({"onClick": "runArbitraryCode"})),
            field("text", json!({"enabled": 1})),
            field("text", json!({"value": null})),
            field("label", json!({"label": " "})),
            field("button", json!({"label": "\u{202e}Open"})),
            field("text", json!({"label": "\u{200b}"})),
            field("label", json!({"value": "x"})),
            field("button", json!({"label": "Linha\nnova"})),
        ];
        for item in invalid {
            assert!(parse_view(&screen(vec![item.clone()])).is_err(), "{item}");
        }
        assert!(
            parse_view(&json!({"version": 1.0, "id": "a", "title": "t", "controls": [field("label", json!({}))]}))
                .is_err()
        );
        assert!(
            parse_view(&json!({"version": 2, "id": "a", "title": "t", "controls": [field("label", json!({}))]}))
                .is_err()
        );
        assert!(
            parse_view(&json!({"version": 1, "id": "1a", "title": "t", "controls": [field("label", json!({}))]}))
                .is_err()
        );
        assert!(parse_view(&json!({"version": 1, "id": "a", "title": "t", "controls": [], "extra": 1})).is_err());
    }

    #[test]
    fn bounds_and_unique_option_and_control_ids() {
        let view = parse_view(&screen(vec![field("select", json!({"value": "first", "options": options()}))])).unwrap();
        assert!(view.event("searchField", "change", Some(&json!("unknown"))).is_err());
        let doubled: Vec<Value> =
            options().as_array().unwrap().iter().chain(options().as_array().unwrap()).cloned().collect();
        let too_many_options: Vec<Value> =
            (0..31).map(|index| json!({"id": format!("row{index}"), "label": "a"})).collect();
        let big_list = |index: usize| {
            let rows: Vec<Value> =
                (0..30).map(|row| json!({"id": format!("row{row}"), "label": "a".repeat(120)})).collect();
            control("list", &format!("list{index}"), json!({"options": rows}))
        };
        let cases: Vec<Vec<Value>> = vec![
            vec![field("text", json!({})), field("button", json!({}))],
            vec![field("text", json!({"value": "🙂".repeat(257)}))],
            vec![field("list", json!({"options": doubled}))],
            vec![field("select", json!({"options": options()}))],
            vec![field("list", json!({"options": too_many_options}))],
            vec![field("list", json!({"options": []}))],
            (0..33).map(|index| control("label", &format!("label{index}"), json!({}))).collect(),
            (0..3).map(big_list).collect(),
        ];
        for (index, controls) in cases.into_iter().enumerate() {
            assert!(parse_view(&screen(controls)).is_err(), "caso {index}");
        }
        assert!(parse_view(&screen(vec![big_list(0), big_list(1)])).is_ok());
    }

    #[test]
    fn text_limits_count_utf16_units() {
        // Um emoji vale duas unidades: 256 emojis cabem em 512, 257 não.
        assert!(parse_view(&screen(vec![field("text", json!({"value": "🙂".repeat(256)}))])).is_ok());
        let view = parse_view(&screen(vec![field("text", json!({}))])).unwrap();
        assert!(view.event("searchField", "change", Some(&json!("a\u{0}b"))).is_err());
        assert!(view.event("searchField", "change", Some(&json!(5))).is_err());
        assert!(view.event("searchField", "change", Some(&json!(""))).is_ok());
    }
}
