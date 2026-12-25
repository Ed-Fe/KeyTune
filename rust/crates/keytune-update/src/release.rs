//! A release do GitHub e o que a atualização tira dela: qual arquivo baixar,
//! qual é o checksum e as notas no idioma da pessoa (`update/service.py`).

use serde_json::Value;

use crate::channels;
use crate::{Result, UpdateError};
use keytune_core::i18n::{self, tr};

pub const SETUP_NAME: &str = "KeyTune-Setup.exe";
pub const SETUP_CHECKSUM_NAME: &str = "KeyTune-Setup.exe.sha256";
pub const PORTABLE_NAME: &str = "KeyTune-Portable.zip";
pub const PORTABLE_CHECKSUM_NAME: &str = "KeyTune-Portable.zip.sha256";
pub const UPDATER_NAME: &str = "KeyTuneUpdater.exe";
/// Só as releases da versão em Rust trazem este arquivo. Sem ele, uma release do
/// KeyTune em Python mais nova que esta não seria oferecida como atualização.
pub const RUST_MARKER_NAME: &str = "KeyTune-Rust.txt";

/// O que a atualização sabe da versão em uso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    pub app_version: String,
    pub portable: bool,
    /// O idioma ativo (`pt_BR`, `en`, `es`).
    pub language: String,
}

impl Context {
    pub fn current() -> Self {
        Self {
            app_version: keytune_core::constants::APP_VERSION.to_owned(),
            portable: keytune_core::paths::portable_dir().is_some(),
            language: i18n::language().to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_page_url: String,
    pub release_notes: String,
    pub archive_name: String,
    pub archive_url: String,
    pub archive_size_bytes: u64,
    pub checksum_name: Option<String>,
    pub checksum_url: Option<String>,
    /// Verdadeiro quando a versão oferecida é uma alfa (pré-release).
    pub prerelease: bool,
}

/// `release-notes.<idioma>.md`: o nome do arquivo com as notas num idioma.
pub fn release_notes_asset_name(language: &str) -> String {
    format!("release-notes.{language}.md")
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn assets_of(payload: &Value) -> Option<&Vec<Value>> {
    payload.get("assets").and_then(Value::as_array)
}

fn name_matches(asset: &Value, wanted: &str) -> bool {
    text(asset, "name").to_lowercase() == wanted.to_lowercase()
}

fn archive_name(portable: bool) -> &'static str {
    if portable { PORTABLE_NAME } else { SETUP_NAME }
}

fn checksum_name(portable: bool) -> &'static str {
    if portable { PORTABLE_CHECKSUM_NAME } else { SETUP_CHECKSUM_NAME }
}

/// O arquivo a baixar: o zip na versão portátil, o instalador nas outras.
pub fn select_archive_asset(assets: &[Value], portable: bool) -> Option<&Value> {
    let objects = || assets.iter().filter(|asset| asset.is_object());
    if let Some(asset) = objects().find(|asset| name_matches(asset, archive_name(portable))) {
        return Some(asset);
    }
    // Sem o zip portátil não cai no instalador: rodá-lo gravaria no Windows.
    if portable {
        return None;
    }
    objects().find(|asset| text(asset, "name").to_lowercase().ends_with("setup.exe"))
}

pub fn select_checksum_asset(assets: &[Value], portable: bool) -> Option<&Value> {
    let objects = || assets.iter().filter(|asset| asset.is_object());
    if let Some(asset) = objects().find(|asset| name_matches(asset, checksum_name(portable))) {
        return Some(asset);
    }
    if portable {
        return None;
    }
    let excluded = PORTABLE_CHECKSUM_NAME.to_lowercase();
    objects().find(|asset| {
        let name = text(asset, "name").to_lowercase();
        name.ends_with(".sha256") && name != excluded
    })
}

/// Se a release é da versão em Rust.
pub fn is_rust_release(payload: &Value) -> bool {
    assets_of(payload).is_some_and(|assets| assets.iter().any(|asset| name_matches(asset, RUST_MARKER_NAME)))
}

/// A release só vale quando o arquivo e o `.sha256` dele já estão nela.
///
/// O GitHub mostra a release antes de terminar de enviar os arquivos; sem
/// esperar o checksum, uma release recém-publicada poderia ser instalada sem a
/// conferência do SHA-256.
pub fn has_archive(payload: &Value, portable: bool) -> bool {
    let Some(assets) = assets_of(payload) else { return false };
    if !is_rust_release(payload) {
        return false;
    }
    let Some(archive) = select_archive_asset(assets, portable) else { return false };
    if text(archive, "browser_download_url").is_empty() {
        return false;
    }
    let expected = format!("{}.sha256", text(archive, "name"));
    select_checksum_asset(assets, portable)
        .is_some_and(|checksum| !text(checksum, "browser_download_url").is_empty() && name_matches(checksum, &expected))
}

fn size_of(asset: &Value) -> u64 {
    match asset.get("size") {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// Notas da release no idioma ativo, publicadas como `release-notes.<idioma>.md`.
///
/// O corpo da release está em português; sem o arquivo do idioma, ou se ele não
/// puder ser baixado, vale o corpo.
fn localized_notes(
    assets: &[Value],
    default_notes: &str,
    language: &str,
    fetch_text: &dyn Fn(&str) -> Result<String>,
) -> String {
    if language.is_empty() || language == i18n::SOURCE_LANGUAGE {
        return default_notes.to_owned();
    }
    let wanted = release_notes_asset_name(language);
    let Some(asset) = assets.iter().find(|asset| name_matches(asset, &wanted)) else {
        return default_notes.to_owned();
    };
    let url = text(asset, "browser_download_url").trim();
    if url.is_empty() {
        return default_notes.to_owned();
    }
    match fetch_text(url) {
        Ok(notes) if !notes.trim().is_empty() => notes.trim().to_owned(),
        _ => default_notes.to_owned(),
    }
}

/// Monta o `UpdateInfo` de uma release. `fetch_text` baixa as notas traduzidas.
pub fn update_info_from_payload(
    payload: &Value,
    context: &Context,
    fetch_text: &dyn Fn(&str) -> Result<String>,
) -> Result<UpdateInfo> {
    let version = channels::release_version(payload);
    if version.is_empty() {
        return Err(UpdateError::failed(tr("Não foi possível ler a versão mais recente.")));
    }
    let Some(assets) = assets_of(payload) else {
        return Err(UpdateError::failed(tr("Não foi possível ler os arquivos da atualização.")));
    };
    let Some(archive) = select_archive_asset(assets, context.portable) else {
        return Err(UpdateError::failed(tr("Não foi encontrado o arquivo da atualização.")));
    };
    let archive_name_found = match text(archive, "name") {
        "" => archive_name(context.portable).to_owned(),
        name => name.to_owned(),
    };
    let archive_url = text(archive, "browser_download_url").trim().to_owned();
    if archive_url.is_empty() {
        return Err(UpdateError::failed(tr("Não foi possível abrir o arquivo da atualização.")));
    }
    let checksum = select_checksum_asset(assets, context.portable);
    let non_empty = |value: &str| Some(value.trim().to_owned()).filter(|value| !value.is_empty());
    let release_name = [text(payload, "name"), text(payload, "tag_name")].into_iter().find(|name| !name.is_empty());
    Ok(UpdateInfo {
        current_version: channels::normalize_version(&context.app_version),
        release_name: release_name.unwrap_or(&archive_name_found).to_owned(),
        release_page_url: text(payload, "html_url").trim().to_owned(),
        release_notes: localized_notes(assets, text(payload, "body").trim(), &context.language, fetch_text),
        archive_size_bytes: size_of(archive),
        checksum_name: checksum.and_then(|asset| non_empty(text(asset, "name"))),
        checksum_url: checksum.and_then(|asset| non_empty(text(asset, "browser_download_url"))),
        prerelease: payload.get("prerelease").and_then(Value::as_bool).unwrap_or(false)
            || channels::is_prerelease_version(&version),
        latest_version: version,
        archive_name: archive_name_found,
        archive_url,
    })
}

/// A primeira sequência de 64 letras de 0 a f no texto do `.sha256`.
pub fn parse_checksum(text: &str) -> Option<String> {
    let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    text.split(|letter: char| !is_word(letter))
        .find(|word| word.len() == 64 && word.chars().all(|letter| letter.is_ascii_hexdigit()))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn asset(name: &str, tag: &str) -> Value {
        json!({"name": name, "browser_download_url": format!("https://example.invalid/{tag}/{name}"), "size": 10})
    }

    fn release(tag: &str, prerelease: bool, names: &[&str]) -> Value {
        let assets: Vec<Value> = names.iter().map(|name| asset(name, tag)).collect();
        json!({
            "tag_name": tag, "name": format!("KeyTune {tag}"), "prerelease": prerelease, "draft": false,
            "html_url": format!("https://example.invalid/{tag}"), "body": format!("Notas {tag}"), "assets": assets,
        })
    }

    const RUST_FILES: [&str; 3] = [SETUP_NAME, SETUP_CHECKSUM_NAME, RUST_MARKER_NAME];

    fn context(portable: bool, language: &str) -> Context {
        Context { app_version: "3.0.0".to_owned(), portable, language: language.to_owned() }
    }

    fn no_fetch(_: &str) -> Result<String> {
        Err(UpdateError::failed("sem rede"))
    }

    #[test]
    fn the_installer_is_chosen_with_its_checksum() {
        let payload = release("v3.1.0", false, &RUST_FILES);
        let info = update_info_from_payload(&payload, &context(false, "pt_BR"), &no_fetch).unwrap();
        assert_eq!(info.latest_version, "3.1.0");
        assert_eq!(info.current_version, "3.0.0");
        assert_eq!(info.archive_name, SETUP_NAME);
        assert_eq!(info.archive_url, "https://example.invalid/v3.1.0/KeyTune-Setup.exe");
        assert_eq!(info.archive_size_bytes, 10);
        assert_eq!(info.checksum_name.as_deref(), Some(SETUP_CHECKSUM_NAME));
        assert_eq!(info.release_notes, "Notas v3.1.0");
        assert!(!info.prerelease);
    }

    #[test]
    fn an_alpha_tag_is_a_prerelease_even_when_not_marked() {
        let payload = release("v3.1.0-alpha.2", false, &RUST_FILES);
        assert!(update_info_from_payload(&payload, &context(false, "pt_BR"), &no_fetch).unwrap().prerelease);
    }

    #[test]
    fn portable_installs_never_fall_back_to_the_installer() {
        let payload = release("v3.1.0", false, &RUST_FILES);
        assert!(!has_archive(&payload, true));
        let error = update_info_from_payload(&payload, &context(true, "pt_BR"), &no_fetch).unwrap_err();
        assert_eq!(error, UpdateError::failed("Não foi encontrado o arquivo da atualização."));
        let files = [PORTABLE_NAME, PORTABLE_CHECKSUM_NAME, RUST_MARKER_NAME];
        let portable = release("v3.1.0", false, &files);
        assert!(has_archive(&portable, true));
        assert!(!has_archive(&portable, false));
        let info = update_info_from_payload(&portable, &context(true, "pt_BR"), &no_fetch).unwrap();
        assert_eq!(info.archive_name, PORTABLE_NAME);
        assert_eq!(info.checksum_name.as_deref(), Some(PORTABLE_CHECKSUM_NAME));
    }

    #[test]
    fn any_setup_executable_is_accepted_for_an_installed_copy() {
        let payload =
            release("v3.1.0", false, &["KeyTune-x64-Setup.exe", "KeyTune-x64-Setup.exe.sha256", RUST_MARKER_NAME]);
        assert!(has_archive(&payload, false));
        let info = update_info_from_payload(&payload, &context(false, "pt_BR"), &no_fetch).unwrap();
        assert_eq!(info.archive_name, "KeyTune-x64-Setup.exe");
    }

    #[test]
    fn a_release_waits_for_its_checksum_and_the_rust_marker() {
        assert!(has_archive(&release("v3.1.0", false, &RUST_FILES), false));
        assert!(!has_archive(&release("v3.1.0", false, &[SETUP_NAME, RUST_MARKER_NAME]), false));
        assert!(!has_archive(&release("v3.1.0", false, &[SETUP_NAME, SETUP_CHECKSUM_NAME]), false));
        // O checksum de outro arquivo não vale para este.
        let android = ["KeyTune-Setup.exe", "KeyTune-Android.apk.sha256", RUST_MARKER_NAME];
        assert!(!has_archive(&release("v3.1.0", false, &android), false));
        assert!(!has_archive(&json!({"tag_name": "v3.1.0"}), false));
    }

    #[test]
    fn the_notes_come_in_the_active_language() {
        let mut names = RUST_FILES.to_vec();
        names.push("release-notes.en.md");
        let payload = release("v3.1.0", false, &names);
        let english = |url: &str| -> Result<String> {
            assert_eq!(url, "https://example.invalid/v3.1.0/release-notes.en.md");
            Ok("  English notes \n".to_owned())
        };
        assert_eq!(
            update_info_from_payload(&payload, &context(false, "en"), &english).unwrap().release_notes,
            "English notes"
        );
        // O idioma do código usa o corpo e não baixa nada.
        let never = |_: &str| -> Result<String> { panic!("não devia baixar") };
        assert_eq!(
            update_info_from_payload(&payload, &context(false, "pt_BR"), &never).unwrap().release_notes,
            "Notas v3.1.0"
        );
        // Sem rede, ou sem o arquivo do idioma, vale o corpo.
        assert_eq!(
            update_info_from_payload(&payload, &context(false, "en"), &no_fetch).unwrap().release_notes,
            "Notas v3.1.0"
        );
        assert_eq!(
            update_info_from_payload(&payload, &context(false, "es"), &never).unwrap().release_notes,
            "Notas v3.1.0"
        );
        let empty = |_: &str| -> Result<String> { Ok("  ".to_owned()) };
        assert_eq!(
            update_info_from_payload(&payload, &context(false, "en"), &empty).unwrap().release_notes,
            "Notas v3.1.0"
        );
    }

    #[test]
    fn bad_releases_say_what_is_missing() {
        let fail =
            |payload: Value| update_info_from_payload(&payload, &context(false, "pt_BR"), &no_fetch).unwrap_err();
        assert_eq!(fail(json!({"assets": []})), UpdateError::failed("Não foi possível ler a versão mais recente."));
        assert_eq!(
            fail(json!({"tag_name": "v3.1.0"})),
            UpdateError::failed("Não foi possível ler os arquivos da atualização.")
        );
        assert_eq!(
            fail(json!({"tag_name": "v3.1.0", "assets": []})),
            UpdateError::failed("Não foi encontrado o arquivo da atualização.")
        );
        let no_url = json!({"tag_name": "v3.1.0", "assets": [{"name": SETUP_NAME, "browser_download_url": ""}]});
        assert_eq!(fail(no_url), UpdateError::failed("Não foi possível abrir o arquivo da atualização."));
    }

    #[test]
    fn the_checksum_is_the_first_64_hex_word() {
        let sum = "0123456789abcdef".repeat(4);
        assert_eq!(parse_checksum(&format!("{sum}  KeyTune-Setup.exe\n")), Some(sum.clone()));
        assert_eq!(parse_checksum(&format!("SHA256 ({sum})")), Some(sum.clone()));
        assert_eq!(parse_checksum(&format!("{}0", sum)), None);
        assert_eq!(parse_checksum(&"g".repeat(64)), None);
        assert_eq!(parse_checksum("curto"), None);
    }
}
