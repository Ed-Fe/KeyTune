//! O YouTube.js: um processo do Node, com os mesmos scripts da versão em Python,
//! que resolve o áudio de um vídeo e o serve ao MPV num endereço local.
//!
//! Cada pedido é uma linha JSON com um número, e a resposta traz o mesmo número:
//! um pedido demorado não segura os outros. O processo fica de pé enquanto o
//! KeyTune está aberto, porque é por ele que a música passa.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::account::Account;
use crate::youtube::{Stream, beside_program, command, node};

const RESULT: &str = "KEYTUNE_YOUTUBEJS_RESULT=";
const TIMEOUT: Duration = Duration::from_secs(15);
/// As últimas linhas soltas do processo, para explicar por que ele caiu.
const KEPT_LINES: usize = 20;

/// Por que o YouTube.js não abriu o vídeo.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// O problema é do vídeo: o yt-dlp receberia a mesma resposta.
    Video(String),
    /// O YouTube recusa quem não está conectado.
    Blocked(String),
    /// O YouTube.js não serviu, mas o yt-dlp pode servir.
    Other(String),
}

type Pending = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

struct Process {
    child: Child,
    input: ChildStdin,
    pending: Pending,
    lines: Arc<Mutex<VecDeque<String>>>,
}

static PROCESS: Mutex<Option<Process>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A pasta dos scripts com os pacotes deles: a do programa ou a que o KeyTune em
/// Python instala. Uma instalação antiga, sem algum pacote, não serve.
fn scripts() -> Option<PathBuf> {
    let installed = keytune_core::paths::storage_dir().join("resources").join("youtubejs");
    let complete = |folder: &PathBuf| {
        let needed = ["resolve.mjs", "playback/account_stream.mjs", "node_modules/youtubei.js", "node_modules/googlevideo"];
        needed.iter().all(|name| folder.join(name).exists())
    };
    [beside_program("youtubejs"), Some(installed)].into_iter().flatten().find(complete)
}

fn start(folder: &Path) -> Result<Process, String> {
    let node = node().ok_or("Node.js")?;
    let cache = keytune_core::paths::storage_dir().join("youtubejs-cache");
    let _ = std::fs::create_dir_all(&cache);
    let mut child = command(&node)
        .arg("resolve.mjs")
        .arg(cache)
        .current_dir(folder)
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err("Node.js".into());
    };
    let (pending, lines) = (Pending::default(), Arc::new(Mutex::new(VecDeque::new())));
    let (waiting, kept) = (pending.clone(), lines.clone());
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if let Some((id, answer)) = parse(&line) {
                if let Some(sender) = lock(&waiting).remove(&id) {
                    let _ = sender.send(answer);
                }
                continue;
            }
            let mut kept = lock(&kept);
            if kept.len() == KEPT_LINES {
                kept.pop_front();
            }
            kept.push_back(line);
        }
        // O processo acabou: sem o remetente, quem espera fica sabendo na hora.
        lock(&waiting).clear();
    });
    Ok(Process { child, input, pending, lines })
}

fn parse(line: &str) -> Option<(u64, Value)> {
    let answer: Value = serde_json::from_str(line.strip_prefix(RESULT)?).ok()?;
    Some((answer.get("id")?.as_u64()?, answer))
}

/// Entrega o pedido ao processo, que é aberto se preciso.
fn send(request: &mut Value) -> Result<Receiver<Value>, String> {
    let mut current = lock(&PROCESS);
    if current.as_mut().is_some_and(|process| !matches!(process.child.try_wait(), Ok(None))) {
        *current = None;
    }
    if current.is_none() {
        *current = Some(start(&scripts().ok_or("YouTube.js")?)?);
    }
    let process = current.as_mut().ok_or("YouTube.js")?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    request["id"] = json!(id);
    let (sender, receiver) = channel();
    lock(&process.pending).insert(id, sender);
    let written = writeln!(process.input, "{request}").and_then(|()| process.input.flush());
    if let Err(error) = written {
        *current = None;
        return Err(error.to_string());
    }
    Ok(receiver)
}

/// Abre o processo antes da primeira faixa, que assim não espera por ele.
pub fn warm_up() {
    let mut current = lock(&PROCESS);
    if current.is_none() {
        *current = scripts().and_then(|folder| start(&folder).ok());
    }
}

/// Encerra o processo, com o que ele estiver tocando.
pub fn stop() {
    if let Some(mut process) = lock(&PROCESS).take() {
        let _ = process.child.kill();
        let _ = process.child.wait();
    }
}

/// O áudio de um vídeo. A conta só entra quando o YouTube recusa sem ela.
pub fn stream(link: &str, account: Option<&Account>) -> Result<Stream, Failure> {
    let mut request = json!({ "media_url": link });
    if let Some(account) = account {
        request["cookie"] = json!(account.cookie_header());
        request["account_index"] = json!(account.index());
    }
    let receiver = send(&mut request).map_err(Failure::Other)?;
    match receiver.recv_timeout(TIMEOUT) {
        Ok(answer) => read(&answer),
        Err(_) => {
            let detail = lock(&PROCESS).as_ref().and_then(|process| lock(&process.lines).back().cloned());
            Err(Failure::Other(detail.unwrap_or_default()))
        }
    }
}

fn read(answer: &Value) -> Result<Stream, Failure> {
    let text = |key: &str| answer.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let url = text("stream_url");
    if !url.is_empty() {
        let live = answer.get("is_live").and_then(Value::as_bool).unwrap_or(false);
        return Ok(Stream { url, title: text("title"), headers: Vec::new(), live });
    }
    Err(match text("reason").as_str() {
        "" => Failure::Video(text("error")),
        "blocked" | "age" => Failure::Blocked(text("error")),
        _ => Failure::Other(text("error")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answers() {
        assert_eq!(parse("[youtubejs] um aviso"), None);
        let (id, answer) = parse(r#"KEYTUNE_YOUTUBEJS_RESULT={"id":7,"stream_url":"http://127.0.0.1/a","title":"T"}"#).unwrap();
        assert_eq!((id, read(&answer).unwrap().url.as_str()), (7, "http://127.0.0.1/a"));
        let failure = |answer: Value| read(&answer).unwrap_err();
        assert_eq!(failure(json!({ "error": "privado" })), Failure::Video("privado".into()));
        assert_eq!(failure(json!({ "error": "robô", "reason": "blocked" })), Failure::Blocked("robô".into()));
        assert_eq!(failure(json!({ "error": "demorou", "reason": "timeout" })), Failure::Other("demorou".into()));
    }
}
