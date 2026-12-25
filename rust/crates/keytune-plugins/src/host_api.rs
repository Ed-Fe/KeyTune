//! As partes da API dos plugins que não dependem da janela: ajustes privados, arquivos
//! de texto e pedidos HTTP. Cada função devolve o mesmo valor, ou o mesmo erro, de
//! `PluginHostAdapter` em Python (`src/player/plugins/host.py`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::contract::{ErrorKind, HostError};
use crate::net::{self, Call, NetError};
use crate::util::py_str;

pub const MAX_NETWORK_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_TEXT_FILE_BYTES: usize = 2 * 1024 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const HTTP_REDIRECTS: u32 = 10;
const HTTP_AGENT: &str = "KeyTune/2 plugin";

/// O equivalente a `int(valor)` do Python para um argumento do plugin.
pub fn to_int(value: &Value) -> Result<i64, HostError> {
    match value {
        Value::Bool(flag) => Ok(i64::from(*flag)),
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().filter(|float| float.is_finite()).map(|float| float.trunc() as i64))
            .ok_or_else(|| HostError::value(format!("Valor inteiro inválido: {number}"))),
        Value::String(text) => text.trim().parse::<i64>().map_err(|_| {
            HostError::value(format!(
                "invalid literal for int() with base 10: {}",
                crate::util::py_repr(&Value::String(text.clone()))
            ))
        }),
        other => {
            Err(HostError::value(format!("int() argument must be a string or a real number, not {}", type_name(other))))
        }
    }
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "'NoneType'",
        Value::Array(_) => "'list'",
        Value::Object(_) => "'dict'",
        _ => "'value'",
    }
}

/// `max(minimo, min(maximo, int(argumentos[chave] ou padrao)))`.
pub fn clamped(arguments: &Value, key: &str, default: i64, minimum: i64, maximum: i64) -> Result<i64, HostError> {
    let value = match arguments.get(key) {
        Some(value) => to_int(value)?,
        None => default,
    };
    Ok(value.clamp(minimum, maximum))
}

/// Um valor JSON como o `str()` do Python o escreveria.
pub fn text_of(value: &Value) -> String {
    py_str(Some(value))
}

/// O argumento como texto, como `str(arguments.get(chave, padrao))`.
pub fn text_argument(arguments: &Value, key: &str, default: &str) -> String {
    arguments.get(key).map_or_else(|| default.to_owned(), |value| py_str(Some(value)))
}

fn settings_path(data_dir: &Path, plugin_id: &str) -> Result<PathBuf, HostError> {
    let directory = data_dir.join(plugin_id);
    fs::create_dir_all(&directory).map_err(|error| HostError::runtime(error.to_string()))?;
    Ok(directory.join("settings.json"))
}

fn read_settings(path: &Path) -> Map<String, Value> {
    let Ok(bytes) = fs::read(path) else { return Map::new() };
    match crate::strict_json::parse(&bytes) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// `storage.get`: o valor guardado, ou `default`.
pub fn storage_get(data_dir: &Path, plugin_id: &str, arguments: &Value) -> Result<Value, HostError> {
    let path = settings_path(data_dir, plugin_id)?;
    let key = text_argument(arguments, "key", "");
    Ok(read_settings(&path)
        .get(&key)
        .cloned()
        .unwrap_or_else(|| arguments.get("default").cloned().unwrap_or(Value::Null)))
}

/// `storage.set`: grava em `plugin-data/<id>/settings.json` sem deixar arquivo pela metade.
pub fn storage_set(data_dir: &Path, plugin_id: &str, arguments: &Value) -> Result<Value, HostError> {
    let path = settings_path(data_dir, plugin_id)?;
    let mut values = read_settings(&path);
    values.insert(text_argument(arguments, "key", ""), arguments.get("value").cloned().unwrap_or(Value::Null));
    let text =
        serde_json::to_string_pretty(&Value::Object(values)).map_err(|error| HostError::runtime(error.to_string()))?;
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text).map_err(|error| HostError::runtime(error.to_string()))?;
    fs::rename(&temporary, &path).map_err(|error| HostError::runtime(error.to_string()))?;
    Ok(Value::Bool(true))
}

/// `~` no começo do caminho vira a pasta do usuário, como o `expanduser` do Python.
fn expand_user(text: &str) -> PathBuf {
    let home = || std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => match home() {
            Some(home) => PathBuf::from(home).join(rest.trim_start_matches(['/', '\\'])),
            None => PathBuf::from(text),
        },
        _ => PathBuf::from(text),
    }
}

const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];
const CP1252_UNDEFINED: [u8; 5] = [0x81, 0x8D, 0x8F, 0x90, 0x9D];

enum Encoding {
    Utf8,
    Utf8Sig,
    Ascii,
    Latin1,
    Cp1252,
    Utf16,
    Utf16Le,
    Utf16Be,
}

fn encoding(name: &str) -> Result<Encoding, HostError> {
    let normalized = name.trim().to_lowercase().replace('_', "-");
    Ok(match normalized.as_str() {
        "utf-8" | "utf8" | "u8" => Encoding::Utf8,
        "utf-8-sig" => Encoding::Utf8Sig,
        "ascii" | "us-ascii" => Encoding::Ascii,
        "latin-1" | "latin1" | "iso-8859-1" | "l1" => Encoding::Latin1,
        "cp1252" | "windows-1252" => Encoding::Cp1252,
        "utf-16" | "utf16" => Encoding::Utf16,
        "utf-16-le" | "utf-16le" => Encoding::Utf16Le,
        "utf-16-be" | "utf-16be" => Encoding::Utf16Be,
        _ => return Err(HostError::value(format!("unknown encoding: {name}"))),
    })
}

fn decode_error(codec: &str, byte: u8, position: usize, reason: &str) -> HostError {
    HostError::value(format!("'{codec}' codec can't decode byte {byte:#04x} in position {position}: {reason}"))
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Result<String, HostError> {
    if bytes.len() % 2 != 0 {
        return Err(HostError::value("'utf-16' codec can't decode byte: truncated data"));
    }
    let units = bytes.chunks_exact(2).map(|pair| {
        if little_endian { u16::from_le_bytes([pair[0], pair[1]]) } else { u16::from_be_bytes([pair[0], pair[1]]) }
    });
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|_| HostError::value("'utf-16' codec can't decode bytes: illegal encoding"))
}

fn decode(bytes: &[u8], encoding: &Encoding) -> Result<String, HostError> {
    match encoding {
        Encoding::Utf8 | Encoding::Utf8Sig => {
            let bytes = match encoding {
                Encoding::Utf8Sig => bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes),
                _ => bytes,
            };
            String::from_utf8(bytes.to_vec()).map_err(|error| {
                let at = error.utf8_error().valid_up_to();
                decode_error("utf-8", bytes[at], at, "invalid start byte")
            })
        }
        Encoding::Ascii => match bytes.iter().position(|byte| *byte > 0x7F) {
            Some(at) => Err(decode_error("ascii", bytes[at], at, "ordinal not in range(128)")),
            None => Ok(bytes.iter().map(|byte| char::from(*byte)).collect()),
        },
        Encoding::Latin1 => Ok(bytes.iter().map(|byte| char::from(*byte)).collect()),
        Encoding::Cp1252 => {
            if let Some(at) = bytes.iter().position(|byte| CP1252_UNDEFINED.contains(byte)) {
                return Err(decode_error("charmap", bytes[at], at, "character maps to <undefined>"));
            }
            Ok(bytes
                .iter()
                .map(
                    |byte| {
                        if (0x80..0xA0).contains(byte) { CP1252[usize::from(byte - 0x80)] } else { char::from(*byte) }
                    },
                )
                .collect())
        }
        Encoding::Utf16Le => decode_utf16(bytes, true),
        Encoding::Utf16Be => decode_utf16(bytes, false),
        Encoding::Utf16 => match bytes {
            [0xFF, 0xFE, rest @ ..] => decode_utf16(rest, true),
            [0xFE, 0xFF, rest @ ..] => decode_utf16(rest, false),
            _ => decode_utf16(bytes, true),
        },
    }
}

/// O byte do cp1252 para o caractere, se existir.
fn cp1252_byte(character: char) -> Option<u8> {
    match u8::try_from(u32::from(character)) {
        Ok(byte) if !(0x80..0xA0).contains(&byte) => Some(byte),
        _ => {
            let index = CP1252.iter().position(|candidate| *candidate == character)?;
            let byte = 0x80 + u8::try_from(index).ok()?;
            (!CP1252_UNDEFINED.contains(&byte)).then_some(byte)
        }
    }
}

fn encode(text: &str, encoding: &Encoding) -> Result<Vec<u8>, HostError> {
    let unencodable = |codec: &str, character: char, position: usize| {
        HostError::value(format!(
            "'{codec}' codec can't encode character {character:?} in position {position}: ordinal not in range"
        ))
    };
    match encoding {
        Encoding::Utf8 => Ok(text.as_bytes().to_vec()),
        Encoding::Utf8Sig => Ok([&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat()),
        Encoding::Ascii | Encoding::Latin1 => {
            let limit = if matches!(encoding, Encoding::Ascii) { 0x7F } else { 0xFF };
            let codec = if matches!(encoding, Encoding::Ascii) { "ascii" } else { "latin-1" };
            text.chars()
                .enumerate()
                .map(|(at, character)| {
                    u8::try_from(u32::from(character))
                        .ok()
                        .filter(|byte| u32::from(*byte) <= limit)
                        .ok_or_else(|| unencodable(codec, character, at))
                })
                .collect()
        }
        Encoding::Cp1252 => text
            .chars()
            .enumerate()
            .map(|(at, character)| cp1252_byte(character).ok_or_else(|| unencodable("charmap", character, at)))
            .collect(),
        Encoding::Utf16 => Ok([&[0xFF, 0xFE][..], &encode(text, &Encoding::Utf16Le)?].concat()),
        Encoding::Utf16Le => Ok(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
        Encoding::Utf16Be => Ok(text.encode_utf16().flat_map(u16::to_be_bytes).collect()),
    }
}

/// `files.read_text`.
pub fn files_read_text(arguments: &Value) -> Result<Value, HostError> {
    let path = expand_user(&text_argument(arguments, "path", ""));
    if !path.is_file() {
        return Err(HostError::new(ErrorKind::FileNotFound, format!("Arquivo não encontrado: {}", path.display())));
    }
    let limit = clamped(arguments, "max_bytes", MAX_TEXT_FILE_BYTES as i64, 1, MAX_TEXT_FILE_BYTES as i64)?;
    let size = fs::metadata(&path).map_err(|error| HostError::runtime(error.to_string()))?.len();
    if size > limit as u64 {
        return Err(HostError::value(format!("O arquivo excede o limite de {limit} bytes.")));
    }
    let encoding = encoding(&text_argument(arguments, "encoding", "utf-8"))?;
    let bytes = fs::read(&path).map_err(|error| HostError::runtime(error.to_string()))?;
    decode(&bytes, &encoding).map(Value::String)
}

/// `files.write_text`.
pub fn files_write_text(arguments: &Value) -> Result<Value, HostError> {
    let requested = text_argument(arguments, "path", "");
    let path = expand_user(&requested);
    if path.to_string_lossy().trim().is_empty() {
        return Err(HostError::value("O caminho de destino é obrigatório."));
    }
    let encoding = encoding(&text_argument(arguments, "encoding", "utf-8"))?;
    let encoded = encode(&text_argument(arguments, "text", ""), &encoding)?;
    if encoded.len() > MAX_TEXT_FILE_BYTES {
        return Err(HostError::value(format!("O conteúdo excede o limite de {MAX_TEXT_FILE_BYTES} bytes.")));
    }
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| HostError::runtime(error.to_string()))?;
    }
    fs::write(&path, encoded).map_err(|error| HostError::runtime(error.to_string()))?;
    Ok(Value::Bool(true))
}

/// O texto padrão de um código HTTP, como o `urllib` o mostra em "HTTP Error 404: Not Found".
fn reason_phrase(status: u16) -> &'static str {
    match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Error",
    }
}

/// `http.request`: só HTTP e HTTPS, cinco métodos, 20 s e no máximo 2 MB de resposta.
pub fn http_request(arguments: &Value) -> Result<Value, HostError> {
    let url = text_argument(arguments, "url", "");
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(HostError::value("Somente URLs HTTP e HTTPS são permitidas."));
    }
    let method = text_argument(arguments, "method", "GET").to_uppercase();
    if !["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&method.as_str()) {
        return Err(HostError::value("Método HTTP não permitido."));
    }
    let body = match arguments.get("body") {
        None | Some(Value::Null) => None,
        Some(value) => Some(py_str(Some(value)).into_bytes()),
    };
    let call = Call {
        method: &method,
        url: &url,
        headers: &[],
        body: body.as_deref(),
        timeout: HTTP_TIMEOUT,
        max_bytes: MAX_NETWORK_RESPONSE_BYTES,
        redirects: HTTP_REDIRECTS,
        https_only: false,
        user_agent: HTTP_AGENT,
    };
    let reply = net::fetch(&call).map_err(|error| match error {
        NetError::TooLarge => HostError::value("A resposta excede o limite de 2 MB."),
        NetError::Failed(detail) => HostError::runtime(detail),
    })?;
    if reply.status >= 400 {
        return Err(HostError::runtime(format!("HTTP Error {}: {}", reply.status, reason_phrase(reply.status))));
    }
    let mut headers = Map::new();
    for (name, value) in &reply.headers {
        headers.insert(name.clone(), Value::String(value.clone()));
    }
    Ok(json!({
        "status": reply.status,
        "headers": headers,
        "body": String::from_utf8_lossy(&reply.body),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn message(result: Result<Value, HostError>) -> String {
        result.unwrap_err().message
    }

    #[test]
    fn storage_keeps_values_per_plugin_and_returns_the_default() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path();
        assert_eq!(storage_get(data, "a", &json!({"key": "x", "default": 7})).unwrap(), json!(7));
        assert_eq!(storage_get(data, "a", &json!({"key": "x"})).unwrap(), Value::Null);
        storage_set(data, "a", &json!({"key": "x", "value": {"n": [1, "é"]}})).unwrap();
        storage_set(data, "a", &json!({"key": "y", "value": true})).unwrap();
        assert_eq!(storage_get(data, "a", &json!({"key": "x"})).unwrap(), json!({"n": [1, "é"]}));
        assert_eq!(storage_get(data, "b", &json!({"key": "x"})).unwrap(), Value::Null);
        let text = fs::read_to_string(data.join("a").join("settings.json")).unwrap();
        assert!(text.contains("\n  \"x\""), "JSON com recuo de dois espaços: {text}");
        assert!(text.contains('é'), "sem escapar caracteres: {text}");
        assert!(!data.join("a").join("settings.tmp").exists());
    }

    #[test]
    fn broken_settings_files_read_as_empty() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join("a")).unwrap();
        fs::write(folder.path().join("a").join("settings.json"), "[1, 2]").unwrap();
        assert_eq!(storage_get(folder.path(), "a", &json!({"key": "x", "default": "d"})).unwrap(), json!("d"));
        fs::write(folder.path().join("a").join("settings.json"), "{ nao eh json").unwrap();
        storage_set(folder.path(), "a", &json!({"key": "x", "value": 1})).unwrap();
        assert_eq!(storage_get(folder.path(), "a", &json!({"key": "x"})).unwrap(), json!(1));
    }

    #[test]
    fn files_round_trip_text_and_honour_the_limits() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sub").join("nota.txt");
        let path_text = path.to_string_lossy().into_owned();
        files_write_text(&json!({"path": path_text, "text": "olá, mundo"})).unwrap();
        assert_eq!(fs::read(&path).unwrap(), "olá, mundo".as_bytes());
        assert_eq!(files_read_text(&json!({"path": path_text})).unwrap(), json!("olá, mundo"));
        assert_eq!(
            message(files_read_text(&json!({"path": path_text, "max_bytes": 3}))),
            "O arquivo excede o limite de 3 bytes."
        );
        assert_eq!(
            message(files_read_text(&json!({"path": path_text, "max_bytes": "abc"}))),
            "invalid literal for int() with base 10: 'abc'"
        );
        let missing = folder.path().join("nada.txt");
        let error = files_read_text(&json!({"path": missing.to_string_lossy()})).unwrap_err();
        assert_eq!(error.kind, ErrorKind::FileNotFound);
        assert!(error.message.starts_with("Arquivo não encontrado: "));
        assert_eq!(
            message(files_write_text(&json!({"path": "  ", "text": "x"}))),
            "O caminho de destino é obrigatório."
        );
        let large = "x".repeat(MAX_TEXT_FILE_BYTES + 1);
        assert_eq!(
            message(files_write_text(&json!({"path": path_text, "text": large}))),
            "O conteúdo excede o limite de 2097152 bytes."
        );
    }

    #[test]
    fn text_encodings_match_python_codecs() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt").to_string_lossy().into_owned();
        for (name, expected) in [
            ("latin-1", vec![0x61, 0xE9]),
            ("cp1252", vec![0x61, 0xE9]),
            ("utf-8-sig", vec![0xEF, 0xBB, 0xBF, 0x61, 0xC3, 0xA9]),
            ("utf-16", vec![0xFF, 0xFE, 0x61, 0x00, 0xE9, 0x00]),
            ("UTF_16_BE", vec![0x00, 0x61, 0x00, 0xE9]),
        ] {
            files_write_text(&json!({"path": path, "text": "aé", "encoding": name})).unwrap();
            assert_eq!(fs::read(&path).unwrap(), expected, "{name}");
            assert_eq!(files_read_text(&json!({"path": path, "encoding": name})).unwrap(), json!("aé"), "{name}");
        }
        files_write_text(&json!({"path": path, "text": "€“", "encoding": "cp1252"})).unwrap();
        assert_eq!(fs::read(&path).unwrap(), vec![0x80, 0x93]);
        assert_eq!(files_read_text(&json!({"path": path, "encoding": "cp1252"})).unwrap(), json!("€“"));
        assert!(files_write_text(&json!({"path": path, "text": "é", "encoding": "ascii"})).is_err());
        assert!(files_write_text(&json!({"path": path, "text": "€", "encoding": "latin-1"})).is_err());
        fs::write(&path, [0x61, 0xFF]).unwrap();
        assert!(
            message(files_read_text(&json!({"path": path})))
                .contains("'utf-8' codec can't decode byte 0xff in position 1")
        );
        assert_eq!(
            message(files_read_text(&json!({"path": path, "encoding": "klingon"}))),
            "unknown encoding: klingon"
        );
    }

    #[test]
    fn limits_are_clamped_like_python() {
        assert_eq!(clamped(&json!({}), "limit", 50, 1, 500).unwrap(), 50);
        assert_eq!(clamped(&json!({"limit": 0}), "limit", 50, 1, 500).unwrap(), 1);
        assert_eq!(clamped(&json!({"limit": 9999}), "limit", 50, 1, 500).unwrap(), 500);
        assert_eq!(clamped(&json!({"limit": "12"}), "limit", 50, 1, 500).unwrap(), 12);
        assert_eq!(clamped(&json!({"limit": 7.9}), "limit", 50, 1, 500).unwrap(), 7);
        assert!(clamped(&json!({"limit": null}), "limit", 50, 1, 500).is_err());
    }

    #[test]
    fn http_refuses_other_schemes_and_methods() {
        assert_eq!(
            message(http_request(&json!({"url": "file:///etc/passwd"}))),
            "Somente URLs HTTP e HTTPS são permitidas."
        );
        assert_eq!(message(http_request(&json!({}))), "Somente URLs HTTP e HTTPS são permitidas.");
        assert_eq!(
            message(http_request(&json!({"url": "https://a.test/", "method": "TRACE"}))),
            "Método HTTP não permitido."
        );
    }

    /// Um servidor de uma resposta só, em `127.0.0.1`.
    fn serve_once(reply: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 4096];
                let _ = stream.read(&mut buffer);
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        format!("http://{address}/")
    }

    #[test]
    fn http_returns_status_headers_and_body() {
        let url =
            serve_once("HTTP/1.1 200 OK\r\nX-Teste: sim\r\nContent-Length: 5\r\nConnection: close\r\n\r\nol\u{e1}!");
        let value = http_request(&json!({"url": url})).unwrap();
        assert_eq!(value["status"], 200);
        assert_eq!(value["headers"]["x-teste"], "sim");
        assert_eq!(value["body"], "olá!");
    }

    #[test]
    fn http_errors_read_like_urllib() {
        let url = serve_once("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert_eq!(message(http_request(&json!({"url": url, "method": "get"}))), "HTTP Error 404: Not Found");
    }
}
