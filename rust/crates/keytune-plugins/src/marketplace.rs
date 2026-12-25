//! O catálogo do marketplace de plugins Python (`catalog.json`).

use std::collections::BTreeSet;
use std::time::Duration;

use keytune_core::i18n::tr;
use keytune_core::pyvalue::truthy;
use keytune_core::tr;
use serde_json::Value;

use crate::manifest::{
    HostInfo, PluginManifest, compatibility_error, is_api_version, is_plugin_id, is_version, parse_target,
};
use crate::net::{self, Call, NetError};
use crate::util::{is_sha256_hex, py_str};

pub const DEFAULT_CATALOG_URL: &str = "https://raw.githubusercontent.com/ed-fe/keytune-plugins/main/catalog.json";
pub const MAX_CATALOG_BYTES: u64 = 2 * 1024 * 1024;
const COMPATIBILITY_FIELDS: [&str; 4] = ["runtime", "platforms", "api_version", "minimum_keytune_version"];

/// O catálogo ou uma entrada dele não serve. O texto já está pronto para a pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketplaceError(pub String);

impl std::fmt::Display for MarketplaceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for MarketplaceError {}

type Result<T> = std::result::Result<T, MarketplaceError>;

fn fail<T>(message: String) -> Result<T> {
    Err(MarketplaceError(message))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketplaceEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub download_url: String,
    pub sha256: String,
    pub homepage: String,
    pub verified: bool,
    pub runtime: String,
    pub platforms: BTreeSet<String>,
    pub api_version: Option<String>,
    pub minimum_keytune_version: Option<String>,
}

impl MarketplaceEntry {
    pub fn compatibility_error(&self, host: &HostInfo) -> Option<String> {
        compatibility_error(
            &self.runtime,
            &self.platforms,
            self.api_version.as_deref(),
            self.minimum_keytune_version.as_deref(),
            host,
        )
    }

    /// O manifesto de dentro do pacote tem de ser o que o catálogo anunciou.
    pub fn validate_manifest(&self, manifest: &PluginManifest) -> Result<()> {
        let api_differs = self.api_version.as_ref().is_some_and(|api| *api != manifest.api_version);
        let minimum_differs =
            self.minimum_keytune_version.as_ref().is_some_and(|minimum| *minimum != manifest.minimum_keytune_version);
        if manifest.id != self.id
            || manifest.version != self.version
            || manifest.runtime != self.runtime
            || manifest.platforms != self.platforms
            || api_differs
            || minimum_differs
        {
            return fail(tr("O manifesto do pacote não corresponde à entrada do marketplace."));
        }
        Ok(())
    }

    pub fn from_value(value: &Value) -> Result<Self> {
        let required = ["id", "name", "version", "author", "download_url", "sha256"];
        let complete =
            value.as_object().is_some_and(|map| required.iter().all(|key| map.get(*key).is_some_and(truthy)));
        if !complete {
            return fail(tr("Entrada incompleta no catálogo."));
        }
        let text = |key: &str| py_str(value.get(key));
        if !is_plugin_id(&text("id")) || !is_version(&text("version")) {
            return fail(tr("Identificador ou versão inválida no catálogo."));
        }
        let download_url = text("download_url");
        let parts = crate::url::split(&download_url);
        if parts.scheme != "https" || parts.netloc.is_empty() {
            return fail(tr("Downloads do marketplace devem usar HTTPS."));
        }
        let checksum = text("sha256").to_lowercase();
        if !is_sha256_hex(&checksum) {
            return fail(tr("Checksum SHA-256 inválido no catálogo."));
        }
        if value.get("verified").is_some_and(|verified| !verified.is_boolean()) {
            return fail(tr("O campo verified deve ser verdadeiro ou falso."));
        }
        let profile = compatibility_profile(value)?;
        let (runtime, platforms, api_version, minimum) = match profile {
            Some(profile) => (profile.0, profile.1, Some(profile.2), Some(profile.3)),
            None => ("python".to_owned(), BTreeSet::from(["windows".to_owned()]), None, None),
        };
        Ok(Self {
            id: text("id"),
            name: text("name"),
            version: text("version"),
            description: text("description"),
            author: text("author"),
            download_url,
            sha256: checksum,
            homepage: text("homepage"),
            verified: value.get("verified").and_then(Value::as_bool).unwrap_or(false),
            runtime,
            platforms,
            api_version,
            minimum_keytune_version: minimum,
        })
    }
}

type Profile = (String, BTreeSet<String>, String, String);

/// Os quatro campos de compatibilidade vêm todos ou nenhum.
fn compatibility_profile(value: &Value) -> Result<Option<Profile>> {
    let present = COMPATIBILITY_FIELDS.iter().filter(|key| value.get(**key).is_some()).count();
    if present == 0 {
        return Ok(None);
    }
    if present != COMPATIBILITY_FIELDS.len() {
        return fail(tr("Metadados de compatibilidade incompletos no catálogo."));
    }
    let (runtime, platforms) =
        parse_target(value.get("runtime"), value.get("platforms")).map_err(|error| MarketplaceError(error.0))?;
    let requested = value.get("api_version").and_then(Value::as_str).filter(|text| is_api_version(text));
    let Some(requested) = requested else { return fail(tr("Versão de API inválida no catálogo.")) };
    let minimum = value.get("minimum_keytune_version").and_then(Value::as_str).filter(|text| is_version(text));
    let Some(minimum) = minimum else { return fail(tr("Versão mínima do KeyTune inválida no catálogo.")) };
    Ok(Some((runtime, platforms, requested.to_owned(), minimum.to_owned())))
}

pub fn parse_catalog(payload: &[u8]) -> Result<Vec<MarketplaceEntry>> {
    let payload = payload.strip_prefix(b"\xef\xbb\xbf").unwrap_or(payload);
    let Ok(document) = serde_json::from_slice::<Value>(payload) else {
        return fail(tr("O catálogo não contém JSON válido."));
    };
    let schema_is_one = document.get("schema_version").and_then(|version| match version {
        Value::Bool(flag) => Some(*flag),
        Value::Number(number) => Some(number.as_f64() == Some(1.0)),
        _ => None,
    });
    if !document.is_object() || schema_is_one != Some(true) {
        return fail(tr("Versão de catálogo incompatível."));
    }
    let Some(plugins) = document.get("plugins").and_then(Value::as_array) else {
        return fail(tr("A lista de plugins do catálogo é inválida."));
    };
    let entries = plugins.iter().map(MarketplaceEntry::from_value).collect::<Result<Vec<_>>>()?;
    let ids: BTreeSet<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
    if ids.len() != entries.len() {
        return fail(tr("O catálogo contém ids duplicados."));
    }
    Ok(entries)
}

/// Baixa e lê o catálogo, só por HTTPS.
pub fn fetch_catalog(url: &str, timeout: Duration) -> Result<Vec<MarketplaceEntry>> {
    let unreachable =
        |detail: String| MarketplaceError(tr!("Não foi possível acessar o marketplace: {error}", error = detail));
    let call = Call {
        method: "GET",
        url,
        headers: &[("Accept", "application/json".to_owned())],
        body: None,
        timeout,
        max_bytes: MAX_CATALOG_BYTES,
        redirects: 5,
        https_only: true,
        user_agent: crate::net::MARKETPLACE_AGENT,
    };
    let reply = match net::fetch(&call) {
        Ok(reply) => reply,
        Err(NetError::TooLarge) => return fail(tr("O catálogo excede o limite de tamanho.")),
        Err(NetError::Failed(detail)) => return Err(unreachable(detail)),
    };
    if !reply.url.starts_with("https://") {
        return fail(tr("O catálogo foi redirecionado para uma conexão não segura."));
    }
    if !(200..300).contains(&reply.status) {
        return Err(unreachable(format!("HTTP {}", reply.status)));
    }
    parse_catalog(&reply.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::windows_host;
    use serde_json::json;

    fn catalog_entry(changes: Value) -> Value {
        let mut value = json!({
            "id": "org.example.source", "name": "Fixture", "author": "Tests", "version": "1.0.0",
            "download_url": "https://example.com/fixture.ktplugin", "sha256": "a".repeat(64)
        });
        if let (Value::Object(base), Value::Object(extra)) = (&mut value, changes) {
            base.extend(extra);
        }
        value
    }

    fn package_manifest(changes: Value) -> PluginManifest {
        let mut value = json!({
            "id": "org.example.source", "name": "Fixture", "author": "Tests", "api_version": "3.0",
            "version": "1.0.0", "entrypoint": "plugin:Plugin"
        });
        if let (Value::Object(base), Value::Object(extra)) = (&mut value, changes) {
            base.extend(extra);
        }
        PluginManifest::from_value(&value).unwrap()
    }

    fn catalog(entry: Value) -> Result<Vec<MarketplaceEntry>> {
        parse_catalog(json!({"schema_version": 1, "plugins": [entry]}).to_string().as_bytes())
    }

    #[test]
    fn catalog_validation() {
        let entry = catalog_entry(json!({}));
        assert_eq!(catalog(entry).unwrap()[0].id, "org.example.source");
        assert!(catalog(catalog_entry(json!({"download_url": "http://example.com/plugin"}))).is_err());
        assert!(catalog(catalog_entry(json!({"verified": "sim"}))).is_err());
        assert!(catalog(catalog_entry(json!({"sha256": "xyz"}))).is_err());
        assert!(catalog(catalog_entry(json!({"name": ""}))).is_err());
        assert!(catalog(catalog_entry(json!({"id": "Mau Id"}))).is_err());
        assert_eq!(catalog(catalog_entry(json!({"sha256": "A".repeat(64)}))).unwrap()[0].sha256, "a".repeat(64));
    }

    #[test]
    fn whole_catalog_rules() {
        assert_eq!(parse_catalog(b"nao json").unwrap_err().0, "O catálogo não contém JSON válido.");
        assert_eq!(parse_catalog(b"{\"schema_version\": 2}").unwrap_err().0, "Versão de catálogo incompatível.");
        assert_eq!(parse_catalog(b"[]").unwrap_err().0, "Versão de catálogo incompatível.");
        assert_eq!(
            parse_catalog(b"{\"schema_version\": 1, \"plugins\": {}}").unwrap_err().0,
            "A lista de plugins do catálogo é inválida."
        );
        let twice = json!({"schema_version": 1, "plugins": [catalog_entry(json!({})), catalog_entry(json!({}))]});
        assert_eq!(parse_catalog(twice.to_string().as_bytes()).unwrap_err().0, "O catálogo contém ids duplicados.");
        assert!(parse_catalog(b"{\"schema_version\": 1, \"plugins\": []}").unwrap().is_empty());
    }

    #[test]
    fn legacy_catalog_metadata_is_unknown_until_manifest_is_read() {
        let entry = catalog(catalog_entry(json!({}))).unwrap().remove(0);
        assert_eq!(entry.api_version, None);
        assert_eq!(entry.platforms, BTreeSet::from(["windows".to_owned()]));
        assert_eq!(entry.compatibility_error(&windows_host()), None);
        let old = package_manifest(json!({"api_version": "2.0"}));
        entry.validate_manifest(&old).unwrap();
        assert!(old.compatibility_error(&windows_host()).unwrap().contains("API 2.0"));
    }

    #[test]
    fn explicit_catalog_requires_complete_and_valid_profile() {
        let explicit = json!({
            "runtime": "javascript", "platforms": ["windows", "android"],
            "api_version": "3.0", "minimum_keytune_version": "2.0.0"
        });
        let accepted = catalog(catalog_entry(explicit.clone())).unwrap().remove(0);
        let with = |key: &str, value: Value| {
            let mut changed = explicit.clone();
            changed[key] = value;
            changed
        };
        for bad in [
            json!({"runtime": "javascript"}),
            with("platforms", json!(["windows", "windows"])),
            with("runtime", json!("python")),
            with("api_version", json!("3")),
            with("minimum_keytune_version", json!(true)),
        ] {
            assert!(catalog(catalog_entry(bad.clone())).is_err(), "{bad}");
        }
        assert!(accepted.compatibility_error(&windows_host()).unwrap().contains("javascript"));
        let host = HostInfo { runtimes: &["javascript"], ..windows_host() };
        assert_eq!(accepted.compatibility_error(&host), None);
    }

    #[test]
    fn catalog_rejects_manifest_runtime_and_compatibility_mismatch() {
        let entry = catalog(catalog_entry(json!({
            "runtime": "javascript", "platforms": ["windows", "android"],
            "api_version": "3.0", "minimum_keytune_version": "2.0.0"
        })))
        .unwrap()
        .remove(0);
        let javascript =
            json!({"runtime": "javascript", "platforms": ["android", "windows"], "entrypoint": "code/plugin.mjs"});
        entry.validate_manifest(&package_manifest(javascript.clone())).unwrap();
        let with = |key: &str, value: Value| {
            let mut changed = javascript.clone();
            changed[key] = value;
            changed
        };
        let wrong = [
            json!({}),
            with("api_version", json!("3.1")),
            with("minimum_keytune_version", json!("2.1.0")),
            with("platforms", json!(["android"])),
        ];
        for value in wrong {
            let error = entry.validate_manifest(&package_manifest(value.clone())).unwrap_err();
            assert_eq!(error.0, "O manifesto do pacote não corresponde à entrada do marketplace.", "{value}");
        }
    }

    #[test]
    fn catalog_needs_https() {
        let error = fetch_catalog("http://example.invalid/catalog.json", Duration::from_secs(1));
        assert!(error.is_err());
    }
}
