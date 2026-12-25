//! Os passos lentos de instalar, baixar e remover plugins, sem tela.
//!
//! Cada função aqui lê disco, usa a rede ou espera um processo: a janela as chama sempre
//! de uma thread de segundo plano e só depois mostra o resultado. O erro é o texto que a
//! pessoa vai ler.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keytune_core::constants::APP_VERSION;
use keytune_core::i18n::tr;

use crate::contract::windows_host;
use crate::installer::{Expected, download_package, install_archive, uninstall_plugin, verify_archive};
use crate::manifest::PluginManifest;
use crate::marketplace::{DEFAULT_CATALOG_URL, MarketplaceEntry, fetch_catalog};
use crate::portable_archive::{
    InactivePackage, MAX_ARCHIVE_BYTES, Target, inspect_package, remove_inactive, store_inactive,
};
use crate::portable_marketplace::{
    Http, PortableReview, download_for_review, fetch_portable_catalog, install_reviewed,
};
use crate::service::PluginService;

const CATALOG_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);

/// Um pacote Python conferido, à espera de a pessoa aprovar a instalação.
#[derive(Debug, Clone)]
pub struct PendingPython {
    pub path: PathBuf,
    pub manifest: PluginManifest,
    pub digest: String,
    /// Foi baixado para uma pasta temporária: apague depois de usar.
    pub temporary: bool,
}

impl PendingPython {
    /// Apaga o arquivo baixado. Um pacote escolhido pela pessoa nunca é apagado.
    pub fn discard(&self) {
        if self.temporary {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// De onde vêm os bytes de um pacote portátil.
#[derive(Debug, Clone)]
pub enum PortableSource {
    /// O arquivo que a pessoa escolheu, já lido.
    Payload(Vec<u8>),
    /// O que foi baixado do marketplace.
    Review(Box<PortableReview>),
}

/// O que há num arquivo `.ktplugin` escolhido pela pessoa.
#[derive(Debug, Clone)]
pub enum LocalPackage {
    Python(PendingPython),
    Portable { payload: Vec<u8>, package: InactivePackage },
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Confere o arquivo escolhido e diz de que tipo é.
pub fn inspect_local(path: &Path) -> Result<LocalPackage, String> {
    let (manifest, digest) = verify_archive(path, None).map_err(text)?;
    if manifest.runtime != "javascript" {
        if let Some(error) = manifest.compatibility_error(&windows_host()) {
            return Err(error);
        }
        return Ok(LocalPackage::Python(PendingPython {
            path: path.to_path_buf(),
            manifest,
            digest,
            temporary: false,
        }));
    }
    let mut payload = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_ARCHIVE_BYTES as u64 + 1).read_to_end(&mut payload))
        .map_err(text)?;
    let package = inspect_package(&payload, Target::windows(APP_VERSION), None).map_err(text)?;
    if package.sha256 != digest {
        return Err(tr("O pacote mudou antes da confirmação."));
    }
    Ok(LocalPackage::Portable { payload, package })
}

/// Baixa e confere um plugin Python do catálogo, sem instalar nada.
pub fn download_python(entry: &MarketplaceEntry) -> Result<PendingPython, String> {
    if let Some(error) = entry.compatibility_error(&windows_host()) {
        return Err(error);
    }
    let file = tempfile::Builder::new().prefix("keytune-plugin-").suffix(".ktplugin").tempfile().map_err(text)?;
    let (_, path) = file.keep().map_err(|error| text(error.error))?;
    let checked = download_package(&entry.download_url, &path, DOWNLOAD_TIMEOUT)
        .and_then(|_| verify_archive(&path, Some(&entry.sha256)))
        .map_err(text)
        .and_then(|(manifest, digest)| {
            entry.validate_manifest(&manifest).map_err(text)?;
            match manifest.compatibility_error(&windows_host()) {
                Some(error) => Err(error),
                None => Ok((manifest, digest)),
            }
        });
    match checked {
        Ok((manifest, digest)) => Ok(PendingPython { path, manifest, digest, temporary: true }),
        Err(error) => {
            let _ = fs::remove_file(&path);
            Err(error)
        }
    }
}

/// Instala o pacote aprovado e deixa o plugin ativado, com todas as permissões dele.
pub fn install_python(service: &PluginService, pending: &PendingPython) -> Result<PluginManifest, String> {
    let manifest = &pending.manifest;
    service.stop(&manifest.id);
    let expected =
        Expected { sha256: Some(&pending.digest), plugin_id: Some(&manifest.id), version: Some(&manifest.version) };
    let installed = install_archive(&pending.path, service.plugins_dir(), &expected).map_err(text)?;
    service.registry().update(&installed.id, true, &installed.permissions).map_err(text)?;
    Ok(installed)
}

/// Tira o plugin: para o processo, apaga a pasta e esquece o registro. Os dados dele ficam.
pub fn remove_plugin(service: &PluginService, plugin_id: &str) -> Result<(), String> {
    service.stop(plugin_id);
    uninstall_plugin(plugin_id, service.plugins_dir()).map_err(text)?;
    service.registry().remove(plugin_id).map_err(text)
}

/// Tira um pacote portátil guardado.
pub fn remove_portable(store: &Path, package: &InactivePackage) -> Result<(), String> {
    remove_inactive(store, &package.manifest.id, &package.sha256).map(|_| ()).map_err(text)
}

/// Guarda o pacote portátil aprovado. `replace_sha256` é o do pacote que está sendo trocado.
pub fn store_portable(
    source: &PortableSource,
    store: &Path,
    package: &InactivePackage,
    replace_sha256: Option<&str>,
) -> Result<InactivePackage, String> {
    match source {
        PortableSource::Payload(payload) => {
            store_inactive(payload, store, &package.sha256, APP_VERSION, None, replace_sha256).map_err(text)
        }
        PortableSource::Review(review) => install_reviewed(review, store, replace_sha256).map_err(text),
    }
}

/// Baixa um plugin portátil do catálogo para a pessoa revisar.
pub fn download_portable(entry: &MarketplaceEntry) -> Result<PortableReview, String> {
    download_for_review(&Http, entry).map_err(text)
}

/// Os dois catálogos e os avisos dos que não carregaram.
pub fn load_catalogs() -> (Vec<MarketplaceEntry>, Vec<String>) {
    let (mut entries, mut warnings) = (Vec::new(), Vec::new());
    match fetch_catalog(DEFAULT_CATALOG_URL, CATALOG_TIMEOUT) {
        Ok(list) => entries.extend(list.into_iter().filter(|entry| entry.runtime == "python")),
        Err(_) => warnings.push(tr("Não foi possível carregar o catálogo de plugins para Windows.")),
    }
    match fetch_portable_catalog(&Http) {
        Ok(list) => entries.extend(list),
        Err(_) => warnings.push(tr("Não foi possível carregar o catálogo de plugins portáteis.")),
    }
    (entries, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::installer::tests::valid_package;
    use crate::portable_archive::tests::{manifest as portable_manifest, pack};
    use serde_json::json;
    use std::sync::Arc;

    struct Nothing;
    impl crate::service::Host for Nothing {
        fn dispatch(
            &self,
            _method: &str,
            _arguments: &serde_json::Value,
            _manifest: &PluginManifest,
        ) -> Result<serde_json::Value, crate::contract::HostError> {
            Ok(serde_json::Value::Null)
        }
    }
    struct NoLauncher;
    impl crate::service::Launcher for NoLauncher {
        fn command(&self, _installed: &crate::registry::InstalledPlugin) -> Result<std::process::Command, String> {
            Err("sem processo nos testes".to_owned())
        }
    }

    fn service(folder: &Path) -> PluginService {
        PluginService::new(folder, Arc::new(Nothing), Arc::new(NoLauncher))
    }

    #[test]
    fn a_local_python_package_is_checked_but_never_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.ktplugin");
        fs::write(&path, valid_package(json!({}))).unwrap();
        let LocalPackage::Python(pending) = inspect_local(&path).unwrap() else { panic!("era Python") };
        assert_eq!(pending.manifest.id, "org.test.plugin");
        assert_eq!(pending.digest.len(), 64);
        pending.discard();
        assert!(path.exists());
    }

    #[test]
    fn a_local_portable_package_is_read_and_inspected() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("p.ktplugin");
        let mut manifest = portable_manifest();
        manifest["minimum_keytune_version"] = json!("3.0.0");
        fs::write(&path, pack(&manifest)).unwrap();
        let LocalPackage::Portable { payload, package } = inspect_local(&path).unwrap() else {
            panic!("era portátil")
        };
        assert_eq!(package.manifest.id, "example-source");
        assert_eq!(package.sha256, crate::util::sha256_hex(&payload));
    }

    #[test]
    fn broken_files_are_refused_with_a_readable_reason() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("ruim.ktplugin");
        fs::write(&path, b"isto nao eh um zip").unwrap();
        assert!(inspect_local(&path).unwrap_err().starts_with("Pacote de plugin inválido"));
        assert!(inspect_local(&folder.path().join("nao-existe.ktplugin")).is_err());
        let incompatible = folder.path().join("api.ktplugin");
        fs::write(&incompatible, valid_package(json!({"api_version": "9.0"}))).unwrap();
        assert!(inspect_local(&incompatible).unwrap_err().contains("API 9.0"));
    }

    #[test]
    fn installing_enables_the_plugin_with_every_permission_and_removing_forgets_it() {
        let folder = tempfile::tempdir().unwrap();
        let service = service(folder.path());
        let package = folder.path().join("a.ktplugin");
        fs::write(&package, valid_package(json!({"permissions": ["network", "ui.menu"]}))).unwrap();
        let LocalPackage::Python(pending) = inspect_local(&package).unwrap() else { panic!("era Python") };
        let manifest = install_python(&service, &pending).unwrap();
        let installed = service.discover();
        assert_eq!(installed.len(), 1);
        assert!(installed[0].enabled);
        assert_eq!(installed[0].granted_permissions, manifest.permissions);
        // Instalar de novo por cima (atualizar) continua funcionando.
        install_python(&service, &pending).unwrap();
        remove_plugin(&service, &manifest.id).unwrap();
        assert!(service.discover().is_empty());
        assert!(!service.plugins_dir().join(&manifest.id).exists());
    }

    #[test]
    fn a_package_that_changed_after_the_check_is_not_installed() {
        let folder = tempfile::tempdir().unwrap();
        let service = service(folder.path());
        let package = folder.path().join("a.ktplugin");
        fs::write(&package, valid_package(json!({}))).unwrap();
        let LocalPackage::Python(pending) = inspect_local(&package).unwrap() else { panic!("era Python") };
        fs::write(&package, valid_package(json!({"version": "2.0.0"}))).unwrap();
        assert!(install_python(&service, &pending).is_err());
        assert!(service.discover().is_empty());
    }

    #[test]
    fn portable_packages_are_stored_replaced_and_removed() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("portable-plugin-archives");
        let mut manifest = portable_manifest();
        manifest["minimum_keytune_version"] = json!("3.0.0");
        let payload = pack(&manifest);
        let package = inspect_package(&payload, Target::windows(APP_VERSION), None).unwrap();
        let source = PortableSource::Payload(payload.clone());
        let stored = store_portable(&source, &store, &package, None).unwrap();
        assert_eq!(stored, package);
        // Guardar de novo sem dizer que substitui o anterior é recusado.
        assert!(store_portable(&source, &store, &package, None).is_err());
        assert!(store_portable(&source, &store, &package, Some(&package.sha256)).is_ok());
        remove_portable(&store, &package).unwrap();
        assert!(crate::portable_archive::list_inactive(&store, APP_VERSION).unwrap().is_empty());
    }
}
