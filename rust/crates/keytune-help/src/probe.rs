//! As verificações do diagnóstico, que olham o computador de verdade.
//!
//! Igual a `run_diagnostics` de `diagnostics/checks.py`. Nenhuma verificação
//! altera o sistema, e uma que falhe por conta própria vira um resultado em vez
//! de interromper as outras. Tudo aqui pode demorar: rode fora da tela.

use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use keytune_net::account::Account as SavedAccount;
use keytune_net::http::Error as NetError;
use keytune_net::youtubejs::Failure;
use keytune_net::{music, youtube, youtubejs};
use serde_json::Value;

use crate::mpv_library::{self, MpvLibraryDiagnosis};
use crate::results::{
    self, Account, CheckResult, Node, PlayerOutcome, Resolution, System, YoutubeJs, YtDlp, failed_check,
};

/// Um vídeo público e curto, para ver se o YouTube ainda responde.
pub const TEST_VIDEO_URL: &str = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
/// A versão mínima do Node que o KeyTune aceita, como `find_runtime` de `keytune-net`.
const NODE_MINIMUM: (u32, u32) = (22, 0);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
const VALIDATION_TIMEOUT: Duration = Duration::from_secs(30);

/// O que as verificações precisam saber do programa.
#[derive(Debug, Clone)]
pub struct Context {
    /// A pasta de dados do KeyTune.
    pub storage: PathBuf,
    /// A preferência "Usar YouTube.js".
    pub youtubejs_enabled: bool,
    pub app_version: String,
}

/// Roda as verificações em ordem.
///
/// `include_optional`: também o que não impede o player de abrir (yt-dlp, Node.js,
/// YouTube.js, FFmpeg e, pela rede, a resolução de um vídeo público e a conta do YouTube).
pub fn run_diagnostics(context: &Context, include_optional: bool) -> Vec<CheckResult> {
    let mut found = vec![results::system_result(&system(&context.app_version))];
    let library = guarded(&tr("Biblioteca do MPV"), || {
        let diagnosis = mpv_library::diagnose_mpv_library(keytune_audio::find_library(&mpv_library::search_folders()));
        let mut found = vec![results::mpv_library_result(&diagnosis)];
        found.extend(results::vulkan_results(&diagnosis, cfg!(windows)));
        (found, diagnosis)
    });
    match library {
        Ok((library_results, diagnosis)) => {
            found.extend(library_results);
            if diagnosis.loaded() || !cfg!(windows) {
                found.extend(collect(&tr("Player"), || player_results(&diagnosis)));
            }
        }
        Err(failure) => found.push(failure),
    }
    if include_optional {
        found.extend(collect("yt-dlp", || results::yt_dlp_results(&yt_dlp(&context.storage))));
        found.extend(collect("Node.js", || results::node_results(&node(&context.storage))));
        found.extend(collect("YouTube.js", || youtubejs_results(context)));
        found.extend(collect(&tr("Vídeo do YouTube"), || resolution_results(context)));
        found.extend(collect("FFmpeg", || {
            let folder = keytune_tasks::ffmpeg::Ffmpeg::find(&context.storage);
            results::ffmpeg_results(folder.as_ref().map(|found| found.folder()))
        }));
        found.extend(collect(&tr("Conta do YouTube"), || results::account_results(&account(&context.storage))));
    }
    found
}

/// Só o que impede o player de abrir, para o relatório de quando ele não inicia.
pub fn run_startup_diagnostics(context: &Context) -> Vec<CheckResult> {
    run_diagnostics(context, false)
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    crate::crash::payload_text(payload)
}

/// Uma verificação que pode quebrar: o que ela devolve, ou o resultado de ela ter quebrado.
fn guarded<T>(title: &str, check: impl FnOnce() -> T) -> Result<T, CheckResult> {
    catch_unwind(AssertUnwindSafe(check)).map_err(|payload| {
        log::error!("Diagnostic check failed: {title}");
        failed_check(title, &panic_text(&*payload))
    })
}

fn collect(title: &str, check: impl FnOnce() -> Vec<CheckResult>) -> Vec<CheckResult> {
    guarded(title, check).unwrap_or_else(|failure| vec![failure])
}

/// O sistema: "Windows 11 (10.0.26300), 64bit".
pub fn system(app_version: &str) -> System {
    let (name, release, build) = os_version();
    let bits = if cfg!(target_pointer_width = "64") { "64bit" } else { "32bit" };
    System { version: app_version.to_owned(), name, release, build, bits: bits.to_owned() }
}

/// O número do Windows: `RtlGetVersion` diz a verdade mesmo sem manifesto.
#[cfg(windows)]
fn os_version() -> (String, String, String) {
    #[repr(C)]
    struct OsVersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(information: *mut OsVersionInfo) -> i32;
    }
    let mut information = OsVersionInfo {
        size: std::mem::size_of::<OsVersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: a estrutura tem o formato e o tamanho que a função espera.
    let status = unsafe { RtlGetVersion(&mut information) };
    if status != 0 {
        return ("Windows".to_owned(), String::new(), String::new());
    }
    (
        "Windows".to_owned(),
        windows_release(information.major, information.minor, information.build),
        format!("{}.{}.{}", information.major, information.minor, information.build),
    )
}

#[cfg(not(windows))]
fn os_version() -> (String, String, String) {
    (std::env::consts::OS.to_owned(), String::new(), String::new())
}

/// "11" para o Windows 11 (que continua sendo a versão 10.0, com número de build a partir de 22000).
pub fn windows_release(major: u32, minor: u32, build: u32) -> String {
    match (major, minor) {
        (10, 0) if build >= 22000 => "11".to_owned(),
        (10, 0) => "10".to_owned(),
        (6, 3) => "8.1".to_owned(),
        (6, 2) => "8".to_owned(),
        (6, 1) => "7".to_owned(),
        _ => format!("{major}.{minor}"),
    }
}

/// O que um programa respondeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Captured {
    /// A saída, ou o erro se a saída vier vazia.
    pub fn text(&self) -> &str {
        if self.stdout.trim().is_empty() { &self.stderr } else { &self.stdout }
    }
}

fn read_all(source: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut source = source;
        let _ = source.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Roda o programa e espera até `timeout`; passado o tempo, ele é encerrado.
pub fn capture(mut command: Command, timeout: Duration) -> Result<Captured, String> {
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let stdout = child.stdout.take().map(read_all);
    let stderr = child.stderr.take().map(read_all);
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => break None,
            Err(error) => return Err(error.to_string()),
        }
    };
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("timeout".to_owned());
    };
    let collect = |reader: Option<std::thread::JoinHandle<String>>| {
        reader.and_then(|reader| reader.join().ok()).unwrap_or_default()
    };
    Ok(Captured { success: status.success(), stdout: collect(stdout), stderr: collect(stderr) })
}

fn run(program: &Path, arguments: &[&str], folder: Option<&Path>, timeout: Duration) -> Result<Captured, String> {
    let mut command = youtube::command(program);
    command.args(arguments);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    capture(command, timeout)
}

fn executable_name(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() }
}

fn beside_program(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(name))
}

/// O primeiro arquivo `name` nas pastas da variável PATH.
fn on_path(name: &str) -> Vec<PathBuf> {
    let folders =
        std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect::<Vec<_>>()).unwrap_or_default();
    folders.into_iter().filter(|folder| folder.is_absolute()).map(|folder| folder.join(name)).collect()
}

/// Onde o KeyTune guarda o que baixa para o YouTube.
fn youtube_resources(storage: &Path) -> PathBuf {
    storage.join("resources").join("youtube_music")
}

/// O yt-dlp atualizado pelo KeyTune, o ao lado do programa ou o do sistema.
pub fn find_yt_dlp(storage: &Path) -> Option<PathBuf> {
    let name = executable_name("yt-dlp");
    let known = [Some(youtube_resources(storage).join("bin").join(&name)), beside_program(&name)];
    known.into_iter().flatten().chain(on_path(&name)).find(|path| path.is_file())
}

fn yt_dlp(storage: &Path) -> YtDlp {
    let Some(path) = find_yt_dlp(storage) else { return YtDlp::Missing };
    let version = run(&path, &["--version"], None, COMMAND_TIMEOUT).ok().map(|answer| answer.text().trim().to_owned());
    match version.as_deref().and_then(|text| text.lines().next()).map(str::trim).filter(|line| !line.is_empty()) {
        Some(line) => YtDlp::Version(line.to_owned()),
        None => YtDlp::Silent(path),
    }
}

/// "v22.1.0" vira (22, 1).
pub fn parse_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().trim_start_matches('v').split(['.', ' ', '\n', '\r']).map(|part| part.parse().ok());
    Some((parts.next()??, parts.next()??))
}

/// O Node que o KeyTune usa: o dele, o ao lado do programa ou o do sistema.
fn node_candidates(storage: &Path) -> Vec<PathBuf> {
    let name = executable_name("node");
    let known = [Some(youtube_resources(storage).join("node").join(&name)), beside_program(&name)];
    known.into_iter().flatten().chain(on_path(&name)).filter(|path| path.is_file()).collect()
}

/// O caminho e a versão do primeiro Node que serve; sem nenhum que sirva, o primeiro que existe.
pub fn find_node(storage: &Path) -> Option<(PathBuf, String)> {
    let mut first_found = None;
    for path in node_candidates(storage) {
        let text = run(&path, &["--version"], None, COMMAND_TIMEOUT)
            .map(|answer| answer.text().trim().to_owned())
            .unwrap_or_default();
        if parse_version(&text).is_some_and(|version| version >= NODE_MINIMUM) {
            return Some((path, text.trim_start_matches('v').to_owned()));
        }
        first_found.get_or_insert((path, text.trim_start_matches('v').to_owned()));
    }
    first_found
}

fn node(storage: &Path) -> Node {
    match find_node(storage) {
        None => Node::Missing,
        Some((_, version)) if parse_version(&version).is_some_and(|number| number >= NODE_MINIMUM) => {
            Node::Version(version)
        }
        Some((path, version)) => Node::Unsupported { path, version },
    }
}

const PLAYBACK_SCRIPT: &str = "resolve.mjs";
const ACTIONS_SCRIPT: &str = "actions.mjs";

/// A pasta dos scripts do YouTube.js com os pacotes deles: a do programa ou a que o KeyTune instala.
pub fn find_youtubejs(storage: &Path) -> Option<PathBuf> {
    let installed = storage.join("resources").join("youtubejs");
    let complete = |folder: &PathBuf| {
        let needed =
            [PLAYBACK_SCRIPT, "playback/account_stream.mjs", "node_modules/youtubei.js", "node_modules/googlevideo"];
        needed.iter().all(|name| folder.join(name).exists())
    };
    [beside_program("youtubejs"), Some(installed)].into_iter().flatten().find(complete)
}

/// Todos os módulos do YouTube.js do KeyTune (sem os pacotes de terceiros), para conferir um a um.
fn worker_scripts(folder: &Path) -> Vec<PathBuf> {
    let mut scripts = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if entry.file_name() != "node_modules" {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|extension| extension == "mjs") {
                scripts.push(path);
            }
        }
    }
    scripts.sort();
    scripts
}

/// O Node confere os scripts e os pacotes do YouTube.js, sem usar a rede.
fn validate_youtubejs(node: &Path, folder: &Path) -> Result<(), String> {
    for script in [PLAYBACK_SCRIPT, ACTIONS_SCRIPT] {
        if !folder.join(script).is_file() {
            return Err(tr("O Node.js ou o pacote YouTube.js não pôde ser preparado."));
        }
    }
    let imports =
        "await import('youtubei.js'); await import('googlevideo/sabr-stream'); await import('googlevideo/utils')";
    let mut commands: Vec<Vec<String>> = worker_scripts(folder)
        .iter()
        .map(|script| vec!["--check".to_owned(), script.to_string_lossy().into_owned()])
        .collect();
    commands.push(["--input-type=module", "--eval", imports].map(str::to_owned).to_vec());
    for arguments in commands {
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let answer = run(node, &arguments, Some(folder), VALIDATION_TIMEOUT)
            .map_err(|_| tr("Não foi possível validar o processo do YouTube.js."))?;
        if !answer.success {
            let detail: Vec<&str> = answer.text().split_whitespace().collect();
            let detail = detail.join(" ");
            let tail: String = detail.chars().rev().take(2000).collect::<Vec<_>>().into_iter().rev().collect();
            let tail = if tail.is_empty() { tr("erro desconhecido") } else { tail };
            return Err(keytune_core::tr!("O processo do YouTube.js não passou na validação: {detail}", detail = tail));
        }
    }
    Ok(())
}

/// A versão do pacote youtubei.js instalado.
pub fn youtubejs_version(folder: &Path) -> String {
    let text = std::fs::read_to_string(folder.join("node_modules").join("youtubei.js").join("package.json"))
        .unwrap_or_default();
    let package: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    package.get("version").and_then(Value::as_str).map(|version| version.trim().to_owned()).unwrap_or_default()
}

fn youtubejs_results(context: &Context) -> Vec<CheckResult> {
    let node = find_node(&context.storage)
        .filter(|(_, version)| parse_version(version).is_some_and(|number| number >= NODE_MINIMUM));
    let folder = find_youtubejs(&context.storage);
    let found = match (node, folder) {
        (Some((node, _)), Some(folder)) => match validate_youtubejs(&node, &folder) {
            Ok(()) => YoutubeJs::Ready { version: youtubejs_version(&folder) },
            Err(error) => YoutubeJs::Invalid(error),
        },
        _ => YoutubeJs::Unavailable,
    };
    results::youtubejs_results(&found, context.youtubejs_enabled)
}

fn timed(resolve: impl FnOnce() -> Result<(), String>) -> (f64, Option<String>) {
    let started = Instant::now();
    let error = resolve().err();
    (started.elapsed().as_secs_f64(), error)
}

fn resolve_with_youtubejs() -> Result<(), String> {
    youtubejs::stream(TEST_VIDEO_URL, None).map(|_| ()).map_err(|failure| match failure {
        Failure::Video(detail) | Failure::Blocked(detail) | Failure::Other(detail) => detail,
    })
}

fn resolve_with_yt_dlp() -> Result<(), String> {
    youtube::stream(TEST_VIDEO_URL, false, None).map(|_| ()).map_err(|error: NetError| error.to_string())
}

/// Resolve um vídeo público de verdade pelo YouTube.js e pelo yt-dlp.
///
/// Sem a conta: nenhum cookie é enviado. Os outros testes dizem se os componentes
/// abrem; este diz se o YouTube ainda responde a eles.
fn resolution_results(context: &Context) -> Vec<CheckResult> {
    let storage = &context.storage;
    let node_ready = find_node(storage)
        .is_some_and(|(_, version)| parse_version(&version).is_some_and(|number| number >= NODE_MINIMUM));
    let mut attempts: Vec<(String, fn() -> Result<(), String>)> = Vec::new();
    if context.youtubejs_enabled && node_ready && find_youtubejs(storage).is_some() {
        attempts.push((tr("Vídeo pelo YouTube.js"), resolve_with_youtubejs));
    }
    if node_ready && find_yt_dlp(storage).is_some() {
        attempts.push((tr("Vídeo pelo yt-dlp"), resolve_with_yt_dlp));
    }
    let outcomes: Vec<Resolution> = attempts
        .into_iter()
        .map(|(title, resolve)| {
            let (seconds, error) = timed(resolve);
            Resolution { title, seconds, error }
        })
        .collect();
    results::resolution_results(&outcomes)
}

/// A conta do YouTube: conectada, não conectada ou com a sessão vencida.
fn account(storage: &Path) -> Account {
    if !SavedAccount::is_saved(storage) {
        return Account::NotConnected;
    }
    let Some(saved) = SavedAccount::load(storage) else {
        return Account::Failed {
            message: tr("A resposta da conta do YouTube veio em formato inválido."),
            signed_out: false,
        };
    };
    match music::account_name(&saved) {
        Ok(name) => Account::Connected(name),
        Err(error) => Account::Failed { signed_out: error == NetError::SignedOut, message: error.to_string() },
    }
}

/// Abre o MPV sem vídeo e conta os dispositivos de saída de áudio.
fn player_results(diagnosis: &MpvLibraryDiagnosis) -> Vec<CheckResult> {
    results::player_results(&open_player(diagnosis.dll_path.as_deref()))
}

fn open_player(dll_path: Option<&Path>) -> PlayerOutcome {
    let opened = match dll_path {
        Some(path) => keytune_audio::Mpv::open(Some(path)),
        None => keytune_audio::Mpv::open(None),
    };
    let mpv = match opened {
        Ok(mpv) => mpv,
        Err(error) => return PlayerOutcome::Failed(error.to_string()),
    };
    let options = [
        ("config", "no"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("osc", "no"),
        ("ytdl", "no"),
        ("idle", "yes"),
        ("vid", "no"),
    ];
    match mpv.create(&options) {
        Ok(handle) => {
            PlayerOutcome::Started { devices: count_output_devices(handle.get("audio-device-list").as_deref()) }
        }
        Err(error) => PlayerOutcome::Failed(error.to_string()),
    }
}

/// Quantos dispositivos de saída o MPV listou; "auto" e "wasapi" são o padrão do sistema e não contam.
pub fn count_output_devices(list: Option<&str>) -> usize {
    let devices: Value = list.and_then(|text| serde_json::from_str(text).ok()).unwrap_or(Value::Null);
    let names = devices.as_array().map(Vec::as_slice).unwrap_or_default();
    names
        .iter()
        .filter_map(|device| device.get("name").and_then(Value::as_str))
        .filter(|name| name.contains('/') || name.contains('\\'))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_saved_account_the_check_needs_no_network_and_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(account(folder.path()), Account::NotConnected);
        let report = results::account_results(&account(folder.path()));
        assert_eq!(report[0].detail, "Nenhuma conta conectada.");
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0, "o diagnóstico não grava nada");
    }

    #[test]
    fn versions_read_the_first_two_numbers() {
        assert_eq!(parse_version("v22.1.0\n"), Some((22, 1)));
        assert_eq!(parse_version("deno 2.3.1"), None);
        assert_eq!(parse_version("22.0"), Some((22, 0)));
        assert_eq!(parse_version(""), None);
        assert!(parse_version("v20.11.1").is_some_and(|version| version < NODE_MINIMUM));
    }

    #[test]
    fn windows_names() {
        assert_eq!(windows_release(10, 0, 26300), "11");
        assert_eq!(windows_release(10, 0, 22000), "11");
        assert_eq!(windows_release(10, 0, 19045), "10");
        assert_eq!(windows_release(6, 1, 7601), "7");
        assert_eq!(windows_release(5, 1, 2600), "5.1");
    }

    #[test]
    fn the_system_line_has_the_version() {
        let found = system("3.0.0");
        assert_eq!(found.version, "3.0.0");
        assert!(found.bits.ends_with("bit"));
        if cfg!(windows) {
            assert_eq!(found.name, "Windows");
            assert!(found.build.starts_with("10.0."), "{}", found.build);
        }
    }

    #[test]
    fn only_real_outputs_count_as_devices() {
        let list = r#"[{"name":"auto","description":"Autoselect device"},
            {"name":"wasapi","description":"Default (wasapi)"},
            {"name":"wasapi/{0.0.0.00000000}.{abc}","description":"Alto-falantes"},
            {"name":"wasapi/{0.0.0.00000000}.{def}","description":"Fones"}]"#;
        assert_eq!(count_output_devices(Some(list)), 2);
        assert_eq!(count_output_devices(Some("[]")), 0);
        assert_eq!(count_output_devices(Some("não é json")), 0);
        assert_eq!(count_output_devices(None), 0);
    }

    #[test]
    fn a_failed_check_does_not_stop_the_others() {
        let found = collect("Teste", || panic!("quebrou de propósito"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].status, results::Status::Problem);
        assert!(found[0].detail.ends_with("quebrou de propósito"), "{}", found[0].detail);
        let fine = collect("Teste", || vec![CheckResult::ok("A", "b")]);
        assert_eq!(fine[0].detail, "b");
    }

    #[test]
    fn the_youtubejs_package_version_is_read_from_its_json() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(youtubejs_version(folder.path()), "");
        let package = folder.path().join("node_modules").join("youtubei.js");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("package.json"), r#"{"name":"youtubei.js","version":" 17.0.1 "}"#).unwrap();
        assert_eq!(youtubejs_version(folder.path()), "17.0.1");
    }

    #[test]
    fn worker_scripts_skip_the_third_party_packages() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["resolve.mjs", "playback/account_stream.mjs", "node_modules/pacote/index.mjs", "leia.txt"] {
            let path = folder.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let names: Vec<String> = worker_scripts(folder.path())
            .iter()
            .map(|path| path.strip_prefix(folder.path()).unwrap().to_string_lossy().replace('\\', "/"))
            .collect();
        assert_eq!(names, ["playback/account_stream.mjs", "resolve.mjs"]);
    }

    #[test]
    fn the_youtubejs_folder_needs_every_piece() {
        let storage = tempfile::tempdir().unwrap();
        assert_eq!(find_youtubejs(storage.path()), None);
        let folder = storage.path().join("resources").join("youtubejs");
        for name in ["resolve.mjs", "playback/account_stream.mjs", "node_modules/youtubei.js/package.json"] {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        assert_eq!(find_youtubejs(storage.path()), None);
        std::fs::create_dir_all(folder.join("node_modules/googlevideo")).unwrap();
        assert_eq!(find_youtubejs(storage.path()), Some(folder));
    }

    #[test]
    fn the_managed_yt_dlp_comes_first() {
        let storage = tempfile::tempdir().unwrap();
        let bin = youtube_resources(storage.path()).join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let name = executable_name("yt-dlp");
        std::fs::write(bin.join(&name), "").unwrap();
        assert_eq!(find_yt_dlp(storage.path()), Some(bin.join(name)));
    }

    #[test]
    fn captures_what_a_program_says_and_gives_up_on_a_slow_one() {
        // O próprio executável dos testes: lista os testes e termina.
        let me = std::env::current_exe().unwrap();
        let answer = run(&me, &["--list"], None, Duration::from_secs(20)).unwrap();
        assert!(answer.success && answer.stdout.contains("captures_what_a_program_says"), "{answer:?}");
        assert!(run(Path::new("programa-que-nao-existe-keytune"), &[], None, Duration::from_secs(1)).is_err());
    }
}
