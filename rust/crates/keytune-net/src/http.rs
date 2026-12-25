//! Pedidos HTTP com tempo limite, tamanho máximo e o nome do KeyTune.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_JSON_BYTES: u64 = 20 * 1024 * 1024;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// O servidor respondeu com um código de erro.
    Status(u16),
    /// Sem conexão, tempo esgotado ou servidor fora do ar.
    Network(String),
    /// A resposta chegou, mas não é o que se esperava.
    Unreadable(String),
    /// O pedido não foi aceito. O texto já está pronto para a pessoa.
    Refused(String),
    /// O YouTube responde como se ninguém estivesse conectado.
    SignedOut,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Status(code) => write!(formatter, "HTTP {code}"),
            Self::Network(detail) | Self::Unreadable(detail) | Self::Refused(detail) => formatter.write_str(detail),
            Self::SignedOut => formatter.write_str(&keytune_core::i18n::tr(
                "O YouTube não aceita mais os cookies salvos: eles venceram ou o navegador os trocou. Conecte a conta de novo. O manual explica como exportar cookies que duram.",
            )),
        }
    }
}

impl std::error::Error for Error {}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(code) => Self::Status(code),
            other => Self::Network(other.to_string()),
        }
    }
}

fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // Os certificados do sistema: uma rede com inspeção própria também funciona.
        let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
        let name = format!("KeyTune/{} (https://github.com/Ed-Fe)", keytune_core::constants::APP_VERSION);
        Agent::config_builder().timeout_global(Some(TIMEOUT)).user_agent(name).tls_config(tls).build().new_agent()
    })
}

/// Só letras, números e `-_.~` passam sem mudar.
pub fn encode(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            result.push(byte as char);
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }
    result
}

/// O endereço com os parâmetros preenchidos; os vazios ficam de fora.
pub fn with_query(url: &str, query: &[(&str, &str)]) -> String {
    let query: Vec<String> = query
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect();
    if query.is_empty() { url.to_owned() } else { format!("{url}?{}", query.join("&")) }
}

pub fn get_bytes(url: &str, accept: &str, max_bytes: u64) -> Result<Vec<u8>> {
    let mut response = agent().get(url).header("Accept", accept).call()?;
    Ok(response.body_mut().with_config().limit(max_bytes).read_to_vec()?)
}

pub fn get_json(url: &str, query: &[(&str, &str)]) -> Result<Value> {
    let bytes = get_bytes(&with_query(url, query), "application/json", MAX_JSON_BYTES)?;
    serde_json::from_slice(&bytes).map_err(|error| Error::Unreadable(error.to_string()))
}

/// Como `get_json`, apresentando-se como um navegador: o endereço das legendas do YouTube só atende assim.
pub(crate) fn get_json_as_browser(url: &str) -> Result<Value> {
    let mut response = agent().get(url).header("User-Agent", "Mozilla/5.0").header("Accept", "application/json").call()?;
    let bytes = response.body_mut().with_config().limit(MAX_JSON_BYTES).read_to_vec()?;
    serde_json::from_slice(&bytes).map_err(|error| Error::Unreadable(error.to_string()))
}

/// Se o servidor entrega o endereço como um arquivo de tamanho conhecido, e não
/// como um stream contínuo, como o de uma rádio.
pub fn is_finite_file(url: &str) -> bool {
    // Há servidores que recusam o HEAD: o GET só lê os cabeçalhos e larga o corpo.
    for head in [true, false] {
        let request = if head { agent().head(url) } else { agent().get(url) };
        let Ok(response) = request.config().timeout_global(Some(Duration::from_secs(10))).build().call() else {
            continue;
        };
        let headers = response.headers();
        if headers.keys().any(|name| name.as_str().to_lowercase().starts_with("icy-")) {
            return false;
        }
        let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_lowercase();
        if text("content-type").starts_with("text/") {
            return false;
        }
        return text("content-length").trim().parse::<u64>().unwrap_or(0) > 0;
    }
    false
}

/// Baixa um arquivo grande. `progress` recebe a porcentagem, quando o servidor diz
/// o tamanho. O que foi baixado pela metade é apagado.
pub fn download(
    url: &str,
    path: &Path,
    max_bytes: u64,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(i64),
) -> Result<()> {
    let request = agent().get(url).config().timeout_global(None).timeout_connect(Some(TIMEOUT));
    let mut response = request.timeout_recv_response(Some(TIMEOUT)).build().call()?;
    let total = response.body().content_length().unwrap_or(0);
    let mut body = response.body_mut().with_config().limit(max_bytes).reader();
    let mut copy = || -> io::Result<()> {
        let mut file = File::create(path)?;
        let mut buffer = vec![0; 256 * 1024];
        let mut done = 0u64;
        loop {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let length = body.read(&mut buffer)?;
            if length == 0 {
                return file.sync_all();
            }
            file.write_all(&buffer[..length])?;
            done += length as u64;
            if let Some(percent) = (done * 100).checked_div(total) {
                progress(percent.min(100) as i64);
            }
        }
    };
    copy().map_err(|error| {
        let _ = std::fs::remove_file(path);
        Error::Network(error.to_string())
    })
}

/// Envia um formulário e lê JSON. Não segue para outro endereço e não repete o
/// envio: um tempo esgotado pode ter gravado o pedido, e repetir o duplicaria.
/// Os campos vazios ficam de fora.
pub(crate) fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<Value> {
    let pairs: Vec<String> = fields
        .iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .map(|(name, value)| format!("{}={}", encode(name), encode(value.trim())))
        .collect();
    let mut request = agent().post(url).config().max_redirects(0).build().header("Accept", "application/json");
    request = request.header("Content-Type", "application/x-www-form-urlencoded");
    let mut response = request.send(pairs.join("&").as_bytes())?;
    let bytes = response.body_mut().with_config().limit(MAX_JSON_BYTES).read_to_vec()?;
    serde_json::from_slice(&bytes).map_err(|error| Error::Unreadable(error.to_string()))
}

/// Envia JSON e lê JSON, com os cabeçalhos dados. Não segue para outro endereço:
/// os cabeçalhos podem levar a sessão da pessoa.
pub(crate) fn post_json(url: &str, headers: &[(&str, String)], body: &Value) -> Result<Value> {
    let mut request = agent().post(url).config().max_redirects(0).build().header("Accept", "application/json");
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    let body = serde_json::to_vec(body).map_err(|error| Error::Unreadable(error.to_string()))?;
    let mut response = request.header("Content-Type", "application/json").send(&body[..])?;
    let bytes = response.body_mut().with_config().limit(MAX_JSON_BYTES).read_to_vec()?;
    serde_json::from_slice(&bytes).map_err(|error| Error::Unreadable(error.to_string()))
}
