//! Os pacotes de recursos que o KeyTune publica junto de cada versão (Node.js e
//! YouTube.js): um zip, a soma dele e um manifesto dentro. Mesmo formato da versão
//! em Python, que usa as mesmas pastas.

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use keytune_core::constants::{APP_TITLE, APP_VERSION};
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::http;
use keytune_net::youtube::Stop;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Result;

pub const MANIFEST: &str = "keytune-resource.json";
const OWNER: &str = "Ed-Fe";
const REPOSITORY: &str = "KeyTune";
const OWNER_ENV: &str = "MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER";
const REPOSITORY_ENV: &str = "MEDIA_PLAYER_UPDATE_REPOSITORY_NAME";
const MAX_PACKAGE_BYTES: u64 = 400 * 1024 * 1024;
const MAX_SUM_BYTES: u64 = 64 * 1024;

/// Um recurso que vem num pacote do KeyTune.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Package {
    /// O nome no manifesto.
    pub resource: &'static str,
    /// O nome no arquivo do pacote.
    pub label: &'static str,
    /// Muda quando o pacote deixa de servir às versões anteriores.
    pub revision: i64,
}

pub const NODE: Package = Package { resource: "node", label: "NodeJS", revision: 1 };
pub const YOUTUBE_JS: Package = Package { resource: "youtubejs", label: "YouTubeJS", revision: 8 };

impl Package {
    /// `KeyTune-NodeJS-win-x64.zip`, ou `arm64` neste tipo de computador.
    pub fn asset(self) -> String {
        let architecture = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
        format!("KeyTune-{}-win-{architecture}.zip", self.label)
    }
}

/// O endereço dos dados da versão publicada, onde estão os pacotes.
pub fn release_url(owner: Option<&str>, repository: Option<&str>) -> String {
    let (owner, repository) = (owner.unwrap_or(OWNER), repository.unwrap_or(REPOSITORY));
    format!("https://api.github.com/repos/{owner}/{repository}/releases/tags/v{APP_VERSION}")
}

fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|value| value.trim().to_owned()).filter(|value| !value.is_empty())
}

/// A soma de `name` numa lista de linhas `soma  arquivo`.
pub fn checksum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let (sum, file) = (parts.first()?, parts.last()?);
        (parts.len() >= 2 && file.trim_start_matches('*').eq_ignore_ascii_case(name) && sum.len() == 64)
            .then(|| (*sum).to_owned())
    })
}

pub fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            length => digest.update(&buffer[..length]),
        }
    }
    Ok(digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Onde um item do pacote vai dentro da pasta, ou `None` se ele sairia dela.
pub fn safe_entry(name: &str) -> Option<PathBuf> {
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return None;
    }
    let path = PathBuf::from(&normalized);
    path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)).then_some(path)
}

/// Abre o zip em `target`. Um caminho que sai da pasta recusa o pacote inteiro.
pub fn extract(archive: &Path, target: &Path) -> Result<()> {
    let corrupted = || tr("O pacote do recurso adicional está corrompido.");
    let file = fs::File::open(archive).map_err(|error| error.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| corrupted())?;
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|_| corrupted())?;
        let name = entry.name().map_err(|_| corrupted())?.to_owned();
        if safe_entry(&name).is_none() {
            return Err(tr("O pacote do recurso adicional contém caminhos inválidos."));
        }
    }
    fs::create_dir_all(target).map_err(|error| error.to_string())?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|_| corrupted())?;
        let name = entry.name().map_err(|_| corrupted())?.to_owned();
        let Some(relative) = safe_entry(&name) else { continue };
        let path = target.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut output = fs::File::create(&path).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
        output.flush().map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Confere o manifesto e devolve o que ele diz ter dentro do pacote.
pub fn check_manifest(manifest: &Value, package: Package) -> Result<Vec<String>> {
    let incompatible = || tr("O pacote baixado não é compatível com esta versão do KeyTune.");
    if manifest.get("resource").and_then(Value::as_str) != Some(package.resource) {
        return Err(tr("O pacote baixado não corresponde ao recurso solicitado."));
    }
    if manifest.get("app_version").and_then(Value::as_str) != Some(APP_VERSION) {
        return Err(incompatible());
    }
    if manifest.get("resource_revision").and_then(Value::as_i64) != Some(package.revision) {
        return Err(incompatible());
    }
    let required: Vec<String> = manifest
        .get("required_paths")
        .and_then(Value::as_array)
        .map(|paths| paths.iter().filter_map(|path| path.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    if required.is_empty() {
        return Err(tr("O manifesto do recurso adicional está incompleto."));
    }
    Ok(required)
}

fn read_manifest(folder: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(folder.join(MANIFEST)).ok()?).ok()
}

/// Se a pasta tem um pacote deste recurso, na revisão que o KeyTune espera, e inteiro.
pub fn is_installed(folder: &Path, package: Package) -> bool {
    let Some(manifest) = read_manifest(folder) else { return false };
    if manifest.get("resource").and_then(Value::as_str) != Some(package.resource) {
        return false;
    }
    // Pacotes antigos, sem revisão, valem para qualquer versão do KeyTune.
    let compatible =
        manifest.get("resource_revision").is_none_or(|revision| revision.as_i64() == Some(package.revision));
    let required = manifest.get("required_paths").and_then(Value::as_array);
    compatible
        && required.is_some_and(|paths| {
            !paths.is_empty() && paths.iter().filter_map(Value::as_str).all(|path| folder.join(path).exists())
        })
}

/// As versões que o manifesto diz, como `node 22.1.0`.
pub fn versions(folder: &Path) -> Option<String> {
    let versions = read_manifest(folder)?.get("versions")?.as_object()?.clone();
    let mut found: Vec<String> =
        versions.iter().filter_map(|(name, version)| Some(format!("{name} {}", version.as_str()?))).collect();
    found.sort();
    (!found.is_empty()).then(|| found.join(", "))
}

/// Põe `staged` no lugar de `target`, guardando o antigo até o novo estar no lugar.
pub fn replace_folder(target: &Path, staged: &Path) -> Result<()> {
    let name = target.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let backup = target.with_file_name(format!("{name}.previous"));
    let _ = fs::remove_dir_all(&backup);
    if target.exists() {
        fs::rename(target, &backup).map_err(|error| error.to_string())?;
    }
    if let Err(error) = fs::rename(staged, target) {
        if backup.exists() && !target.exists() {
            let _ = fs::rename(&backup, target);
        }
        return Err(error.to_string());
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(())
}

/// Baixa, confere e instala o pacote em `target`. Devolve as versões que ele traz.
pub fn install(package: Package, target: &Path, stop: &Stop, progress: &mut dyn FnMut(i64)) -> Result<String> {
    let asset = package.asset();
    let checksum_name = format!("{asset}.sha256");
    let url = release_url(environment(OWNER_ENV).as_deref(), environment(REPOSITORY_ENV).as_deref());
    let release =
        http::get_json(&url, &[]).map_err(|_| tr("Não foi possível consultar os recursos adicionais do KeyTune."))?;
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| tr("A release do KeyTune não informou seus recursos adicionais."))?;
    let find = |name: &str| {
        let found = assets.iter().find(|item| {
            item.get("name").and_then(Value::as_str).is_some_and(|known| known.eq_ignore_ascii_case(name))
        });
        found.and_then(|item| item.get("browser_download_url")?.as_str().map(str::to_owned))
    };
    let (Some(archive_url), Some(sum_url)) = (find(&asset), find(&checksum_name)) else {
        return Err(tr!("A release instalada do KeyTune não publicou o pacote opcional {name}.", name = asset));
    };
    let parent = target.parent().ok_or_else(|| tr("Não foi possível baixar um recurso adicional do KeyTune."))?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let work = parent.join(format!(".keytune-{}-baixando", package.resource));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|error| error.to_string())?;
    let result = install_in(package, &work, &archive_url, &sum_url, &asset, target, stop, progress);
    let _ = fs::remove_dir_all(&work);
    result
}

#[allow(clippy::too_many_arguments)]
fn install_in(
    package: Package,
    work: &Path,
    archive_url: &str,
    sum_url: &str,
    asset: &str,
    target: &Path,
    stop: &Stop,
    progress: &mut dyn FnMut(i64),
) -> Result<String> {
    let failed = || tr("Não foi possível baixar um recurso adicional do KeyTune.");
    let archive = work.join(asset);
    http::download(archive_url, &archive, MAX_PACKAGE_BYTES, || stop.is_cancelled(), &mut *progress)
        .map_err(|_| failed())?;
    let sums = http::get_bytes(sum_url, "*/*", MAX_SUM_BYTES)
        .map_err(|_| tr("Não foi possível ler o checksum do recurso adicional."))?;
    let expected = checksum(&String::from_utf8_lossy(&sums), asset)
        .ok_or_else(|| tr("O checksum do recurso adicional é inválido."))?;
    let actual = sha256(&archive).map_err(|error| error.to_string())?;
    if !actual.eq_ignore_ascii_case(&expected) {
        return Err(tr!("O pacote {name} não passou na validação de integridade.", name = asset));
    }
    let staging = work.join("content");
    extract(&archive, &staging)?;
    let manifest =
        read_manifest(&staging).ok_or_else(|| tr("O pacote do recurso adicional não possui um manifesto válido."))?;
    let required = check_manifest(&manifest, package)?;
    if !required.iter().all(|path| staging.join(path).exists()) {
        return Err(tr("O pacote do recurso adicional está incompleto."));
    }
    replace_folder(target, &staging)?;
    Ok(versions(target).unwrap_or_else(|| APP_TITLE.to_owned()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn zip_with(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn assets_are_named_like_the_release() {
        assert!(NODE.asset().starts_with("KeyTune-NodeJS-win-"));
        assert!(YOUTUBE_JS.asset().ends_with(".zip"));
        assert!(release_url(None, None).ends_with(&format!("/releases/tags/v{APP_VERSION}")));
        assert!(release_url(Some("a"), Some("b")).contains("repos/a/b/"));
    }

    #[test]
    fn checksums_are_read_by_file_name() {
        let sum = "a".repeat(64);
        let text = format!("{sum}  *Pacote.ZIP\n{} outro.zip\n", "b".repeat(64));
        assert_eq!(checksum(&text, "pacote.zip").as_deref(), Some(sum.as_str()));
        assert_eq!(checksum(&text, "falta.zip"), None);
        assert_eq!(checksum("curto  pacote.zip", "pacote.zip"), None);
    }

    #[test]
    fn entries_cannot_leave_the_folder() {
        assert!(safe_entry("node.exe").is_some());
        assert!(safe_entry("pasta\\arquivo.js").is_some());
        for bad in ["../fora.txt", "a/../../b", "/abs", "C:/x", "C:\\x"] {
            assert!(safe_entry(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_package_with_a_bad_path_is_refused_whole() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("a.zip");
        zip_with(&archive, &[("bom.txt", "1"), ("../ruim.txt", "2")]);
        let target = folder.path().join("fora");
        assert!(extract(&archive, &target).is_err());
        assert!(!target.join("bom.txt").exists());
        zip_with(&archive, &[("sub/bom.txt", "1")]);
        extract(&archive, &target).unwrap();
        assert_eq!(fs::read_to_string(target.join("sub/bom.txt")).unwrap(), "1");
        fs::write(&archive, b"nada").unwrap();
        assert!(extract(&archive, &folder.path().join("x")).is_err());
    }

    #[test]
    fn the_manifest_must_match_the_resource_and_the_version() {
        let good = json!({"resource": "node", "app_version": APP_VERSION, "resource_revision": 1, "required_paths": ["node.exe"]});
        assert_eq!(check_manifest(&good, NODE).unwrap(), ["node.exe"]);
        assert!(check_manifest(&good, YOUTUBE_JS).is_err());
        let old =
            json!({"resource": "node", "app_version": "0.0.1", "resource_revision": 1, "required_paths": ["node.exe"]});
        assert!(check_manifest(&old, NODE).is_err());
        let revised =
            json!({"resource": "node", "app_version": APP_VERSION, "resource_revision": 2, "required_paths": ["a"]});
        assert!(check_manifest(&revised, NODE).is_err());
        let empty =
            json!({"resource": "node", "app_version": APP_VERSION, "resource_revision": 1, "required_paths": []});
        assert!(check_manifest(&empty, NODE).is_err());
    }

    #[test]
    fn a_folder_counts_as_installed_only_when_whole() {
        let folder = tempfile::tempdir().unwrap();
        let manifest = json!({"resource": "node", "resource_revision": 1, "required_paths": ["node.exe"], "versions": {"node": "22.1.0"}});
        fs::write(folder.path().join(MANIFEST), manifest.to_string()).unwrap();
        assert!(!is_installed(folder.path(), NODE));
        fs::write(folder.path().join("node.exe"), b"x").unwrap();
        assert!(is_installed(folder.path(), NODE));
        assert!(!is_installed(folder.path(), YOUTUBE_JS));
        assert_eq!(versions(folder.path()).as_deref(), Some("node 22.1.0"));
        let old = json!({"resource": "node", "resource_revision": 0, "required_paths": ["node.exe"]});
        fs::write(folder.path().join(MANIFEST), old.to_string()).unwrap();
        assert!(!is_installed(folder.path(), NODE));
    }

    #[test]
    fn the_new_folder_takes_the_place_of_the_old_one() {
        let root = tempfile::tempdir().unwrap();
        let (target, staged) = (root.path().join("node"), root.path().join("novo"));
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("velho.txt"), b"1").unwrap();
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("novo.txt"), b"2").unwrap();
        replace_folder(&target, &staged).unwrap();
        assert!(target.join("novo.txt").exists() && !target.join("velho.txt").exists());
        assert!(!root.path().join("node.previous").exists());
    }
}
