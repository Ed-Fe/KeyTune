//! Conversões com as mesmas regras do Python.
//!
//! O `settings.json` e o `session.json` podem ter sido editados à mão ou
//! gravados por versões antigas. O Python passa cada valor por `bool()`,
//! `int()` e `str()`; estas funções aceitam e recusam as mesmas coisas.

use serde_json::Value;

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

/// Lista de textos sem espaços nas pontas e sem vazios.
pub fn string_list(value: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| string_or_empty(Some(item)).trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect()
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

    #[test]
    fn round1_follows_python() {
        assert_eq!(round1(0.25), 0.2);
        assert_eq!(round1(0.35), 0.3);
        assert_eq!(round1(-3.14), -3.1);
    }
}
