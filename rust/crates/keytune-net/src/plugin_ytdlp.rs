//! O que os plugins pedem ao yt-dlp: `media.info` e `media.download`.
//!
//! São `extract_info` e `download_media` de `youtube_music/yt_dlp_runtime.py`, com o mesmo
//! conjunto pequeno de opções: o plugin não escolhe argumentos do programa nem o caminho de
//! saída. Quem chama roda isto fora da tela; um [`Stop`] encerra o yt-dlp quando o KeyTune fecha.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use serde_json::Value;

use crate::account::Account;
use crate::youtube::{self, Stop};

/// O prazo que o yt-dlp dá a cada conexão ao pedir os dados de uma mídia.
const SOCKET_TIMEOUT: u64 = 20;
/// Um download inteiro pode demorar: a mesma 1 hora do programa em Python.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const DEFAULT_FORMAT: &str = "best[ext=mp4]/best";
const DEFAULT_TEMPLATE: &str = "%(title).200B [%(id)s].%(ext)s";
/// Um plugin pede de 1 a 500 itens de uma lista.
pub const MAX_PLAYLIST_ITEMS: u32 = 500;

/// O pedido de `media.info`.
pub struct InfoRequest<'a> {
    pub media: &'a str,
    /// Uma lista vem inteira (só com o básico de cada item); sem isto, só o primeiro vídeo.
    pub flat_playlist: bool,
    pub playlist_limit: u32,
    pub account: Option<&'a Account>,
}

/// O pedido de `media.download`.
pub struct DownloadRequest<'a> {
    pub media: &'a str,
    pub destination: &'a str,
    pub format_selector: &'a str,
    pub filename_template: &'a str,
    pub playlist: bool,
    pub playlist_limit: u32,
    pub account: Option<&'a Account>,
}

/// Os dados de uma mídia, como o yt-dlp os entrega em JSON.
pub fn info(request: &InfoRequest, stop: &Stop) -> Result<Value, String> {
    if !youtube::is_available() {
        return Err(tr(
            "O executável yt-dlp não está disponível. Ative os Recursos adicionais do YouTube Music ou use uma build do player que já inclua o yt-dlp.",
        ));
    }
    let media = request.media.trim();
    if media.is_empty() {
        return Err(tr("Nenhuma mídia válida foi informada ao yt-dlp."));
    }
    let cookies = request.account.and_then(|account| account.cookie_copy().ok());
    let cookie_path = cookies.as_ref().map(|file| file.0.to_string_lossy().into_owned());
    let arguments = info_arguments(request, cookie_path.as_deref(), &youtube::javascript());
    let timeout = Duration::from_secs(SOCKET_TIMEOUT + 20);
    let output = run(&arguments, timeout, stop).map_err(|failure| match failure {
        Failure::Start => tr("Não foi possível iniciar o executável yt-dlp."),
        Failure::Timeout => tr("O yt-dlp demorou demais para responder e foi interrompido."),
    })?;
    // Mesmo com um aviso e um código de saída ruim, um JSON inteiro na saída vale.
    match parse_json(&output.stdout) {
        Some(data) => Ok(data),
        None => Err(first_text([&output.stderr, &output.stdout], tr("O yt-dlp não retornou dados válidos."))),
    }
}

/// Baixa e devolve os caminhos dos arquivos prontos, todos dentro da pasta de destino.
pub fn download(request: &DownloadRequest, stop: &Stop) -> Result<Vec<String>, String> {
    if !youtube::is_available() {
        return Err(tr("O executável yt-dlp não está disponível."));
    }
    let media = request.media.trim();
    if media.is_empty() {
        return Err(tr("Nenhuma mídia válida foi informada ao yt-dlp."));
    }
    let destination = request.destination.trim();
    if destination.is_empty() {
        return Err(tr("Escolha uma pasta de destino para o download."));
    }
    let folder = prepare_folder(destination)?;
    let template = checked_template(request.filename_template)?;
    let cookies = request.account.and_then(|account| account.cookie_copy().ok());
    let cookie_path = cookies.as_ref().map(|file| file.0.to_string_lossy().into_owned());
    let arguments = download_arguments(request, &folder, &template, cookie_path.as_deref(), &youtube::javascript());
    let output = run(&arguments, DOWNLOAD_TIMEOUT, stop).map_err(|failure| match failure {
        Failure::Start => tr("Não foi possível iniciar o download pelo yt-dlp."),
        Failure::Timeout => tr("O download pelo yt-dlp excedeu o tempo limite."),
    })?;
    if !output.success {
        return Err(first_text([&output.stderr, &output.stdout], tr("O yt-dlp não conseguiu baixar a mídia.")));
    }
    Ok(files_inside(&folder, &output.stdout))
}

// -- Argumentos ---------------------------------------------------------------------

fn limit_of(value: u32) -> String {
    value.clamp(1, MAX_PLAYLIST_ITEMS).to_string()
}

fn info_arguments(request: &InfoRequest, cookies: Option<&str>, javascript: &[String]) -> Vec<String> {
    let mut arguments: Vec<String> =
        ["--ignore-config", "--encoding", "utf-8", "--skip-download", "--dump-single-json", "--quiet", "--no-warnings"]
            .map(str::to_owned)
            .to_vec();
    arguments.push(if request.flat_playlist { "--flat-playlist" } else { "--no-playlist" }.to_owned());
    arguments.extend(["--socket-timeout".to_owned(), SOCKET_TIMEOUT.to_string()]);
    arguments.extend(["--playlist-end".to_owned(), limit_of(request.playlist_limit)]);
    if let Some(cookies) = cookies {
        arguments.extend(["--cookies".to_owned(), cookies.to_owned()]);
    }
    arguments.extend(javascript.iter().cloned());
    // `--` impede que o endereço do plugin vire uma opção do programa.
    arguments.extend(["--".to_owned(), request.media.trim().to_owned()]);
    arguments
}

fn download_arguments(
    request: &DownloadRequest,
    folder: &Path,
    template: &str,
    cookies: Option<&str>,
    javascript: &[String],
) -> Vec<String> {
    let format = Some(request.format_selector.trim()).filter(|format| !format.is_empty()).unwrap_or(DEFAULT_FORMAT);
    let mut arguments: Vec<String> =
        ["--ignore-config", "--encoding", "utf-8", "--newline"].map(str::to_owned).to_vec();
    arguments.extend(["--print".to_owned(), "after_move:filepath".to_owned()]);
    arguments.extend(["--paths".to_owned(), folder.to_string_lossy().into_owned()]);
    arguments.extend(["--output".to_owned(), template.to_owned()]);
    arguments.extend(["--format".to_owned(), format.to_owned()]);
    arguments.extend(["--playlist-end".to_owned(), limit_of(request.playlist_limit)]);
    arguments.push(if request.playlist { "--yes-playlist" } else { "--no-playlist" }.to_owned());
    if let Some(cookies) = cookies {
        arguments.extend(["--cookies".to_owned(), cookies.to_owned()]);
    }
    arguments.extend(javascript.iter().cloned());
    arguments.extend(["--".to_owned(), request.media.trim().to_owned()]);
    arguments
}

/// O modelo do nome do arquivo: sem pastas, para o plugin não escolher onde gravar.
fn checked_template(template: &str) -> Result<String, String> {
    let template = template.trim();
    let template = if template.is_empty() { DEFAULT_TEMPLATE } else { template };
    let has_folder =
        template.contains(['/', '\\']) || template.contains("..") || Path::new(template).file_name().is_none();
    if has_folder {
        return Err(tr("O modelo do nome do arquivo não pode conter pastas."));
    }
    Ok(template.to_owned())
}

// -- Pasta de destino ---------------------------------------------------------------

/// "~" e "~/música" valem a pasta da pessoa, como no Python.
fn expand_home(path: &str) -> PathBuf {
    let rest = path.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
    let home = ["USERPROFILE", "HOME"].iter().find_map(|name| std::env::var_os(name)).map(PathBuf::from);
    match (rest, home) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(path),
    }
}

/// Sem o prefixo `\\?\` que o Windows põe nos caminhos resolvidos: o yt-dlp e o plugin não o querem.
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

fn prepare_folder(destination: &str) -> Result<PathBuf, String> {
    let folder = expand_home(destination);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    folder.canonicalize().map(plain).map_err(|error| error.to_string())
}

/// Só entram os arquivos que existem de verdade dentro da pasta de destino.
fn files_inside(folder: &Path, printed: &str) -> Vec<String> {
    let Ok(folder) = folder.canonicalize() else { return Vec::new() };
    let mut found = Vec::new();
    for line in printed.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let candidate = Path::new(line);
        let candidate = if candidate.is_absolute() { candidate.to_path_buf() } else { folder.join(candidate) };
        let Ok(resolved) = candidate.canonicalize() else { continue };
        if resolved.starts_with(&folder) && resolved.is_file() {
            found.push(plain(resolved).to_string_lossy().into_owned());
        }
    }
    found
}

// -- Saída --------------------------------------------------------------------------

/// O primeiro dos textos que não está vazio, ou o `fallback`.
fn first_text(texts: [&str; 2], fallback: String) -> String {
    texts.iter().map(|text| text.trim()).find(|text| !text.is_empty()).map_or(fallback, str::to_owned)
}

/// O JSON da saída: ela toda ou, se vier algo antes, a última linha que seja um.
fn parse_json(stdout: &str) -> Option<Value> {
    let stdout = stdout.trim();
    let is_data = |value: &Value| value.is_object() || value.is_array();
    if let Ok(value) = serde_json::from_str::<Value>(stdout)
        && is_data(&value)
    {
        return Some(value);
    }
    stdout
        .lines()
        .rev()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .find_map(|line| serde_json::from_str::<Value>(line).ok().filter(is_data))
}

struct Output {
    success: bool,
    stdout: String,
    stderr: String,
}

enum Failure {
    Start,
    Timeout,
}

fn reader(stream: Option<impl Read + Send + 'static>) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Roda o yt-dlp até acabar, passar do prazo ou o `stop` mandar parar.
fn run(arguments: &[String], timeout: Duration, stop: &Stop) -> Result<Output, Failure> {
    let mut child = youtube::command(&youtube::executable()).args(arguments).spawn().map_err(|_| Failure::Start)?;
    let mine = stop.child();
    if !mine.watch(child.id()) {
        let _ = child.kill();
    }
    let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {}
            Err(_) => break false,
        }
        if Instant::now() >= deadline {
            // Encerra o processo e os que ele abriu.
            mine.cancel();
            let _ = child.kill();
            let _ = child.wait();
            timed_out = true;
            break false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    mine.watch(0);
    let (stdout, stderr) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if timed_out {
        return Err(Failure::Timeout);
    }
    Ok(Output { success, stdout, stderr })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info_request(flat: bool, limit: u32) -> InfoRequest<'static> {
        InfoRequest { media: "  https://example.com/v  ", flat_playlist: flat, playlist_limit: limit, account: None }
    }

    #[test]
    fn info_asks_for_one_video_or_the_flat_list_with_a_clamped_limit() {
        let single = info_arguments(&info_request(false, 0), None, &[]);
        assert!(single.contains(&"--no-playlist".to_owned()) && !single.contains(&"--flat-playlist".to_owned()));
        let at = single.iter().position(|argument| argument == "--playlist-end").unwrap();
        assert_eq!(single[at + 1], "1");
        let flat =
            info_arguments(&info_request(true, 9_999), Some("c.txt"), &["--js-runtimes".into(), "node:n".into()]);
        assert!(flat.contains(&"--flat-playlist".to_owned()));
        let at = flat.iter().position(|argument| argument == "--playlist-end").unwrap();
        assert_eq!(flat[at + 1], "500");
        assert!(flat.windows(2).any(|pair| pair == ["--cookies", "c.txt"]));
        assert!(flat.windows(2).any(|pair| pair == ["--js-runtimes", "node:n"]));
        // O endereço vai por último, depois de `--`.
        assert_eq!(&flat[flat.len() - 2..], ["--", "https://example.com/v"]);
    }

    #[test]
    fn download_uses_the_defaults_and_keeps_the_media_after_the_separator() {
        let request = DownloadRequest {
            media: "-o /tmp/x",
            destination: "d",
            format_selector: "  ",
            filename_template: "",
            playlist: true,
            playlist_limit: 3,
            account: None,
        };
        let arguments = download_arguments(&request, Path::new("C:/musicas"), DEFAULT_TEMPLATE, None, &[]);
        assert!(arguments.windows(2).any(|pair| pair == ["--format", DEFAULT_FORMAT]));
        assert!(arguments.windows(2).any(|pair| pair == ["--output", DEFAULT_TEMPLATE]));
        assert!(arguments.windows(2).any(|pair| pair == ["--paths", "C:/musicas"]));
        assert!(arguments.windows(2).any(|pair| pair == ["--print", "after_move:filepath"]));
        assert!(arguments.contains(&"--yes-playlist".to_owned()));
        assert_eq!(&arguments[arguments.len() - 2..], ["--", "-o /tmp/x"]);
    }

    #[test]
    fn the_file_name_template_cannot_reach_other_folders() {
        assert_eq!(checked_template("").unwrap(), DEFAULT_TEMPLATE);
        assert_eq!(checked_template(" %(title)s.%(ext)s ").unwrap(), "%(title)s.%(ext)s");
        for bad in ["a/b.%(ext)s", "..\\x", "x..y", "C:\\x.mp3", "/abs", ".."] {
            assert!(checked_template(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn json_is_read_from_the_whole_output_or_from_its_last_line() {
        assert_eq!(parse_json("  {\"id\": \"a\"}\n").unwrap()["id"], "a");
        assert_eq!(parse_json("aviso\n{\"id\": \"b\"}\n\n").unwrap()["id"], "b");
        assert_eq!(parse_json("[1, 2]").unwrap().as_array().unwrap().len(), 2);
        assert!(parse_json("").is_none() && parse_json("7").is_none() && parse_json("erro").is_none());
    }

    #[test]
    fn only_files_that_exist_inside_the_destination_are_returned() {
        let outside = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.mp4"), "x").unwrap();
        std::fs::create_dir(folder.path().join("sub")).unwrap();
        std::fs::write(folder.path().join("sub").join("b.mp4"), "x").unwrap();
        std::fs::write(outside.path().join("fora.mp4"), "x").unwrap();
        let printed = format!(
            "{}\n\nsub/b.mp4\nnao-existe.mp4\n{}\n{}\n",
            folder.path().join("a.mp4").display(),
            outside.path().join("fora.mp4").display(),
            folder.path().join("sub").display()
        );
        let found = files_inside(folder.path(), &printed);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].ends_with("a.mp4") && found[1].ends_with("b.mp4"));
        assert!(found.iter().all(|path| !path.starts_with(r"\\?\")));
    }

    #[test]
    fn a_destination_that_does_not_exist_is_created() {
        let base = tempfile::tempdir().unwrap();
        let wanted = base.path().join("novas").join("musicas");
        let made = prepare_folder(&wanted.to_string_lossy()).unwrap();
        assert!(made.is_dir() && made.ends_with("musicas"));
    }

    #[test]
    fn the_home_folder_mark_is_expanded() {
        assert_eq!(expand_home("relativo"), PathBuf::from("relativo"));
        assert_eq!(expand_home("~x"), PathBuf::from("~x"));
        if let Some(home) = ["USERPROFILE", "HOME"].iter().find_map(|name| std::env::var_os(name)) {
            assert_eq!(expand_home("~"), PathBuf::from(&home).join(""));
            assert!(expand_home("~/a").starts_with(&home));
        }
    }

    #[test]
    fn the_first_text_that_is_not_blank_explains_the_failure() {
        assert_eq!(first_text(["  ", "saída"], "padrão".into()), "saída");
        assert_eq!(first_text(["erro\n", "saída"], "padrão".into()), "erro");
        assert_eq!(first_text(["", " "], "padrão".into()), "padrão");
    }
}
