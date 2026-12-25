//! Pacotes portáteis (JavaScript): são guardados como bytes inertes e nunca
//! extraídos nem executados por aqui.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;
use zip::{CompressionMethod, ZipArchive};

use crate::manifest::{HostInfo, Permission, Permissions, PluginManifest, is_plugin_id};
use crate::marketplace::MarketplaceEntry;
use crate::registry::MANIFEST_NAME;
use crate::strict_json;
use crate::util::{is_sha256_hex, sha256_hex, utf16_units};

pub const MAX_ARCHIVE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_UNPACKED_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_MEMBERS: usize = 128;
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
pub const MAX_SCRIPT_BYTES: u64 = 256 * 1024;
pub const MAX_INSTALLED: usize = 64;
const EXTENSION: &str = ".ktplugin";
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

static STORE_LOCK: Mutex<()> = Mutex::new(());

/// O pacote não serve. O texto é técnico e em inglês, como no Python; quem
/// mostra à pessoa escolhe a frase em português.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageError(pub String);

impl std::fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for PackageError {}

type Result<T> = std::result::Result<T, PackageError>;

fn fail<T>(message: &str) -> Result<T> {
    Err(PackageError(message.to_owned()))
}

/// Um pacote já conferido, ainda desligado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InactivePackage {
    pub manifest: PluginManifest,
    pub sha256: String,
}

/// `(?i)(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\.|$)` no começo do texto.
fn starts_reserved(text: &str) -> bool {
    let upper = text.to_uppercase();
    RESERVED.iter().any(|name| upper.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')))
}

/// `[A-Za-z0-9_-][A-Za-z0-9_.-]{0,63}`
fn is_component(part: &str) -> bool {
    let bytes = part.as_bytes();
    let first = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    (1..=64).contains(&bytes.len()) && first(bytes[0]) && bytes[1..].iter().all(|byte| first(*byte) || *byte == b'.')
}

fn has_forbidden_character(value: &str) -> bool {
    value.chars().any(|c| {
        (c as u32) < 32
            || (127..=159).contains(&(c as u32))
            || "\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}".contains(c)
    })
}

fn strict_manifest(body: &str) -> Result<PluginManifest> {
    let invalid = || PackageError("invalid portable archive".to_owned());
    let data = strict_json::parse(body.as_bytes()).map_err(|_| invalid())?;
    let mandatory =
        ["id", "name", "version", "api_version", "entrypoint", "author", "runtime", "minimum_keytune_version"];
    let all_strings =
        data.as_object().is_some_and(|map| mandatory.iter().all(|key| map.get(*key).is_some_and(Value::is_string)));
    if !all_strings {
        return fail("portable manifest requires explicit string metadata");
    }
    if data.get("platforms").is_none() {
        return fail("missing portable platform metadata");
    }
    for (label, limit) in [("name", 120), ("author", 120), ("description", 2048)] {
        let value = match data.get(label) {
            None => "",
            Some(Value::String(text)) => text.as_str(),
            Some(_) => return fail("invalid display metadata"),
        };
        if utf16_units(value) > limit || has_forbidden_character(value) {
            return fail("invalid display metadata");
        }
    }
    PluginManifest::from_value(&data).map_err(|_| invalid())
}

struct Member {
    index: usize,
    size: u64,
}

fn validate_members(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<HashMap<String, Member>> {
    if archive.len() > MAX_MEMBERS {
        return fail("package exceeds content limits");
    }
    let mut sizes = Vec::new();
    for index in 0..archive.len() {
        sizes
            .push(archive.by_index_raw(index).map_err(|_| PackageError("invalid portable archive".to_owned()))?.size());
    }
    if sizes.iter().sum::<u64>() > MAX_UNPACKED_BYTES {
        return fail("package exceeds content limits");
    }
    let invalid = || PackageError("invalid archive member".to_owned());
    let mut files = HashMap::new();
    let mut paths: HashMap<String, (String, bool)> = HashMap::new();
    let mut explicit = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|_| PackageError("invalid portable archive".to_owned()))?;
        let original = String::from_utf8(entry.name_raw().to_vec()).map_err(|_| invalid())?;
        let is_dir = original.ends_with('/');
        let name = if is_dir { &original[..original.len() - 1] } else { original.as_str() };
        let parts: Vec<&str> = name.split('/').collect();
        let mode = (entry.external_attributes() >> 16) & 0o170000;
        let expected_mode = if is_dir { 0o040000 } else { 0o100000 };
        let method = entry.compression();
        let bad = name.chars().count() > 240
            || parts.len() > 8
            || parts.iter().any(|part| !is_component(part) || part.ends_with('.') || starts_reserved(part))
            || (mode != 0 && mode != expected_mode)
            || entry.encrypted()
            || !matches!(method, CompressionMethod::Stored | CompressionMethod::Deflated)
            || (is_dir && entry.size() != 0);
        if bad {
            return Err(invalid());
        }
        for end in 1..=parts.len() {
            let component_path = parts[..end].join("/");
            let directory = is_dir || end < parts.len();
            let key = component_path.to_lowercase();
            let value = (component_path, directory);
            if paths.get(&key).is_some_and(|seen| *seen != value) {
                return fail("conflicting archive paths");
            }
            paths.insert(key, value);
        }
        if !explicit.insert(name.to_owned()) {
            return fail("duplicate archive member");
        }
        if !is_dir {
            files.insert(name.to_owned(), Member { index, size: entry.size() });
        }
    }
    Ok(files)
}

fn bounded_read(archive: &mut ZipArchive<Cursor<&[u8]>>, member: Option<&Member>, maximum: u64) -> Result<Vec<u8>> {
    let Some(member) = member.filter(|member| member.size <= maximum) else {
        return fail("required package member is missing or too large");
    };
    let entry = archive.by_index(member.index).map_err(|_| PackageError("invalid portable archive".to_owned()))?;
    let mut content = Vec::new();
    entry
        .take(maximum + 1)
        .read_to_end(&mut content)
        .map_err(|_| PackageError("invalid portable archive".to_owned()))?;
    if content.len() as u64 != member.size {
        return fail("package member size does not match its directory record");
    }
    Ok(content)
}

/// O lugar onde este programa roda, para conferir a compatibilidade.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub platform: &'a str,
    pub api_version: &'a str,
    pub keytune_version: &'a str,
}

impl<'a> Target<'a> {
    pub fn windows(keytune_version: &'a str) -> Self {
        Self { platform: "windows", api_version: "3.0", keytune_version }
    }
}

fn inspect_inner(
    payload: &[u8],
    target: Target,
    catalog: Option<&MarketplaceEntry>,
) -> Result<(InactivePackage, Vec<u8>)> {
    if payload.is_empty() || payload.len() > MAX_ARCHIVE_BYTES {
        return fail("archive size is invalid");
    }
    let digest = sha256_hex(payload);
    if let Some(entry) = catalog {
        if entry.sha256 != digest {
            return fail("catalog checksum mismatch");
        }
        if entry.api_version.is_none() || entry.minimum_keytune_version.is_none() {
            return fail("portable catalog entry lacks compatibility metadata");
        }
    }
    let invalid = || PackageError("invalid portable archive".to_owned());
    let mut archive = ZipArchive::new(Cursor::new(payload)).map_err(|_| invalid())?;
    let files = validate_members(&mut archive)?;
    let body = bounded_read(&mut archive, files.get(MANIFEST_NAME), MAX_MANIFEST_BYTES)?;
    let body = String::from_utf8(body).map_err(|_| invalid())?;
    let manifest = strict_manifest(&body)?;
    if starts_reserved(&manifest.id) || manifest.id.ends_with('.') {
        return fail("invalid plugin id");
    }
    if manifest.runtime != "javascript" || manifest.isolation != "sandbox" {
        return fail("not a portable JavaScript package");
    }
    let host = HostInfo {
        platform: target.platform,
        api_version: target.api_version,
        keytune_version: target.keytune_version,
        runtimes: &["javascript"],
    };
    if let Some(error) = manifest.compatibility_error(&host) {
        return Err(PackageError(error));
    }
    if let Some(entry) = catalog {
        entry.validate_manifest(&manifest).map_err(|error| PackageError(error.0))?;
    }
    let source = bounded_read(&mut archive, files.get(manifest.entrypoint.as_str()), MAX_SCRIPT_BYTES)?;
    let script = std::str::from_utf8(&source).map_err(|_| invalid())?;
    if script.trim().is_empty() || source.contains(&0) {
        return fail("invalid script bytes");
    }
    // Lê tudo até o fim: é aí que a leitura confere o CRC de cada arquivo.
    for member in files.values() {
        let entry = archive.by_index(member.index).map_err(|_| invalid())?;
        let mut sink = std::io::sink();
        let copied = std::io::copy(&mut entry.take(member.size + 1), &mut sink).map_err(|_| invalid())?;
        if copied != member.size {
            return fail("package contents did not pass archive checks");
        }
    }
    Ok((InactivePackage { manifest, sha256: digest }, source))
}

pub fn inspect_package(payload: &[u8], target: Target, catalog: Option<&MarketplaceEntry>) -> Result<InactivePackage> {
    inspect_inner(payload, target, catalog).map(|(package, _source)| package)
}

/// Se o plugin cabe numa tela portátil: só `ui.view`, com ou sem `playback.read`.
pub fn supports_portable_view(manifest: &PluginManifest) -> bool {
    let view: Permissions = [Permission::UiView].into_iter().collect();
    let view_and_playback: Permissions = [Permission::UiView, Permission::PlaybackRead].into_iter().collect();
    manifest.runtime == "javascript"
        && manifest.isolation == "sandbox"
        && manifest.api_version == "3.0"
        && manifest.network_origins.is_empty()
        && (manifest.permissions == view || manifest.permissions == view_and_playback)
}

#[cfg(windows)]
fn is_reparse_point(info: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    info.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_info: &fs::Metadata) -> bool {
    false
}

/// Se é de verdade uma pasta (ou arquivo) e não um atalho nem junção.
fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|info| info.is_dir() && !info.file_type().is_symlink() && !is_reparse_point(&info))
}

fn invalid_id(plugin_id: &str) -> bool {
    !is_plugin_id(plugin_id) || starts_reserved(plugin_id) || plugin_id.ends_with('.')
}

fn read_limited(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut payload = Vec::new();
    fs::File::open(path)?.take(MAX_ARCHIVE_BYTES as u64 + 1).read_to_end(&mut payload)?;
    Ok(payload)
}

/// Lê o arquivo guardado, conferindo que é arquivo comum e do tamanho certo.
fn stored_bytes(target: &Path, changed: &str) -> Result<Option<Vec<u8>>> {
    let info = match fs::symlink_metadata(target) {
        Ok(info) => info,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return fail("invalid entry in plugin storage"),
    };
    if !info.is_file()
        || info.file_type().is_symlink()
        || is_reparse_point(&info)
        || info.len() > MAX_ARCHIVE_BYTES as u64
    {
        return fail("invalid entry in plugin storage");
    }
    let payload = read_limited(target).map_err(|_| PackageError("invalid entry in plugin storage".to_owned()))?;
    if payload.len() as u64 != info.len() {
        return fail(changed);
    }
    Ok(Some(payload))
}

/// Lê o pacote revisado, sem extrair nada em disco. Devolve o manifesto e o código.
pub fn source_for_view(
    store: &Path,
    plugin_id: &str,
    approved_sha256: &str,
    keytune_version: &str,
) -> Result<(PluginManifest, Vec<u8>)> {
    if invalid_id(plugin_id) {
        return fail("invalid plugin id");
    }
    if !is_sha256_hex(approved_sha256) {
        return fail("invalid approval checksum");
    }
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !is_real_dir(store) {
        return fail("invalid plugin storage");
    }
    let target = store.join(format!("{plugin_id}{EXTENSION}"));
    let payload = match stored_bytes(&target, "installed plugin changed after review")? {
        Some(payload) if !payload.is_empty() => payload,
        _ => return fail("invalid entry in plugin storage"),
    };
    if sha256_hex(&payload) != approved_sha256 {
        return fail("installed plugin changed after review");
    }
    let (package, source) = inspect_inner(&payload, Target::windows(keytune_version), None)?;
    if package.manifest.id != plugin_id || !supports_portable_view(&package.manifest) {
        return fail("plugin cannot run as a portable view");
    }
    Ok((package.manifest, source))
}

fn current_digest(target: &Path) -> Result<Option<String>> {
    Ok(stored_bytes(target, "installed plugin changed during review")?.map(|payload| sha256_hex(&payload)))
}

fn installed_count(store: &Path) -> usize {
    fs::read_dir(store)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.file_name().to_string_lossy().ends_with(EXTENSION))
                .count()
        })
        .unwrap_or(0)
}

/// Guarda o ZIP aprovado numa pasta do programa, fora do registro de plugins ativos.
pub fn store_inactive(
    payload: &[u8],
    store: &Path,
    approved_sha256: &str,
    keytune_version: &str,
    catalog: Option<&MarketplaceEntry>,
    replace_sha256: Option<&str>,
) -> Result<InactivePackage> {
    let inspected = inspect_package(payload, Target::windows(keytune_version), catalog)?;
    if inspected.sha256 != approved_sha256 {
        return fail("archive changed after approval");
    }
    let target = store.join(format!("{}{EXTENSION}", inspected.manifest.id));
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    fs::create_dir_all(store).map_err(|_| PackageError("invalid plugin storage".to_owned()))?;
    if !is_real_dir(store) {
        return fail("invalid plugin storage");
    }
    let previous = current_digest(&target)?;
    if previous.as_deref() != replace_sha256 {
        return fail("installed plugin changed or replacement was not approved");
    }
    if previous.is_none() && installed_count(store) >= MAX_INSTALLED {
        return fail("too many installed plugins");
    }
    let failed = |_: std::io::Error| PackageError("invalid plugin storage".to_owned());
    let mut temporary = tempfile::Builder::new().prefix(".portable-").tempfile_in(store).map_err(failed)?;
    temporary.write_all(payload).map_err(failed)?;
    temporary.as_file().sync_all().map_err(failed)?;
    temporary.persist(&target).map_err(|error| failed(error.error))?;
    Ok(inspected)
}

/// Tira o pacote guardado, se for o mesmo que a pessoa revisou. `false` se não havia.
pub fn remove_inactive(store: &Path, plugin_id: &str, approved_sha256: &str) -> Result<bool> {
    if invalid_id(plugin_id) {
        return fail("invalid plugin id");
    }
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if fs::symlink_metadata(store).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) {
        return Ok(false);
    }
    if !is_real_dir(store) {
        return fail("invalid plugin storage");
    }
    let target = store.join(format!("{plugin_id}{EXTENSION}"));
    let Some(current) = current_digest(&target)? else { return Ok(false) };
    if current != approved_sha256 {
        return fail("installed plugin changed after approval");
    }
    fs::remove_file(&target).map_err(|_| PackageError("invalid entry in plugin storage".to_owned()))?;
    Ok(true)
}

/// Os pacotes guardados, sem entrar no registro de plugins Python.
pub fn list_inactive(store: &Path, keytune_version: &str) -> Result<Vec<InactivePackage>> {
    let _guard = STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if fs::symlink_metadata(store).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) {
        return Ok(Vec::new());
    }
    if !is_real_dir(store) {
        return fail("invalid plugin storage");
    }
    let mut targets: Vec<PathBuf> = fs::read_dir(store)
        .map(|entries| entries.filter_map(|entry| entry.ok()).map(|entry| entry.path()).collect())
        .unwrap_or_default();
    targets.retain(|path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(EXTENSION)));
    targets.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()));
    let mut packages = Vec::new();
    for target in targets.into_iter().take(MAX_INSTALLED) {
        let Ok(Some(payload)) = stored_bytes(&target, "installed plugin changed during review") else { continue };
        let Ok(package) = inspect_package(&payload, Target::windows(keytune_version), None) else { continue };
        let expected_name = format!("{}{EXTENSION}", package.manifest.id);
        if target.file_name().is_some_and(|name| name.to_string_lossy() == expected_name) {
            packages.push(package);
        }
    }
    Ok(packages)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use zip::write::SimpleFileOptions;

    pub const SCRIPT: &str = "throw new Error('Archive inspection must never execute a plugin');";

    pub fn manifest() -> Value {
        json!({
            "id": "example-source", "name": "Example Source", "author": "Example", "version": "1.0.0",
            "runtime": "javascript", "platforms": ["windows", "android"], "minimum_keytune_version": "3.0.0",
            "api_version": "3.0", "entrypoint": "plugin.mjs"
        })
    }

    pub fn with(changes: Value) -> Value {
        let mut value = manifest();
        for (key, item) in changes.as_object().unwrap() {
            value[key] = item.clone();
        }
        value
    }

    pub fn pack_with(manifest_text: &str, script: &[u8], extra: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file(MANIFEST_NAME, options).unwrap();
        writer.write_all(manifest_text.as_bytes()).unwrap();
        writer.start_file("plugin.mjs", options).unwrap();
        writer.write_all(script).unwrap();
        for (name, data) in extra {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    pub fn pack(manifest: &Value) -> Vec<u8> {
        pack_with(&manifest.to_string(), SCRIPT.as_bytes(), &[])
    }

    fn inspect(payload: &[u8]) -> Result<InactivePackage> {
        inspect_package(payload, Target::windows("3.0.0"), None)
    }

    #[test]
    fn checked_in_fixture_is_cross_platform() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/plugins/portable-source");
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored).unix_permissions(0o644);
        for (name, file) in [(MANIFEST_NAME, "keytune-plugin.preview.json"), ("plugin.mjs", "plugin.mjs")] {
            writer.start_file(name, options).unwrap();
            writer.write_all(&fs::read(source.join(file)).unwrap()).unwrap();
        }
        let package = writer.finish().unwrap().into_inner();
        let native = inspect(&package).unwrap();
        let android = inspect_package(
            &package,
            Target { platform: "android", api_version: "3.0", keytune_version: "3.0.0" },
            None,
        )
        .unwrap();
        assert_eq!(native, android);
        assert_eq!(native.manifest.id, "org.keytune.example.public-archive");
    }

    #[test]
    fn inert_archive_stays_compressed_outside_the_plugin_directory() {
        let data = pack_with(&manifest().to_string(), SCRIPT.as_bytes(), &[("assets/info.txt", b"hello")]);
        let seen = inspect(&data).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("inactive");
        assert_eq!(store_inactive(&data, &store, &seen.sha256, "3.0.0", None, None).unwrap(), seen);
        let names: Vec<_> = fs::read_dir(&store).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["example-source.ktplugin"]);
        assert_eq!(fs::read(store.join("example-source.ktplugin")).unwrap(), data);
        assert_eq!(list_inactive(&store, "3.0.0").unwrap(), vec![seen]);
    }

    #[test]
    fn approval_applies_only_to_the_same_bytes() {
        let digest = inspect(&pack(&manifest())).unwrap().sha256;
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("inactive");
        let other = pack_with(&manifest().to_string(), format!("{SCRIPT}\n").as_bytes(), &[]);
        let error = store_inactive(&other, &store, &digest, "3.0.0", None, None).unwrap_err();
        assert!(error.0.contains("changed after approval"));
        assert!(!store.exists());
    }

    #[test]
    fn replace_and_remove_require_review_of_the_installed_digest() {
        let first = pack(&manifest());
        let update = pack(&with(json!({"version": "1.0.1"})));
        let (a, b) = (inspect(&first).unwrap(), inspect(&update).unwrap());
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path();
        store_inactive(&first, store, &a.sha256, "3.0.0", None, None).unwrap();
        let error = store_inactive(&update, store, &b.sha256, "3.0.0", None, None).unwrap_err();
        assert!(error.0.contains("replacement was not approved"));
        store_inactive(&update, store, &b.sha256, "3.0.0", None, Some(&a.sha256)).unwrap();
        let error = remove_inactive(store, &b.manifest.id, &a.sha256).unwrap_err();
        assert!(error.0.contains("changed after approval"));
        assert_eq!(remove_inactive(store, &b.manifest.id, &b.sha256), Ok(true));
        assert_eq!(remove_inactive(store, &b.manifest.id, &b.sha256), Ok(false));
    }

    #[test]
    fn paths_and_non_regular_entries_are_rejected() {
        let examples: [&[(&str, &[u8])]; 6] = [
            &[("../outside", b"a")],
            &[("C:windows", b"b")],
            &[("assets/CON.txt", b"c")],
            &[("assets/a", b"d"), ("Assets/b", b"e")],
            &[("assets", b"f"), ("assets/b", b"g")],
            &[("a//b", b"h")],
        ];
        for paths in examples {
            let data = pack_with(&manifest().to_string(), SCRIPT.as_bytes(), paths);
            assert!(inspect(&data).is_err(), "{paths:?}");
        }
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        writer.start_file(MANIFEST_NAME, options).unwrap();
        writer.write_all(manifest().to_string().as_bytes()).unwrap();
        writer.start_file("plugin.mjs", options).unwrap();
        writer.write_all(SCRIPT.as_bytes()).unwrap();
        writer.add_symlink("assets/link", "target", options).unwrap();
        let data = writer.finish().unwrap().into_inner();
        assert!(inspect(&data).is_err());
    }

    #[test]
    fn profile_and_catalog_metadata_are_validated() {
        let data = pack(&manifest());
        let entry = |changes: Value| {
            let mut value = json!({
                "id": "example-source", "name": "Example Source", "author": "Example", "version": "1.0.0",
                "runtime": "javascript", "platforms": ["windows", "android"], "minimum_keytune_version": "3.0.0",
                "api_version": "3.0", "download_url": "https://archive.example/source.ktplugin",
                "sha256": sha256_hex(&data)
            });
            for (key, item) in changes.as_object().unwrap() {
                value[key] = item.clone();
            }
            MarketplaceEntry::from_value(&value).unwrap()
        };
        let good = inspect_package(&data, Target::windows("3.0.0"), Some(&entry(json!({})))).unwrap();
        assert_eq!(good.manifest.id, "example-source");
        for invalid in [json!({"version": "1.0.1"}), json!({"sha256": "0".repeat(64)})] {
            assert!(inspect_package(&data, Target::windows("3.0.0"), Some(&entry(invalid))).is_err());
        }
        assert!(inspect(&pack(&with(json!({"platforms": ["android"]})))).is_err());
        let legacy = MarketplaceEntry::from_value(&json!({
            "id": "example-source", "name": "x", "author": "x", "version": "1.0.0",
            "download_url": "https://a.example/x.ktplugin", "sha256": sha256_hex(&data)
        }))
        .unwrap();
        let error = inspect_package(&data, Target::windows("3.0.0"), Some(&legacy)).unwrap_err();
        assert!(error.0.contains("lacks compatibility metadata"));
    }

    #[test]
    fn oversize_and_malformed_packages_are_rejected() {
        let text = manifest().to_string();
        let mut repeated = text[..text.len() - 1].to_owned();
        repeated.push_str(",\"id\":\"other\"}");
        let mut no_minimum = manifest();
        no_minimum.as_object_mut().unwrap().remove("minimum_keytune_version");
        let cases = [
            pack_with(&text, &vec![b'a'; 262_145], &[]),
            pack_with(&text, b"\xff", &[]),
            pack_with(&text, b"  ", &[]),
            pack_with(&repeated, SCRIPT.as_bytes(), &[]),
            pack_with(&no_minimum.to_string(), SCRIPT.as_bytes(), &[]),
            pack_with(&text, b"a\x00b", &[]),
        ];
        for data in cases {
            assert!(inspect(&data).is_err());
        }
        assert!(inspect(b"").is_err());
        assert!(inspect(b"isto nao e um zip").is_err());
        assert!(inspect(&vec![0u8; MAX_ARCHIVE_BYTES + 1]).is_err());
    }

    #[test]
    fn display_metadata_is_limited_and_clean() {
        for changes in [
            json!({"name": "x".repeat(121)}),
            json!({"name": "Linha\nnova"}),
            json!({"author": "Autor\u{202e}"}),
            json!({"description": 5}),
            json!({"description": "d".repeat(2049)}),
        ] {
            assert!(inspect(&pack(&with(changes.clone()))).is_err(), "{changes}");
        }
        assert!(inspect(&pack(&with(json!({"name": "x".repeat(120), "description": "d".repeat(2048)})))).is_ok());
        assert!(inspect(&pack(&with(json!({"id": "con"})))).is_err());
        assert!(
            inspect(&pack(&with(
                json!({"runtime": "python", "platforms": ["windows"], "entrypoint": "plugin:Plugin"})
            )))
            .is_err()
        );
    }

    #[test]
    fn view_support_depends_on_permissions() {
        let parse = |changes: Value| PluginManifest::from_value(&with(changes)).unwrap();
        assert!(supports_portable_view(&parse(json!({"permissions": ["ui.view"]}))));
        assert!(supports_portable_view(&parse(json!({"permissions": ["ui.view", "playback.read"]}))));
        assert!(!supports_portable_view(&parse(json!({"permissions": ["ui.view", "network"]}))));
        assert!(!supports_portable_view(&parse(json!({}))));
        assert!(!supports_portable_view(&parse(json!({"permissions": ["ui.view"], "api_version": "2.0"}))));
    }

    #[test]
    fn view_source_is_read_from_the_exact_reviewed_bytes() {
        let data = pack(&with(json!({"permissions": ["ui.view"]})));
        let digest = inspect(&data).unwrap().sha256;
        let folder = tempfile::tempdir().unwrap();
        store_inactive(&data, folder.path(), &digest, "3.0.0", None, None).unwrap();
        let (manifest, source) = source_for_view(folder.path(), "example-source", &digest, "3.0.0").unwrap();
        assert_eq!(manifest.id, "example-source");
        assert_eq!(source, SCRIPT.as_bytes());
        let error = source_for_view(folder.path(), "example-source", &"0".repeat(64), "3.0.0").unwrap_err();
        assert!(error.0.contains("changed after review"));
        assert!(source_for_view(folder.path(), "../x", &digest, "3.0.0").is_err());
        assert!(source_for_view(folder.path(), "example-source", "ABC", "3.0.0").is_err());
        // Sem permissão de tela: o pacote guardado não abre como tela.
        let plain = pack(&with(json!({"id": "plain-source"})));
        let plain_digest = inspect(&plain).unwrap().sha256;
        store_inactive(&plain, folder.path(), &plain_digest, "3.0.0", None, None).unwrap();
        let error = source_for_view(folder.path(), "plain-source", &plain_digest, "3.0.0").unwrap_err();
        assert!(error.0.contains("cannot run as a portable view"));
    }
}
