//! O `keytune-plugin.json`: leitura estrita, sem depender de mais nada.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Map, Value, json};

use crate::util::{is_digits, py_str};

pub const PLATFORMS: [&str; 2] = ["windows", "android"];
pub const RUNTIMES: [&str; 2] = ["python", "javascript"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError(pub String);

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ManifestError {}

type Result<T> = std::result::Result<T, ManifestError>;

fn fail<T>(message: String) -> Result<T> {
    Err(ManifestError(message))
}

/// Uma permissão que o plugin pede. A ordem é a do nome gravado, como no Python.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    PlaybackRead,
    PlaybackControl,
    LibraryRead,
    LibraryWrite,
    Network,
    FilesystemRead,
    FilesystemWrite,
    Clipboard,
    Notifications,
    UiMenu,
    UiTab,
    UiView,
    Settings,
    YoutubeMusicRead,
    YoutubeMusicWrite,
    YtDlp,
    AutodjAnalyze,
    MediaSource,
}

impl Permission {
    pub const ALL: [Permission; 18] = [
        Self::PlaybackRead,
        Self::PlaybackControl,
        Self::LibraryRead,
        Self::LibraryWrite,
        Self::Network,
        Self::FilesystemRead,
        Self::FilesystemWrite,
        Self::Clipboard,
        Self::Notifications,
        Self::UiMenu,
        Self::UiTab,
        Self::UiView,
        Self::Settings,
        Self::YoutubeMusicRead,
        Self::YoutubeMusicWrite,
        Self::YtDlp,
        Self::AutodjAnalyze,
        Self::MediaSource,
    ];

    /// O nome que vai no manifesto e no `registry.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlaybackRead => "playback.read",
            Self::PlaybackControl => "playback.control",
            Self::LibraryRead => "library.read",
            Self::LibraryWrite => "library.write",
            Self::Network => "network",
            Self::FilesystemRead => "filesystem.read",
            Self::FilesystemWrite => "filesystem.write",
            Self::Clipboard => "clipboard",
            Self::Notifications => "notifications",
            Self::UiMenu => "ui.menu",
            Self::UiTab => "ui.tab",
            Self::UiView => "ui.view",
            Self::Settings => "settings",
            Self::YoutubeMusicRead => "youtube_music.read",
            Self::YoutubeMusicWrite => "youtube_music.write",
            Self::YtDlp => "yt_dlp",
            Self::AutodjAnalyze => "autodj.analyze",
            Self::MediaSource => "media.source",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|permission| permission.as_str() == name)
    }

    /// A frase que o gerenciador mostra. `media.source` tem uma; as outras também.
    pub fn description(self) -> String {
        tr(match self {
            Self::PlaybackRead => "Ler a faixa, a posição e o estado de reprodução",
            Self::PlaybackControl => "Controlar reprodução, volume, fila e troca de faixa",
            Self::LibraryRead => "Consultar a biblioteca carregada, playlists e metadados",
            Self::LibraryWrite => "Alterar biblioteca, playlists, favoritos e avaliações",
            Self::MediaSource => "Oferecer fontes de mídia para busca e navegação",
            Self::Network => "Acessar a internet e outros serviços de rede",
            Self::FilesystemRead => "Usar a API do KeyTune para ler arquivos externos",
            Self::FilesystemWrite => "Usar a API do KeyTune para criar ou alterar arquivos externos",
            Self::Clipboard => "Ler ou alterar a área de transferência",
            Self::Notifications => "Mostrar avisos e fazer anúncios pelo leitor de telas",
            Self::UiMenu => "Adicionar ações e submenus",
            Self::UiTab => "Adicionar abas ao player",
            Self::UiView => "Adicionar telas ou painéis",
            Self::Settings => "Armazenar configurações próprias",
            Self::YoutubeMusicRead => "Consultar a conta e a biblioteca do YouTube Music",
            Self::YoutubeMusicWrite => "Alterar playlists e avaliações do YouTube Music",
            Self::YtDlp => "Usar o resolvedor de mídia yt-dlp",
            Self::AutodjAnalyze => "Analisar BPM, batidas, energia e tonalidade de faixas",
        })
    }
}

impl PartialOrd for Permission {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Permission {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

pub type Permissions = BTreeSet<Permission>;

/// Os nomes, em ordem, como o `sorted(item.value ...)` do Python.
pub fn permission_names(permissions: &Permissions) -> Vec<&'static str> {
    permissions.iter().map(|permission| permission.as_str()).collect()
}

fn is_plugin_id_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c)
}

/// `^[a-z0-9][a-z0-9._-]{2,63}$`
pub fn is_plugin_id(text: &str) -> bool {
    let mut chars = text.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first && (3..=64).contains(&text.chars().count()) && text.chars().all(is_plugin_id_char)
}

/// `^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$`
pub fn is_version(text: &str) -> bool {
    let core_end = text.find(['-', '+']).unwrap_or(text.len());
    let (core, suffix) = text.split_at(core_end);
    let numbers: Vec<&str> = core.split('.').collect();
    if numbers.len() != 3 || !numbers.iter().all(|part| is_digits(part)) {
        return false;
    }
    suffix.is_empty()
        || (suffix.len() > 1 && suffix[1..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
}

/// `^[0-9]{1,6}\.[0-9]{1,6}$`
pub fn is_api_version(text: &str) -> bool {
    text.split_once('.')
        .is_some_and(|(major, minor)| [major, minor].iter().all(|part| is_digits(part) && part.len() <= 6))
}

fn is_js_entrypoint(text: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut parts: Vec<&str> = text.split('/').collect();
    let Some(last) = parts.pop() else { return false };
    let folders_ok = parts.iter().all(|part| !part.is_empty() && part.chars().all(word));
    let Some(body) = last.strip_suffix(".mjs") else { return false };
    let mut chars = body.chars();
    folders_ok && chars.next().is_some_and(word) && chars.all(|c| word(c) || c == '.')
}

fn is_python_entrypoint(text: &str) -> bool {
    let name = |part: &str| {
        let mut chars = part.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_alphanumeric() || c == '_')
    };
    match text.split_once(':') {
        Some((module, object)) => module.split('.').all(name) && name(object),
        None => false,
    }
}

/// O tempo de execução e as plataformas, já conferidos.
pub fn parse_target(runtime: Option<&Value>, platforms: Option<&Value>) -> Result<(String, BTreeSet<String>)> {
    let runtime = match runtime {
        Some(Value::String(runtime)) if RUNTIMES.contains(&runtime.as_str()) => runtime.clone(),
        _ => return fail(tr("Runtime de plugin desconhecido.")),
    };
    let invalid = || fail(tr("Informe plataformas válidas, sem duplicatas."));
    let Some(Value::Array(items)) = platforms else { return invalid() };
    if items.is_empty() || items.len() > PLATFORMS.len() {
        return invalid();
    }
    let mut targets = BTreeSet::new();
    for item in items {
        match item {
            Value::String(name) if PLATFORMS.contains(&name.as_str()) => {
                if !targets.insert(name.clone()) {
                    return invalid();
                }
            }
            _ => return invalid(),
        }
    }
    if runtime == "python" && targets != BTreeSet::from(["windows".to_owned()]) {
        return fail(tr("Plugins Python só são compatíveis com Windows."));
    }
    Ok((runtime, targets))
}

fn is_dns_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let edge = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    !bytes.is_empty()
        && bytes.len() <= 63
        && edge(bytes[0])
        && edge(bytes[bytes.len() - 1])
        && bytes.iter().all(|byte| edge(*byte) || *byte == b'-')
}

/// As origens HTTPS que um plugin portátil declara. Voltam em minúsculas e em ordem.
pub fn parse_network_origins(value: Option<&Value>) -> Result<Vec<String>> {
    let items = match value {
        Some(Value::Array(items)) if items.len() <= 32 => items,
        _ => return fail(tr("Informe até 32 origens HTTPS para o plugin.")),
    };
    let mut origins: Vec<String> = Vec::new();
    for item in items {
        let text = match item {
            Value::String(text) => text,
            _ => return fail(tr("Cada origem deve usar HTTPS, sem caminho, credenciais ou curingas.")),
        };
        // `https://` e depois só letras, números, `.`, `-` e uma porta.
        let shape_ok = text.strip_prefix("https://").is_some_and(|rest| {
            let (host, port) = rest.split_once(':').map_or((rest, None), |(host, port)| (host, Some(port)));
            !host.is_empty()
                && host.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
                && port
                    .is_none_or(|port| (1..=5).contains(&port.len()) && port.bytes().all(|byte| byte.is_ascii_digit()))
        });
        if !shape_ok {
            return fail(tr("Cada origem deve usar HTTPS, sem caminho, credenciais ou curingas."));
        }
        let parts = crate::url::split(text);
        let host = parts.hostname().unwrap_or_default();
        let port = parts.port();
        let bad = host.len() > 253 || !host.split('.').all(is_dns_label) || matches!(port, Err(()) | Ok(Some(0)));
        if bad {
            return fail(tr("Origem HTTPS inválida no manifesto."));
        }
        let origin = match port {
            Ok(Some(port)) if port != 443 => format!("https://{host}:{port}"),
            _ => format!("https://{host}"),
        };
        if origins.contains(&origin) {
            return fail(tr("Origem HTTPS duplicada no manifesto."));
        }
        origins.push(origin);
    }
    origins.sort();
    Ok(origins)
}

/// O que o programa oferece aos plugins.
#[derive(Debug, Clone, Copy)]
pub struct HostInfo<'a> {
    pub platform: &'a str,
    pub api_version: &'a str,
    pub keytune_version: &'a str,
    pub runtimes: &'a [&'a str],
}

/// Os números de `a.b.c`, ou `0.0.0` se o texto não começa assim.
fn version_parts(value: &str) -> (u64, u64, u64) {
    let mut numbers = [0u64; 3];
    let mut rest = value;
    for (index, slot) in numbers.iter_mut().enumerate() {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return (0, 0, 0);
        }
        *slot = digits.parse().unwrap_or(u64::MAX);
        rest = &rest[digits.len()..];
        if index < 2 {
            match rest.strip_prefix('.') {
                Some(next) => rest = next,
                None => return (0, 0, 0),
            }
        }
    }
    (numbers[0], numbers[1], numbers[2])
}

fn api_parts(value: &str) -> (u64, u64) {
    let (major, minor) = value.split_once('.').unwrap_or((value, "0"));
    (major.parse().unwrap_or(0), minor.parse().unwrap_or(0))
}

/// Por que o plugin não serve a este programa. `None` se serve.
pub fn compatibility_error(
    runtime: &str,
    platforms: &BTreeSet<String>,
    requested_api: Option<&str>,
    minimum_keytune_version: Option<&str>,
    host: &HostInfo,
) -> Option<String> {
    if !platforms.contains(host.platform) {
        return Some(tr!("O plugin não é compatível com {platform}.", platform = host.platform));
    }
    if !host.runtimes.contains(&runtime) {
        return Some(tr!("O runtime {runtime} ainda não está disponível nesta versão do KeyTune.", runtime = runtime));
    }
    if let Some(requested) = requested_api {
        let (wanted, supported) = (api_parts(requested), api_parts(host.api_version));
        if wanted.0 != supported.0 || wanted > supported {
            return Some(tr!(
                "Plugin requer API {api_version}; o KeyTune oferece {host_version}.",
                api_version = requested,
                host_version = host.api_version
            ));
        }
    }
    if let Some(minimum) = minimum_keytune_version
        && version_parts(minimum) > version_parts(host.keytune_version)
    {
        return Some(tr!(
            "Plugin requer KeyTune {required_version} ou posterior; esta versão é {app_version}.",
            required_version = minimum,
            app_version = host.keytune_version
        ));
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: String,
    pub entrypoint: String,
    pub author: String,
    pub description: String,
    pub homepage: String,
    pub license: String,
    pub permissions: Permissions,
    pub isolation: String,
    pub minimum_keytune_version: String,
    pub runtime: String,
    pub platforms: BTreeSet<String>,
    pub network_origins: Vec<String>,
}

impl PluginManifest {
    pub fn compatibility_error(&self, host: &HostInfo) -> Option<String> {
        compatibility_error(
            &self.runtime,
            &self.platforms,
            Some(&self.api_version),
            Some(&self.minimum_keytune_version),
            host,
        )
    }

    /// Lê e confere o manifesto. Os textos dos erros são os do Python.
    pub fn from_value(value: &Value) -> Result<Self> {
        let Value::Object(map) = value else { return fail(tr("O manifesto deve ser um objeto JSON.")) };
        let text = |key: &str| py_str(map.get(key)).trim().to_owned();
        let required = ["id", "name", "version", "api_version", "entrypoint", "author"];
        let missing: Vec<&str> = required.into_iter().filter(|key| text(key).is_empty()).collect();
        if !missing.is_empty() {
            return fail(tr!("Campos obrigatórios ausentes: {fields}", fields = missing.join(", ")));
        }
        let id = text("id");
        if !is_plugin_id(&id) {
            return fail(tr("O id deve ter de 3 a 64 caracteres minúsculos seguros."));
        }
        let version = text("version");
        if !is_version(&version) {
            return fail(tr("A versão deve seguir o versionamento semântico."));
        }
        let api_version = text("api_version");
        if !is_api_version(&api_version) {
            return fail(tr("api_version deve usar o formato principal.secundária."));
        }
        let minimum = if map.contains_key("minimum_keytune_version") {
            text("minimum_keytune_version")
        } else {
            "2.0.0".to_owned()
        };
        if !is_version(&minimum) {
            return fail(tr("minimum_keytune_version deve seguir o versionamento semântico."));
        }
        let default_runtime = json!("python");
        let runtime_value = map.get("runtime").unwrap_or(&default_runtime);
        let default_platforms = json!(["windows"]);
        let platforms_value = match map.get("platforms") {
            Some(value) => Some(value),
            None => (runtime_value.as_str() == Some("python")).then_some(&default_platforms),
        };
        let (runtime, platforms) = parse_target(Some(runtime_value), platforms_value)?;
        let entrypoint = text("entrypoint");
        if runtime == "python" && !is_python_entrypoint(&entrypoint) {
            return fail(tr("O entrypoint deve usar o formato modulo:objeto."));
        }
        if runtime == "javascript" && !is_js_entrypoint(&entrypoint) {
            return fail(tr("O entrypoint JavaScript deve ser um arquivo .mjs relativo ao pacote."));
        }
        let permissions = parse_permissions(map.get("permissions"))?;
        let empty = json!([]);
        let network_origins = parse_network_origins(Some(map.get("network_origins").unwrap_or(&empty)))?;
        if !network_origins.is_empty() && (runtime != "javascript" || !permissions.contains(&Permission::Network)) {
            return fail(tr("Origens de rede exigem um plugin JavaScript com permissão de rede."));
        }
        let isolation = match map.get("isolation") {
            Some(Value::String(mode)) => mode.clone(),
            Some(other) => py_str(Some(other)),
            None if runtime == "javascript" => "sandbox".to_owned(),
            None => "process".to_owned(),
        };
        if runtime == "javascript" && isolation != "sandbox" {
            return fail(tr("Plugins JavaScript exigem o modo sandbox."));
        }
        if runtime == "python" && !["process", "in_process"].contains(&isolation.as_str()) {
            return fail(tr("isolation deve ser process ou in_process."));
        }
        Ok(Self {
            id,
            name: text("name"),
            version,
            api_version,
            entrypoint,
            author: text("author"),
            description: text("description"),
            homepage: text("homepage"),
            license: text("license"),
            permissions,
            isolation,
            minimum_keytune_version: minimum,
            runtime,
            platforms,
            network_origins,
        })
    }

    /// O mesmo objeto que o Python grava, na mesma ordem de campos.
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".into(), json!(self.id));
        map.insert("name".into(), json!(self.name));
        map.insert("version".into(), json!(self.version));
        map.insert("api_version".into(), json!(self.api_version));
        map.insert("entrypoint".into(), json!(self.entrypoint));
        map.insert("author".into(), json!(self.author));
        map.insert("description".into(), json!(self.description));
        map.insert("homepage".into(), json!(self.homepage));
        map.insert("license".into(), json!(self.license));
        map.insert("permissions".into(), json!(permission_names(&self.permissions)));
        map.insert("isolation".into(), json!(self.isolation));
        map.insert("minimum_keytune_version".into(), json!(self.minimum_keytune_version));
        map.insert("runtime".into(), json!(self.runtime));
        map.insert("platforms".into(), json!(self.platforms.iter().collect::<Vec<_>>()));
        map.insert("network_origins".into(), json!(self.network_origins));
        Value::Object(map)
    }
}

fn parse_permissions(value: Option<&Value>) -> Result<Permissions> {
    let unknown = |detail: String| fail(tr!("Permissão desconhecida: {error}", error = detail));
    let items = match value {
        None => return Ok(Permissions::new()),
        Some(Value::Array(items)) => items,
        Some(_) => return unknown("permissions".to_owned()),
    };
    let mut permissions = Permissions::new();
    for item in items {
        match item.as_str().and_then(Permission::parse) {
            Some(permission) => {
                permissions.insert(permission);
            }
            None => return unknown(format!("{} is not a valid PluginPermission", crate::util::py_repr(item))),
        }
    }
    Ok(permissions)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn sample(changes: Value) -> Value {
        let mut value = json!({
            "id": "org.test.plugin", "name": "Teste", "version": "1.0.0", "api_version": "3.0",
            "entrypoint": "plugin:Plugin", "author": "Testes", "permissions": ["network"]
        });
        if let (Value::Object(base), Value::Object(extra)) = (&mut value, changes) {
            base.extend(extra);
        }
        value
    }

    fn parse(changes: Value) -> Result<PluginManifest> {
        PluginManifest::from_value(&sample(changes))
    }

    const WINDOWS: HostInfo =
        HostInfo { platform: "windows", api_version: "3.0", keytune_version: "2.6.1", runtimes: &["python"] };

    #[test]
    fn manifest_is_strict_and_round_trips() {
        let parsed = parse(json!({})).unwrap();
        assert_eq!(parsed.id, "org.test.plugin");
        assert_eq!(PluginManifest::from_value(&parsed.to_value()).unwrap(), parsed);
        assert!(parse(json!({"id": "Unsafe ID"})).is_err());
        assert!(parse(json!({"permissions": ["root"]})).is_err());
        assert!(parse(json!({"api_version": "dois"})).is_err());
        assert!(parse(json!({"minimum_keytune_version": "2"})).is_err());
    }

    #[test]
    fn manifest_json_keeps_the_python_field_order() {
        let text = serde_json::to_string(&parse(json!({})).unwrap().to_value()).unwrap();
        let keys: Vec<&str> =
            ["\"id\"", "\"name\"", "\"permissions\"", "\"isolation\"", "\"runtime\"", "\"network_origins\""]
                .into_iter()
                .collect();
        let positions: Vec<usize> = keys.iter().map(|key| text.find(key).unwrap()).collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
    }

    #[test]
    fn numbers_in_the_manifest_read_like_python_text() {
        // `"api_version": 3.0` vira "3.0" no Python; `3` vira "3" e é recusado.
        let value = sample(json!({"api_version": 3.0}));
        assert_eq!(PluginManifest::from_value(&value).unwrap().api_version, "3.0");
        assert!(parse(json!({"api_version": 3})).is_err());
        assert_eq!(parse(json!({"name": ""})).unwrap_err().0, "Campos obrigatórios ausentes: name");
    }

    #[test]
    fn ids_and_versions() {
        assert!(is_plugin_id("abc") && is_plugin_id("a.b-c_d") && !is_plugin_id("ab") && !is_plugin_id("-abc"));
        assert!(!is_plugin_id(&"a".repeat(65)) && is_plugin_id(&"a".repeat(64)));
        assert!(is_version("1.0.0") && is_version("1.0.0-beta.1") && is_version("1.0.0+build"));
        assert!(!is_version("1.0") && !is_version("1.0.0-") && !is_version("v1.0.0") && !is_version("1.0.0 "));
        assert!(is_api_version("3.0") && !is_api_version("3") && !is_api_version("1234567.0"));
    }

    #[test]
    fn javascript_requires_safe_module_and_network_origins() {
        let js = json!({"runtime": "javascript", "platforms": ["android", "windows"], "entrypoint": "code/plugin.mjs"});
        let mut with_origin = js.clone();
        with_origin["permissions"] = json!(["network", "media.source"]);
        with_origin["network_origins"] = json!(["https://ARCHIVE.example:443"]);
        let supported = parse(with_origin).unwrap();
        assert_eq!(supported.isolation, "sandbox");
        assert_eq!(supported.network_origins, vec!["https://archive.example".to_owned()]);
        assert_eq!(PluginManifest::from_value(&supported.to_value()).unwrap(), supported);
        for entrypoint in ["../plugin.mjs", "dir/../plugin.mjs", "/plugin.mjs", "plugin.py", "plugin:Plugin", ".mjs"] {
            let mut value = js.clone();
            value["entrypoint"] = json!(entrypoint);
            assert!(parse(value).is_err(), "{entrypoint}");
        }
        for origins in [
            json!(["http://example.com"]),
            json!(["https://user@example.com"]),
            json!(["https://*.example.com"]),
            json!(["https://example.com?scope=x"]),
            json!(["https://example.com/path"]),
            json!(["https://example.com:65536"]),
            json!(["https://example.com:443", "https://EXAMPLE.com"]),
        ] {
            let mut value = js.clone();
            value["permissions"] = json!(["network"]);
            value["network_origins"] = origins.clone();
            assert!(parse(value).is_err(), "{origins}");
        }
        let mut value = js.clone();
        value["permissions"] = json!(["settings"]);
        value["network_origins"] = json!(["https://example.com"]);
        assert!(parse(value).is_err());
        let mut value = js;
        value["isolation"] = json!("in_process");
        assert!(parse(value).is_err());
    }

    #[test]
    fn python_plugins_only_target_windows() {
        assert!(parse(json!({"platforms": ["android"]})).is_err());
        assert!(parse(json!({"platforms": ["windows", "windows"]})).is_err());
        assert!(parse(json!({"isolation": "sandbox"})).is_err());
        assert_eq!(parse(json!({"isolation": "in_process"})).unwrap().isolation, "in_process");
        // Sem plataformas, só o Python tem um padrão.
        assert!(parse(json!({"runtime": "javascript", "entrypoint": "a.mjs"})).is_err());
    }

    #[test]
    fn compatibility_messages() {
        let message = |changes: Value| parse(changes).unwrap().compatibility_error(&WINDOWS);
        assert_eq!(message(json!({})), None);
        assert!(message(json!({"api_version": "2.0"})).unwrap().contains("API 2.0"));
        assert!(message(json!({"api_version": "3.9"})).is_some());
        assert!(message(json!({"minimum_keytune_version": "9.0.0"})).unwrap().contains("9.0.0"));
        let script = parse(json!({"runtime": "javascript", "platforms": ["windows"], "entrypoint": "a.mjs"})).unwrap();
        assert!(script.compatibility_error(&WINDOWS).unwrap().contains("javascript"));
        let android = parse(json!({"runtime": "javascript", "platforms": ["android"], "entrypoint": "a.mjs"})).unwrap();
        assert!(android.compatibility_error(&WINDOWS).unwrap().contains("windows"));
    }

    #[test]
    fn version_numbers_compare_like_python_tuples() {
        assert!(version_parts("2.10.0") > version_parts("2.9.9"));
        assert_eq!(version_parts("x"), (0, 0, 0));
        assert_eq!(version_parts("3.0.0-beta"), (3, 0, 0));
    }

    #[test]
    fn permissions_sort_by_name() {
        let all: Permissions = Permission::ALL.into_iter().collect();
        let names = permission_names(&all);
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
        assert!(Permission::ALL.iter().all(|permission| Permission::parse(permission.as_str()) == Some(*permission)));
    }
}
