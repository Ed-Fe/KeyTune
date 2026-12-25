//! O YouTube pelo yt-dlp, um programa à parte: busca, playlists e o endereço
//! de reprodução. A biblioteca da conta está em `music`.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::Value;

use crate::account::{Account, TemporaryFile};
use crate::http::{Error, Result};
use crate::youtubejs::{self, Failure};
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

/// O que o KeyTune em Python baixa e mantém em dia para o YouTube, dentro da pasta de dados `storage`.
pub fn resources_in(storage: &Path) -> PathBuf {
    storage.join("resources").join("youtube_music")
}

/// O arquivo `name` na pasta do programa.
pub fn beside_program(name: &str) -> Option<PathBuf> {
    Some(keytune_core::paths::program_dir()?.join(name))
}

/// O nome do arquivo de um programa neste sistema: `node` vira `node.exe` no Windows.
pub fn executable_name(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() }
}

/// O arquivo `file` em cada pasta do PATH.
pub fn on_path(file: &str) -> Vec<PathBuf> {
    keytune_core::paths::path_folders().into_iter().map(|folder| folder.join(file)).collect()
}

/// Onde o yt-dlp do KeyTune pode estar: o atualizado por ele e o ao lado do programa.
fn yt_dlp_known(storage: &Path) -> Vec<PathBuf> {
    let name = executable_name("yt-dlp");
    [Some(resources_in(storage).join("bin").join(&name)), beside_program(&name)].into_iter().flatten().collect()
}

/// O yt-dlp atualizado pelo KeyTune, o ao lado do programa ou o do sistema.
pub fn find_yt_dlp(storage: &Path) -> Option<PathBuf> {
    let known = yt_dlp_known(storage);
    known.into_iter().chain(on_path(&executable_name("yt-dlp"))).find(|path| path.is_file())
}

/// O yt-dlp que roda: o do KeyTune ou, sem ele, o nome sozinho, que o sistema procura.
fn executable() -> PathBuf {
    let known = yt_dlp_known(&keytune_core::paths::storage_dir());
    known.into_iter().find(|path| path.is_file()).unwrap_or_else(|| PathBuf::from(executable_name("yt-dlp")))
}

/// A versão mínima do Node que o KeyTune e o yt-dlp aceitam.
pub const NODE_MINIMUM: (u32, u32) = (22, 0);

/// Os programas que resolvem o JavaScript do YouTube, com a versão mínima que o yt-dlp aceita.
const RUNTIMES: [(&str, (u32, u32)); 2] = [("deno", (2, 3)), ("node", NODE_MINIMUM)];

/// "v22.1.0" ou "deno 2.3.1 (stable...)": os dois primeiros números.
pub fn parse_version(text: &str) -> Option<(u32, u32)> {
    let number = text.trim().trim_start_matches("deno ").trim_start_matches('v');
    let mut parts = number.split(['.', ' ', '\n', '\r']).map(|part| part.parse().ok());
    Some((parts.next()??, parts.next()??))
}

/// O primeiro motor de JavaScript que serve ao yt-dlp: o nome e o caminho.
fn runtime() -> Option<&'static (&'static str, PathBuf)> {
    static FOUND: OnceLock<Option<(&str, PathBuf)>> = OnceLock::new();
    FOUND.get_or_init(|| RUNTIMES.iter().find_map(|(name, minimum)| Some((*name, find_runtime(name, *minimum)?)))).as_ref()
}

/// O Node que roda o YouTube.js.
pub(crate) fn node() -> Option<PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || match runtime() {
        Some((name, path)) if *name == "node" => Some(path.clone()),
        _ => RUNTIMES.iter().find(|(name, _)| *name == "node").and_then(|(name, minimum)| find_runtime(name, *minimum)),
    };
    FOUND.get_or_init(find).clone()
}

/// Os arquivos do programa `name` (`node`, `deno`) que existem: o do KeyTune, o ao lado do
/// programa e os do PATH, nesta ordem.
pub fn runtime_files(storage: &Path, name: &str) -> Vec<PathBuf> {
    let file = executable_name(name);
    let managed = resources_in(storage).join(name).join(&file);
    [managed].into_iter().chain(beside_program(&file)).chain(on_path(&file)).filter(|path| path.is_file()).collect()
}

fn find_runtime(name: &str, minimum: (u32, u32)) -> Option<PathBuf> {
    runtime_files(&keytune_core::paths::storage_dir(), name).into_iter().find(|path| {
        let output = command(path).arg("--version").output();
        let text = output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default();
        parse_version(&text).is_some_and(|version| version >= minimum)
    })
}

/// A opção que entrega ao yt-dlp um motor de JavaScript, ou nada se não há nenhum.
/// Sem ele a conta não recebe nenhum formato que toque.
pub(crate) fn javascript() -> Vec<String> {
    let option = |(name, path): &(&str, PathBuf)| vec!["--js-runtimes".to_owned(), format!("{name}:{}", path.to_string_lossy())];
    runtime().map(option).unwrap_or_default()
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

pub(crate) fn run(arguments: &[&str]) -> Result<Value> {
    let child = command(&executable())
        .args(["--ignore-config", "--encoding", "utf-8", "-J"])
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
        if cookies_expired(&errors) {
            return Err(Error::SignedOut);
        }
        let reason = errors.lines().rev().find(|line| line.starts_with("ERROR:")).unwrap_or("yt-dlp");
        return Err(Error::Network(reason.trim_start_matches("ERROR:").trim().to_owned()));
    }
    serde_json::from_slice(&output.stdout).map_err(|error| Error::Unreadable(error.to_string()))
}

/// Por onde um download ou uma conversão é cancelado.
///
/// Uma fila baixa vários itens ao mesmo tempo: cada processo fica com um
/// [`Stop`] filho (veja [`Stop::child`]), e cancelar o pai cancela todos.
#[derive(Debug, Clone, Default)]
pub struct Stop {
    running: Arc<AtomicU32>,
    children: Arc<Mutex<Vec<Stop>>>,
}

impl Stop {
    const CANCELLED: u32 = u32::MAX;

    pub fn cancel(&self) {
        let running = self.running.swap(Self::CANCELLED, Ordering::SeqCst);
        if running != 0 && running != Self::CANCELLED {
            kill(running);
        }
        let children = self.children.lock().map(|children| children.clone()).unwrap_or_default();
        for child in children {
            child.cancel();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.running.load(Ordering::SeqCst) == Self::CANCELLED
    }

    /// Anota o processo em curso, ou 0 quando ele acaba. `false` se já foi cancelado.
    pub fn watch(&self, id: u32) -> bool {
        let now = self.running.load(Ordering::SeqCst);
        // Só `cancel` mexe aqui ao mesmo tempo: se a troca falhar, foi ele.
        now != Self::CANCELLED && self.running.compare_exchange(now, id, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }

    /// Um filho para um processo da fila: cancelar este também o cancela.
    pub fn child(&self) -> Stop {
        let child = Stop::default();
        if let Ok(mut children) = self.children.lock() {
            children.push(child.clone());
        }
        // Se o cancelamento passou antes de o filho entrar na lista, ele não o viu.
        if self.is_cancelled() {
            child.cancel();
        }
        child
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

/// O andamento de um download.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    Percent(i64),
    /// O arquivo chegou e agora é processado: unir, converter, gravar as tags.
    Processing,
}

/// O que um download entregou.
#[derive(Debug, Clone, PartialEq)]
pub struct Downloaded {
    /// O caminho inteiro do arquivo.
    pub path: String,
    /// A altura do vídeo, quando há imagem.
    pub height: Option<i64>,
}

impl Downloaded {
    pub fn file(&self) -> &str {
        keytune_core::paths::basename(&self.path)
    }
}

/// Se o endereço é do YouTube. Só nele a conta entra e só dele se sabe que não é rádio.
pub fn is_youtube_link(link: &str) -> bool {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default().to_lowercase();
    ["youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com", "youtu.be"].contains(&host.as_str())
}

/// Baixa um link e devolve o nome do arquivo.
///
/// Como em [`stream`], a conta só entra quando o YouTube recusa sem ela.
pub fn download(wanted: &Download, stop: &Stop, mut progress: impl FnMut(i64)) -> Result<String> {
    let percent = |event| {
        if let Progress::Percent(percent) = event {
            progress(percent);
        }
    };
    download_full(wanted, stop, percent).map(|done| done.file().to_owned())
}

/// Como [`download`], com o caminho, a altura e o aviso de que o arquivo está sendo processado.
pub fn download_full(wanted: &Download, stop: &Stop, mut progress: impl FnMut(Progress)) -> Result<Downloaded> {
    let first = download_guarded(wanted, &[], stop, &mut progress);
    let (error, account) = match (first, wanted.account) {
        (Err(error), Some(account)) if is_youtube_link(wanted.link) && !stop.is_cancelled() => (error, account),
        (result, _) => return result,
    };
    let Ok(cookies) = account.cookie_copy() else { return Err(error) };
    download_guarded(wanted, &["--cookies", &cookies.0.to_string_lossy()], stop, &mut progress)
}

/// O que impede o yt-dlp de baixar algo que não termina, o que prenderia a fila.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Guard {
    /// No YouTube basta barrar a transmissão ao vivo.
    Live,
    /// Fora dele o endereço pode ser uma rádio ou uma lista: só vale o que tem duração, e só o primeiro item.
    Endless,
    /// Um link direto que o servidor entrega com tamanho conhecido.
    Direct,
}

impl Guard {
    fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Live => &["--match-filter", "!is_live"],
            Self::Endless => &[
                "--playlist-items",
                "1",
                "--match-filter",
                "!is_live & duration",
                "--match-filter",
                "!is_live & !direct",
            ],
            Self::Direct => &["--playlist-items", "1", "--match-filter", "!is_live"],
        }
    }
}

/// Por que uma tentativa não deu em arquivo.
enum Attempt {
    /// O item foi barrado pelo filtro, sem erro: o yt-dlp termina bem e não entrega nada.
    Filtered,
    Failed(Error),
}

fn download_guarded(wanted: &Download, options: &[&str], stop: &Stop, progress: &mut impl FnMut(Progress)) -> Result<Downloaded> {
    let youtube = is_youtube_link(wanted.link);
    let guard = if youtube { Guard::Live } else { Guard::Endless };
    let mut result = download_with(wanted, options, guard, stop, progress);
    // Num link direto o yt-dlp não distingue um arquivo de uma rádio: o servidor decide.
    if matches!(result, Err(Attempt::Filtered)) && !youtube && !stop.is_cancelled() && crate::http::is_finite_file(wanted.link) {
        result = download_with(wanted, options, Guard::Direct, stop, progress);
    }
    result.map_err(|attempt| match attempt {
        Attempt::Failed(error) => error,
        Attempt::Filtered if youtube => Error::Network(tr("Não é possível baixar uma transmissão ao vivo.")),
        Attempt::Filtered => {
            Error::Network(tr("Não é possível baixar uma transmissão ao vivo ou contínua, como uma rádio."))
        }
    })
}

/// O modelo do nome do arquivo no yt-dlp.
fn output_name(stem: &str) -> String {
    match stem {
        // O id evita que dois vídeos de mesmo título se sobreponham.
        "" => "%(title).200B [%(id)s].%(ext)s".to_owned(),
        // Nele, "%" é especial.
        stem => format!("{}.%(ext)s", stem.replace('%', "%%")),
    }
}

/// Lê uma linha por vez e as manda para quem espera.
fn forward_lines(stream: impl Read + Send + 'static, sender: Sender<String>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut lines = BufReader::new(stream);
        let mut line = Vec::new();
        while lines.read_until(b'\n', &mut line).is_ok_and(|length| length > 0) {
            let _ = sender.send(String::from_utf8_lossy(&line).trim().to_owned());
            line.clear();
        }
    })
}

/// "ARQUIVO caminho|altura": o caminho pode ter qualquer caractere, menos `|`, que o Windows recusa.
fn parse_result(text: &str) -> Option<Downloaded> {
    let (path, height) = text.strip_prefix("ARQUIVO ")?.rsplit_once('|')?;
    let height = height.trim().parse::<f64>().ok().map(|height| height as i64);
    Some(Downloaded { path: path.trim().to_owned(), height })
}

/// "PROGRESSO estado|porcentagem".
fn parse_progress(text: &str) -> Option<Progress> {
    let (status, percent) = text.strip_prefix("PROGRESSO ")?.split_once('|')?;
    if status.trim() == "finished" {
        return Some(Progress::Processing);
    }
    let percent = percent.trim().trim_end_matches('%').trim().parse::<f64>().ok()?;
    Some(Progress::Percent(percent as i64))
}

fn download_with(
    wanted: &Download,
    options: &[&str],
    guard: Guard,
    stop: &Stop,
    progress: &mut impl FnMut(Progress),
) -> std::result::Result<Downloaded, Attempt> {
    let failed = |detail: &str| Attempt::Failed(Error::Network(detail.to_owned()));
    if stop.is_cancelled() {
        return Err(failed(""));
    }
    let name = output_name(wanted.stem);
    let mut child = command(&executable())
        .args(["--ignore-config", "--encoding", "utf-8", "--no-playlist", "--newline", "--progress"])
        .args(["--progress-template", "download:PROGRESSO %(progress.status)s|%(progress._percent_str)s"])
        .args(["--print", "after_move:ARQUIVO %(filepath)s|%(height)s", "--force-overwrites"])
        .args(guard.arguments())
        .args(["--windows-filenames", "--paths", wanted.folder, "--output", &name])
        .args(options)
        .args(javascript())
        .args(wanted.arguments)
        .args(["--", wanted.link])
        .spawn()
        .map_err(|error| failed(&format!("yt-dlp: {error}")))?;
    if !stop.watch(child.id()) {
        let _ = child.kill();
    }
    // Com --print o yt-dlp pode mandar o andamento para qualquer um dos dois canos:
    // os dois são lidos ao mesmo tempo, ou um cano cheio travaria o programa.
    let (sender, lines) = channel();
    let readers: Vec<_> = [
        child.stdout.take().map(|stream| forward_lines(stream, sender.clone())),
        child.stderr.take().map(|stream| forward_lines(stream, sender.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();
    drop(sender);
    let mut file = None;
    let mut errors: Vec<String> = Vec::new();
    for text in lines {
        if let Some(event) = parse_progress(&text) {
            progress(event);
        } else if let Some(done) = parse_result(&text) {
            file = Some(done);
        } else if !text.is_empty() {
            errors.push(text);
            // O fim do que o yt-dlp disse basta para explicar uma falha.
            if errors.len() > 200 {
                errors.remove(0);
            }
        }
    }
    for reader in readers {
        let _ = reader.join();
    }
    let success = child.wait().is_ok_and(|status| status.success());
    // O processo acabou: o número dele pode ser de outro programa daqui em diante.
    stop.watch(0);
    let errors = errors.join("\n");
    let has_error = errors.lines().any(|line| line.starts_with("ERROR:"));
    match file {
        Some(done) if success => Ok(done),
        _ if stop.is_cancelled() => Err(failed("")),
        _ if cookies_expired(&errors) => Err(Attempt::Failed(Error::SignedOut)),
        _ if errors.contains("does not pass filter") || (success && !has_error) => Err(Attempt::Filtered),
        _ => {
            let reason = errors.lines().rev().find(|line| line.starts_with("ERROR:")).unwrap_or("yt-dlp");
            Err(failed(&explain(reason.trim_start_matches("ERROR:"), !options.is_empty())))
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

/// Descobre o endereço de reprodução. `youtubejs`: tenta primeiro por ele, que é
/// bem mais rápido e, como na versão em Python, entrega só o som.
///
/// Primeiro sem a conta; ela só entra quando o YouTube recusa ou pede login.
pub fn stream(link: &str, youtubejs: bool, account: Option<&Account>) -> Result<Stream> {
    stream_with_audio(link, youtubejs, account, "")
}

/// Como `stream`, com a faixa de áudio pedida ("original" ou um idioma). Uma faixa que não é
/// a padrão só o yt-dlp consegue inteira, então com ela o YouTube.js não é usado.
pub fn stream_with_audio(link: &str, youtubejs: bool, account: Option<&Account>, audio: &str) -> Result<Stream> {
    find_stream(link, youtubejs, account, audio).map_err(|error| match error {
        Error::Network(detail) => Error::Refused(explain(&detail, account.is_some())),
        other => other,
    })
}

/// O yt-dlp avisa, à parte do erro, que o YouTube não reconhece mais os cookies.
fn cookies_expired(errors: &str) -> bool {
    errors.contains("cookies are no longer valid")
}

/// O YouTube quer uma conta: prova de que não é um robô, ou de idade.
fn wants_account(reason: &str) -> bool {
    let lower = reason.to_lowercase();
    ["not a bot", "sign in to confirm", "confirm your age", "age-restricted", "age restricted"].iter().any(|text| lower.contains(text))
}

/// O erro a mostrar quando nem a conta abriu o vídeo: o da primeira tentativa, sem
/// a conta, a não ser que ela fosse a saída e os cookies já não valham.
fn account_failure(refused: Option<Error>, error: Error) -> Error {
    match (refused, error) {
        (Some(Error::Network(reason)), Error::SignedOut) if wants_account(&reason) => Error::SignedOut,
        (Some(refused), _) => refused,
        (None, error) => error,
    }
}

/// O motivo do yt-dlp em palavras que a pessoa entende: ele responde em inglês,
/// com endereços e opções de linha de comando.
pub fn explain(reason: &str, has_account: bool) -> String {
    let lower = reason.to_lowercase();
    let says = |texts: &[&str]| texts.iter().any(|text| lower.contains(text));
    if says(&["confirm your age", "age-restricted", "age restricted"]) {
        return tr("Este vídeo tem restrição de idade. Para tocá-lo, conecte a sua conta do YouTube na aba KeyTube (Ctrl+Shift+Y), em Conta e biblioteca > Conectar conta..., usando uma conta com a idade confirmada, e tente de novo.");
    }
    if says(&["not a bot", "sign in to confirm", "http error 429", "captcha"]) {
        return if has_account {
            tr("o YouTube recusou o acesso, mesmo com a sua conta. Espere alguns minutos e tente de novo")
        } else {
            tr("o YouTube não aceitou tocar sem uma conta. Conecte a sua conta na aba KeyTube (Ctrl+Shift+Y) e tente de novo")
        };
    }
    // "[youtube] abc123: motivo. See https://..." fica só com o motivo.
    let reason = reason.trim();
    let reason = match reason.strip_prefix('[').and_then(|rest| rest.split_once("] ")) {
        Some((_, rest)) => rest.split_once(": ").map_or(rest, |(_, reason)| reason),
        None => reason,
    };
    let end = [" See ", " Use --", " Also see", "; please report", "http://", "https://"];
    let end = end.iter().filter_map(|mark| reason.find(mark)).filter(|at| *at > 0).min().unwrap_or(reason.len());
    reason[..end].trim().trim_end_matches(['.', ';', ',']).to_owned()
}

fn find_stream(link: &str, youtubejs: bool, account: Option<&Account>, audio: &str) -> Result<Stream> {
    if !youtubejs || !audio.is_empty() {
        return stream_with_yt_dlp(link, false, account, audio);
    }
    match youtubejs::stream(link, account) {
        Ok(stream) => Ok(stream),
        Err(Failure::Video(detail)) => Err(Error::Refused(detail)),
        // Sem a conta o yt-dlp ouviria a mesma recusa: com ela, vai direto.
        Err(Failure::Blocked(_)) => stream_with_yt_dlp(link, account.is_some(), account, audio),
        Err(Failure::Other(detail)) => {
            eprintln!("YouTube.js: {detail}");
            stream_with_yt_dlp(link, false, account, audio)
        }
    }
}

/// O filtro de formatos do yt-dlp que pega a faixa de áudio pedida, ou a melhor se ela não existe.
pub(crate) fn audio_format(audio: &str) -> String {
    let audio: String = audio.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    match audio.as_str() {
        "" => "ba/b".to_owned(),
        "original" => "ba[language_preference=10]/ba[format_note*=original]/ba/b".to_owned(),
        language => {
            let prefix = language.split('-').next().unwrap_or(language);
            format!("ba[language={language}]/ba[language^={prefix}]/ba/b")
        }
    }
}

fn stream_with_yt_dlp(link: &str, needs_account: bool, account: Option<&Account>, audio: &str) -> Result<Stream> {
    let javascript = javascript();
    let javascript: Vec<&str> = javascript.iter().map(String::as_str).collect();
    let format = audio_format(audio);
    let open = |client: &str, options: &[&str]| {
        let client = format!("youtube:player_client={client}");
        let common = ["--extractor-args", &client, "--no-playlist", "-f", &format, "--", link];
        parse_stream(&run(&[options, &javascript, &common].concat())?)
    };
    let refused = match account {
        Some(_) if needs_account => None,
        _ => match open("visionos", &[]) {
            Ok(stream) => return Ok(stream),
            Err(error) => Some(error),
        },
    };
    let Some(account) = account else { return Err(refused.unwrap_or(Error::SignedOut)) };
    // Com cookies o yt-dlp não usa o visionos.
    let answer = match account.cookie_copy() {
        Ok(cookies) => open("web_safari", &["--cookies", &cookies.0.to_string_lossy()]),
        Err(error) => Err(Error::Network(error.to_string())),
    };
    answer.map_err(|error| account_failure(refused, error))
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
    fn explains_refusals_without_links() {
        let blocked = "[youtube] 8QoRJcs9iWM: Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies for the authentication. See  https://github.com/x  for how";
        assert!(explain(blocked, false).contains("Conecte a sua conta") && explain(blocked, true).contains("mesmo com"));
        let reason = |text| explain(text, false);
        assert_eq!(reason("[youtube] abc: Video unavailable. See https://x.y"), "Video unavailable");
        assert_eq!(reason("[generic] Unable to download webpage: https://x.y"), "https://x.y");
        assert_eq!(reason("yt-dlp: tempo esgotado"), "yt-dlp: tempo esgotado");
    }

    #[test]
    fn tells_when_the_account_has_expired() {
        assert!(cookies_expired("WARNING: [youtube] The provided YouTube account cookies are no longer valid. They have"));
        assert!(!cookies_expired("ERROR: [youtube] abc: Video unavailable"));
        let network = |text: &str| Error::Network(text.into());
        let robot = "[youtube] abc: Sign in to confirm you’re not a bot";
        assert_eq!(account_failure(None, Error::SignedOut), Error::SignedOut);
        assert_eq!(account_failure(Some(network(robot)), Error::SignedOut), Error::SignedOut);
        assert_eq!(account_failure(Some(network("Video unavailable")), Error::SignedOut), network("Video unavailable"));
        assert_eq!(account_failure(Some(network(robot)), network("outro")), network(robot));
    }

    #[test]
    fn reads_the_version_of_a_runtime() {
        assert_eq!(parse_version("v25.8.1\r\n"), Some((25, 8)));
        assert_eq!(parse_version("deno 2.3.1 (stable, release)\nv8 13"), Some((2, 3)));
        assert_eq!(parse_version("erro"), None);
    }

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

    #[test]
    fn reads_the_lines_of_a_download() {
        assert_eq!(parse_progress("PROGRESSO downloading| 43.5%"), Some(Progress::Percent(43)));
        assert_eq!(parse_progress("PROGRESSO finished|100.0%"), Some(Progress::Processing));
        assert_eq!(parse_progress("PROGRESSO downloading|NA"), None);
        assert_eq!(parse_progress("[download] 3%"), None);
        let done = parse_result("ARQUIVO C:\\Música\\Artista - Canção.mp3|NA").unwrap();
        assert_eq!((done.file(), done.height), ("Artista - Canção.mp3", None));
        let video = parse_result("ARQUIVO D:\\v\\clipe.mp4|1080").unwrap();
        assert_eq!(video.height, Some(1080));
        assert_eq!(parse_result("ARQUIVO sem altura"), None);
    }

    #[test]
    fn names_the_output_and_tells_the_youtube_links() {
        assert_eq!(output_name("100% Hits"), "100%% Hits.%(ext)s");
        assert_eq!(output_name(""), "%(title).200B [%(id)s].%(ext)s");
        assert!(is_youtube_link("https://www.youtube.com/watch?v=abc") && is_youtube_link("https://youtu.be/abc"));
        assert!(!is_youtube_link("https://exemplo.com/youtube.com/a.mp3") && !is_youtube_link("https://soundcloud.com/x"));
    }

    #[test]
    fn a_stop_cancels_its_children_even_the_late_ones() {
        let parent = Stop::default();
        let early = parent.child();
        assert!(!early.is_cancelled());
        parent.cancel();
        assert!(parent.is_cancelled() && early.is_cancelled());
        assert!(parent.child().is_cancelled());
        // O processo de um filho cancelado não é mais anotado.
        assert!(!early.watch(1234));
    }

    /// Baixa um arquivo de um servidor desta máquina pelo yt-dlp de verdade.
    #[test]
    #[ignore = "precisa do yt-dlp instalado"]
    fn downloads_a_direct_file_from_a_local_server() {
        use std::io::Write;
        use std::net::TcpListener;

        let body = vec![7u8; 200_000];
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut request = [0u8; 2048];
                let length = std::io::Read::read(&mut stream, &mut request).unwrap_or(0);
                let head = String::from_utf8_lossy(&request[..length]).starts_with("HEAD");
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    served.len()
                );
                let _ = stream.write_all(header.as_bytes());
                if !head {
                    let _ = stream.write_all(&served);
                }
            }
        });
        let folder = tempfile::tempdir().unwrap();
        let link = format!("http://127.0.0.1:{port}/teste.mp3");
        let wanted = Download {
            link: &link,
            folder: &folder.path().to_string_lossy(),
            stem: "Meu nome",
            arguments: &[],
            account: None,
        };
        let mut events = Vec::new();
        let done = download_full(&wanted, &Stop::default(), |event| events.push(event)).unwrap();
        assert_eq!(done.file(), "Meu nome.mp3");
        assert_eq!(std::fs::read(&done.path).unwrap().len(), body.len());
        assert!(events.contains(&Progress::Percent(100)) && events.contains(&Progress::Processing));
    }
}
