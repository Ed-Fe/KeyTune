//! Entrar na conta pelo navegador do KeyTune, em duas fases.
//!
//! 1. O Chrome, o Brave ou o Edge abre num perfil novo, em music.youtube.com. A
//!    pessoa entra na conta e fecha a janela. Nada escuta enquanto ela digita.
//! 2. O mesmo perfil é reaberto sem janela, só para entregar os cookies, e apagado.
//!
//! Como nenhum navegador volta a usar aquela sessão, os cookies duram mais.

use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::account::{Account, Cookie, now};
use crate::http::{Error, Result};

const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(600);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const RELEASE_TIMEOUT: Duration = Duration::from_secs(10);
/// Fechar antes disso é sinal de que a janela foi para um navegador já aberto.
const EARLY_EXIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(250);
const PROFILE_PREFIX: &str = "keytune_login_";
const MAX_MESSAGE: u64 = 32 * 1024 * 1024;

/// O nome, o programa e onde ele costuma ficar no Windows. O Edge por último: ele
/// às vezes ignora o perfil separado.
const BROWSERS: [(&str, &str, &str); 3] = [
    ("Google Chrome", "google-chrome", r"Google\Chrome\Application\chrome.exe"),
    ("Brave", "brave", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
    ("Microsoft Edge", "msedge", r"Microsoft\Edge\Application\msedge.exe"),
];

const COMMON: [&str; 8] = [
    "--no-first-run",
    "--no-default-browser-check",
    "--no-service-autorun",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-features=Translate,MediaRouter",
    "--disable-background-mode",
    "--disable-extensions",
];

fn refused(text: String) -> Error {
    Error::Refused(text)
}

fn find_browser() -> Result<(&'static str, PathBuf)> {
    let roots: Vec<PathBuf> = if cfg!(windows) {
        ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .collect()
    } else {
        std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default()
    };
    let paths = BROWSERS.iter().flat_map(|(label, program, windows)| {
        let name = if cfg!(windows) { *windows } else { *program };
        roots.iter().map(move |root| (*label, root.join(name)))
    });
    let mut paths = paths.filter(|(_, path)| path.is_file());
    paths.next().ok_or_else(|| refused(tr("Não encontrei o Chrome, o Brave nem o Edge instalados para abrir o login.")))
}

/// Por onde o KeyTune desiste do login ao ser fechado.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// O navegador aberto por este módulo. Fecha junto com a variável.
struct Browser(Child);

impl Browser {
    fn exited(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }

    fn wait(&mut self, limit: Duration, cancel: &Cancel) -> bool {
        let start = Instant::now();
        while !self.exited() {
            if start.elapsed() >= limit || cancel.is_cancelled() {
                return false;
            }
            sleep(POLL);
        }
        true
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if !self.exited() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

/// A pasta com a sessão do Google. Some sempre, mesmo depois de um erro.
struct Profile(PathBuf);

impl Profile {
    fn new() -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("{PROFILE_PREFIX}{}_{}", std::process::id(), now()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path)?;
        Ok(Self(path))
    }

    /// Se nenhum navegador usa mais a pasta.
    fn is_free(&self) -> bool {
        let lock = self.0.join("lockfile");
        fs::symlink_metadata(self.0.join("SingletonLock")).is_err() && (!lock.exists() || fs::remove_file(lock).is_ok())
    }

    /// A porta e o caminho que o próprio navegador anuncia.
    fn endpoint(&self) -> Option<(u16, String)> {
        let text = fs::read_to_string(self.0.join("DevToolsActivePort")).ok()?;
        let (port, path) = text.split_once('\n')?;
        let path = path.trim();
        path.starts_with("/devtools/browser/").then_some((port.trim().parse().ok()?, path.to_owned()))
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        // O Windows pode segurar os arquivos por um instante depois que o navegador fecha.
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            sleep(POLL);
        }
    }
}

/// Apaga o que sobrou de um login interrompido, como numa queda de energia.
pub fn clean_leftovers() {
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else { return };
    let own = format!("{PROFILE_PREFIX}{}_", std::process::id());
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Só há um KeyTune aberto por pasta de dados, e este é o que está começando.
        if name.starts_with(PROFILE_PREFIX) && !name.starts_with(&own) {
            let profile = Profile(entry.path());
            // Em uso por outra cópia do KeyTune: fica.
            if !profile.is_free() {
                std::mem::forget(profile);
            }
        }
    }
}

fn launch(program: &Path, label: &str, profile: &Profile, extra: &[&str]) -> Result<Browser> {
    let mut folder = std::ffi::OsString::from("--user-data-dir=");
    folder.push(&profile.0);
    let mut command = Command::new(program);
    command.arg(folder).args(COMMON).args(extra);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let child = command.spawn();
    child.map(Browser).map_err(|_| refused(tr!("Não consegui abrir o {browser}. Tente de novo.", browser = label)))
}

/// Abre o navegador, espera a pessoa entrar e fechar a janela, e lê a sessão.
/// `None` quando ela fechou sem entrar.
pub fn sign_in(cancel: &Cancel) -> Result<Option<Account>> {
    let (label, program) = find_browser()?;
    let profile = Profile::new().map_err(|error| Error::Network(error.to_string()))?;
    let start = Instant::now();
    let mut browser = launch(&program, label, &profile, &["--new-window", "https://music.youtube.com/"])?;
    let closed = browser.wait(SIGN_IN_TIMEOUT, cancel);
    drop(browser);
    if cancel.is_cancelled() {
        return Ok(None);
    }
    if !closed {
        return Err(refused(tr(
            "O tempo para entrar na conta acabou e o KeyTune fechou o navegador. Tente de novo e feche a janela do navegador quando terminar.",
        )));
    }
    if start.elapsed() < EARLY_EXIT {
        return Err(refused(tr!(
            "O {browser} fechou logo ao abrir, sem mostrar a janela do login. Feche todas as janelas do {browser} e tente de novo.",
            browser = label
        )));
    }
    let release = Instant::now();
    while !profile.is_free() {
        if release.elapsed() > RELEASE_TIMEOUT {
            return Err(refused(tr!(
                "O {browser} continua aberto em segundo plano depois que a janela fechou. Feche o {browser} por completo, inclusive na área de notificação, e tente de novo.",
                browser = label
            )));
        }
        sleep(POLL);
    }
    let cookies = read_cookies(&program, label, &profile, cancel).map_err(|reason| {
        refused(tr!(
            "Você entrou na conta, mas o KeyTune não conseguiu pegar a sessão do {browser}. {what_happened}\n\nFeche todas as janelas do {browser} e tente de novo. Se continuar falhando, conecte pelo modo Exportar do navegador instalado ou Informar manualmente, com um arquivo cookies.txt.",
            browser = label,
            what_happened = reason
        ))
    })?;
    // Sem os cookies da conta, a pessoa fechou a janela antes de entrar.
    Ok(Account::new(Default::default(), cookies).ok().filter(Account::has_login_info))
}

/// Reabre o perfil sem janela. O erro diz o que aconteceu, para a pessoa.
fn read_cookies(program: &Path, label: &str, profile: &Profile, cancel: &Cancel) -> Result<Vec<Cookie>> {
    // Um arquivo velho apontaria para quem não é este navegador.
    let _ = fs::remove_file(profile.0.join("DevToolsActivePort"));
    let mut browser = launch(program, label, profile, &["--headless=new", "--remote-debugging-port=0", "about:blank"])?;
    let start = Instant::now();
    let (port, path) = loop {
        if let Some(endpoint) = profile.endpoint() {
            break endpoint;
        }
        if browser.exited() || cancel.is_cancelled() {
            return Err(refused(tr!(
                "O {browser} fechou sozinho quando o KeyTune o reabriu, sem janela, para pegar a sessão.",
                browser = label
            )));
        }
        if start.elapsed() > READ_TIMEOUT {
            return Err(refused(tr!(
                "O {browser} foi reaberto, sem janela, para entregar a sessão, mas não respondeu em {seconds} segundos.",
                browser = label,
                seconds = READ_TIMEOUT.as_secs()
            )));
        }
        sleep(POLL);
    };
    let cookies = ask_cookies(port, &path).map_err(|_| {
        refused(tr!("A conexão com o {browser} caiu enquanto o KeyTune lia os cookies.", browser = label))
    })?;
    browser.wait(RELEASE_TIMEOUT, cancel);
    Ok(cookies)
}

/// Fala com o navegador pelo endereço que ele anunciou, só neste computador.
fn ask_cookies(port: u16, path: &str) -> std::io::Result<Vec<Cookie>> {
    let broken = || std::io::Error::from(std::io::ErrorKind::InvalidData);
    let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    socket.set_read_timeout(Some(RELEASE_TIMEOUT))?;
    socket.set_write_timeout(Some(RELEASE_TIMEOUT))?;
    // A chave só serve para o servidor provar que entende o protocolo.
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: S2V5VHVuZSBsb2dpbiBrZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    socket.write_all(request.as_bytes())?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        socket.read_exact(&mut byte)?;
        head.push(byte[0]);
        if head.len() > 8192 {
            return Err(broken());
        }
    }
    if !head.starts_with(b"HTTP/1.1 101") {
        return Err(broken());
    }
    send_text(&mut socket, &json!({ "id": 1, "method": "Storage.getCookies" }).to_string())?;
    let start = Instant::now();
    let cookies = loop {
        if start.elapsed() > READ_TIMEOUT {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        let message: Value = serde_json::from_slice(&receive(&mut socket)?)?;
        if message.get("id").and_then(Value::as_i64) == Some(1) {
            let list = message.pointer("/result/cookies").and_then(Value::as_array).ok_or_else(broken)?;
            break list.iter().filter_map(Cookie::from_json).collect();
        }
    };
    let _ = send_text(&mut socket, &json!({ "id": 2, "method": "Browser.close" }).to_string());
    Ok(cookies)
}

/// Um quadro de texto de WebSocket. Quem pede é obrigado a mascarar; a máscara
/// zero vale, e aqui os dois lados estão no mesmo computador.
fn send_text(socket: &mut impl Write, text: &str) -> std::io::Result<()> {
    let length = u8::try_from(text.len()).ok().filter(|length| *length < 126);
    let length = length.ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut frame = vec![0x81, 0x80 | length, 0, 0, 0, 0];
    frame.extend_from_slice(text.as_bytes());
    socket.write_all(&frame)
}

/// A próxima mensagem inteira. Uma lista grande de cookies pode vir em pedaços.
fn receive(socket: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut message = Vec::new();
    loop {
        let mut head = [0; 2];
        socket.read_exact(&mut head)?;
        let length = match head[1] & 0x7f {
            126 => {
                let mut size = [0; 2];
                socket.read_exact(&mut size)?;
                u64::from(u16::from_be_bytes(size))
            }
            127 => {
                let mut size = [0; 8];
                socket.read_exact(&mut size)?;
                u64::from_be_bytes(size)
            }
            short => u64::from(short),
        };
        if length + message.len() as u64 > MAX_MESSAGE {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut part = vec![0; length as usize];
        socket.read_exact(&mut part)?;
        match head[0] & 0x0f {
            0x8 => return Err(std::io::ErrorKind::ConnectionAborted.into()),
            0x9 | 0xa => continue,
            _ => message.append(&mut part),
        }
        if head[0] & 0x80 != 0 {
            return Ok(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_the_pieces_of_a_message() {
        let mut data: Vec<u8> = vec![0x01, 2, b'o', b'l', 0x89, 1, b'x', 0x80, 126, 0, 200];
        data.extend(vec![b'a'; 200]);
        let message = receive(&mut data.as_slice()).unwrap();
        assert_eq!(message.len(), 202);
        assert!(message.starts_with(b"ola"));
        assert!(receive(&mut [0x88u8, 0].as_slice()).is_err());
    }

    /// Com um navegador de verdade, sem internet: `cargo test -p keytune-net -- --ignored browser`.
    #[test]
    #[ignore = "precisa do Chrome, do Brave ou do Edge"]
    fn a_real_browser_hands_over_its_cookies() {
        let (label, program) = find_browser().unwrap();
        let profile = Profile::new().unwrap();
        let folder = profile.0.clone();
        let cookies = read_cookies(&program, label, &profile, &Cancel::default()).unwrap();
        assert!(cookies.is_empty());
        drop(profile);
        assert!(!folder.exists());
    }
}
