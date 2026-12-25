//! O catálogo oficial dos plugins portáteis e a baixa dos pacotes aprovados.

use std::path::Path;
use std::time::Duration;

use crate::contract::API_VERSION;
use crate::manifest::HostInfo;
use crate::marketplace::{MAX_CATALOG_BYTES, MarketplaceEntry, MarketplaceError, parse_catalog};
use crate::net::{self, Call, NetError};
use crate::portable_archive::{
    InactivePackage, MAX_ARCHIVE_BYTES, PackageError, Target, inspect_package, store_inactive,
};
use crate::strict_json;
use crate::url;
use keytune_core::i18n::tr;
use keytune_core::tr;

pub const CATALOG_URL: &str = "https://raw.githubusercontent.com/Ed-Fe/keytune-plugins/main/catalog-v3.json";
const REPO_DOWNLOAD: &str = "/ed-fe/keytune-plugins/releases/download/";
const ASSET_HOSTS: [&str; 2] = ["release-assets.githubusercontent.com", "objects.githubusercontent.com"];
const MAX_REDIRECTS: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(10);

type Result<T> = std::result::Result<T, MarketplaceError>;

fn fail<T>(message: String) -> Result<T> {
    Err(MarketplaceError(message))
}

/// `[A-Za-z0-9_-][A-Za-z0-9_.-]{0,120}\.ktplugin`, sem diferenciar maiúsculas na extensão.
fn is_package_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".ktplugin") else { return false };
    let stem = &name[..stem.len()];
    let first = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    let bytes = stem.as_bytes();
    (1..=121).contains(&bytes.len()) && first(bytes[0]) && bytes[1..].iter().all(|byte| first(*byte) || *byte == b'.')
}

/// `/Ed-Fe/keytune-plugins/<40 hex>/packages/<nome>.ktplugin`, sem diferenciar maiúsculas.
fn is_pinned_raw_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts.len() == 6
        && parts[0].is_empty()
        && parts[1].eq_ignore_ascii_case("Ed-Fe")
        && parts[2].eq_ignore_ascii_case("keytune-plugins")
        && parts[3].len() == 40
        && parts[3].bytes().all(|byte| byte.is_ascii_hexdigit())
        && parts[4].eq_ignore_ascii_case("packages")
        && is_package_name(parts[5])
}

/// Só o repositório oficial, por HTTPS, sem credenciais, porta nem fragmento. Depois de
/// um redirecionamento, os servidores de arquivos do GitHub também valem.
pub fn download_url_allowed(address: &str, redirected: bool) -> bool {
    if address.chars().any(|c| (c as u32) <= 32 || (c as u32) >= 127 || c == '\\') {
        return false;
    }
    let info = url::split(address);
    if info.scheme != "https"
        || info.has_credentials()
        || !matches!(info.port(), Ok(None | Some(443)))
        || !info.fragment.is_empty()
    {
        return false;
    }
    let host = info.hostname().unwrap_or_default();
    if host == "raw.githubusercontent.com" && info.query.is_empty() {
        return is_pinned_raw_path(&info.path);
    }
    if redirected && ASSET_HOSTS.contains(&host.as_str()) {
        return true;
    }
    let lower = info.path.to_lowercase();
    let Some(rest) = lower.strip_prefix(REPO_DOWNLOAD) else { return false };
    let parts: Vec<&str> = rest.split('/').collect();
    host == "github.com"
        && info.query.is_empty()
        && parts.len() == 2
        && parts.iter().all(|part| !part.is_empty() && *part != "." && *part != ".." && !part.contains('%'))
        && lower.ends_with(".ktplugin")
}

/// Como os bytes chegam. Os testes trocam isto por respostas prontas.
pub trait Transport {
    /// Lê `address`; cada redirecionamento só vale se `allowed` aprovar o novo endereço.
    fn read(&self, address: &str, maximum: u64, accept: &str, allowed: &dyn Fn(&str) -> bool) -> Result<Vec<u8>>;
}

/// A internet de verdade.
pub struct Http;

impl Transport for Http {
    fn read(&self, address: &str, maximum: u64, accept: &str, allowed: &dyn Fn(&str) -> bool) -> Result<Vec<u8>> {
        let mut current = address.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            let call = Call {
                method: "GET",
                url: &current,
                headers: &[("Accept", accept.to_owned())],
                body: None,
                timeout: TIMEOUT,
                max_bytes: maximum,
                redirects: 0,
                https_only: true,
                user_agent: crate::net::MARKETPLACE_AGENT,
            };
            let reply = match net::fetch(&call) {
                Ok(reply) => reply,
                Err(NetError::TooLarge) => {
                    return fail(tr("O marketplace retornou um arquivo maior que o limite permitido."));
                }
                Err(NetError::Failed(detail)) => {
                    return fail(tr!("Não foi possível acessar o marketplace: {error}", error = detail));
                }
            };
            if matches!(reply.status, 301 | 302 | 303 | 307 | 308) {
                let next = reply.header("location").map(|location| url::join(&current, location));
                let Some(next) = next.filter(|next| allowed(next)) else {
                    return fail(tr("O download foi redirecionado para um endereço não permitido."));
                };
                current = next;
                continue;
            }
            if !(200..300).contains(&reply.status) {
                return fail(tr!(
                    "Não foi possível acessar o marketplace: {error}",
                    error = format!("HTTP {}", reply.status)
                ));
            }
            return Ok(reply.body);
        }
        fail(tr!("Não foi possível acessar o marketplace: {error}", error = "too many redirects"))
    }
}

pub fn valid_portable_entry(entry: &MarketplaceEntry) -> bool {
    entry.runtime == "javascript"
        && entry.api_version.is_some()
        && entry.minimum_keytune_version.is_some()
        && download_url_allowed(&entry.download_url, false)
}

/// O catálogo de plugins portáteis para Windows.
pub fn fetch_portable_catalog(transport: &dyn Transport) -> Result<Vec<MarketplaceEntry>> {
    let payload =
        transport.read(CATALOG_URL, MAX_CATALOG_BYTES, "application/json", &|address| address == CATALOG_URL)?;
    // Campos repetidos são recusados antes de usar o leitor comum com o catálogo antigo.
    let document = match strict_json::parse(&payload) {
        Ok(document) => document,
        Err(error) if error.contains("campo repetido") => return fail(tr("O catálogo contém campos duplicados.")),
        Err(_) => return fail(tr("O catálogo não contém JSON válido.")),
    };
    let integer_schema = document.get("schema_version").is_some_and(|version| version.is_i64() || version.is_u64());
    if !document.is_object() || !integer_schema {
        return fail(tr("Versão de catálogo incompatível."));
    }
    let entries = parse_catalog(document.to_string().as_bytes())?;
    if entries.iter().any(|entry| !valid_portable_entry(entry)) {
        return fail(tr("O catálogo portátil contém uma entrada inválida."));
    }
    Ok(entries.into_iter().filter(|entry| entry.platforms.contains("windows")).collect())
}

/// Se este programa consegue guardar o pacote. Não promete um runtime ativo.
pub fn portable_compatibility(entry: &MarketplaceEntry) -> Option<String> {
    let host = HostInfo {
        platform: "windows",
        api_version: API_VERSION,
        keytune_version: keytune_core::constants::APP_VERSION,
        runtimes: &["javascript"],
    };
    entry.compatibility_error(&host)
}

/// O pacote baixado, à espera de a pessoa revisar e aprovar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortableReview {
    pub entry: MarketplaceEntry,
    pub payload: Vec<u8>,
    pub package: InactivePackage,
}

/// Erro de pacote ou de catálogo, para quem baixa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewError {
    Marketplace(MarketplaceError),
    Package(PackageError),
}

impl std::fmt::Display for ReviewError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Marketplace(error) => error.fmt(formatter),
            Self::Package(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ReviewError {}

/// Baixa o pacote e confere tudo, sem guardar nada em disco.
pub fn download_for_review(
    transport: &dyn Transport,
    entry: &MarketplaceEntry,
) -> std::result::Result<PortableReview, ReviewError> {
    if !valid_portable_entry(entry) {
        return Err(ReviewError::Marketplace(MarketplaceError(tr(
            "A entrada não pertence ao catálogo de plugins portáteis.",
        ))));
    }
    if let Some(error) = portable_compatibility(entry) {
        return Err(ReviewError::Marketplace(MarketplaceError(error)));
    }
    let payload = transport
        .read(&entry.download_url, MAX_ARCHIVE_BYTES as u64, "application/octet-stream", &|address| {
            download_url_allowed(address, true)
        })
        .map_err(ReviewError::Marketplace)?;
    let target = Target::windows(keytune_core::constants::APP_VERSION);
    let package = inspect_package(&payload, target, Some(entry)).map_err(ReviewError::Package)?;
    Ok(PortableReview { entry: entry.clone(), payload, package })
}

/// Guarda o pacote revisado. `replace_sha256` é o do pacote que está sendo trocado.
pub fn install_reviewed(
    review: &PortableReview,
    store: &Path,
    replace_sha256: Option<&str>,
) -> std::result::Result<InactivePackage, PackageError> {
    store_inactive(
        &review.payload,
        store,
        &review.package.sha256,
        keytune_core::constants::APP_VERSION,
        Some(&review.entry),
        replace_sha256,
    )
}

/// Se todas as palavras da busca aparecem no nome, autor, descrição ou id.
pub fn plugin_matches(entry: &MarketplaceEntry, query: &str) -> bool {
    let value = [entry.name.as_str(), entry.author.as_str(), entry.description.as_str(), entry.id.as_str()]
        .join(" ")
        .to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| value.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portable_archive::list_inactive;
    use crate::portable_archive::remove_inactive;
    use crate::portable_archive::tests::{manifest, pack, with};
    use crate::util::sha256_hex;
    use serde_json::{Value, json};
    use std::cell::RefCell;

    fn archive_url() -> String {
        format!("https://raw.githubusercontent.com/Ed-Fe/keytune-plugins/{}/packages/example.ktplugin", "a".repeat(40))
    }

    struct Canned(RefCell<Vec<Vec<u8>>>, RefCell<usize>);

    impl Canned {
        fn new(items: Vec<Vec<u8>>) -> Self {
            Self(RefCell::new(items), RefCell::new(0))
        }
    }

    impl Transport for Canned {
        fn read(
            &self,
            _address: &str,
            _maximum: u64,
            _accept: &str,
            _allowed: &dyn Fn(&str) -> bool,
        ) -> Result<Vec<u8>> {
            *self.1.borrow_mut() += 1;
            Ok(self.0.borrow_mut().remove(0))
        }
    }

    fn metadata(payload: &[u8], changes: Value) -> Value {
        let mut value = with(json!({"minimum_keytune_version": "2.6.0"}));
        value["download_url"] = json!(archive_url());
        value["sha256"] = json!(sha256_hex(payload));
        for (key, item) in changes.as_object().unwrap() {
            value[key] = item.clone();
        }
        value
    }

    fn entry(value: &Value) -> MarketplaceEntry {
        MarketplaceEntry::from_value(value).unwrap()
    }

    #[test]
    fn feed_to_install_update_and_remove() {
        let data = pack(&with(json!({"minimum_keytune_version": "2.6.0"})));
        let updated = pack(&with(json!({"minimum_keytune_version": "2.6.0", "version": "1.1.0"})));
        let android_only = metadata(&data, json!({"id": "android-only", "platforms": ["android"]}));
        let catalog = json!({"schema_version": 1, "plugins": [metadata(&data, json!({})), android_only]});
        let transport = Canned::new(vec![catalog.to_string().into_bytes(), data.clone(), updated.clone()]);
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("portable");

        let entries = fetch_portable_catalog(&transport).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(plugin_matches(&entries[0], "source example"));
        assert!(!plugin_matches(&entries[0], "another source"));
        let review = download_for_review(&transport, &entries[0]).unwrap();
        assert!(!store.exists());
        let installed = install_reviewed(&review, &store, None).unwrap();
        assert_eq!(list_inactive(&store, "2.6.0").unwrap(), vec![installed.clone()]);

        let next = entry(&metadata(&updated, json!({"version": "1.1.0"})));
        let update = download_for_review(&transport, &next).unwrap();
        assert!(install_reviewed(&update, &store, None).is_err());
        let new = install_reviewed(&update, &store, Some(&installed.sha256)).unwrap();
        assert_eq!(remove_inactive(&store, &new.manifest.id, &new.sha256), Ok(true));
        assert!(list_inactive(&store, "2.6.0").unwrap().is_empty());
    }

    #[test]
    fn unofficial_hosts_and_unpinned_raw_paths_never_download() {
        let main = archive_url().replace(&format!("/{}/", "a".repeat(40)), "/main/");
        let urls = [
            main,
            format!("{}?another=1", archive_url()),
            archive_url().replace("Ed-Fe", "someone"),
            archive_url().replace("/packages/", "/packages/../"),
            archive_url().replace("https:", "http:"),
            archive_url().replace("raw.githubusercontent.com", "user@raw.githubusercontent.com"),
            "https://release-assets.githubusercontent.com/random.ktplugin".to_owned(),
            "https://example.com/a.ktplugin".to_owned(),
            "https://github.com/Ed-Fe/keytune-plugins/releases/download/v1/%2e%2e.ktplugin".to_owned(),
            format!("{}#frag", archive_url()),
            archive_url().replace(".com/", ".com:8443/"),
        ];
        for address in urls {
            // Um endereço sem HTTPS já nem entra no catálogo.
            let Ok(item) = MarketplaceEntry::from_value(&metadata(b"", json!({"download_url": address}))) else {
                continue;
            };
            let transport = Canned::new(Vec::new());
            assert!(download_for_review(&transport, &item).is_err(), "{address}");
            assert_eq!(*transport.1.borrow(), 0, "{address}");
        }
        assert!(download_url_allowed("https://release-assets.githubusercontent.com/random?secret=x", true));
        assert!(!download_url_allowed("https://release-assets.githubusercontent.com/random?secret=x", false));
        assert!(download_url_allowed(
            "https://github.com/ed-fe/keytune-plugins/releases/download/v1/a.ktplugin",
            false
        ));
        assert!(download_url_allowed(&archive_url().replace("Ed-Fe", "ed-fe"), false));
        assert!(download_url_allowed(&archive_url().replace(".com/", ".com:443/"), false));
    }

    #[test]
    fn unsupported_versions_are_declared_before_download() {
        let item = entry(&metadata(b"", json!({"api_version": "99.0"})));
        assert!(portable_compatibility(&item).is_some());
        let transport = Canned::new(Vec::new());
        assert!(download_for_review(&transport, &item).is_err());
        assert_eq!(*transport.1.borrow(), 0);
    }

    #[test]
    fn a_bad_checksum_never_reaches_the_install_confirmation() {
        let item = entry(&metadata(b"wrong", json!({})));
        let transport = Canned::new(vec![b"payload".to_vec()]);
        let error = download_for_review(&transport, &item).unwrap_err();
        assert!(error.to_string().contains("checksum mismatch"));
    }

    #[test]
    fn the_catalog_rejects_repeated_fields_and_non_integer_schema() {
        let repeated = Canned::new(vec![br#"{"schema_version":1,"plugins":[],"plugins":[]}"#.to_vec()]);
        assert_eq!(fetch_portable_catalog(&repeated).unwrap_err().0, "O catálogo contém campos duplicados.");
        for text in [&br#"{"schema_version":1.0,"plugins":[]}"#[..], br#"{"schema_version":true,"plugins":[]}"#, b"[]"]
        {
            let transport = Canned::new(vec![text.to_vec()]);
            assert_eq!(fetch_portable_catalog(&transport).unwrap_err().0, "Versão de catálogo incompatível.");
        }
        let broken = Canned::new(vec![b"nao json".to_vec()]);
        assert_eq!(fetch_portable_catalog(&broken).unwrap_err().0, "O catálogo não contém JSON válido.");
        let data = pack(&manifest());
        let foreign = metadata(&data, json!({"download_url": "https://example.com/a.ktplugin"}));
        let transport = Canned::new(vec![json!({"schema_version": 1, "plugins": [foreign]}).to_string().into_bytes()]);
        assert_eq!(
            fetch_portable_catalog(&transport).unwrap_err().0,
            "O catálogo portátil contém uma entrada inválida."
        );
    }
}
