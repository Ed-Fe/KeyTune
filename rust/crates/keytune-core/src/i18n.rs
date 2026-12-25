//! Traduções: os mesmos catálogos `locale/<idioma>/LC_MESSAGES/keytune.mo`.
//!
//! O português é a língua do código. Sem catálogo, o texto sai como está.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

pub const SOURCE_LANGUAGE: &str = "pt_BR";
pub const LANGUAGES: [(&str, &str); 3] = [("pt_BR", "Português (Brasil)"), ("en", "English"), ("es", "Español")];

/// O idioma em uso, como em `normalize_language`.
static LANGUAGE: RwLock<&str> = RwLock::new(SOURCE_LANGUAGE);
static CATALOG: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

/// O idioma conhecido mais próximo de um código como `en_US`; português se nenhum.
pub fn normalize_language(language: &str) -> &'static str {
    let raw = language.trim().replace('-', "_").to_lowercase();
    let prefix = raw.split('_').next().unwrap_or_default();
    match prefix {
        "en" => "en",
        "es" => "es",
        _ => SOURCE_LANGUAGE,
    }
}

/// Lê um catálogo `.mo` do gettext. Chave de plural: `singular\0plural`.
fn parse_mo(data: &[u8]) -> Option<HashMap<String, String>> {
    let little = match data.get(..4)? {
        [0xde, 0x12, 0x04, 0x95] => true,
        [0x95, 0x04, 0x12, 0xde] => false,
        _ => return None,
    };
    let number = |offset: usize| -> Option<usize> {
        let bytes: [u8; 4] = data.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) } as usize)
    };
    let text = |table: usize, index: usize| -> Option<String> {
        let entry = table.checked_add(index.checked_mul(8)?)?;
        let (length, start) = (number(entry)?, number(entry + 4)?);
        String::from_utf8(data.get(start..start.checked_add(length)?)?.to_vec()).ok()
    };
    let (count, originals, translations) = (number(8)?, number(12)?, number(16)?);
    let mut messages = HashMap::new();
    for index in 0..count {
        messages.insert(text(originals, index)?, text(translations, index)?);
    }
    Some(messages)
}

/// Liga o idioma pedido e devolve o que ficou valendo.
pub fn activate(locale_dir: &Path, language: &str) -> &'static str {
    let language = normalize_language(language);
    let catalog = (language != SOURCE_LANGUAGE)
        .then(|| std::fs::read(locale_dir.join(language).join("LC_MESSAGES").join("keytune.mo")).ok())
        .flatten()
        .and_then(|data| parse_mo(&data));
    let active = if catalog.is_some() { language } else { SOURCE_LANGUAGE };
    *CATALOG.write().unwrap_or_else(|e| e.into_inner()) = catalog;
    *LANGUAGE.write().unwrap_or_else(|e| e.into_inner()) = active;
    active
}

/// O idioma do computador, quando a pessoa não escolheu um: as variáveis de ambiente de
/// idioma ou, no Windows, o idioma do usuário. Vazio se não há nenhum.
pub fn system_language() -> String {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .or_else(platform_language)
        .unwrap_or_default()
}

#[cfg(windows)]
fn platform_language() -> Option<String> {
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, size: i32) -> i32;
    }
    let mut name = [0u16; 85];
    // SAFETY: o tamanho passado é o do vetor; a função escreve no máximo isso.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    usize::try_from(length - 1)
        .ok()
        .filter(|length| *length > 0)
        .map(|length| String::from_utf16_lossy(&name[..length]))
}

#[cfg(not(windows))]
fn platform_language() -> Option<String> {
    None
}

/// O idioma em uso.
pub fn language() -> &'static str {
    *LANGUAGE.read().unwrap_or_else(|e| e.into_inner())
}

fn lookup(key: &str) -> Option<String> {
    let catalog = CATALOG.read().unwrap_or_else(|e| e.into_inner());
    catalog.as_ref()?.get(key).filter(|text| !text.is_empty()).cloned()
}

/// Traduz um texto escrito em português.
pub fn tr(message: &str) -> String {
    lookup(message).unwrap_or_else(|| message.to_owned())
}

/// Singular ou plural. As línguas do KeyTune usam o plural para tudo que não é 1.
pub fn trn(singular: &str, plural: &str, count: i64) -> String {
    let translated = lookup(&format!("{singular}\0{plural}"));
    let forms = translated.unwrap_or_else(|| format!("{singular}\0{plural}"));
    let wanted = usize::from(count != 1);
    let mut forms = forms.split('\0');
    forms.nth(wanted).unwrap_or(plural).to_owned()
}

/// Preenche os campos `{nome}` de um texto traduzido.
pub fn fill(template: &str, fields: &[(&str, &str)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        result.push_str(&rest[..start]);
        let tail = &rest[start..];
        let field = tail.find('}').and_then(|end| {
            let name = &tail[1..end];
            fields.iter().find(|(key, _)| *key == name).map(|(_, value)| (end, *value))
        });
        match field {
            Some((end, value)) => {
                result.push_str(value);
                rest = &tail[end + 1..];
            }
            None => {
                result.push('{');
                rest = &tail[1..];
            }
        }
    }
    result.push_str(rest);
    result
}

/// `tr!("Volume {value}", value = 10)`.
#[macro_export]
macro_rules! tr {
    ($message:expr) => { $crate::i18n::tr($message) };
    ($message:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fill(&$crate::i18n::tr($message), &[$((stringify!($name), &$value.to_string())),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_only_known_fields() {
        assert_eq!(fill("{a} e {b} {c", &[("a", "{b}"), ("b", "2")]), "{b} e 2 {c");
    }

    #[test]
    fn project_catalogs_load() {
        let locale = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../locale");
        for language in ["en", "es"] {
            let data = std::fs::read(locale.join(language).join("LC_MESSAGES/keytune.mo")).unwrap();
            let catalog = parse_mo(&data).unwrap();
            assert!(catalog.len() > 1000, "{language}: {}", catalog.len());
        }
    }

    #[test]
    fn truncated_catalog_is_refused() {
        assert!(parse_mo(&[0xde, 0x12, 0x04, 0x95, 0, 0, 0, 0, 9, 0, 0, 0, 20, 0, 0, 0]).is_none());
    }
}
