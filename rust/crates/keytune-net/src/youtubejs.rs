//! O YouTube.js: um processo do Node, com os mesmos scripts da versão em Python,
//! que resolve o áudio de um vídeo e o serve ao MPV num endereço local.
//!
//! Cada pedido é uma linha JSON com um número, e a resposta traz o mesmo número:
//! um pedido demorado não segura os outros. O processo fica de pé enquanto o
//! KeyTune está aberto, porque é por ele que a música passa. As consultas têm um
//! processo só delas: uma que demore ou falhe não interrompe o que toca.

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
use crate::music::duration;
use crate::youtube::{Stream, Video, beside_program, command, node};

const RESULT: &str = "KEYTUNE_YOUTUBEJS_RESULT=";
const TIMEOUT: Duration = Duration::from_secs(15);
const ACTION_TIMEOUT: Duration = Duration::from_secs(30);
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

type Slot = Mutex<Option<Process>>;

/// O processo por onde a música passa.
static PROCESS: Slot = Mutex::new(None);
/// O das consultas, aberto só quando alguma é feita.
static ACTIONS: Slot = Mutex::new(None);
const PLAYBACK_SCRIPT: &str = "resolve.mjs";
const ACTIONS_SCRIPT: &str = "actions.mjs";
static NEXT: AtomicU64 = AtomicU64::new(1);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A pasta dos scripts com os pacotes deles: a do programa ou a que o KeyTune em
/// Python instala. Uma instalação antiga, sem algum pacote, não serve.
fn scripts() -> Option<PathBuf> {
    scripts_in(&keytune_core::paths::storage_dir())
}

/// A mesma pasta, com os dados guardados em `storage`.
pub fn scripts_in(storage: &Path) -> Option<PathBuf> {
    let installed = storage.join("resources").join("youtubejs");
    let complete = |folder: &PathBuf| {
        let needed =
            ["resolve.mjs", "playback/account_stream.mjs", "node_modules/youtubei.js", "node_modules/googlevideo"];
        needed.iter().all(|name| folder.join(name).exists())
    };
    [beside_program("youtubejs"), Some(installed)].into_iter().flatten().find(complete)
}

fn start(folder: &Path, script: &str) -> Result<Process, String> {
    let node = node().ok_or("Node.js")?;
    let cache = keytune_core::paths::storage_dir().join("youtubejs-cache");
    let _ = std::fs::create_dir_all(&cache);
    let mut child = command(&node)
        .arg(script)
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
fn send(slot: &Slot, script: &str, request: &mut Value) -> Result<Receiver<Value>, String> {
    let mut current = lock(slot);
    if current.as_mut().is_some_and(|process| !matches!(process.child.try_wait(), Ok(None))) {
        *current = None;
    }
    if current.is_none() {
        *current = Some(start(&scripts().ok_or("YouTube.js")?, script)?);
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
        *current = scripts().and_then(|folder| start(&folder, PLAYBACK_SCRIPT).ok());
    }
}

/// Encerra o processo, com o que ele estiver tocando.
pub fn stop() {
    for slot in [&PROCESS, &ACTIONS] {
        if let Some(mut process) = lock(slot).take() {
            let _ = process.child.kill();
            let _ = process.child.wait();
        }
    }
}

/// Os vídeos que o YouTube sugere depois deste. Com a conta, os que ele sugere a ela.
pub fn related(link: &str, account: Option<&Account>) -> Result<Vec<Video>, String> {
    let mut request = json!({ "action": "related_videos", "media_url": link });
    sign(&mut request, account);
    let receiver = send(&ACTIONS, ACTIONS_SCRIPT, &mut request)?;
    let answer = receiver.recv_timeout(ACTION_TIMEOUT).map_err(|_| "YouTube.js".to_owned())?;
    match answer.get("error").and_then(Value::as_str) {
        Some(error) => Err(error.to_owned()),
        None => Ok(parse_videos(&answer)),
    }
}

/// Uma ação qualquer do `actions.mjs` (comentários, chat, notificações, canais...).
/// A resposta volta como veio; o `error` do script vira `Err`.
pub fn action(name: &str, fields: Value, account: Option<&Account>) -> Result<Value, String> {
    let mut request = fields;
    if !request.is_object() {
        request = json!({});
    }
    request["action"] = json!(name);
    sign(&mut request, account);
    let receiver = send(&ACTIONS, ACTIONS_SCRIPT, &mut request)?;
    let answer = receiver.recv_timeout(ACTION_TIMEOUT).map_err(|_| "YouTube.js".to_owned())?;
    match answer.get("error").and_then(Value::as_str) {
        Some(error) => Err(error.to_owned()),
        None => Ok(answer),
    }
}

fn parse_videos(answer: &Value) -> Vec<Video> {
    let read = |entry: &Value| {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let seconds = entry.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
        let duration_ms =
            if seconds > 0.0 { (seconds * 1000.0) as i64 } else { duration(&text("duration_text")).unwrap_or(0) };
        let (id, title) = (text("id"), text("title"));
        (id.len() == 11 && !title.is_empty()).then(|| Video {
            id,
            title,
            channel: text("channel"),
            duration_ms,
            music: false,
        })
    };
    answer.get("entries").and_then(Value::as_array).into_iter().flatten().filter_map(read).collect()
}

fn sign(request: &mut Value, account: Option<&Account>) {
    if let Some(account) = account {
        request["cookie"] = json!(account.cookie_header());
        request["account_index"] = json!(account.index());
    }
}

/// O áudio de um vídeo. A conta só entra quando o YouTube recusa sem ela.
pub fn stream(link: &str, account: Option<&Account>) -> Result<Stream, Failure> {
    let mut request = json!({ "media_url": link });
    sign(&mut request, account);
    let receiver = send(&PROCESS, PLAYBACK_SCRIPT, &mut request).map_err(Failure::Other)?;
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
    fn reads_related_videos() {
        let answer = json!({ "entries": [
            { "id": "aaaaaaaaaaa", "title": "Um", "channel": "Ana", "duration": 65 },
            { "id": "bbbbbbbbbbb", "title": "Dois", "duration_text": "1:02:03" },
            { "id": "bbbbbbbbbbb", "title": "" },
            { "id": "UCcanal", "title": "Canal" },
        ] });
        assert_eq!(
            parse_videos(&answer).iter().map(Video::label).collect::<Vec<_>>(),
            ["Um — Ana — 1:05", "Dois — 1:02:03"]
        );
    }

    #[test]
    fn reads_the_answers() {
        assert_eq!(parse("[youtubejs] um aviso"), None);
        let (id, answer) =
            parse(r#"KEYTUNE_YOUTUBEJS_RESULT={"id":7,"stream_url":"http://127.0.0.1/a","title":"T"}"#).unwrap();
        assert_eq!((id, read(&answer).unwrap().url.as_str()), (7, "http://127.0.0.1/a"));
        let failure = |answer: Value| read(&answer).unwrap_err();
        assert_eq!(failure(json!({ "error": "privado" })), Failure::Video("privado".into()));
        assert_eq!(failure(json!({ "error": "robô", "reason": "blocked" })), Failure::Blocked("robô".into()));
        assert_eq!(failure(json!({ "error": "demorou", "reason": "timeout" })), Failure::Other("demorou".into()));
    }
}
