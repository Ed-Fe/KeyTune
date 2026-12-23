//! O YouTube pelo yt-dlp, um programa à parte: busca, playlists e o endereço
//! de reprodução. A biblioteca da conta está em `music`.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use keytune_core::tr;
use serde_json::Value;

use crate::account::{Account, TemporaryFile};
use crate::http::{Error, Result};
use crate::{PAGE_SIZE, Page};

const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: i64,
    /// Do YouTube Music: toca só o som.
    pub music: bool,
}

impl Video {
    pub fn url(&self) -> String {
        let site = if self.music { "music" } else { "www" };
        format!("https://{site}.youtube.com/watch?v={}", self.id)
    }

    pub fn label(&self) -> String {
        let seconds = self.duration_ms / 1000;
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let duration = match (hours, self.duration_ms) {
            (_, 0) => String::new(),
            (0, _) => format!("{minutes}:{seconds:02}"),
            _ => format!("{hours}:{minutes:02}:{seconds:02}"),
        };
        [self.title.as_str(), &self.channel, &duration]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" — ")
    }
}

/// O que se abre: uma busca ou o link de uma playlist ou canal.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Search(String),
    List(String),
}

/// O endereço que o player abre, com os cabeçalhos que o servidor exige.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub url: String,
    pub title: String,
    pub headers: Vec<(String, String)>,
    pub live: bool,
}

/// O yt-dlp ao lado do programa ou o instalado no sistema.
fn executable() -> PathBuf {
    let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(name)));
    beside.filter(|path| path.is_file()).unwrap_or_else(|| Path::new(name).to_owned())
}

pub fn is_available() -> bool {
    let program = executable();
    program.is_absolute() || command(&program).arg("--version").output().is_ok_and(|output| output.status.success())
}

/// Um programa sem janela, com a saída lida por aqui.
pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run(arguments: &[&str]) -> Result<Value> {
    let child = command(&executable())
        .args(["--ignore-config", "--no-warnings", "--encoding", "utf-8", "-J"])
        .args(arguments)
        .spawn()
        .map_err(|error| Error::Network(format!("yt-dlp: {error}")))?;
    let id = child.id();
    let (sender, receiver) = channel();
    std::thread::spawn(move || sender.send(child.wait_with_output()));
    let output = match receiver.recv_timeout(TIMEOUT) {
        Ok(output) => output.map_err(|error| Error::Network(error.to_string()))?,
        Err(_) => {
            kill(id);
            return Err(Error::Network("yt-dlp: tempo esgotado".into()));
        }
    };
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        let reason = errors.lines().rev().find(|line| line.starts_with("ERROR:")).unwrap_or("yt-dlp");
        return Err(Error::Network(reason.trim_start_matches("ERROR:").trim().to_owned()));
    }
    serde_json::from_slice(&output.stdout).map_err(|error| Error::Unreadable(error.to_string()))
}

/// Por onde um download ou uma conversão é cancelado.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<AtomicU32>);

impl Stop {
    const CANCELLED: u32 = u32::MAX;

    pub fn cancel(&self) {
        let running = self.0.swap(Self::CANCELLED, Ordering::SeqCst);
        if running != 0 && running != Self::CANCELLED {
            kill(running);
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst) == Self::CANCELLED
    }

    /// Anota o processo em curso, ou 0 quando ele acaba. `false` se já foi cancelado.
    pub fn watch(&self, id: u32) -> bool {
        let now = self.0.load(Ordering::SeqCst);
        // Só `cancel` mexe aqui ao mesmo tempo: se a troca falhar, foi ele.
        now != Self::CANCELLED && self.0.compare_exchange(now, id, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }
}

/// Um arquivo a baixar.
pub struct Download<'a> {
    pub link: &'a str,
    pub folder: &'a str,
    /// Sem a extensão. Vazio usa o título.
    pub stem: &'a str,
    /// O formato e a conversão.
    pub arguments: &'a [String],
    pub account: Option<&'a Account>,
}

/// Baixa um link e devolve o nome do arquivo.
///
/// Como em [`stream`], a conta só entra quando o YouTube recusa sem ela.
pub fn download(wanted: &Download, stop: &Stop, mut progress: impl FnMut(i64)) -> Result<String> {
    let first = download_with(wanted, &[], stop, &mut progress);
    let from_youtube = wanted.link.starts_with("https://www.youtube.com/");
    let (error, account) = match (first, wanted.account) {
        (Err(error), Some(account)) if from_youtube && !stop.is_cancelled() => (error, account),
        (result, _) => return result,
    };
    let Ok(cookies) = account.cookie_copy() else { return Err(error) };
    download_with(wanted, &["--cookies", &cookies.0.to_string_lossy()], stop, &mut progress)
}

fn download_with(wanted: &Download, options: &[&str], stop: &Stop, progress: &mut impl FnMut(i64)) -> Result<String> {
    let failed = |detail: &str| Error::Network(detail.to_owned());
    if stop.is_cancelled() {
        return Err(failed(""));
    }
    // No modelo do yt-dlp, "%" é especial.
    let name = match wanted.stem {
        "" => "%(title).150B.%(ext)s".to_owned(),
        stem => format!("{}.%(ext)s", stem.replace('%', "%%")),
    };
    let mut child = command(&executable())
        .args(["--ignore-config", "--encoding", "utf-8", "--no-playlist", "--newline", "--progress"])
        .args(["--progress-template", "download:PROGRESSO %(progress._percent_str)s"])
        .args(["--print", "after_move:ARQUIVO %(filepath)s", "--match-filter", "!is_live"])
        .args(["--windows-filenames", "--paths", wanted.folder, "--output", &name])
        .args(options)
        .args(wanted.arguments)
        .args(["--", wanted.link])
        .spawn()
        .map_err(|error| failed(&format!("yt-dlp: {error}")))?;
    if !stop.watch(child.id()) {
        let _ = child.kill();
    }
    // Os erros são lidos à parte: um cano cheio travaria o programa.
    let errors = child.stderr.take().map(|mut errors| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = errors.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    });
    let mut file = None;
    if let Some(output) = child.stdout.take() {
        let mut lines = BufReader::new(output);
        let mut line = Vec::new();
        while lines.read_until(b'\n', &mut line).is_ok_and(|length| length > 0) {
            let text = String::from_utf8_lossy(&line).trim().to_owned();
            if let Some(percent) = text.strip_prefix("PROGRESSO ") {
                if let Ok(percent) = percent.trim().trim_end_matches('%').parse::<f64>() {
                    progress(percent as i64);
                }
            } else if let Some(path) = text.strip_prefix("ARQUIVO ") {
                file = Some(keytune_core::paths::basename(path).to_owned());
            }
            line.clear();
        }
    }
    let success = child.wait().is_ok_and(|status| status.success());
    // O processo acabou: o número dele pode ser de outro programa daqui em diante.
    stop.watch(0);
    let errors = errors.and_then(|errors| errors.join().ok()).unwrap_or_default();
    match file {
        Some(file) if success => Ok(file),
        _ => {
            let reason = errors.lines().rev().find(|line| line.starts_with("ERROR:")).unwrap_or("yt-dlp");
            Err(failed(reason.trim_start_matches("ERROR:").trim()))
        }
    }
}

/// Encerra só o processo que este módulo abriu.
fn kill(id: u32) {
    let id = id.to_string();
    let mut stop = if cfg!(windows) { command(Path::new("taskkill")) } else { command(Path::new("kill")) };
    let _ = if cfg!(windows) { stop.args(["/F", "/T", "/PID", &id]) } else { stop.arg(&id) }.output();
}

/// Uma página da busca ou da lista.
pub fn list(source: &Source, start: usize) -> Result<Page<Video>> {
    let (first, last) = ((start + 1).to_string(), start + PAGE_SIZE);
    let last_text = last.to_string();
    let target = match source {
        Source::Search(text) => format!("ytsearch{last}:{text}"),
        Source::List(link) => link.clone(),
    };
    // `--` impede que o texto digitado vire uma opção do programa.
    let answer = run(&["--flat-playlist", "--playlist-start", &first, "--playlist-end", &last_text, "--", &target])?;
    Ok(parse_list(&answer))
}

fn parse_list(answer: &Value) -> Page<Video> {
    let text = |entry: &Value, key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let entries = answer.get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    let read = |entry: &Value| {
        let id = text(entry, "id");
        let channel = [text(entry, "channel"), text(entry, "uploader")].into_iter().find(|name| !name.is_empty());
        (id.len() == 11).then(|| Video {
            title: text(entry, "title"),
            channel: channel.unwrap_or_default(),
            duration_ms: (entry.get("duration").and_then(Value::as_f64).unwrap_or(0.0) * 1000.0) as i64,
            music: false,
            id,
        })
    };
    Page { has_more: entries.len() >= PAGE_SIZE, items: entries.iter().filter_map(read).collect(), next: None }
}

/// Descobre o endereço de reprodução. `video`: traz a imagem junto, se houver.
///
/// Primeiro sem a conta; ela só entra quando o YouTube recusa ou pede login.
pub fn stream(link: &str, video: bool, account: Option<&Account>) -> Result<Stream> {
    // Um arquivo só: imagem e som separados pediriam juntar dois endereços.
    let format = if video { "b/ba" } else { "ba/b" };
    let open =
        |options: &[&str]| parse_stream(&run(&[options, &["--no-playlist", "-f", format, "--", link]].concat())?);
    let refused = match (open(&[]), account) {
        (Err(error), Some(account)) => (error, account),
        (result, _) => return result,
    };
    let Ok(cookies) = refused.1.cookie_copy() else { return Err(refused.0) };
    open(&["--cookies", &cookies.0.to_string_lossy()])
}

/// Os navegadores de que o yt-dlp lê os cookies, com o nome de cada um.
pub const BROWSERS: [(&str, &str); 5] = [
    ("firefox", "Firefox (recomendado)"),
    ("edge", "Microsoft Edge (pode falhar no Windows)"),
    ("chrome", "Google Chrome (pode falhar no Windows)"),
    ("brave", "Brave (pode falhar no Windows)"),
    ("opera", "Opera"),
];

/// Copia a sessão do YouTube de um navegador instalado.
pub fn account_from_browser(browser: &str) -> Result<Account> {
    // O yt-dlp exporta os cookies de todos os sites; o arquivo some logo depois.
    let file = TemporaryFile::new("export.txt");
    let path = file.0.to_string_lossy();
    let done = run(&[
        "--cookies-from-browser",
        browser,
        "--cookies",
        &path,
        "--skip-download",
        "--flat-playlist",
        "--playlist-end",
        "1",
        "https://music.youtube.com",
    ]);
    // A página em si pode falhar: o que importa é o arquivo dos cookies.
    let text = std::fs::read_to_string(&file.0).unwrap_or_default();
    if !text.is_empty() {
        return Account::parse(&text).map_err(|_| {
            Error::Refused(tr!("Nenhum cookie válido do YouTube foi encontrado no {browser}. Verifique se você está logado em music.youtube.com.", browser = browser))
        });
    }
    let detail = done.err().map(|error| error.to_string()).unwrap_or_default();
    Err(Error::Refused(browser_failure(browser, &detail)))
}

fn browser_failure(browser: &str, detail: &str) -> String {
    let lower = detail.to_lowercase();
    let mentions = |marks: &[&str]| marks.iter().any(|mark| lower.contains(mark));
    if mentions(&["database is locked", "permission denied", "could not copy"]) {
        tr!("Feche o {browser} completamente e tente exportar novamente.", browser = browser)
    } else if mentions(&["decrypt", "dpapi", "app-bound"]) {
        tr!(
            "O Windows não permitiu descriptografar os cookies do {browser}. Tente usar o Firefox ou a importação manual.",
            browser = browser
        )
    } else {
        let text = tr!("Não foi possível exportar cookies do {browser}.", browser = browser);
        if detail.is_empty() { text } else { format!("{text}\n\n{}", detail.chars().take(300).collect::<String>()) }
    }
}

fn parse_stream(answer: &Value) -> Result<Stream> {
    let text = |key: &str| answer.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let url = text("url");
    if url.is_empty() {
        return Err(Error::Unreadable("yt-dlp".into()));
    }
    let headers = answer.get("http_headers").and_then(Value::as_object).into_iter().flatten();
    Ok(Stream {
        url,
        title: text("title"),
        headers: headers.filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned()))).collect(),
        live: answer.get("is_live").and_then(Value::as_bool).unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_results_and_streams() {
        let page = parse_list(&json!({"entries": [
            {"id": "dQw4w9WgXcQ", "title": "Canção", "channel": "Ana", "duration": 3725.0},
            {"id": "UCcanal", "title": "Um canal"},
            {"id": "aaaaaaaaaaa", "title": "Ao vivo", "uploader": "Bia", "duration": null}
        ]}));
        let labels: Vec<_> = page.items.iter().map(Video::label).collect();
        assert_eq!(labels, ["Canção — Ana — 1:02:05", "Ao vivo — Bia"]);
        assert!(!page.has_more);
        let stream = parse_stream(&json!({"url": "https://x", "title": "T", "http_headers": {"A": "b"}})).unwrap();
        assert_eq!(stream.headers, [("A".to_owned(), "b".to_owned())]);
        assert!(parse_stream(&json!({"title": "sem endereço"})).is_err());
        let video = Video { music: true, ..page.items[0].clone() };
        assert_eq!(video.url(), "https://music.youtube.com/watch?v=dQw4w9WgXcQ");
        assert!(browser_failure("chrome", "ERROR: Failed to decrypt with DPAPI").contains("Firefox"));
    }
}
