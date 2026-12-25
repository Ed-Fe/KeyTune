//! A ponte com o programa de renderização isolada dos plugins portáteis (Windows).
//!
//! O programa lança o `keytune-portable-view-launcher.exe`, que roda o JavaScript do
//! plugin dentro de um AppContainer, sem rede nem arquivos, e devolve só a descrição
//! de uma tela. Antes de cada uso os dois executáveis têm o SHA-256 conferido contra
//! um manifesto de confiança guardado em outro lugar.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::portable_archive::MAX_SCRIPT_BYTES;
use crate::portable_views::{is_identifier, parse_view};
use crate::strict_json;
use crate::util::{is_sha256_hex, sha256_hex};

pub const LAUNCHER: &str = "keytune-portable-view-launcher.exe";
pub const WORKER: &str = "keytune-portable-view-worker.exe";
pub const MANIFEST: &str = "runtime-sha256.json";
const MAX_INPUT: usize = 32 * 1024;
const MAX_OUTPUT: usize = 32 * 1024 + 128;
const MAX_EXECUTABLE: u64 = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(7);
const MAX_LABEL_UNITS: usize = 112;

/// O runtime não está disponível ou não confere. O texto é técnico, em inglês.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortableRuntimeError(pub String);

impl std::fmt::Display for PortableRuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for PortableRuntimeError {}

type Result<T> = std::result::Result<T, PortableRuntimeError>;

fn fail<T>(message: &str) -> Result<T> {
    Err(PortableRuntimeError(message.to_owned()))
}

#[cfg(windows)]
fn is_reparse_point(info: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    info.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_info: &fs::Metadata) -> bool {
    false
}

fn check_path(path: &Path, directory: bool) -> Result<fs::Metadata> {
    let info = fs::symlink_metadata(path)
        .map_err(|_| PortableRuntimeError("Invalid portable runtime directory or file.".to_owned()))?;
    let right_type = if directory { info.is_dir() } else { info.is_file() };
    if !right_type || info.file_type().is_symlink() || is_reparse_point(&info) {
        return fail("Invalid portable runtime directory or file.");
    }
    Ok(info)
}

fn read_checked(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let info = check_path(path, false)?;
    if info.len() == 0 || info.len() > limit {
        return fail("Invalid portable runtime file size.");
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut data))
        .map_err(|_| PortableRuntimeError("Portable runtime file changed.".to_owned()))?;
    if data.len() as u64 != info.len() {
        return fail("Portable runtime file changed.");
    }
    Ok(data)
}

/// Os dois SHA-256 do manifesto de integridade, na ordem (launcher, worker).
fn integrity(path: &Path) -> Result<(String, String)> {
    let invalid = || PortableRuntimeError("Invalid portable runtime integrity metadata.".to_owned());
    let value = strict_json::parse(&read_checked(path, 2048)?).map_err(|_| invalid())?;
    let map = value.as_object().filter(|map| map.len() == 2).ok_or_else(invalid)?;
    let version_ok = map.get("schema_version").is_some_and(|version| version.as_i64() == Some(1));
    let files = map.get("files").and_then(Value::as_object).filter(|files| files.len() == 2).ok_or_else(invalid)?;
    let digest =
        |name: &str| files.get(name).and_then(Value::as_str).filter(|digest| is_sha256_hex(digest)).map(str::to_owned);
    match (version_ok, digest(LAUNCHER), digest(WORKER)) {
        (true, Some(launcher), Some(worker)) => Ok((launcher, worker)),
        _ => Err(invalid()),
    }
}

/// Compara sem parar no primeiro byte diferente.
fn same_digest(left: &str, right: &str) -> bool {
    left.len() == right.len() && left.bytes().zip(right.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// `[a-z][a-z0-9+.-]*://` em qualquer ponto, drive, caminho de rede ou `/`, `content:`, `file:` no começo.
fn looks_private(value: &str) -> bool {
    let chars: Vec<char> = value.chars().collect();
    let scheme_char = |c: char| c.is_ascii_alphanumeric() || "+.-".contains(c);
    let mut index = 0;
    while let Some(found) = value[index..].find("://") {
        let position = index + found;
        let run: Vec<char> = value[..position].chars().rev().take_while(|c| scheme_char(*c)).collect();
        if run.iter().any(char::is_ascii_alphabetic) {
            return true;
        }
        index = position + 3;
    }
    let starts_word = |at: usize| at == 0 || chars[at - 1].is_whitespace();
    for at in 0..chars.len() {
        if !starts_word(at) {
            continue;
        }
        let drive = chars.get(at).is_some_and(char::is_ascii_alphabetic)
            && chars.get(at + 1) == Some(&':')
            && matches!(chars.get(at + 2), Some('\\' | '/'));
        let unc = chars.get(at) == Some(&'\\') && chars.get(at + 1) == Some(&'\\');
        if drive || unc {
            return true;
        }
    }
    let lower = value.to_lowercase();
    lower.starts_with('/') || lower.starts_with("content:") || lower.starts_with("file:")
}

fn is_sanitized_category(c: char) -> bool {
    // Cc, Cf, Zl e Zp (Cs não existe em texto Rust).
    c.is_control()
        || matches!(c as u32, 0x2028 | 0x2029 | 0x00AD | 0x061C | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF)
}

/// O texto da faixa que o plugin pode receber: sem endereços nem caminhos, curto e sem controles.
pub fn safe_playback_label(value: Option<&Value>) -> String {
    let Some(Value::String(text)) = value else { return String::new() };
    let text = text.trim();
    if looks_private(text) {
        return String::new();
    }
    let mut result = String::new();
    let mut units = 0;
    for c in text.chars() {
        let width = c.len_utf16();
        if units + width > MAX_LABEL_UNITS {
            break;
        }
        result.push(if is_sanitized_category(c) { ' ' } else { c });
        units += width;
    }
    result.trim().to_owned()
}

/// A linha de entrada do renderizador: só o evento, os valores e o resumo da reprodução.
pub fn encode_input(data: &Value) -> Result<Vec<u8>> {
    let invalid = |message: &str| PortableRuntimeError(message.to_owned());
    let Some(map) =
        data.as_object().filter(|map| map.keys().all(|key| ["event", "values", "playback"].contains(&key.as_str())))
    else {
        return Err(invalid("Invalid portable view input."));
    };
    let event = map.get("event").cloned().unwrap_or(Value::Null);
    if !event.is_null() {
        let valid = event.as_object().is_some_and(|fields| {
            fields.len() == 3
                && fields.get("type").and_then(Value::as_str) == Some("activate")
                && ["viewId", "controlId"]
                    .iter()
                    .all(|key| fields.get(*key).and_then(Value::as_str).is_some_and(is_identifier))
        });
        if !valid {
            return Err(invalid("Invalid portable view activation."));
        }
    }
    let values = map.get("values").cloned().unwrap_or_else(|| json!({}));
    let values_ok = values.as_object().is_some_and(|fields| {
        fields.len() <= 32
            && fields.iter().all(|(key, value)| {
                is_identifier(key)
                    && (value.is_boolean() || value.as_str().is_some_and(|text| text.chars().count() <= 512))
            })
    });
    if !values_ok {
        return Err(invalid("Invalid portable view state."));
    }
    let playback = match map.get("playback") {
        Some(Value::Object(snapshot)) => json!({
            "title": safe_playback_label(snapshot.get("title")),
            "artist": safe_playback_label(snapshot.get("artist")),
            "playing": snapshot.get("playing") == Some(&Value::Bool(true)),
        }),
        _ => Value::Null,
    };
    let body = json!({"mode": "view", "input": {"event": event, "values": values, "playback": playback}});
    let mut bytes = serde_json::to_vec(&body).map_err(|_| invalid("Portable view request is too large."))?;
    if bytes.is_empty() || bytes.len() > MAX_INPUT {
        return Err(invalid("Portable view request is too large."));
    }
    bytes.push(b'\n');
    Ok(bytes)
}

/// Onde estão os executáveis e o manifesto de confiança.
#[derive(Debug, Clone)]
pub struct PortableRuntime {
    directory: Option<PathBuf>,
    anchor: Option<PathBuf>,
    checkout_output: Option<PathBuf>,
}

impl PortableRuntime {
    /// Ao lado do programa instalado; numa compilação de desenvolvimento, na pasta `build/`
    /// do repositório (`scripts/build_portable_plugin_runtime.py develop`).
    pub fn discover() -> Self {
        let installed = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
        if let Some(folder) = installed.filter(|folder| folder.join("portable_plugins").is_dir()) {
            return Self {
                directory: Some(folder.join("portable_plugins")),
                anchor: Some(folder.join(MANIFEST)),
                checkout_output: None,
            };
        }
        if cfg!(debug_assertions)
            && let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3)
        {
            let output = root.join("build").join("portable-plugin-dev");
            return Self {
                directory: Some(output.join("portable_plugins")),
                anchor: Some(output.join(MANIFEST)),
                checkout_output: Some(output),
            };
        }
        Self { directory: None, anchor: None, checkout_output: None }
    }

    /// Pastas explícitas, só para a verificação do pacote e para os testes.
    pub fn with_paths(directory: PathBuf, anchor: PathBuf) -> Self {
        Self { directory: Some(directory), anchor: Some(anchor), checkout_output: None }
    }

    fn paths(&self, verify_bytes: bool) -> Result<PathBuf> {
        let (Some(directory), Some(anchor)) = (&self.directory, &self.anchor) else {
            return fail("Windows plugin runtime is unavailable.");
        };
        if !cfg!(windows) {
            return fail("Windows plugin runtime is unavailable.");
        }
        if let Some(output) = &self.checkout_output {
            if let Some(parent) = output.parent() {
                check_path(parent, true)?;
            }
            check_path(output, true)?;
        }
        check_path(directory, true)?;
        let trusted = integrity(anchor)?;
        if trusted != integrity(&directory.join(MANIFEST))? {
            return fail("Portable runtime integrity manifests differ.");
        }
        for (name, digest) in [(LAUNCHER, &trusted.0), (WORKER, &trusted.1)] {
            let path = directory.join(name);
            if verify_bytes {
                let observed = sha256_hex(&read_checked(&path, MAX_EXECUTABLE)?);
                if !same_digest(&observed, digest) {
                    return fail("Portable runtime executable integrity check failed.");
                }
            } else {
                check_path(&path, false)?;
            }
        }
        Ok(directory.join(LAUNCHER))
    }

    /// Se os arquivos do runtime estão no lugar. Não promete que vai funcionar.
    pub fn available(&self) -> bool {
        self.paths(false).is_ok()
    }

    /// Confere os arquivos e os SHA-256 dos dois executáveis contra os dois manifestos, sem
    /// lançar nada. Serve à verificação do pacote montado.
    pub fn verify(&self) -> std::result::Result<(), PortableRuntimeError> {
        self.paths(true).map(|_| ())
    }

    /// Roda o código do plugin e devolve a tela que ele descreveu, já validada.
    pub fn render(&self, source: &[u8], input: &Value) -> Result<Value> {
        let failed = || PortableRuntimeError("The isolated plugin could not render a view.".to_owned());
        if source.is_empty()
            || source.len() as u64 > MAX_SCRIPT_BYTES
            || source.contains(&0)
            || std::str::from_utf8(source).is_err()
        {
            return fail("Invalid portable plugin entrypoint.");
        }
        let mut frame = format!("{}\n", source.len()).into_bytes();
        frame.extend_from_slice(source);
        frame.push(b'\n');
        frame.extend_from_slice(&encode_input(input)?);
        let launcher = self.paths(true)?;
        let output = run_launcher(&launcher, frame).ok_or_else(failed)?;
        let response = strict_json::parse(&output).map_err(|_| failed())?;
        let valid = response.as_object().is_some_and(|map| {
            map.len() == 2
                && map.get("type").and_then(Value::as_str) == Some("result")
                && map.get("value").is_some_and(Value::is_object)
        });
        if !valid {
            return fail("The isolated plugin returned an invalid view.");
        }
        let view = response["value"].clone();
        parse_view(&view).map_err(|_| failed())?;
        Ok(view)
    }
}

fn environment() -> Option<(PathBuf, String, String)> {
    let system_root = std::env::var("SystemRoot").ok()?;
    let local = std::env::var("LOCALAPPDATA").ok()?;
    if !Path::new(&system_root).is_absolute() || !Path::new(&local).is_absolute() {
        return None;
    }
    Some((Path::new(&system_root).join("System32"), system_root, local))
}

/// Lança o launcher só com `SystemRoot` e `LOCALAPPDATA`, sem janela, e devolve a
/// linha de resposta (sem o `\n` final). `None` se algo falhar ou passar do prazo.
fn run_launcher(launcher: &Path, frame: Vec<u8>) -> Option<Vec<u8>> {
    let (system32, system_root, local) = environment()?;
    let mut command = Command::new(launcher);
    command
        .env_clear()
        .env("SystemRoot", system_root)
        .env("LOCALAPPDATA", local)
        .current_dir(system32)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::util::hide_window(&mut command);
    let mut child = command.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let mut stdout = child.stdout.take()?;
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&frame);
    });
    let reader = std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = (&mut stdout).take(MAX_OUTPUT as u64 + 1).read_to_end(&mut output);
        output
    });
    let started = Instant::now();
    let mut expired = false;
    // A resposta termina quando o launcher fecha a saída; se não fechar a tempo, é morto.
    while !reader.is_finished() {
        if started.elapsed() >= TIMEOUT {
            expired = true;
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let output = reader.join().ok()?;
    let oversize = output.len() > MAX_OUTPUT;
    if oversize {
        let _ = child.kill();
    }
    let wait_until = Instant::now() + Duration::from_secs(1);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= wait_until => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(2)),
            Err(_) => break None,
        }
    };
    let _ = writer.join();
    let well_formed = output.ends_with(b"\n") && !output[..output.len().saturating_sub(1)].contains(&b'\n');
    if expired || oversize || !status?.success() || !well_formed {
        return None;
    }
    Some(output[..output.len() - 1].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_contains_only_a_bounded_consent_snapshot() {
        let frame = encode_input(&json!({
            "values": {"query": "Canção", "selected": true},
            "event": {"viewId": "view", "controlId": "button", "type": "activate"},
            "playback": {"title": "Audiolivro\nparte 2", "artist": "https://private.example/user",
                         "playing": true, "url": "https://private.example/file", "token": "ignore"}
        }))
        .unwrap();
        assert!(frame.ends_with(b"\n"));
        let value: Value = serde_json::from_slice(&frame).unwrap();
        assert_eq!(value["mode"], "view");
        assert_eq!(value["input"]["playback"], json!({"title": "Audiolivro parte 2", "artist": "", "playing": true}));
        assert_eq!(value["input"]["values"]["query"], "Canção");
        let empty: Value = serde_json::from_slice(&encode_input(&json!({})).unwrap()).unwrap();
        assert_eq!(empty["input"]["playback"], Value::Null);
        assert_eq!(empty["input"]["event"], Value::Null);
        assert_eq!(empty["input"]["values"], json!({}));
    }

    #[test]
    fn unexpected_shape_invalid_events_and_oversized_input_are_refused() {
        let big: serde_json::Map<String, Value> =
            (0..32).map(|index| (format!("field{index}"), json!("😀".repeat(512)))).collect();
        let cases = [
            json!({"capability": "network"}),
            json!({"values": {"x": {"url": "https://example.test"}}}),
            json!({"event": {"viewId": "a", "controlId": "b", "type": "change"}}),
            json!({"event": {"viewId": "a", "controlId": "b"}}),
            json!({"event": {"viewId": "1a", "controlId": "b", "type": "activate"}}),
            json!({"values": {"bad key": true}}),
            json!({"values": {"ok": "x".repeat(513)}}),
            json!({"values": Value::Object(big)}),
            json!([]),
        ];
        for case in cases {
            assert!(encode_input(&case).is_err(), "{case}");
        }
        let many: serde_json::Map<String, Value> = (0..33).map(|index| (format!("f{index}"), json!(true))).collect();
        assert!(encode_input(&json!({"values": Value::Object(many)})).is_err());
    }

    #[test]
    fn playback_labels_hide_addresses_paths_and_control_characters() {
        let label = |text: &str| safe_playback_label(Some(&json!(text)));
        assert_eq!(label("  Faixa  um "), "Faixa  um");
        assert_eq!(label("https://example.test/a"), "");
        assert_eq!(label("veja ftp://host/x"), "");
        assert_eq!(label("C:\\Musicas\\a.mp3"), "");
        assert_eq!(label("em D:/audio"), "");
        assert_eq!(label("\\\\servidor\\pasta"), "");
        assert_eq!(label("/home/a"), "");
        assert_eq!(label("file:x"), "");
        assert_eq!(label("CONTENT:x"), "");
        assert_eq!(label("Título: parte 2"), "Título: parte 2");
        assert_eq!(label("a\u{202e}b\u{200b}c"), "a b c");
        assert_eq!(label(&"a".repeat(200)).len(), 112);
        assert_eq!(label(&"😀".repeat(100)).chars().count(), 56);
        assert_eq!(safe_playback_label(None), "");
        assert_eq!(safe_playback_label(Some(&json!(5))), "");
    }

    #[test]
    fn integrity_manifest_is_strict() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(MANIFEST);
        let files = json!({LAUNCHER: "a".repeat(64), WORKER: "b".repeat(64)});
        fs::write(&path, json!({"schema_version": 1, "files": files}).to_string()).unwrap();
        assert_eq!(integrity(&path), Ok(("a".repeat(64), "b".repeat(64))));
        let mut with_foreign = files.clone();
        with_foreign["foreign.exe"] = json!("c".repeat(64));
        let invalid = [
            r#"{"schema_version":1,"schema_version":1,"files":{}}"#.to_owned(),
            json!({"schema_version": true, "files": files}).to_string(),
            json!({"schema_version": 1, "files": with_foreign}).to_string(),
            json!({"schema_version": 1, "files": {LAUNCHER: "A".repeat(64), WORKER: "b".repeat(64)}}).to_string(),
            json!({"schema_version": 1, "files": files, "extra": 1}).to_string(),
        ];
        for text in invalid {
            fs::write(&path, &text).unwrap();
            assert!(integrity(&path).is_err(), "{text}");
        }
    }

    #[test]
    fn digests_compare_exactly() {
        assert!(same_digest(&"a".repeat(64), &"a".repeat(64)));
        assert!(!same_digest(&"a".repeat(64), &format!("{}b", "a".repeat(63))));
        assert!(!same_digest("a", "ab"));
    }

    #[test]
    fn a_missing_runtime_is_reported_as_unavailable() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = PortableRuntime::with_paths(folder.path().join("portable_plugins"), folder.path().join(MANIFEST));
        assert!(!runtime.available());
        assert!(runtime.render(b"export default 1", &json!({})).is_err());
        assert!(runtime.render(b"", &json!({})).is_err());
        assert!(runtime.render(b"a\x00", &json!({})).is_err());
        assert!(runtime.render(b"\xff", &json!({})).is_err());
    }
}
