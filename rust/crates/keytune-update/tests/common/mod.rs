//! O que os testes de atualização repartem: um servidor HTTP no próprio computador (só `std`),
//! uma release de mentira e um lançador que anota em vez de abrir programas.
//!
//! Nada aqui sai da máquina: o servidor escuta em `127.0.0.1` numa porta que o sistema escolhe.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Value, json};

/// A resposta de uma rota.
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn ok(content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self { status: 200, content_type, body: body.into() }
    }

    pub fn text(body: &str) -> Self {
        Self::ok("text/plain; charset=utf-8", body)
    }

    pub fn json(value: &Value) -> Self {
        Self::ok("application/json; charset=utf-8", value.to_string())
    }

    pub fn bytes(body: &[u8]) -> Self {
        Self::ok("application/octet-stream", body)
    }

    pub fn status(status: u16) -> Self {
        Self { status, content_type: "text/plain", body: b"nao".to_vec() }
    }
}

/// Um servidor HTTP que responde só às rotas que recebeu e anota o que foi pedido.
pub struct Server {
    /// `http://127.0.0.1:porta`, sem barra no fim.
    pub base: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    address: SocketAddr,
    thread: Option<JoinHandle<()>>,
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        404 => "Not Found",
        _ => "Error",
    }
}

fn answer(mut stream: TcpStream, routes: &HashMap<String, Reply>, requests: &Mutex<Vec<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(length) => head.extend_from_slice(&chunk[..length]),
        }
        if head.len() > 64 * 1024 {
            return;
        }
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let target = text.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or_default().to_owned();
    requests.lock().unwrap().push(target.clone());
    let fallback = Reply::status(404);
    let reply = routes.get(&target).unwrap_or(&fallback);
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reason(reply.status),
        reply.content_type,
        reply.body.len()
    );
    if stream.write_all(header.as_bytes()).is_ok() {
        let _ = stream.write_all(&reply.body);
    }
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
    // Espera o cliente fechar, para a resposta inteira chegar antes de a conexão cair.
    let mut sink = [0u8; 64];
    while matches!(stream.read(&mut sink), Ok(length) if length > 0) {}
}

/// Se o computador manda a internet por um proxy que não deixa de fora o endereço local, os
/// pedidos para `127.0.0.1` não chegariam ao servidor de teste.
pub fn proxy_would_intercept_loopback() -> bool {
    let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.trim().is_empty());
    let proxied = ["ALL_PROXY", "all_proxy", "HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"]
        .iter()
        .any(|name| set(name));
    let bypass = ["NO_PROXY", "no_proxy"].iter().filter_map(|name| std::env::var(name).ok()).any(|value| {
        value.split(',').map(str::trim).any(|host| matches!(host, "*" | "127.0.0.1" | "localhost" | "127.0.0.1/8"))
    });
    proxied && !bypass
}

impl Server {
    /// Sobe o servidor. `routes` recebe o endereço base, para as releases apontarem para ele.
    pub fn start(routes: impl FnOnce(&str) -> HashMap<String, Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("uma porta local livre");
        let address = listener.local_addr().unwrap();
        let base = format!("http://{address}");
        let routes = Arc::new(routes(&base));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (routes, requests, stop) = (routes.clone(), requests.clone(), stop.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let (routes, requests) = (routes.clone(), requests.clone());
                    std::thread::spawn(move || answer(stream, &routes, &requests));
                }
            })
        };
        Self { base, requests, stop, address, thread: Some(thread) }
    }

    /// Os caminhos pedidos até agora, na ordem (com o `?` e o que vem depois).
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Uma conexão só para o `accept` acordar e ver que acabou.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(2));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Um arquivo qualquer de `size` bytes que não se repete, para o download vir em vários pedaços.
pub fn fake_file(size: usize, seed: u8) -> Vec<u8> {
    (0..size).map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed).wrapping_add((index >> 8) as u8)).collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let path = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(path.path(), bytes).unwrap();
    keytune_core::hash::sha256_file(path.path()).unwrap()
}

/// Um asset de uma release do GitHub, com os campos que a API traz além dos que o KeyTune lê.
pub fn asset(base: &str, tag: &str, name: &str, size: usize) -> Value {
    json!({
        "url": format!("{base}/api/assets/{name}"),
        "id": 1,
        "name": name,
        "label": null,
        "content_type": "application/octet-stream",
        "state": "uploaded",
        "size": size,
        "download_count": 0,
        "browser_download_url": format!("{base}/download/{tag}/{name}"),
    })
}

pub fn release(base: &str, tag: &str, prerelease: bool, assets: &[(&str, usize)]) -> Value {
    json!({
        "tag_name": tag,
        "name": format!("KeyTune {tag}"),
        "draft": false,
        "prerelease": prerelease,
        "html_url": format!("{base}/releases/tag/{tag}"),
        "body": format!("Novidades da {tag}"),
        "assets": assets.iter().map(|(name, size)| asset(base, tag, name, *size)).collect::<Vec<_>>(),
    })
}

/// O que um lançador de mentira viu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub working_dir: PathBuf,
    pub args: Vec<String>,
    pub elevated: bool,
    /// O conteúdo do programa quando foi aberto (a cópia some depois, se quiserem).
    pub program_bytes: Vec<u8>,
}

/// Anota o que seria aberto, sem abrir nada. Com `fail`, finge que o Windows recusou.
#[derive(Default)]
pub struct Recorder {
    pub launches: Mutex<Vec<Launch>>,
    pub fail: bool,
}

impl Recorder {
    pub fn failing() -> Self {
        Self { fail: true, ..Self::default() }
    }

    pub fn only(&self) -> Launch {
        let launches = self.launches.lock().unwrap();
        assert_eq!(launches.len(), 1, "devia ter aberto uma vez");
        launches[0].clone()
    }

    fn note(&self, program: &Path, working_dir: &Path, args: Vec<String>, elevated: bool) -> std::io::Result<()> {
        self.launches.lock().unwrap().push(Launch {
            program: program.to_path_buf(),
            working_dir: working_dir.to_path_buf(),
            args,
            elevated,
            program_bytes: std::fs::read(program).unwrap_or_default(),
        });
        if self.fail { Err(std::io::Error::other("o Windows recusou")) } else { Ok(()) }
    }
}

impl keytune_update::install::InstallerLauncher for Recorder {
    fn launch(&self, installer: &Path, working_dir: &Path, args: &[&str], elevated: bool) -> std::io::Result<()> {
        self.note(installer, working_dir, args.iter().map(|arg| (*arg).to_owned()).collect(), elevated)
    }
}

impl keytune_update::portable::UpdaterLauncher for Recorder {
    fn launch(&self, updater: &Path, working_dir: &Path, args: &[std::ffi::OsString]) -> std::io::Result<()> {
        self.note(updater, working_dir, args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect(), false)
    }
}
