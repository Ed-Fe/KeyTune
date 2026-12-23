//! Pedidos HTTP com tempo limite, tamanho máximo e o nome do KeyTune.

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
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Status(code) => write!(formatter, "HTTP {code}"),
            Self::Network(detail) | Self::Unreadable(detail) => formatter.write_str(detail),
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
