//! Instalação de pacotes `.ktplugin` com conferência de SHA-256, tudo ou nada.

use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::Value;
use zip::ZipArchive;

use crate::manifest::{PluginManifest, is_plugin_id};
use crate::net::{self, Call, NetError};
use crate::registry::MANIFEST_NAME;
use crate::util::sha256_hex;

pub const MAX_ARCHIVE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_EXTRACTED_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_FILES: usize = 2000;
const MANIFEST_LIMIT: u64 = 64 * 1024;
const RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A instalação falhou. O texto já está pronto para a pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallationError(pub String);

impl std::fmt::Display for InstallationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for InstallationError {}

type Result<T> = std::result::Result<T, InstallationError>;

fn fail<T>(message: String) -> Result<T> {
    Err(InstallationError(message))
}

fn invalid_package(error: impl std::fmt::Display) -> InstallationError {
    InstallationError(tr!("Pacote de plugin inválido: {error}", error = error))
}

/// Um nome de pacote é inseguro se sai da pasta, usa nomes reservados do Windows
/// ou pode colidir com outro só por diferença de maiúsculas.
fn is_unsafe_component(part: &str) -> bool {
    let base = part.trim_end_matches([' ', '.']).split('.').next().unwrap_or("").to_uppercase();
    part.contains(':') || RESERVED_NAMES.contains(&base.as_str()) || part != part.trim_end_matches([' ', '.'])
}

/// Um membro do pacote, já conferido.
struct Member {
    index: usize,
    name: String,
    is_dir: bool,
}

const SYMLINK: u32 = 0o120000;
const FILE_TYPE_MASK: u32 = 0o170000;

fn safe_members<R: Read + std::io::Seek>(archive: &mut ZipArchive<R>) -> Result<Vec<Member>> {
    let unsafe_paths = || InstallationError(tr("O pacote contém caminhos inseguros."));
    let mut total = 0u64;
    if archive.len() > MAX_FILES {
        return fail(tr("O pacote excede os limites de segurança."));
    }
    for index in 0..archive.len() {
        total += archive.by_index_raw(index).map_err(invalid_package)?.size();
    }
    if total > MAX_EXTRACTED_BYTES {
        return fail(tr("O pacote excede os limites de segurança."));
    }
    let mut seen = HashSet::new();
    let mut members = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(invalid_package)?;
        let raw = entry.name_raw();
        if raw.contains(&0) || raw.contains(&b'\\') {
            return Err(unsafe_paths());
        }
        let filename = entry.name().map_err(invalid_package)?.into_owned();
        let components: Vec<&str> = filename.split('/').filter(|part| !part.is_empty() && *part != ".").collect();
        let normalized = components.join("/");
        let is_link = (entry.external_attributes() >> 16) & FILE_TYPE_MASK == SYMLINK;
        let key = normalized.to_lowercase();
        if normalized.is_empty()
            || filename.starts_with('/')
            || components.contains(&"..")
            || components.iter().any(|part| is_unsafe_component(part))
            || seen.contains(&key)
            || is_link
            || entry.encrypted()
        {
            return Err(unsafe_paths());
        }
        seen.insert(key);
        members.push(Member { index, is_dir: entry.is_dir(), name: filename });
    }
    Ok(members)
}

fn read_limited(archive: &mut ZipArchive<Cursor<&[u8]>>, index: usize, limit: u64) -> Result<Vec<u8>> {
    let entry = archive.by_index(index).map_err(invalid_package)?;
    let mut content = Vec::new();
    entry.take(limit + 1).read_to_end(&mut content).map_err(invalid_package)?;
    if content.len() as u64 > limit {
        return fail(tr("O manifesto do plugin excede 64 KB."));
    }
    Ok(content)
}

fn inspect_zip(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<PluginManifest> {
    let members = safe_members(archive)?;
    let names: HashSet<&str> =
        members.iter().filter(|member| !member.is_dir).map(|member| member.name.as_str()).collect();
    let Some(manifest_member) = members.iter().find(|member| member.name == MANIFEST_NAME && !member.is_dir) else {
        return fail(tr!("O pacote não contém {name} na raiz.", name = MANIFEST_NAME));
    };
    let content = read_limited(archive, manifest_member.index, MANIFEST_LIMIT)?;
    let value: Value =
        serde_json::from_slice(content.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&content)).map_err(invalid_package)?;
    let manifest = PluginManifest::from_value(&value).map_err(invalid_package)?;
    let has_entrypoint = if manifest.runtime == "python" {
        let module = manifest.entrypoint.split(':').next().unwrap_or("").replace('.', "/");
        names.contains(format!("{module}.py").as_str()) || names.contains(format!("{module}/__init__.py").as_str())
    } else {
        names.contains(manifest.entrypoint.as_str())
    };
    if !has_entrypoint {
        return fail(tr("O entrypoint declarado não existe no pacote."));
    }
    Ok(manifest)
}

fn archive_bytes(path: &Path) -> Result<Vec<u8>> {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut content = Vec::new();
        fs::File::open(path)?.take(MAX_ARCHIVE_BYTES + 1).read_to_end(&mut content)?;
        Ok(content)
    };
    let content = read().map_err(invalid_package)?;
    if content.len() as u64 > MAX_ARCHIVE_BYTES {
        return fail(tr("O pacote excede o limite de 50 MB."));
    }
    Ok(content)
}

fn verify_content(content: &[u8], expected_sha256: Option<&str>) -> Result<(PluginManifest, String)> {
    let digest = sha256_hex(content);
    if expected_sha256.is_some_and(|expected| digest != expected.to_lowercase()) {
        return fail(tr("O SHA-256 do pacote não corresponde ao esperado."));
    }
    let mut archive = ZipArchive::new(Cursor::new(content)).map_err(invalid_package)?;
    Ok((inspect_zip(&mut archive)?, digest))
}

/// O manifesto e o SHA-256 do mesmo arquivo lido uma vez só.
pub fn verify_archive(path: &Path, expected_sha256: Option<&str>) -> Result<(PluginManifest, String)> {
    verify_content(&archive_bytes(path)?, expected_sha256)
}

pub fn inspect_archive(path: &Path) -> Result<PluginManifest> {
    Ok(verify_archive(path, None)?.0)
}

/// O que o catálogo prometeu sobre o pacote, para conferir depois de ler.
#[derive(Debug, Clone, Default)]
pub struct Expected<'a> {
    pub sha256: Option<&'a str>,
    pub plugin_id: Option<&'a str>,
    pub version: Option<&'a str>,
}

fn extract(content: &[u8], staging: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(content)).map_err(invalid_package)?;
    let members = safe_members(&mut archive)?;
    let mut written = 0u64;
    for member in members {
        let relative: PathBuf = member.name.split('/').filter(|part| !part.is_empty() && *part != ".").collect();
        let target = staging.join(&relative);
        if member.is_dir {
            fs::create_dir_all(&target).map_err(invalid_package)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(invalid_package)?;
        }
        let entry = archive.by_index(member.index).map_err(invalid_package)?;
        let mut file = fs::File::create(&target).map_err(invalid_package)?;
        let mut limited = entry.take(MAX_EXTRACTED_BYTES - written + 1);
        let copied = std::io::copy(&mut limited, &mut file).map_err(invalid_package)?;
        file.flush().map_err(invalid_package)?;
        written += copied;
        if written > MAX_EXTRACTED_BYTES {
            return fail(tr("O pacote excede os limites de segurança."));
        }
    }
    Ok(())
}

/// Instala o pacote em `plugins_dir/<id>`. Se algo falhar, a versão que estava
/// instalada volta como estava.
pub fn install_archive(path: &Path, plugins_dir: &Path, expected: &Expected) -> Result<PluginManifest> {
    // Confere e extrai exatamente os mesmos bytes, mesmo que o arquivo mude no disco
    // entre a aprovação e a publicação na pasta dos plugins.
    let content = archive_bytes(path)?;
    let (manifest, _digest) = verify_content(&content, expected.sha256)?;
    if expected.plugin_id.is_some_and(|id| !id.is_empty() && manifest.id != id) {
        return fail(tr("O id do pacote não corresponde à entrada selecionada no catálogo."));
    }
    if expected.version.is_some_and(|version| !version.is_empty() && manifest.version != version) {
        return fail(tr("A versão do pacote não corresponde à entrada selecionada no catálogo."));
    }
    fs::create_dir_all(plugins_dir).map_err(invalid_package)?;
    let destination = plugins_dir.join(&manifest.id);
    let staging = tempfile::Builder::new()
        .prefix(&format!(".{}-", manifest.id))
        .tempdir_in(plugins_dir)
        .map_err(invalid_package)?;
    extract(&content, staging.path())?;
    let backup = plugins_dir.join(format!(".{}.backup", manifest.id));
    if backup.exists() {
        fs::remove_dir_all(&backup).map_err(invalid_package)?;
    }
    let had_previous = destination.exists();
    if had_previous {
        fs::rename(&destination, &backup).map_err(invalid_package)?;
    }
    let published = fs::rename(staging.path(), &destination);
    match published {
        Ok(()) => {
            // A pasta de preparo já virou o plugin; não há mais o que apagar.
            let _ = staging.keep();
            let _ = fs::remove_dir_all(&backup);
            Ok(manifest)
        }
        Err(error) => {
            if had_previous && backup.exists() {
                let _ = fs::remove_dir_all(&destination);
                let _ = fs::rename(&backup, &destination);
            }
            let _ = fs::remove_dir_all(&backup);
            Err(invalid_package(error))
        }
    }
}

/// Baixa o pacote para `output`, só por HTTPS e até 50 MB.
pub fn download_package(url: &str, output: &Path, timeout: Duration) -> Result<PathBuf> {
    if !url.starts_with("https://") {
        return fail(tr("Downloads de plugins devem usar HTTPS."));
    }
    let call = Call {
        method: "GET",
        url,
        headers: &[],
        body: None,
        timeout,
        max_bytes: MAX_ARCHIVE_BYTES,
        redirects: 5,
        https_only: true,
        user_agent: crate::net::MARKETPLACE_AGENT,
    };
    let reply = net::fetch(&call).map_err(|error| match error {
        NetError::TooLarge => InstallationError(tr("O download excede o limite de 50 MB.")),
        NetError::Failed(detail) => {
            InstallationError(tr!("Não foi possível acessar o marketplace: {error}", error = detail))
        }
    })?;
    if !reply.url.starts_with("https://") {
        return fail(tr("O download foi redirecionado para uma conexão não segura."));
    }
    if !(200..300).contains(&reply.status) {
        return fail(tr!("Não foi possível acessar o marketplace: {error}", error = format!("HTTP {}", reply.status)));
    }
    fs::write(output, &reply.body).map_err(invalid_package)?;
    Ok(output.to_path_buf())
}

/// Apaga a pasta do plugin. `false` se ele não estava instalado.
pub fn uninstall_plugin(plugin_id: &str, plugins_dir: &Path) -> Result<bool> {
    if !is_plugin_id(plugin_id) {
        return fail(tr("Id de plugin inválido."));
    }
    let target = plugins_dir.join(plugin_id);
    if !target.is_dir() {
        return Ok(false);
    }
    fs::remove_dir_all(&target).map_err(invalid_package)?;
    Ok(true)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use zip::write::SimpleFileOptions;

    pub fn manifest_bytes(changes: Value) -> Vec<u8> {
        serde_json::to_vec(&crate::manifest::tests::sample(changes)).unwrap()
    }

    pub fn package(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            writer.start_file(*name, SimpleFileOptions::default()).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    pub fn valid_package(changes: Value) -> Vec<u8> {
        package(&[(MANIFEST_NAME, &manifest_bytes(changes)), ("plugin.py", b"class Plugin: pass\n")])
    }

    fn write_package(folder: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = folder.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn valid_package_installs_and_replaces_the_old_version() {
        let folder = tempfile::tempdir().unwrap();
        let plugins = folder.path().join("plugins");
        let path = write_package(folder.path(), "a.ktplugin", &valid_package(json!({})));
        let digest = sha256_hex(&fs::read(&path).unwrap());
        let expected = Expected {
            sha256: Some(&digest.to_uppercase()),
            plugin_id: Some("org.test.plugin"),
            version: Some("1.0.0"),
        };
        let manifest = install_archive(&path, &plugins, &expected).unwrap();
        assert_eq!(manifest.id, "org.test.plugin");
        assert!(plugins.join("org.test.plugin/plugin.py").is_file());

        let newer = write_package(folder.path(), "b.ktplugin", &valid_package(json!({"version": "1.1.0"})));
        let manifest = install_archive(&newer, &plugins, &Expected::default()).unwrap();
        assert_eq!(manifest.version, "1.1.0");
        let leftovers: Vec<_> = fs::read_dir(&plugins).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(leftovers, ["org.test.plugin"], "sem pasta de preparo nem backup");
    }

    #[test]
    fn checksum_id_and_version_must_match() {
        let folder = tempfile::tempdir().unwrap();
        let plugins = folder.path().join("plugins");
        let path = write_package(folder.path(), "a.ktplugin", &valid_package(json!({})));
        let bad = |expected: Expected| install_archive(&path, &plugins, &expected).unwrap_err().0;
        assert_eq!(
            bad(Expected { sha256: Some(&"0".repeat(64)), ..Default::default() }),
            "O SHA-256 do pacote não corresponde ao esperado."
        );
        assert_eq!(
            bad(Expected { plugin_id: Some("outro.plugin"), ..Default::default() }),
            "O id do pacote não corresponde à entrada selecionada no catálogo."
        );
        assert_eq!(
            bad(Expected { version: Some("9.9.9"), ..Default::default() }),
            "A versão do pacote não corresponde à entrada selecionada no catálogo."
        );
        assert!(!plugins.join("org.test.plugin").exists());
    }

    #[test]
    fn unsafe_names_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let manifest = manifest_bytes(json!({}));
        let cases: [&str; 9] = [
            "../evil.py",
            "/absolute.py",
            "dir/../../evil.py",
            "CON.txt",
            "dir/aux",
            "bad:name.py",
            "trailing.",
            "space ",
            "a\\b.py",
        ];
        for name in cases {
            let bytes = package(&[(MANIFEST_NAME, &manifest), ("plugin.py", b"x"), (name, b"x")]);
            let path = write_package(folder.path(), "bad.ktplugin", &bytes);
            let error = inspect_archive(&path).unwrap_err().0;
            assert_eq!(error, "O pacote contém caminhos inseguros.", "{name}");
        }
        let bytes = package(&[(MANIFEST_NAME, &manifest), ("plugin.py", b"x"), ("Plugin.PY", b"y")]);
        let path = write_package(folder.path(), "case.ktplugin", &bytes);
        assert_eq!(inspect_archive(&path).unwrap_err().0, "O pacote contém caminhos inseguros.");
    }

    #[test]
    fn manifest_and_entrypoint_are_checked() {
        let folder = tempfile::tempdir().unwrap();
        let check = |files: &[(&str, &[u8])]| {
            let path = write_package(folder.path(), "x.ktplugin", &package(files));
            inspect_archive(&path).unwrap_err().0
        };
        assert_eq!(check(&[("plugin.py", b"x")]), "O pacote não contém keytune-plugin.json na raiz.");
        assert_eq!(
            check(&[(MANIFEST_NAME, &manifest_bytes(json!({})))]),
            "O entrypoint declarado não existe no pacote."
        );
        let big = vec![b' '; 70 * 1024];
        assert_eq!(check(&[(MANIFEST_NAME, &big), ("plugin.py", b"x")]), "O manifesto do plugin excede 64 KB.");
        assert!(check(&[(MANIFEST_NAME, b"{}"), ("plugin.py", b"x")]).starts_with("Pacote de plugin inválido: "));
        let path = write_package(folder.path(), "y.ktplugin", b"isto nao e zip");
        assert!(inspect_archive(&path).unwrap_err().0.starts_with("Pacote de plugin inválido: "));
        // Um pacote de módulo em pasta também serve.
        let package_form = package(&[(MANIFEST_NAME, &manifest_bytes(json!({}))), ("plugin/__init__.py", b"x")]);
        assert!(inspect_archive(&write_package(folder.path(), "z.ktplugin", &package_form)).is_ok());
    }

    #[test]
    fn a_failed_install_leaves_the_old_version_alone() {
        let folder = tempfile::tempdir().unwrap();
        let plugins = folder.path().join("plugins");
        let path = write_package(folder.path(), "a.ktplugin", &valid_package(json!({})));
        install_archive(&path, &plugins, &Expected::default()).unwrap();
        let broken = write_package(
            folder.path(),
            "b.ktplugin",
            &package(&[(MANIFEST_NAME, &manifest_bytes(json!({"version": "2.0.0"})))]),
        );
        assert!(install_archive(&broken, &plugins, &Expected::default()).is_err());
        let installed: Value =
            serde_json::from_slice(&fs::read(plugins.join("org.test.plugin").join(MANIFEST_NAME)).unwrap()).unwrap();
        assert_eq!(installed["version"], "1.0.0");
    }

    #[test]
    fn uninstall_removes_only_that_plugin() {
        let folder = tempfile::tempdir().unwrap();
        let plugins = folder.path().join("plugins");
        let path = write_package(folder.path(), "a.ktplugin", &valid_package(json!({})));
        install_archive(&path, &plugins, &Expected::default()).unwrap();
        assert_eq!(uninstall_plugin("org.test.plugin", &plugins), Ok(true));
        assert_eq!(uninstall_plugin("org.test.plugin", &plugins), Ok(false));
        assert_eq!(uninstall_plugin("../x", &plugins).unwrap_err().0, "Id de plugin inválido.");
    }

    #[test]
    fn download_needs_https() {
        let folder = tempfile::tempdir().unwrap();
        let error =
            download_package("http://example.invalid/a.ktplugin", &folder.path().join("a"), Duration::from_secs(1));
        assert_eq!(error.unwrap_err().0, "Downloads de plugins devem usar HTTPS.");
    }
}
