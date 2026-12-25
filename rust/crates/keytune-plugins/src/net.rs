//! Pedidos HTTP dos plugins: tempo limite, tamanho máximo e redirecionamentos sob controle.

use std::time::Duration;

use ureq::Agent;
use ureq::http::{Request, header::HeaderName, header::HeaderValue};
use ureq::tls::{RootCerts, TlsConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// O corpo passou do limite pedido.
    TooLarge,
    /// Sem conexão, tempo esgotado ou pedido recusado.
    Failed(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::TooLarge => formatter.write_str("body too large"),
            Self::Failed(detail) => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for NetError {}

/// A resposta, sem seguir nada além do que o pedido autorizou.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    /// Nome e valor de cada cabeçalho, na ordem em que vieram.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// O endereço que de fato respondeu.
    pub url: String,
}

impl Reply {
    /// O primeiro cabeçalho com este nome (sem diferenciar maiúsculas).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// A identificação nos pedidos do marketplace.
pub const MARKETPLACE_AGENT: &str = "KeyTune/2 plugin-marketplace";

/// Um pedido.
pub struct Call<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: &'a [(&'a str, String)],
    pub body: Option<&'a [u8]>,
    pub timeout: Duration,
    pub max_bytes: u64,
    /// Quantos redirecionamentos seguir sozinho. Zero devolve a resposta `3xx`.
    pub redirects: u32,
    pub https_only: bool,
    pub user_agent: &'a str,
}

fn agent(call: &Call) -> Agent {
    // Os certificados do sistema: uma rede com inspeção própria também funciona.
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder()
        .timeout_global(Some(call.timeout))
        .max_redirects(call.redirects)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .https_only(call.https_only)
        .user_agent(call.user_agent)
        .tls_config(tls)
        .build()
        .new_agent()
}

fn failed(error: impl std::fmt::Display) -> NetError {
    NetError::Failed(error.to_string())
}

/// Faz o pedido e lê a resposta até o limite.
pub fn fetch(call: &Call) -> Result<Reply, NetError> {
    use ureq::ResponseExt;
    let mut builder = Request::builder().method(call.method).uri(call.url);
    for (name, value) in call.headers {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(failed)?;
        builder = builder.header(name, HeaderValue::from_str(value).map_err(failed)?);
    }
    let agent = agent(call);
    let mut response = match call.body {
        Some(body) => agent.run(builder.body(body).map_err(failed)?),
        None => agent.run(builder.body(()).map_err(failed)?),
    }
    .map_err(failed)?;
    let url = response.get_uri().to_string();
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| (name.as_str().to_owned(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .collect();
    let body = match response.body_mut().with_config().limit(call.max_bytes).read_to_vec() {
        Ok(body) => body,
        Err(ureq::Error::BodyExceedsLimit(_)) => return Err(NetError::TooLarge),
        Err(error) => return Err(failed(error)),
    };
    Ok(Reply { status, headers, body, url })
}
