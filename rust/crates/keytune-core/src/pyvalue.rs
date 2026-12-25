//! Conversões com as mesmas regras do Python.
//!
//! O `settings.json` e o `session.json` podem ter sido editados à mão ou
//! gravados por versões antigas. O Python passa cada valor por `bool()`,
//! `int()` e `str()`; estas funções aceitam e recusam as mesmas coisas.

use serde_json::{Map, Value};

/// As chaves de `map` na ordem de `order`, e as que `order` não nomeia depois, como vieram.
///
/// O Python grava `session.json` com um `dict` montado numa ordem fixa, e o arquivo é lido por
/// gente: a mesma ordem mantém os dois programas gravando arquivos que só diferem no conteúdo.
pub fn in_order(mut map: Map<String, Value>, order: &[&str]) -> Map<String, Value> {
    let mut sorted = Map::new();
    for key in order {
        if let Some(value) = map.shift_remove(*key) {
            sorted.insert((*key).to_owned(), value);
        }
    }
    sorted.extend(map);
    sorted
}

/// `bool(value)`.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_none_or(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// `int(value)`, ou `None` onde o Python levantaria `TypeError` ou `ValueError`.
pub fn int(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(value) => Some(i64::from(*value)),
        Value::Number(number) => number.as_i64().or_else(|| {
            let value = number.as_f64()?;
            value.is_finite().then_some(value.trunc() as i64)
        }),
        Value::String(text) => parse_int(text),
        _ => None,
    }
}

fn parse_int(text: &str) -> Option<i64> {
    let text = text.trim();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    // "1_000" vale; "_1", "1_" e "1__0" não.
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return None;
    }
    if !digits.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    let clean: String = text.chars().filter(|c| *c != '_').collect();
    match clean.parse() {
        Ok(value) => Some(value),
        // Número grande demais: satura, e quem chama limita à faixa dele.
        Err(_) if clean.starts_with('-') => Some(i64::MIN),
        Err(_) => Some(i64::MAX),
    }
}

/// `float(value)`, com a mesma regra de recusa.
pub fn float(value: &Value) -> Option<f64> {
    match value {
        Value::Bool(value) => Some(f64::from(u8::from(*value))),
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// `str(value or "")`. Uma lista ou um objeto no lugar de um texto vira vazio:
/// o Python gravaria a representação dele, que não serve para nada.
pub fn string_or_empty(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(value) if truthy(value) => match value {
            Value::Bool(_) => "True".to_owned(),
            Value::Array(_) | Value::Object(_) => String::new(),
            other => other.to_string(),
        },
        _ => String::new(),
    }
}

/// `str(value)` de um valor do JSON, com o texto que o Python mostraria: `True`, `None`, `1.5`,
/// `[1, 'a']`.
pub fn py_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => py_repr(other),
    }
}

/// `str(value or "")`: o texto de um valor, ou vazio se o Python o tomaria por falso.
///
/// Diferente de [`string_or_empty`], uma lista ou um objeto viram a representação do Python: é o que
/// o programa em Python gravaria no lugar do texto, e quem lê o arquivo depois tem de achar a mesma coisa.
pub fn py_string(value: Option<&Value>) -> String {
    match value {
        Some(value) if truthy(value) => py_str(value),
        _ => String::new(),
    }
}

fn py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) if number.is_i64() || number.is_u64() => number.to_string(),
        Value::Number(number) => float_repr(number.as_f64().unwrap_or_default()),
        Value::String(text) => string_repr(text),
        Value::Array(items) => format!("[{}]", items.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => {
            let pairs: Vec<String> =
                map.iter().map(|(key, item)| format!("{}: {}", string_repr(key), py_repr(item))).collect();
            format!("{{{}}}", pairs.join(", "))
        }
    }
}

/// `repr(float)`: os dígitos mais curtos, com expoente abaixo de 1e-4 e a partir de 1e16.
fn float_repr(number: f64) -> String {
    let scientific = format!("{number:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if (-4..16).contains(&exponent) {
        let fixed = number.to_string();
        if fixed.contains('.') { fixed } else { format!("{fixed}.0") }
    } else {
        format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs())
    }
}

/// `repr(str)`: aspas simples, ou duplas se o texto tem só aspas simples.
fn string_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut shown = String::from(quote);
    for character in text.chars() {
        match character {
            '\\' => shown.push_str("\\\\"),
            '\n' => shown.push_str("\\n"),
            '\r' => shown.push_str("\\r"),
            '\t' => shown.push_str("\\t"),
            other if other == quote => {
                shown.push('\\');
                shown.push(other);
            }
            other if (other as u32) < 0x20 || (0x7f..0xa0).contains(&(other as u32)) => {
                shown.push_str(&format!("\\x{:02x}", other as u32));
            }
            other => shown.push(other),
        }
    }
    shown.push(quote);
    shown
}

/// Lista de textos sem espaços nas pontas e sem vazios.
pub fn string_list(value: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items.iter().map(|item| string_or_empty(Some(item)).trim().to_owned()).filter(|item| !item.is_empty()).collect()
}

/// `round(value, 1)` do Python: arredonda pelo valor exato, com empate para o par.
pub fn round1(value: f64) -> f64 {
    format!("{value:.1}").parse().unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_come_out_in_the_given_order_and_the_unknown_ones_last() {
        let map = |value: Value| match value {
            Value::Object(map) => map,
            _ => unreachable!(),
        };
        let shuffled = map(json!({"c": 3, "x": 24, "a": 1, "y": 25, "b": 2}));
        let keys = |map: &Map<String, Value>| map.keys().cloned().collect::<Vec<_>>();
        let sorted = in_order(shuffled, &["a", "b", "c", "ausente"]);
        assert_eq!(keys(&sorted), ["a", "b", "c", "x", "y"]);
        assert_eq!(sorted["x"], 24);
        assert!(in_order(Map::new(), &["a"]).is_empty());
    }

    #[test]
    fn int_follows_python() {
        for (value, expected) in [
            (json!("12"), Some(12)),
            (json!(" -7 "), Some(-7)),
            (json!("1_000"), Some(1000)),
            (json!("1.5"), None),
            (json!(1.9), Some(1)),
            (json!(-1.9), Some(-1)),
            (json!(true), Some(1)),
            (json!(null), None),
            (json!([1]), None),
            (json!("_1"), None),
        ] {
            assert_eq!(int(&value), expected, "{value}");
        }
    }

    /// Os valores abaixo vêm de `str()` no Python 3.13.
    #[test]
    fn py_str_follows_python() {
        for (value, expected) in [
            (json!("texto"), "texto"),
            (json!(5), "5"),
            (json!(1.5), "1.5"),
            (json!(3.0), "3.0"),
            (json!(1e16), "1e+16"),
            (json!(1.5e-5), "1.5e-05"),
            (json!(0.0001), "0.0001"),
            (json!(100000.0), "100000.0"),
            (json!(1e15), "1000000000000000.0"),
            (json!(-2.5), "-2.5"),
            (json!(12345678901234567890.0), "1.2345678901234567e+19"),
            (json!(true), "True"),
            (json!(null), "None"),
            (json!([1, 2]), "[1, 2]"),
            (
                json!(["a", "it's", "say \"x\"", "a\nb", null, true, 1.0]),
                "['a', \"it's\", 'say \"x\"', 'a\\nb', None, True, 1.0]",
            ),
            (json!({"k": [1]}), "{'k': [1]}"),
        ] {
            assert_eq!(py_str(&value), expected, "{value}");
        }
    }

    #[test]
    fn py_string_is_empty_for_what_python_takes_as_false() {
        for value in [json!(null), json!(0), json!(0.0), json!(false), json!(""), json!([]), json!({})] {
            assert_eq!(py_string(Some(&value)), "", "{value}");
        }
        assert_eq!(py_string(None), "");
        assert_eq!(py_string(Some(&json!(7))), "7");
        assert_eq!(py_string(Some(&json!([1]))), "[1]");
    }

    #[test]
    fn round1_follows_python() {
        assert_eq!(round1(0.25), 0.2);
        assert_eq!(round1(0.35), 0.3);
        assert_eq!(round1(-3.16), -3.2);
    }
}
