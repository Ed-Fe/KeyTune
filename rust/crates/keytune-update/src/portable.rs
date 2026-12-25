//! A versão portátil: trocar os arquivos da pasta por um zip, com volta atrás
//! (`portable_update.py` e `update/portable_apply.py`).
//!
//! O `KeyTuneUpdater.exe` chama `apply_portable_update` depois que o player fecha.
//! O `portable.ini` que já existe e a pasta `data` não são substituídos. Se uma
//! cópia falha, os arquivos já trocados voltam do backup e o programa anterior é
//! aberto de novo.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use keytune_core::i18n::{fill, tr};
use zip::ZipArchive;

use crate::clock;
use crate::release::UPDATER_NAME;
use crate::{UpdateError, install, pending};

pub const MARKER_NAME: &str = "portable.ini";
pub const DATA_DIR_NAME: &str = "data";
pub const UPDATE_LOG_NAME: &str = "portable-update.log";
const METADATA_DIR: &str = "__macosx";
const COPY_ATTEMPTS: u32 = 5;
const RETRY_PAUSE: Duration = Duration::from_millis(400);
const WAIT_TIMEOUT: Duration = Duration::from_secs(180);
const READ_CHUNK: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortableError {
    /// Alguém pediu para parar enquanto o zip era lido.
    Cancelled,
    /// A troca não pôde ser concluída. O texto já está pronto para a pessoa.
    Failed(String),
    /// Uma falha do disco, que só o registro mostra.
    Io(String),
}

impl PortableError {
    fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }

    fn io(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl std::fmt::Display for PortableError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => formatter.write_str("Cancelado."),
            Self::Failed(message) | Self::Io(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PortableError {}

fn corrupt() -> PortableError {
    PortableError::failed(tr("O pacote de atualização está corrompido ou não pôde ser lido."))
}

fn conflicting() -> PortableError {
    PortableError::failed(tr("O pacote de atualização contém nomes de arquivo conflitantes."))
}

/// Nomes que o Windows reserva (`ntpath.isreserved`): `CON`, `NUL`, `COM1`, ponto ou
/// espaço no fim, caracteres que não valem em nome de arquivo.
fn is_reserved_name(name: &str) -> bool {
    const NAMES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    if name.ends_with(['.', ' ']) && name != "." && name != ".." {
        return true;
    }
    if name.chars().any(|letter| letter < ' ' || "*?\"<>:|".contains(letter)) {
        return true;
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end_matches(' ').to_uppercase();
    if NAMES.contains(&stem.as_str()) {
        return true;
    }
    let device = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            let mut letters = rest.chars();
            matches!((letters.next(), letters.next()), (Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None))
        })
    };
    device("COM") || device("LPT")
}

/// Os caminhos do pacote, vistos como o Windows os veria: sem maiúsculas.
struct Layout {
    /// A pasta que envolve tudo, quando o zip vem dentro de uma (vazio se não vem).
    payload: Vec<String>,
    /// Caminho sem maiúsculas para o caminho original e se é pasta.
    paths: HashMap<Vec<String>, (Vec<String>, bool)>,
    /// Os itens do zip na ordem, com o número de cada um.
    members: Vec<(Vec<String>, usize)>,
}

fn archive_layout(archive: &mut ZipArchive<File>, executable_name: &str) -> Result<Layout, PortableError> {
    let mut paths: HashMap<Vec<String>, (Vec<String>, bool)> = HashMap::new();
    let mut members = Vec::new();
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    for index in 0..archive.len() {
        let member = archive.by_index(index).map_err(|_| corrupt())?;
        if member.encrypted() {
            return Err(corrupt());
        }
        let name = member.name().map_err(|_| corrupt())?.replace('\\', "/");
        let is_dir = name.ends_with('/');
        let parts: Vec<String> = name.strip_suffix('/').unwrap_or(&name).split('/').map(str::to_owned).collect();
        let invalid = |part: &String| part.is_empty() || part == "." || part == ".." || is_reserved_name(part);
        if parts.iter().any(invalid) {
            return Err(PortableError::failed(tr("O pacote de atualização contém um caminho inválido.")));
        }
        // Indexa também as pastas implícitas: `A/x` e `a/y` não podem se juntar
        // na mesma pasta quando extraídos no Windows.
        let key: Vec<String> = parts.iter().map(|part| part.to_lowercase()).collect();
        if !seen.insert(key.clone()) {
            return Err(conflicting());
        }
        for depth in 1..=parts.len() {
            let entry = (parts[..depth].to_vec(), is_dir || depth < parts.len());
            if paths.entry(key[..depth].to_vec()).or_insert_with(|| entry.clone()) != &entry {
                return Err(conflicting());
            }
        }
        members.push((key, index));
    }

    let executable = executable_name.to_lowercase();
    let mut payload = Vec::new();
    let is_file = |key: &Vec<String>| matches!(paths.get(key), Some((_, false)));
    if !is_file(&vec![executable.clone()]) {
        let roots: Vec<&Vec<String>> = paths.keys().filter(|key| key.len() == 1 && key[0] != METADATA_DIR).collect();
        let [root] = roots.as_slice() else {
            return Err(PortableError::failed(tr("O pacote de atualização não contém o programa.")));
        };
        if !is_file(&vec![root[0].clone(), executable]) {
            return Err(PortableError::failed(tr("O pacote de atualização não contém o programa.")));
        }
        payload = (*root).clone();
    }
    let data = DATA_DIR_NAME.to_owned();
    let inside = payload.iter().cloned().chain([data.clone()]).collect::<Vec<_>>();
    if paths.contains_key(&vec![data]) || paths.contains_key(&inside) {
        return Err(PortableError::failed(tr("O pacote de atualização contém a pasta de dados do KeyTune.")));
    }
    Ok(Layout { payload, paths, members })
}

fn open_archive(package: &Path) -> Result<ZipArchive<File>, PortableError> {
    ZipArchive::new(File::open(package).map_err(|_| corrupt())?).map_err(|_| corrupt())
}

/// Confere os caminhos, o programa e o CRC de cada arquivo com o player ainda aberto.
pub fn validate_portable_archive(
    package: &Path,
    executable_name: &str,
    check_cancelled: &dyn Fn() -> Result<(), PortableError>,
) -> Result<(), PortableError> {
    let mut archive = open_archive(package)?;
    let layout = archive_layout(&mut archive, executable_name)?;
    let mut buffer = vec![0; READ_CHUNK];
    for (_, index) in &layout.members {
        let mut member = archive.by_index(*index).map_err(|_| corrupt())?;
        check_cancelled()?;
        loop {
            let length = member.read(&mut buffer).map_err(|_| corrupt())?;
            if length == 0 {
                break;
            }
            check_cancelled()?;
        }
    }
    Ok(())
}

/// Tira o zip em `directory`, sem a pasta que o envolve e sem os metadados do macOS.
pub fn extract_archive(package: &Path, directory: &Path, executable_name: &str) -> Result<(), PortableError> {
    let mut archive = open_archive(package)?;
    let layout = archive_layout(&mut archive, executable_name)?;
    let depth = layout.payload.len();
    for (key, index) in &layout.members {
        if key[..depth.min(key.len())] != layout.payload[..] || key.len() <= depth || key[depth] == METADATA_DIR {
            continue;
        }
        let (parts, is_dir) = &layout.paths[key];
        let target = parts[depth..].iter().fold(directory.to_path_buf(), |path, part| path.join(part));
        if *is_dir {
            fs::create_dir_all(&target).map_err(PortableError::io)?;
            continue;
        }
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(PortableError::io)?;
        }
        let mut member = archive.by_index(*index).map_err(|_| corrupt())?;
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(PortableError::io)?;
        io::copy(&mut member, &mut file).map_err(|_| corrupt())?;
    }
    Ok(())
}

// Operações no disco

pub fn remove_path(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}

fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    if source.is_dir() {
        fs::create_dir_all(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_tree(&entry.path(), &destination.join(entry.file_name()))?;
        }
        return Ok(());
    }
    fs::copy(source, destination).map(|_| ())
}

#[cfg(windows)]
fn relaunch(executable: &Path) -> Result<(), PortableError> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let failed = || PortableError::failed(tr("Não foi possível reabrir o KeyTune."));
    if !executable.is_file() {
        return Err(failed());
    }
    std::process::Command::new(executable)
        .current_dir(executable.parent().unwrap_or(Path::new(".")))
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|_| failed())
}

#[cfg(not(windows))]
fn relaunch(executable: &Path) -> Result<(), PortableError> {
    let failed = || PortableError::failed(tr("Não foi possível reabrir o KeyTune."));
    if !executable.is_file() {
        return Err(failed());
    }
    std::process::Command::new(executable).spawn().map(|_| ()).map_err(|_| failed())
}

#[cfg(windows)]
fn wait_for_process_exit(process_id: u32, timeout: Duration) -> Result<(), PortableError> {
    use std::ffi::c_void;
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const ERROR_INVALID_PARAMETER: i32 = 87;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 0x102;
    if process_id == 0 {
        return Ok(());
    }
    // SAFETY: só pede um identificador de espera; ele é fechado logo depois.
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, process_id) };
    if handle.is_null() {
        // O processo já não existe: nada a esperar.
        if io::Error::last_os_error().raw_os_error() == Some(ERROR_INVALID_PARAMETER) {
            return Ok(());
        }
        return Err(PortableError::failed(tr("Não foi possível esperar o KeyTune fechar.")));
    }
    let milliseconds = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
    // SAFETY: `handle` acabou de ser aberto e só é usado aqui.
    let result = unsafe { WaitForSingleObject(handle, milliseconds) };
    // SAFETY: o mesmo identificador, fechado uma vez.
    unsafe { CloseHandle(handle) };
    match result {
        WAIT_OBJECT_0 => Ok(()),
        WAIT_TIMEOUT => Err(PortableError::failed(tr("O tempo acabou esperando o KeyTune fechar."))),
        _ => Err(PortableError::failed(tr("Não foi possível esperar o KeyTune fechar."))),
    }
}

#[cfg(not(windows))]
fn wait_for_process_exit(process_id: u32, timeout: Duration) -> Result<(), PortableError> {
    let started = std::time::Instant::now();
    while started.elapsed() < timeout {
        if !Path::new(&format!("/proc/{process_id}")).exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err(PortableError::failed(tr("O tempo acabou esperando o KeyTune fechar.")))
}

/// Cada passo que mexe no disco ou em outro processo. Os testes trocam alguns
/// deles para simular uma cópia que falha ou um arquivo preso.
pub trait Steps {
    fn wait_for_exit(&self, process_id: u32) -> Result<(), PortableError> {
        wait_for_process_exit(process_id, WAIT_TIMEOUT)
    }

    fn extract(&self, package: &Path, directory: &Path, executable_name: &str) -> Result<(), PortableError> {
        extract_archive(package, directory, executable_name)
    }

    /// Tira o original do caminho, para o backup.
    fn move_aside(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn remove_path(&self, path: &Path) -> io::Result<()> {
        remove_path(path)
    }

    fn remove_if_present(&self, path: &Path) -> io::Result<()> {
        if fs::symlink_metadata(path).is_ok() { self.remove_path(path) } else { Ok(()) }
    }

    fn copy_replacing(&self, source: &Path, destination: &Path) -> io::Result<()> {
        self.remove_if_present(destination)?;
        if let Some(folder) = destination.parent() {
            fs::create_dir_all(folder)?;
        }
        copy_tree(source, destination)
    }

    fn restore_entry(&self, backup: &Path, destination: &Path) -> io::Result<()> {
        self.remove_if_present(destination)?;
        fs::rename(backup, destination)
    }

    fn relaunch(&self, executable: &Path) -> Result<(), PortableError> {
        relaunch(executable)
    }
}

/// Os passos de verdade.
pub struct RealSteps;

impl Steps for RealSteps {}

pub struct ApplyOptions {
    /// O nome do programa que reabre no fim.
    pub restart_executable: String,
    /// O processo a esperar fechar antes de mexer na pasta.
    pub parent_pid: Option<u32>,
    pub relaunch: bool,
    pub copy_attempts: u32,
    pub retry_pause: Duration,
}

impl ApplyOptions {
    pub fn new(restart_executable: &str) -> Self {
        Self {
            restart_executable: restart_executable.to_owned(),
            parent_pid: None,
            relaunch: true,
            copy_attempts: COPY_ATTEMPTS,
            retry_pause: RETRY_PAUSE,
        }
    }
}

struct Replacement {
    destination: PathBuf,
    backup: PathBuf,
    had_original: bool,
}

struct UpdateLog {
    path: PathBuf,
}

impl UpdateLog {
    fn new(app_dir: &Path) -> Self {
        Self { path: app_dir.join(DATA_DIR_NAME).join(UPDATE_LOG_NAME) }
    }

    fn write(&self, message: &str) {
        let line = format!("[{}] {message}\n", clock::now().log_stamp());
        if let Some(folder) = self.path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

/// Anota uma linha no registro `data/portable-update.log`, ao lado do programa.
pub fn note(app_dir: &Path, message: &str) {
    UpdateLog::new(app_dir).write(message);
}

fn with_retries(attempts: u32, pause: Duration, mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let total = attempts.max(1);
    for attempt in 1..=total {
        match action() {
            Ok(()) => return Ok(()),
            Err(error) if attempt == total => return Err(error),
            Err(_) => {
                if !pause.is_zero() {
                    std::thread::sleep(pause);
                }
            }
        }
    }
    Ok(())
}

fn replace_entry(
    steps: &dyn Steps,
    source: &Path,
    replacement: &Replacement,
    options: &ApplyOptions,
) -> io::Result<()> {
    let retry =
        |action: &mut dyn FnMut() -> io::Result<()>| with_retries(options.copy_attempts, options.retry_pause, action);
    if replacement.had_original {
        retry(&mut || steps.move_aside(&replacement.destination, &replacement.backup))?;
    }
    retry(&mut || steps.copy_replacing(source, &replacement.destination))
}

/// Desfaz o que foi trocado, do último para o primeiro. Devolve o que não voltou.
fn rollback(steps: &dyn Steps, replacements: &[Replacement], log: &UpdateLog, options: &ApplyOptions) -> Vec<PathBuf> {
    let mut failed = Vec::new();
    for replacement in replacements.iter().rev() {
        let (destination, backup) = (&replacement.destination, &replacement.backup);
        let result = with_retries(options.copy_attempts, options.retry_pause, || {
            if replacement.had_original {
                // Sem backup, a primeira troca nem chegou a acontecer: o original está no lugar.
                if fs::symlink_metadata(backup).is_ok() {
                    return steps.restore_entry(backup, destination);
                }
                return Ok(());
            }
            steps.remove_if_present(destination)
        });
        if let Err(error) = result {
            log.write(&format!("Could not restore {}: {error}", destination.display()));
            failed.push(destination.clone());
        }
    }
    failed
}

fn unique_directory(parent: &Path, prefix: &str) -> io::Result<PathBuf> {
    Ok(tempfile::Builder::new().prefix(prefix).tempdir_in(parent)?.keep())
}

/// Extrai `package` e substitui os arquivos de `app_dir`.
///
/// Espera o processo `parent_pid` terminar antes de mexer na pasta. O registro fica
/// em `data/portable-update.log`. `status` recebe cada passo, para a janela mostrar.
pub fn apply_portable_update(
    app_dir: &Path,
    package: &Path,
    options: &ApplyOptions,
    steps: &dyn Steps,
    status: &mut dyn FnMut(&str, &str),
) -> Result<(), PortableError> {
    let app_path = crate::resolve(app_dir);
    let executable_name = keytune_core::paths::basename(&options.restart_executable).to_owned();
    let log = UpdateLog::new(&app_path);
    let mut report = |title: &str, detail: &str| {
        log.write(&if detail.is_empty() { title.to_owned() } else { format!("{title} {detail}") });
        status(title, detail);
    };

    if !app_path.is_dir() {
        return Err(PortableError::failed(tr("A pasta do KeyTune não foi encontrada.")));
    }
    report(&tr("Preparando a atualização portátil."), "");
    if let Some(process_id) = options.parent_pid.filter(|id| *id != 0) {
        report(&tr("Aguardando o KeyTune fechar."), "");
        steps.wait_for_exit(process_id)?;
    }

    let mut work = None;
    let mut backup_dir = None;
    let mut preserve_backup = false;
    let mut replacements: Vec<Replacement> = Vec::new();
    let mut executable = app_path.join(&executable_name);
    let outcome = (|| -> Result<(), PortableError> {
        let existing = existing_entries(&app_path).map_err(PortableError::io)?;
        if let Some(found) = existing.get(&executable_name.to_lowercase()) {
            executable = found.clone();
        }
        let package_path = crate::resolve(package);
        if !package_path.is_file() {
            return Err(PortableError::failed(tr("O pacote da atualização não foi encontrado.")));
        }
        let job = unique_directory(&std::env::temp_dir(), "keytune-updater-job-").map_err(PortableError::io)?;
        work = Some(job.clone());
        let extract_dir = job.join("extract");
        report(&tr("Preparando os arquivos novos."), "");
        steps.extract(&package_path, &extract_dir, &executable_name)?;

        let data_dir = existing.get(DATA_DIR_NAME).cloned().unwrap_or_else(|| app_path.join(DATA_DIR_NAME));
        fs::create_dir_all(&data_dir).map_err(PortableError::io)?;
        let prefix = format!("portable-update-backup-{}-", clock::now().folder_stamp());
        let backup = unique_directory(&data_dir, &prefix).map_err(PortableError::io)?;
        backup_dir = Some(backup.clone());
        report(&tr("Aplicando a atualização."), "");

        let mut entries: Vec<fs::DirEntry> =
            fs::read_dir(&extract_dir).map_err(PortableError::io)?.filter_map(Result::ok).collect();
        entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
        for entry in entries {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy().to_lowercase();
            let original = existing.get(&name);
            if name == MARKER_NAME && original.is_some() {
                report(&tr("Mantendo o portable.ini que já está na pasta."), "");
                continue;
            }
            let destination = original.cloned().unwrap_or_else(|| app_path.join(&file_name));
            if original.is_none() && fs::symlink_metadata(&destination).is_ok() {
                // O Windows pode resolver um apelido 8.3 para outra entrada da pasta.
                return Err(conflicting());
            }
            let backup_path = backup.join(destination.file_name().unwrap_or(&file_name));
            replacements.push(Replacement { destination, backup: backup_path, had_original: original.is_some() });
            let replacement = replacements.last().expect("acabou de entrar");
            replace_entry(steps, &entry.path(), replacement, options).map_err(PortableError::io)?;
        }
        if options.relaunch {
            steps.relaunch(&executable)?;
        }
        report(&tr("Atualização concluída."), &tr("O KeyTune será aberto em instantes."));
        Ok(())
    })();

    let result = match outcome {
        Ok(()) => Ok(()),
        Err(error) => Err(handle_failure(
            steps,
            &error,
            &replacements,
            backup_dir.as_deref(),
            &executable,
            options,
            &log,
            &mut report,
            &mut preserve_backup,
        )),
    };
    if let Some(backup) = backup_dir.filter(|_| !preserve_backup) {
        let _ = fs::remove_dir_all(backup);
    }
    if let Some(job) = work {
        let _ = fs::remove_dir_all(job);
    }
    result
}

fn existing_entries(app_path: &Path) -> io::Result<HashMap<String, PathBuf>> {
    let mut entries = HashMap::new();
    for entry in fs::read_dir(app_path)? {
        let entry = entry?;
        entries.insert(entry.file_name().to_string_lossy().to_lowercase(), entry.path());
    }
    Ok(entries)
}

/// Volta atrás o que já foi trocado e reabre o programa anterior. Devolve o erro
/// que a pessoa vai ler.
#[allow(clippy::too_many_arguments)]
fn handle_failure(
    steps: &dyn Steps,
    error: &PortableError,
    replacements: &[Replacement],
    backup_dir: Option<&Path>,
    executable: &Path,
    options: &ApplyOptions,
    log: &UpdateLog,
    report: &mut dyn FnMut(&str, &str),
    preserve_backup: &mut bool,
) -> PortableError {
    log.write(&format!("Portable update failed: {error:?}"));
    let mut message = match error {
        PortableError::Failed(message) => message.clone(),
        PortableError::Io(_) | PortableError::Cancelled => tr("Não foi possível aplicar a atualização portátil."),
    };
    let mut failed_paths = Vec::new();
    if !replacements.is_empty() {
        report(&tr("Não foi possível aplicar a atualização. Restaurando a versão anterior."), "");
        failed_paths = rollback(steps, replacements, log, options);
        if failed_paths.is_empty() {
            report(&tr("A versão anterior foi restaurada."), "");
            message = tr("Não foi possível aplicar a atualização portátil. A versão anterior foi restaurada.");
        } else {
            *preserve_backup = true;
            let path = backup_dir.map(|path| path.display().to_string()).unwrap_or_default();
            message = fill(
                &tr(
                    "Não foi possível restaurar todos os arquivos anteriores. Os arquivos de backup foram preservados em {path}.",
                ),
                &[("path", &path)],
            );
            log.write(&message);
        }
    }
    if options.relaunch {
        let reopened = if failed_paths.iter().any(|path| path == executable) {
            Err(PortableError::failed(tr("Não foi possível restaurar o executável anterior.")))
        } else {
            steps.relaunch(executable)
        };
        if let Err(restart_error) = reopened {
            let restart_message = tr("Não foi possível reabrir o KeyTune.");
            report(&restart_message, &restart_error.to_string());
            if !message.contains(&restart_message) {
                message.push_str("\n\n");
                message.push_str(&restart_message);
            }
        }
    }
    PortableError::Failed(message)
}

/// Sobras da versão em Python numa pasta que já virou Rust: a pasta `_internal` do
/// PyInstaller. Só sai quando traz o `base_library.zip` dele.
pub fn clean_python_leftovers(app_dir: &Path) -> bool {
    let internal = app_dir.join("_internal");
    internal.join("base_library.zip").is_file() && fs::remove_dir_all(internal).is_ok()
}

/// Quem de fato abre o atualizador. O de verdade cria o processo; os testes só anotam com que
/// argumentos e de qual pasta ele seria aberto.
pub trait UpdaterLauncher {
    fn launch(&self, updater: &Path, working_dir: &Path, args: &[std::ffi::OsString]) -> io::Result<()>;
}

/// Abre o atualizador como um processo à parte, sem janela de console.
pub struct SystemUpdaterLauncher;

impl UpdaterLauncher for SystemUpdaterLauncher {
    fn launch(&self, updater: &Path, working_dir: &Path, args: &[std::ffi::OsString]) -> io::Result<()> {
        let mut command = std::process::Command::new(updater);
        command.args(args).current_dir(working_dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        command.spawn().map(|_| ())
    }
}

/// Entrega o zip ao `KeyTuneUpdater`, fora da pasta que será trocada.
///
/// O atualizador está dentro da pasta do programa. Ele é copiado para uma pasta
/// temporária e iniciado de lá, senão a troca de arquivos o apaga enquanto ele ainda
/// está em execução. O instalador do Windows não entra neste caminho.
pub fn launch_portable_update(archive: &Path, storage: &Path, target_version: &str) -> Result<(), UpdateError> {
    let failed = |message: &str| UpdateError::failed(tr(message));
    if !install::can_self_update() {
        return Err(failed("A instalação automática só está disponível na versão do Windows empacotada."));
    }
    let Some(app_dir) = keytune_core::paths::portable_dir().filter(|folder| folder.is_dir()) else {
        return Err(failed("Não foi possível preparar a atualização portátil."));
    };
    let current_exe = std::env::current_exe().ok();
    let restart = current_exe.as_ref().and_then(|exe| exe.file_name()).map(|name| name.to_string_lossy().into_owned());
    launch_portable_update_with(
        &SystemUpdaterLauncher,
        &app_dir,
        &restart.unwrap_or_else(|| "KeyTune.exe".to_owned()),
        std::process::id(),
        archive,
        storage,
        target_version,
    )
}

/// O mesmo caminho de `launch_portable_update`, com o lançador à escolha (e sem a regra de só
/// atualizar a versão empacotada): confere a pasta, copia o atualizador e o zip para uma
/// pasta temporária, anota a atualização pendente e abre a cópia com os argumentos
/// `--parent-pid --app-dir --package --restart-executable`.
pub fn launch_portable_update_with(
    launcher: &dyn UpdaterLauncher,
    app_dir: &Path,
    restart_executable: &str,
    parent_pid: u32,
    archive: &Path,
    storage: &Path,
    target_version: &str,
) -> Result<(), UpdateError> {
    let failed = |message: &str| UpdateError::failed(tr(message));
    let updater = app_dir.join(UPDATER_NAME);
    if !updater.is_file() {
        return Err(failed("Não foi possível encontrar o atualizador da versão portátil."));
    }
    let archive = crate::resolve(archive);
    if !archive.is_file() {
        return Err(failed("Não foi possível encontrar o arquivo baixado."));
    }
    if !is_writable(app_dir) || !is_writable(&app_dir.join(DATA_DIR_NAME)) {
        return Err(failed(
            "Não foi possível gravar na pasta do KeyTune. A atualização portátil precisa de permissão de escrita nessa pasta.",
        ));
    }
    let prepare = || failed("Não foi possível preparar a atualização portátil.");
    let runner = tempfile::Builder::new().prefix("keytune-updater-runner-").tempdir().map_err(|_| prepare())?.keep();
    let runner_updater = runner.join(UPDATER_NAME);
    let runner_archive = runner.join(archive.file_name().unwrap_or_default());
    if fs::copy(&updater, &runner_updater).and_then(|_| fs::copy(&archive, &runner_archive)).is_err() {
        let _ = fs::remove_dir_all(&runner);
        return Err(prepare());
    }
    let args: Vec<std::ffi::OsString> = vec![
        "--parent-pid".into(),
        parent_pid.to_string().into(),
        "--app-dir".into(),
        app_dir.into(),
        "--package".into(),
        runner_archive.into(),
        "--restart-executable".into(),
        restart_executable.into(),
    ];
    pending::record(storage, target_version, keytune_core::constants::APP_VERSION);
    if launcher.launch(&runner_updater, &runner, &args).is_err() {
        pending::clear(storage);
        let _ = fs::remove_dir_all(&runner);
        return Err(prepare());
    }
    Ok(())
}

/// Se dá para criar um arquivo na pasta (criando a pasta, se faltar).
fn is_writable(folder: &Path) -> bool {
    fs::create_dir_all(folder).is_ok()
        && tempfile::Builder::new().prefix("keytune-update-probe-").tempfile_in(folder).is_ok()
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use zip::CompressionMethod;
    use zip::write::SimpleFileOptions;

    use super::*;

    struct Setup {
        _root: tempfile::TempDir,
        app: PathBuf,
        data: PathBuf,
        executable: PathBuf,
        package: PathBuf,
    }

    fn setup() -> Setup {
        let root = tempfile::tempdir().unwrap();
        // Como o `resolve` do programa: o nome longo, que é o que as mensagens mostram.
        let resolved = crate::resolve(root.path());
        let app = resolved.join("app");
        let data = app.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("settings.json"), b"user data").unwrap();
        let executable = app.join("KeyTune.exe");
        fs::write(&executable, b"old program").unwrap();
        let package = resolved.join("KeyTune-Portable.zip");
        Setup { app, data, executable, package, _root: root }
    }

    fn write_package(setup: &Setup, entries: &[(&str, &[u8])]) {
        let mut archive = zip::ZipWriter::new(File::create(&setup.package).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, contents) in entries {
            archive.start_file(*name, options).unwrap();
            archive.write_all(contents).unwrap();
        }
        archive.finish().unwrap();
    }

    fn options(relaunch: bool) -> ApplyOptions {
        ApplyOptions { relaunch, copy_attempts: 1, retry_pause: Duration::ZERO, ..ApplyOptions::new("KeyTune.exe") }
    }

    fn apply(setup: &Setup, options: &ApplyOptions, steps: &dyn Steps) -> Result<(), PortableError> {
        apply_portable_update(&setup.app, &setup.package, options, steps, &mut |_, _| {})
    }

    fn backups(setup: &Setup) -> Vec<PathBuf> {
        let entries = fs::read_dir(&setup.data).unwrap().filter_map(Result::ok);
        entries
            .map(|entry| entry.path())
            .filter(|path| path.file_name().unwrap().to_string_lossy().starts_with("portable-update-backup-"))
            .collect()
    }

    fn message(error: PortableError) -> String {
        error.to_string()
    }

    /// Os passos de verdade, com a reabertura anotada em vez de feita.
    #[derive(Default)]
    struct Recording {
        relaunched: RefCell<Vec<PathBuf>>,
        waited: Cell<u32>,
    }

    impl Steps for Recording {
        fn wait_for_exit(&self, _: u32) -> Result<(), PortableError> {
            self.waited.set(self.waited.get() + 1);
            Ok(())
        }

        fn relaunch(&self, executable: &Path) -> Result<(), PortableError> {
            self.relaunched.borrow_mut().push(executable.to_path_buf());
            Ok(())
        }
    }

    #[test]
    fn a_good_package_replaces_the_program_and_keeps_the_data() {
        let setup = setup();
        write_package(&setup, &[("KeyTune.exe", b"new program"), ("locale/en.mo", b"mo"), ("portable.ini", b"")]);
        fs::write(setup.app.join("portable.ini"), b"meu").unwrap();
        let steps = Recording::default();
        apply(&setup, &options(true), &steps).unwrap();
        assert_eq!(fs::read(&setup.executable).unwrap(), b"new program");
        assert_eq!(fs::read(setup.app.join("locale").join("en.mo")).unwrap(), b"mo");
        assert_eq!(fs::read(setup.app.join("portable.ini")).unwrap(), b"meu");
        assert_eq!(fs::read(setup.data.join("settings.json")).unwrap(), b"user data");
        assert_eq!(*steps.relaunched.borrow(), [crate::resolve(&setup.executable)]);
        assert!(backups(&setup).is_empty());
        let log = fs::read_to_string(setup.data.join(UPDATE_LOG_NAME)).unwrap();
        assert!(log.contains("Atualização concluída."));
    }

    #[test]
    fn a_wrapped_package_is_unwrapped() {
        let setup = setup();
        write_package(&setup, &[("KeyTune/KeyTune.exe", b"new"), ("KeyTune/docs/a.md", b"a"), ("__MACOSX/lixo", b"x")]);
        apply(&setup, &options(false), &Recording::default()).unwrap();
        assert_eq!(fs::read(&setup.executable).unwrap(), b"new");
        assert_eq!(fs::read(setup.app.join("docs").join("a.md")).unwrap(), b"a");
        assert!(!setup.app.join("KeyTune").exists());
        assert!(!setup.app.join("__MACOSX").exists());
    }

    struct PartialCopy {
        internal: PathBuf,
        relaunched: RefCell<Vec<PathBuf>>,
    }

    impl Steps for PartialCopy {
        fn copy_replacing(&self, source: &Path, destination: &Path) -> io::Result<()> {
            if destination == self.internal {
                fs::create_dir_all(destination)?;
                fs::write(destination.join("new.dll"), b"partial")?;
                return Err(io::Error::other("copy failed"));
            }
            fs::create_dir_all(destination.parent().unwrap())?;
            if destination.exists() {
                remove_path(destination)?;
            }
            copy_tree(source, destination)
        }

        fn remove_path(&self, path: &Path) -> io::Result<()> {
            if path == self.internal {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "partial DLL is locked"));
            }
            remove_path(path)
        }

        fn relaunch(&self, executable: &Path) -> Result<(), PortableError> {
            self.relaunched.borrow_mut().push(executable.to_path_buf());
            Ok(())
        }
    }

    #[test]
    fn incomplete_restore_keeps_backup_and_attempts_remaining_entries() {
        let setup = setup();
        let earlier = setup.app.join("00-earlier.txt");
        fs::write(&earlier, b"old").unwrap();
        let internal = setup.app.join("_internal");
        fs::create_dir(&internal).unwrap();
        fs::write(internal.join("old.dll"), b"original dll").unwrap();
        write_package(
            &setup,
            &[
                ("00-earlier.txt", b"new"),
                ("01-added.txt", b"added"),
                ("_internal/new.dll", b"new dll"),
                ("KeyTune.exe", b"new program"),
            ],
        );
        let steps = PartialCopy { internal: internal.clone(), relaunched: RefCell::default() };
        let error = apply(&setup, &options(true), &steps).unwrap_err();

        let backup = backups(&setup);
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(backup[0].join("_internal").join("old.dll")).unwrap(), b"original dll");
        assert_eq!(fs::read(&earlier).unwrap(), b"old");
        assert!(!setup.app.join("01-added.txt").exists());
        let log = fs::read_to_string(setup.data.join(UPDATE_LOG_NAME)).unwrap();
        assert!(log.contains("partial DLL is locked"));
        assert!(log.contains(&backup[0].display().to_string()));
        assert!(message(error).contains(&backup[0].display().to_string()));
        assert_eq!(steps.relaunched.borrow().len(), 1);
    }

    struct LockedMove;

    impl Steps for LockedMove {
        fn move_aside(&self, _: &Path, _: &Path) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "locked"))
        }
    }

    #[test]
    fn failed_initial_move_leaves_original_in_place() {
        let setup = setup();
        write_package(&setup, &[("KeyTune.exe", b"new")]);
        assert!(apply(&setup, &options(false), &LockedMove).is_err());
        assert_eq!(fs::read(&setup.executable).unwrap(), b"old program");
        assert!(backups(&setup).is_empty());
    }

    struct BrokenExecutableRestore {
        relaunched: Cell<u32>,
    }

    impl Steps for BrokenExecutableRestore {
        fn copy_replacing(&self, source: &Path, destination: &Path) -> io::Result<()> {
            if destination.file_name().is_some_and(|name| name == "zzz-added.txt") {
                return Err(io::Error::other("copy failed"));
            }
            self.remove_if_present(destination)?;
            copy_tree(source, destination)
        }

        fn restore_entry(&self, _: &Path, _: &Path) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "locked"))
        }

        fn relaunch(&self, _: &Path) -> Result<(), PortableError> {
            self.relaunched.set(self.relaunched.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn failed_executable_restore_keeps_old_binary_without_running_partial_update() {
        let setup = setup();
        write_package(&setup, &[("KeyTune.exe", b"new"), ("zzz-added.txt", b"added")]);
        let steps = BrokenExecutableRestore { relaunched: Cell::new(0) };
        let error = apply(&setup, &options(true), &steps).unwrap_err();
        let backup = backups(&setup);
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(backup[0].join("KeyTune.exe")).unwrap(), b"old program");
        assert!(message(error.clone()).contains(&backup[0].display().to_string()));
        assert!(message(error).contains("reabrir"));
        assert_eq!(steps.relaunched.get(), 0);
    }

    #[test]
    fn rejects_invalid_paths_and_collisions_before_touching_program_files() {
        let cases: [&[(&str, &[u8])]; 5] = [
            &[("Data/settings.json", b"replacement")],
            &[("PORTABLE.INI", b"one"), ("portable.ini", b"two")],
            &[("_Internal/one.dll", b"one"), ("_internal/two.dll", b"two")],
            &[("docs", b"one"), ("docs/readme.txt", b"two")],
            &[("data./settings.json", b"replacement")],
        ];
        for extra in cases {
            let setup = setup();
            let mut entries: Vec<(&str, &[u8])> = vec![("KeyTune.exe", b"new")];
            entries.extend_from_slice(extra);
            write_package(&setup, &entries);
            assert!(apply(&setup, &options(false), &Recording::default()).is_err(), "{extra:?}");
            assert_eq!(fs::read(&setup.executable).unwrap(), b"old program");
            assert_eq!(fs::read(setup.data.join("settings.json")).unwrap(), b"user data");
        }
    }

    #[test]
    fn rejects_a_wrapped_zip_containing_data() {
        let setup = setup();
        write_package(&setup, &[("KeyTune/KeyTune.exe", b"new"), ("KeyTune/DATA/settings.json", b"replace")]);
        let error = apply(&setup, &options(false), &Recording::default()).unwrap_err();
        assert!(message(error).contains("pasta de dados"));
    }

    #[test]
    fn reserved_windows_names_are_refused() {
        for name in ["CON", "con.txt", "nul ", "COM1", "lpt9.log", "a:b", "a?", "fim.", "COM\u{b9}", "NUL.tar.gz"] {
            assert!(is_reserved_name(name), "{name}");
        }
        for name in ["KeyTune.exe", "COM10", "COM0", "console", ".", "..", "a b", "conta.txt"] {
            // "." e ".." são recusados à parte, pela lista de partes.
            assert!(!is_reserved_name(name), "{name}");
        }
    }

    #[test]
    fn download_checks_the_crc_even_when_the_checksum_matches() {
        let setup = setup();
        write_package(&setup, &[("KeyTune.exe", b"payload-to-corrupt")]);
        let bytes = fs::read(&setup.package).unwrap();
        let text = b"payload-to-corrupt";
        let at = bytes.windows(text.len()).position(|window| window == text).unwrap();
        let mut broken = bytes.clone();
        broken[at + text.len() - 1] = b'T';
        fs::write(&setup.package, broken).unwrap();
        let error = validate_portable_archive(&setup.package, "KeyTune.exe", &|| Ok(())).unwrap_err();
        assert!(message(error).contains("corrompido"));
    }

    #[test]
    fn a_package_without_the_program_is_refused() {
        let setup = setup();
        write_package(&setup, &[("readme.txt", b"no executable")]);
        let error = validate_portable_archive(&setup.package, "KeyTune.exe", &|| Ok(())).unwrap_err();
        assert!(message(error).contains("não contém o programa"));
    }

    #[test]
    fn a_valid_package_passes_and_cancelling_is_reported_as_such() {
        let setup = setup();
        write_package(&setup, &[("KeyTune.exe", b"new")]);
        validate_portable_archive(&setup.package, "KeyTune.exe", &|| Ok(())).unwrap();
        let error =
            validate_portable_archive(&setup.package, "KeyTune.exe", &|| Err(PortableError::Cancelled)).unwrap_err();
        assert_eq!(error, PortableError::Cancelled);
    }

    struct DiskFull(Cell<u32>, Cell<u32>);

    impl Steps for DiskFull {
        fn wait_for_exit(&self, _: u32) -> Result<(), PortableError> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }

        fn extract(&self, _: &Path, _: &Path, _: &str) -> Result<(), PortableError> {
            assert_eq!(self.0.get(), 1, "deve esperar o KeyTune fechar antes");
            Err(PortableError::Io("disk full".to_owned()))
        }

        fn relaunch(&self, _: &Path) -> Result<(), PortableError> {
            self.1.set(self.1.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn extraction_failure_after_exit_relaunches_previous_version() {
        let setup = setup();
        write_package(&setup, &[("KeyTune.exe", b"new")]);
        let steps = DiskFull(Cell::new(0), Cell::new(0));
        let options = ApplyOptions { parent_pid: Some(12345), ..options(true) };
        assert!(apply(&setup, &options, &steps).is_err());
        assert_eq!(fs::read(&setup.executable).unwrap(), b"old program");
        assert_eq!(steps.1.get(), 1);
    }

    struct TimedOut(Cell<u32>);

    impl Steps for TimedOut {
        fn wait_for_exit(&self, _: u32) -> Result<(), PortableError> {
            Err(PortableError::failed("timeout"))
        }

        fn relaunch(&self, _: &Path) -> Result<(), PortableError> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn wait_timeout_leaves_the_running_instance_alone() {
        let setup = setup();
        write_package(&setup, &[("KeyTune.exe", b"new")]);
        let steps = TimedOut(Cell::new(0));
        let options = ApplyOptions { parent_pid: Some(12345), ..options(true) };
        assert!(apply(&setup, &options, &steps).is_err());
        assert_eq!(fs::read(&setup.executable).unwrap(), b"old program");
        assert_eq!(steps.0.get(), 0);
    }

    #[test]
    fn a_missing_package_is_reported_and_the_program_reopens() {
        let setup = setup();
        let steps = Recording::default();
        let error = apply(&setup, &options(true), &steps).unwrap_err();
        assert!(message(error).contains("não foi encontrado"));
        assert_eq!(steps.relaunched.borrow().len(), 1);
    }

    #[test]
    fn python_leftovers_go_only_with_the_pyinstaller_mark() {
        let setup = setup();
        let internal = setup.app.join("_internal");
        fs::create_dir(&internal).unwrap();
        fs::write(internal.join("a.dll"), b"x").unwrap();
        assert!(!clean_python_leftovers(&setup.app));
        assert!(internal.exists());
        fs::write(internal.join("base_library.zip"), b"x").unwrap();
        assert!(clean_python_leftovers(&setup.app));
        assert!(!internal.exists());
        assert!(!clean_python_leftovers(&setup.app));
    }
}
