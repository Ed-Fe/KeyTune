//! Os pedidos de rede da atualização: texto pequeno e arquivo grande com progresso.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

use crate::Cancel;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_TEXT_BYTES: u64 = 20 * 1024 * 1024;
const CHUNK_BYTES: usize = 256 * 1024;
/// De quanto em quanto tempo o progresso é avisado, para a tela não ser inundada.
const PROGRESS_EVERY: Duration = Duration::from_millis(120);

/// Por que o pedido não terminou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    Cancelled,
    /// O que deu errado, para o registro. A pessoa lê a mensagem de quem chamou.
    Failed(String),
}

fn failed(error: impl std::fmt::Display) -> Failure {
    Failure::Failed(error.to_string())
}

fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // Os certificados do sistema: uma rede com inspeção própria também funciona.
        let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
        let name = format!("KeyTune/{}", keytune_core::constants::APP_VERSION);
        Agent::config_builder().timeout_global(Some(TIMEOUT)).user_agent(name).tls_config(tls).build().new_agent()
    })
}

pub(crate) fn get_text(url: &str, accept: &str) -> Result<String, Failure> {
    let mut response = agent().get(url).header("Accept", accept).call().map_err(failed)?;
    let bytes = response.body_mut().with_config().limit(MAX_TEXT_BYTES).read_to_vec().map_err(failed)?;
    String::from_utf8(bytes).map_err(failed)
}

/// Baixa `url` em `path`. `progress` recebe o que já veio e o tamanho total (0 se
/// ninguém sabe). Devolve os mesmos dois números no fim.
pub(crate) fn download(
    url: &str,
    path: &Path,
    expected_size: u64,
    max_bytes: u64,
    cancel: &Cancel,
    mut progress: impl FnMut(u64, u64),
) -> Result<(u64, u64), Failure> {
    let request = agent().get(url).header("Accept", "application/octet-stream");
    let request = request.config().timeout_global(None).timeout_connect(Some(TIMEOUT));
    let mut response = request.timeout_recv_response(Some(TIMEOUT)).build().call().map_err(failed)?;
    let total = response.body().content_length().filter(|length| *length > 0).unwrap_or(expected_size);
    let mut body = response.body_mut().with_config().limit(max_bytes).reader();
    progress(0, total);
    let mut file = File::create(path).map_err(failed)?;
    let mut buffer = vec![0; CHUNK_BYTES];
    let mut done = 0u64;
    let mut last = Instant::now();
    loop {
        if cancel.is_cancelled() {
            return Err(Failure::Cancelled);
        }
        let length = body.read(&mut buffer).map_err(failed)?;
        if length == 0 {
            break;
        }
        file.write_all(&buffer[..length]).map_err(failed)?;
        done += length as u64;
        if last.elapsed() >= PROGRESS_EVERY {
            last = Instant::now();
            progress(done, total);
        }
    }
    file.sync_all().map_err(failed)?;
    progress(done, total.max(done));
    Ok((done, total.max(done)))
}
