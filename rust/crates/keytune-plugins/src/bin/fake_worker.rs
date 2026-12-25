//! Um processo de plugin de mentira, só para os testes do protocolo.
//!
//! Com o argumento `<modo>` ele faz o papel do worker Python (linhas JSON em
//! stdin/stdout). Chamado como `keytune-portable-view-launcher.exe` ele faz o papel do
//! renderizador isolado das telas portáteis.

use std::collections::VecDeque;
use std::io::{BufRead, Read, Write};

use serde_json::{Value, json};

fn send(message: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

fn read_message(input: &mut impl BufRead) -> Option<Value> {
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if let Ok(value) = serde_json::from_str(&line) {
            return Some(value);
        }
    }
}

/// Faz uma chamada ao host e conta o resultado no stderr (que vai para o registro do plugin).
/// Os eventos que chegam enquanto espera a resposta vão para `pending`, para não se perderem.
fn call(input: &mut impl BufRead, pending: &mut VecDeque<Value>, method: &str, arguments: &Value) {
    send(&json!({"type": "request", "id": "r1", "method": method, "arguments": arguments}));
    while let Some(message) = read_message(input) {
        if message["type"] == "response" && message["id"] == "r1" {
            eprintln!("RESULT {}", json!({"method": method, "response": message}));
            return;
        }
        pending.push_back(message);
    }
}

fn worker(mode: &str) {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let Some(start) = read_message(&mut input) else { return };
    match mode {
        "crash" => std::process::exit(3),
        "silent" => std::thread::sleep(std::time::Duration::from_secs(120)),
        "garbage" => {
            println!("isto não é JSON");
            println!("[1, 2]");
            println!("{}", json!({"type": "unknown"}));
        }
        "huge" => {
            let line = "x".repeat(5 * 1024 * 1024);
            println!("{line}");
            std::thread::sleep(std::time::Duration::from_secs(120));
        }
        _ => {}
    }
    eprintln!("START {}", start["context"]["plugin_id"]);
    send(&json!({"type": "ready"}));
    if mode == "crash_after_ready" {
        std::process::exit(5);
    }
    let mut pending = VecDeque::new();
    loop {
        let message = match pending.pop_front() {
            Some(message) => message,
            None => match read_message(&mut input) {
                Some(message) => message,
                None => break,
            },
        };
        if message["type"] != "event" {
            continue;
        }
        match message["event"].as_str() {
            Some("call") => {
                let (method, arguments) =
                    (message["payload"]["method"].as_str().unwrap_or(""), &message["payload"]["arguments"]);
                call(&mut input, &mut pending, method, arguments);
            }
            Some(other) => eprintln!("EVENT {other} {}", message["payload"]),
            None => {}
        }
    }
    eprintln!("STOPPED");
}

/// O renderizador das telas portáteis: lê o quadro `<tamanho>\n<código>\n<entrada>\n`.
fn launcher() {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut size = String::new();
    let _ = input.read_line(&mut size);
    let size: usize = size.trim().parse().unwrap_or(0);
    let mut source = vec![0; size];
    let _ = input.read_exact(&mut source);
    let mut newline = [0u8; 1];
    let _ = input.read_exact(&mut newline);
    let mut line = String::new();
    let _ = input.read_line(&mut line);
    let data: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    let source = String::from_utf8_lossy(&source);
    if source.contains("FAIL") {
        std::process::exit(1);
    }
    if source.contains("SLEEP") {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
    if source.contains("HUGE") {
        println!("{}", "a".repeat(100 * 1024));
        return;
    }
    if source.contains("BADVIEW") {
        println!("{}", json!({"type": "result", "value": {"version": 2}}));
        return;
    }
    let mut label = "Plugin ok".to_owned();
    if let Some(control) = data["input"]["event"]["controlId"].as_str() {
        label = format!("Evento {control}");
    }
    if let Some(title) = data["input"]["playback"]["title"].as_str() {
        label = format!("{label}; faixa {title}");
    }
    let view = json!({
        "version": 1, "id": "fake", "title": "Tela de teste",
        "controls": [
            {"id": "info", "kind": "label", "label": label},
            {"id": "go", "kind": "button", "label": "Atualizar"}
        ]
    });
    println!("{}", json!({"type": "result", "value": view}));
}

fn main() {
    let exe =
        std::env::current_exe().ok().and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()));
    if exe.is_some_and(|name| name.starts_with("keytune-portable-view-launcher")) {
        launcher();
    } else {
        worker(&std::env::args().nth(1).unwrap_or_default());
    }
}
