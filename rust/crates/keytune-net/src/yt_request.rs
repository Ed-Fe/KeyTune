//! O que todo pedido ao YouTube.js leva deste lado: o idioma e a região do conteúdo,
//! a conta, o erro sem segredos e os pequenos formatadores de números e tempos que
//! os detalhes, os comentários e os posts compartilham.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::account::Account;
use crate::youtubejs;

/// Os códigos que o YouTube aceita em `hl`.
const LANGUAGES: [&str; 16] =
    ["pt", "pt-PT", "en", "es", "fr", "de", "it", "nl", "pl", "tr", "ru", "ar", "hi", "ja", "ko", "zh-CN"];
/// O teto do texto de um erro, como no KeyTune em Python.
const MAX_ERROR: usize = 400;
const REDACTED: &str = "[oculto]";

/// O idioma e a região que acompanham cada pedido ao YouTube.js.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locale {
    pub language: String,
    pub region: String,
}

impl Locale {
    /// `chosen` e `region` são as preferências; sem idioma escolhido vale o do KeyTune.
    pub fn new(chosen: &str, region: &str, app_language: &str) -> Self {
        let from_app = || {
            let app = app_language.replace('-', "_");
            normalize_language(&app).or_else(|| normalize_language(app.split('_').next().unwrap_or_default()))
        };
        let language = normalize_language(chosen).or_else(from_app).unwrap_or("en");
        Self { language: language.to_owned(), region: normalize_region(region) }
    }

    /// Os campos do pedido.
    pub fn fields(&self) -> Value {
        json!({ "lang": self.language, "location": self.region })
    }
}

/// O código como o YouTube espera, ou `None` para seguir o idioma do KeyTune.
pub fn normalize_language(language: &str) -> Option<&'static str> {
    let wanted = language.trim().replace('_', "-").to_lowercase();
    LANGUAGES.iter().find(|code| code.to_lowercase() == wanted).copied()
}

/// O código do país, ou vazio para deixar o YouTube decidir.
pub fn normalize_region(region: &str) -> String {
    let region = region.trim().to_uppercase();
    if region.len() == 2 && region.bytes().all(|byte| byte.is_ascii_alphabetic()) { region } else { String::new() }
}

/// O que cada consulta precisa saber: se o YouTube.js está ligado, o idioma do conteúdo
/// e a conta conectada, se houver.
#[derive(Debug, Clone)]
pub struct Access {
    pub youtubejs: bool,
    pub locale: Locale,
    pub account: Option<Arc<Account>>,
}

impl Access {
    /// Uma ação do YouTube.js com a conta, se houver.
    pub fn call(&self, name: &str, fields: Value) -> Result<Value, String> {
        call(name, fields, &self.locale, self.account.as_deref())
    }

    /// Uma ação do YouTube.js sem a conta: como um visitante.
    pub fn call_anonymous(&self, name: &str, fields: Value) -> Result<Value, String> {
        call(name, fields, &self.locale, None)
    }
}

/// Uma ação do YouTube.js com o idioma do conteúdo. A conta entra quando ela é dada.
/// O erro volta sem cookies nem tokens.
pub fn call(name: &str, fields: Value, locale: &Locale, account: Option<&Account>) -> Result<Value, String> {
    let mut request = locale.fields();
    if let (Some(request), Some(fields)) = (request.as_object_mut(), fields.as_object()) {
        request.extend(fields.iter().map(|(key, value)| (key.clone(), value.clone())));
    }
    youtubejs::action(name, request, account).map_err(|error| clean_error(&error))
}

/// O texto de um erro sem cookies, cabeçalhos de autorização nem tokens de endereço.
pub fn clean_error(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.trim().lines() {
        lines.push(hide_header(line));
    }
    let message = lines.join("\n");
    let message = hide_assignments(&message);
    if message.chars().count() > MAX_ERROR {
        let cut: String = message.chars().take(MAX_ERROR).collect();
        return format!("{}...", cut.trim_end());
    }
    message
}

/// "Cookie: ..." e parecidos: o valor inteiro some.
fn hide_header(line: &str) -> String {
    let lower = line.to_lowercase();
    for name in ["set-cookie", "cookie", "authorization"] {
        let mut from = 0;
        while let Some(found) = lower[from..].find(name) {
            let start = from + found;
            let after = start + name.len();
            let boundary =
                lower[..start].chars().next_back().is_none_or(|before| !before.is_alphanumeric() && before != '-');
            let rest = lower[after..].trim_start();
            if boundary && rest.starts_with(':') {
                let colon = after + (lower[after..].len() - rest.len()) + 1;
                return format!("{} {REDACTED}", &line[..colon]);
            }
            from = after;
        }
    }
    line.to_owned()
}

/// "SAPISID=valor", "Bearer valor" e "?token=valor": só o valor some.
fn hide_assignments(text: &str) -> String {
    const COOKIES: [&str; 8] =
        ["__Secure-3PAPISID", "__Secure-1PAPISID", "SAPISID", "APISID", "SID", "HSID", "SSID", "LOGIN_INFO"];
    let mut hide_next = false;
    let mut out = String::with_capacity(text.len());
    for word in text.split_inclusive(char::is_whitespace) {
        let trimmed = word.trim_end();
        let spaces = &word[trimmed.len()..];
        if hide_next && !trimmed.is_empty() {
            hide_next = false;
            out.push_str(REDACTED);
            out.push_str(spaces);
            continue;
        }
        let lower = trimmed.to_lowercase();
        if lower == "bearer" || lower == "sapisidhash" {
            hide_next = true;
        }
        out.push_str(&hide_cookie(trimmed, &COOKIES));
        out.push_str(spaces);
    }
    hide_parameters(&out)
}

/// "SID=valor;" dentro de uma palavra.
fn hide_cookie(word: &str, cookies: &[&str]) -> String {
    let Some(equals) = word.find('=') else { return word.to_owned() };
    let (name, value) = (&word[..equals], &word[equals + 1..]);
    let bare = name.trim_start_matches(['?', '&', ';', ',']);
    if cookies.iter().any(|cookie| cookie.eq_ignore_ascii_case(bare)) && !value.is_empty() {
        let tail = if value.ends_with([';', ',']) { &value[value.len() - 1..] } else { "" };
        return format!("{name}={REDACTED}{tail}");
    }
    word.to_owned()
}

/// "?token=valor&" de um endereço: o valor vai até o próximo "&" ou espaço.
fn hide_parameters(text: &str) -> String {
    const PARAMETERS: [&str; 7] = ["token", "po_token", "sig", "signature", "lsig", "spc", "x-goog-visitor-id"];
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let found = PARAMETERS.iter().find_map(|name| {
            let mark = lower.get(at..)?.chars().next().filter(|mark| *mark == '?' || *mark == '&')?;
            let rest = &lower[at + mark.len_utf8()..];
            rest.strip_prefix(name)?.starts_with('=').then(|| (mark.len_utf8() + name.len() + 1, name))
        });
        match found {
            Some((length, _)) => {
                out.push_str(&text[at..at + length]);
                out.push_str(REDACTED);
                let value = &text[at + length..];
                at += length + value.find(|c: char| c == '&' || c.is_whitespace()).unwrap_or(value.len());
            }
            None => {
                let next = text[at..].chars().next().map_or(1, char::len_utf8);
                out.push_str(&text[at..at + next]);
                at += next;
            }
        }
    }
    out
}

/// O texto de uma chave, sem espaços nas pontas.
pub fn text(entry: &Value, key: &str) -> String {
    entry.get(key).map(plain).unwrap_or_default()
}

/// O valor como texto: número vira dígitos, nulo vira vazio.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

pub fn flag(entry: &Value, key: &str) -> bool {
    entry.get(key).is_some_and(|value| match value {
        Value::Bool(flag) => *flag,
        Value::Null => false,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty(),
        _ => true,
    })
}

/// Um número inteiro de um valor que pode vir como número ou como texto.
pub fn integer(entry: &Value, key: &str) -> i64 {
    match entry.get(key) {
        Some(Value::Number(number)) => {
            number.as_i64().or_else(|| number.as_f64().map(|float| float as i64)).unwrap_or(0)
        }
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// "1.234.567" seguido de `suffix`, ou vazio quando não há número positivo.
pub fn format_count(count: i64, suffix: &str) -> String {
    if count <= 0 {
        return String::new();
    }
    let digits = count.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped + suffix
}

/// "3:33" ou "1:02:03"; vazio para zero ou menos.
pub fn format_duration(seconds: i64) -> String {
    if seconds <= 0 {
        return String::new();
    }
    clock(seconds)
}

/// "m:ss" ou "h:mm:ss".
pub fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (hours, rest) = (seconds / 3600, seconds % 3600);
    let (minutes, seconds) = (rest / 60, rest % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// O texto numa linha só, com um espaço entre as palavras.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locale_follows_the_choice_then_the_app() {
        assert_eq!(Locale::new("", "", "pt_BR"), Locale { language: "pt".into(), region: String::new() });
        assert_eq!(Locale::new("", "br", "en").fields(), json!({ "lang": "en", "location": "BR" }));
        assert_eq!(Locale::new("pt_pt", "", "en").language, "pt-PT");
        assert_eq!(Locale::new("klingon", "", "es").language, "es");
        assert_eq!(Locale::new("", "Brasil", "xx").language, "en");
        assert_eq!(Locale::new("", "Brasil", "xx").region, "");
    }

    #[test]
    fn errors_lose_the_secrets() {
        assert_eq!(clean_error("falhou\nCookie: SID=abc; HSID=def\nfim"), "falhou\nCookie: [oculto]\nfim");
        assert_eq!(clean_error("Authorization: SAPISIDHASH 123_abc"), "Authorization: [oculto]");
        assert_eq!(
            clean_error("usou SAPISID=segredo; e Bearer xyz.abc agora"),
            "usou SAPISID=[oculto]; e Bearer [oculto] agora"
        );
        assert_eq!(clean_error("https://a.com/v?id=1&token=XYZ&b=2"), "https://a.com/v?id=1&token=[oculto]&b=2");
        assert_eq!(clean_error("  sem segredo  "), "sem segredo");
        assert!(clean_error(&"a".repeat(500)).ends_with("..."));
        assert_eq!(clean_error(&"a".repeat(500)).chars().count(), 403);
    }

    #[test]
    fn numbers_and_times_are_written_like_the_python_version() {
        assert_eq!(format_count(19458, " curtidas"), "19.458 curtidas");
        assert_eq!(format_count(1_234_567, ""), "1.234.567");
        assert_eq!(format_count(999, ""), "999");
        assert_eq!(format_count(0, "x"), "");
        assert_eq!(format_duration(213), "3:33");
        assert_eq!(format_duration(3723), "1:02:03");
        assert_eq!(format_duration(0), "");
        assert_eq!(clock(59), "0:59");
        assert_eq!(one_line("a\n\n b\t c"), "a b c");
    }

    #[test]
    fn values_are_read_leniently() {
        let entry = json!({ "a": " x ", "n": 12, "s": "7", "f": 3.9, "t": true, "z": null });
        assert_eq!(text(&entry, "a"), "x");
        assert_eq!(text(&entry, "n"), "12");
        assert_eq!(text(&entry, "z"), "");
        assert_eq!(integer(&entry, "n"), 12);
        assert_eq!(integer(&entry, "s"), 7);
        assert_eq!(integer(&entry, "f"), 3);
        assert_eq!(integer(&entry, "a"), 0);
        assert!(flag(&entry, "t") && !flag(&entry, "z") && !flag(&entry, "missing"));
    }
}
