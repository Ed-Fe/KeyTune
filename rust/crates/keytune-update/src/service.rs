//! Procurar a atualização no GitHub e baixar o arquivo, conferindo o SHA-256
//! (`update/service.py`).

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::channels::{self, ALPHA};
use crate::http::{self, Failure};
use crate::portable;
use crate::release::{self, Context, UpdateInfo};
use crate::{Cancel, Result, UpdateError};
use keytune_core::i18n::tr;

pub const REPOSITORY_OWNER_ENV: &str = "MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER";
pub const REPOSITORY_NAME_ENV: &str = "MEDIA_PLAYER_UPDATE_REPOSITORY_NAME";
const DEFAULT_OWNER: &str = "ed-fe";
const DEFAULT_NAME: &str = "KeyTune";
/// Quantas releases vêm de uma vez; as mais novas primeiro.
const PAGE_SIZE: usize = 30;
/// Páginas lidas no máximo: o GitHub limita os pedidos sem conta.
const MAX_PAGES: usize = 10;
/// Um arquivo maior que isto não é o KeyTune.
const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: usize = 64 * 1024;

/// De onde vêm as releases. O GitHub de verdade, ou uma lista pronta nos testes.
pub trait Source {
    fn releases(&self, url: &str) -> Result<Vec<Value>>;
    fn text(&self, url: &str) -> Result<String>;
}

pub struct Github;

impl Source for Github {
    fn releases(&self, url: &str) -> Result<Vec<Value>> {
        let text = self.text_with(url, "application/vnd.github+json")?;
        let unreadable = || UpdateError::failed(tr("Não foi possível verificar as atualizações."));
        match serde_json::from_str::<Value>(&text).map_err(|_| unreadable())? {
            Value::Array(items) => Ok(items.into_iter().filter(Value::is_object).collect()),
            _ => Err(unreadable()),
        }
    }

    fn text(&self, url: &str) -> Result<String> {
        self.text_with(url, "text/plain")
    }
}

impl Github {
    fn text_with(&self, url: &str, accept: &str) -> Result<String> {
        http::get_text(url, accept).map_err(|_| UpdateError::failed(tr("Não foi possível acessar as atualizações.")))
    }
}

/// O dono e o nome do repositório, que as variáveis de ambiente podem trocar para
/// testar a atualização num repositório à parte.
pub fn repository() -> Result<(String, String)> {
    let read = |variable: &str, default: &str| {
        let value = std::env::var(variable).unwrap_or_default();
        let value = value.trim();
        if value.is_empty() { default.to_owned() } else { value.to_owned() }
    };
    let (owner, name) = (read(REPOSITORY_OWNER_ENV, DEFAULT_OWNER), read(REPOSITORY_NAME_ENV, DEFAULT_NAME));
    if owner.is_empty() || name.is_empty() {
        return Err(UpdateError::failed(tr("Não foi possível verificar as atualizações.")));
    }
    Ok((owner, name))
}

pub fn releases_url(owner: &str, name: &str) -> String {
    format!("https://api.github.com/repos/{owner}/{name}/releases")
}

/// Procura a atualização no GitHub. `None` quando já está na versão mais nova.
pub fn check_for_update(channel: &str) -> Result<Option<UpdateInfo>> {
    let (owner, name) = repository()?;
    check_with(&Github, channel, &Context::current(), &releases_url(&owner, &name))
}

/// A release mais nova do canal que traz os arquivos desta instalação.
///
/// O canal estável nunca escolhe uma pré-release; o alfa escolhe a mais nova entre
/// estáveis e alfas. As duas leem a lista de releases: uma release do KeyTune em
/// Python, publicada depois, não esconde a do Rust.
pub fn check_with(source: &dyn Source, channel: &str, context: &Context, base_url: &str) -> Result<Option<UpdateInfo>> {
    let channel = channels::normalize_channel(channel);
    let current = channels::normalize_version(&context.app_version);
    let mut found = None;
    for page in 1..=MAX_PAGES {
        let releases = source.releases(&format!("{base_url}?per_page={PAGE_SIZE}&page={page}"))?;
        let picked = channels::pick_release(&releases, channel, |payload| release::has_archive(payload, context.portable));
        if let Some(payload) = picked {
            found = Some(payload.clone());
            break;
        }
        if releases.len() < PAGE_SIZE {
            break;
        }
    }
    let Some(payload) = found else { return Ok(None) };
    let info = release::update_info_from_payload(&payload, context, &|url| source.text(url))?;
    Ok(channels::is_newer_version(&info.latest_version, &current).then_some(info))
}

/// O estado do download, para a janela mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub downloaded: u64,
    /// 0 quando o servidor não disse o tamanho.
    pub total: u64,
    pub message: String,
}

pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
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

fn download_failed() -> UpdateError {
    UpdateError::failed(tr("Não foi possível baixar a atualização."))
}

fn integrity_unavailable() -> UpdateError {
    UpdateError::failed(tr("Não foi possível validar a integridade do arquivo."))
}

/// Baixa o arquivo da atualização para uma pasta temporária e confere o SHA-256.
/// Na versão portátil confere também o conteúdo do zip. Devolve o caminho do arquivo.
pub fn download_release_archive(
    info: &UpdateInfo,
    context: &Context,
    source: &dyn Source,
    cancel: &Cancel,
    progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf> {
    // Sem o checksum, nada é instalado: o arquivo não teria como ser conferido.
    let Some(checksum_url) = info.checksum_url.as_deref() else {
        return Err(integrity_unavailable());
    };
    let folder = tempfile::Builder::new()
        .prefix("keytune-update-")
        .tempdir()
        .map_err(|_| download_failed())?
        .keep();
    let result = download_into(&folder, info, context, source, checksum_url, cancel, progress);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&folder);
    }
    result
}

fn download_into(
    folder: &Path,
    info: &UpdateInfo,
    context: &Context,
    source: &dyn Source,
    checksum_url: &str,
    cancel: &Cancel,
    progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf> {
    // O nome vem da release: só o último pedaço vale, para não sair da pasta.
    let name = Path::new(&info.archive_name).file_name().map_or_else(|| release::SETUP_NAME.into(), |name| name.to_owned());
    let target = folder.join(&name);
    let mut partial_name = name.clone();
    partial_name.push(".part");
    let partial = folder.join(partial_name);
    let message = tr("Baixando atualização...");
    let (downloaded, total) = http::download(
        &info.archive_url,
        &partial,
        info.archive_size_bytes,
        MAX_ARCHIVE_BYTES,
        cancel,
        |downloaded, total| progress(Progress { downloaded, total, message: message.clone() }),
    )
    .map_err(|failure| match failure {
        Failure::Cancelled => UpdateError::Cancelled,
        Failure::Failed(_) => download_failed(),
    })?;
    std::fs::rename(&partial, &target).map_err(|_| download_failed())?;

    progress(Progress { downloaded, total, message: tr("Validando integridade do pacote...") });
    let text = source.text(checksum_url)?;
    let expected = release::parse_checksum(&text.chars().take(MAX_CHECKSUM_BYTES).collect::<String>())
        .ok_or_else(integrity_unavailable)?;
    cancel.check()?;
    let actual = sha256_of(&target).map_err(|_| UpdateError::failed(tr("O arquivo baixado não pôde ser validado.")))?;
    if !actual.eq_ignore_ascii_case(&expected) {
        return Err(UpdateError::failed(tr("O arquivo baixado não pôde ser validado.")));
    }
    if context.portable {
        cancel.check()?;
        let executable = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.file_name().map(|name| name.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "KeyTune.exe".to_owned());
        portable::validate_portable_archive(&target, &executable, &|| cancel.check().map_err(|_| portable::PortableError::Cancelled))
            .map_err(|error| match error {
                portable::PortableError::Cancelled => UpdateError::Cancelled,
                other => UpdateError::failed(other.to_string()),
            })?;
        cancel.check()?;
    }
    Ok(target)
}

/// Se este canal procura alfas também (para as mensagens e o diálogo).
pub fn channel_includes_alpha(channel: &str) -> bool {
    channels::normalize_channel(channel) == ALPHA
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use serde_json::json;

    use super::*;
    use crate::release::{RUST_MARKER_NAME, SETUP_CHECKSUM_NAME, SETUP_NAME};

    struct Fake {
        pages: Vec<Vec<Value>>,
        texts: HashMap<String, String>,
        asked: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(pages: Vec<Vec<Value>>) -> Self {
            Self { pages, texts: HashMap::new(), asked: RefCell::new(Vec::new()) }
        }
    }

    impl Source for Fake {
        fn releases(&self, url: &str) -> Result<Vec<Value>> {
            self.asked.borrow_mut().push(url.to_owned());
            let page: usize = url.rsplit("page=").next().unwrap().parse().unwrap();
            Ok(self.pages.get(page - 1).cloned().unwrap_or_default())
        }

        fn text(&self, url: &str) -> Result<String> {
            self.texts.get(url).cloned().ok_or_else(|| UpdateError::failed("sem texto"))
        }
    }

    fn release(tag: &str, prerelease: bool, names: &[&str]) -> Value {
        let assets: Vec<Value> = names
            .iter()
            .map(|name| json!({"name": name, "browser_download_url": format!("https://example.invalid/{tag}/{name}"), "size": 10}))
            .collect();
        json!({"tag_name": tag, "name": format!("KeyTune {tag}"), "prerelease": prerelease, "draft": false,
               "html_url": format!("https://example.invalid/{tag}"), "body": format!("Notas {tag}"), "assets": assets})
    }

    const FILES: [&str; 3] = [SETUP_NAME, SETUP_CHECKSUM_NAME, RUST_MARKER_NAME];

    fn context(version: &str) -> Context {
        Context { app_version: version.to_owned(), portable: false, language: "pt_BR".to_owned() }
    }

    fn sample() -> Vec<Value> {
        vec![release("v3.1.0-alpha.5", true, &FILES), release("v3.0.5", false, &FILES)]
    }

    fn latest(source: &Fake, channel: &str, version: &str) -> Option<UpdateInfo> {
        check_with(source, channel, &context(version), "https://example.invalid/releases").unwrap()
    }

    #[test]
    fn stable_channel_skips_alphas() {
        let update = latest(&Fake::new(vec![sample()]), "stable", "3.0.0").unwrap();
        assert_eq!(update.latest_version, "3.0.5");
        assert!(!update.prerelease);
    }

    #[test]
    fn alpha_channel_offers_the_newest_alpha() {
        let update = latest(&Fake::new(vec![sample()]), "alpha", "3.0.0").unwrap();
        assert_eq!(update.latest_version, "3.1.0-alpha.5");
        assert!(update.prerelease);
        assert_eq!(update.archive_name, "KeyTune-Setup.exe");
    }

    #[test]
    fn alpha_channel_offers_a_newer_stable_to_an_alpha_build() {
        let mut releases = sample();
        releases.insert(0, release("v3.1.0", false, &FILES));
        let update = latest(&Fake::new(vec![releases]), "alpha", "3.1.0-alpha.5").unwrap();
        assert_eq!(update.latest_version, "3.1.0");
    }

    #[test]
    fn already_on_the_latest_version_offers_nothing() {
        assert!(latest(&Fake::new(vec![sample()]), "stable", "3.0.5").is_none());
        assert!(latest(&Fake::new(vec![sample()]), "stable", "3.1.0-alpha.5").is_some() == false);
        assert!(latest(&Fake::new(vec![]), "alpha", "3.0.0").is_none());
    }

    #[test]
    fn releases_of_the_python_version_are_never_offered() {
        let python = release("v3.0.9", false, &[SETUP_NAME, SETUP_CHECKSUM_NAME]);
        assert!(latest(&Fake::new(vec![vec![python]]), "stable", "3.0.0").is_none());
    }

    #[test]
    fn a_release_without_its_files_is_skipped() {
        let mut releases = sample();
        releases.insert(0, release("v3.1.0-alpha.6", true, &["release-notes.en.md"]));
        assert_eq!(latest(&Fake::new(vec![releases]), "alpha", "3.0.0").unwrap().latest_version, "3.1.0-alpha.5");
        let mut releases = sample();
        releases.insert(0, release("v3.1.0-alpha.6", true, &[SETUP_NAME, RUST_MARKER_NAME]));
        assert_eq!(latest(&Fake::new(vec![releases]), "alpha", "3.0.0").unwrap().latest_version, "3.1.0-alpha.5");
    }

    #[test]
    fn it_keeps_reading_pages_until_it_finds_a_release() {
        let android = release("v3.1.0-alpha.50", true, &["KeyTune-Android.apk", "KeyTune-Android.apk.sha256"]);
        let source = Fake::new(vec![vec![android; PAGE_SIZE], sample()]);
        assert_eq!(latest(&source, "alpha", "3.0.0").unwrap().latest_version, "3.1.0-alpha.5");
        let asked = source.asked.borrow();
        assert_eq!(asked.len(), 2);
        assert!(asked[0].ends_with("?per_page=30&page=1"));
        assert!(asked[1].ends_with("&page=2"));
    }

    #[test]
    fn a_short_page_ends_the_search() {
        let source = Fake::new(vec![vec![release("v2.0.0", false, &FILES)]]);
        assert!(latest(&source, "stable", "3.0.0").is_none());
        assert_eq!(source.asked.borrow().len(), 1);
    }

    #[test]
    fn the_repository_can_be_changed_by_the_environment() {
        // Só o formato do endereço: as variáveis de ambiente são do processo todo.
        assert_eq!(releases_url("dono", "nome"), "https://api.github.com/repos/dono/nome/releases");
    }

    #[test]
    fn sha256_matches_the_known_digest() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.bin");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(sha256_of(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn a_download_without_a_checksum_is_refused() {
        let info = UpdateInfo { archive_name: SETUP_NAME.to_owned(), ..UpdateInfo::default() };
        let source = Fake::new(vec![]);
        let result = download_release_archive(&info, &context("3.0.0"), &source, &Cancel::new(), &mut |_| {});
        assert_eq!(result, Err(UpdateError::failed("Não foi possível validar a integridade do arquivo.")));
    }

    #[test]
    fn the_alpha_channel_is_recognised() {
        assert!(channel_includes_alpha(" Alpha "));
        assert!(!channel_includes_alpha("stable"));
        assert!(!channel_includes_alpha("outro"));
    }
}
