//! Pastas do KeyTune e nomes de arquivo (`session.py` e `portable.py`).

use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

const STORAGE_DIR: &str = "KeyTune";
/// Nome da pasta nas primeiras versões, que usavam o VLC.
const LEGACY_STORAGE_DIR: &str = "KeyTuneVLC";
const PORTABLE_MARKER: &str = "portable.ini";
const PORTABLE_DATA_DIR: &str = "data";
const PORTABLE_ENV: &str = "KEYTUNE_PORTABLE_DIR";

/// `os.path.basename` da plataforma. No Windows as duas barras separam.
pub fn basename(path: &str) -> &str {
    let is_separator = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    let rest = if cfg!(windows) && path.as_bytes().get(1) == Some(&b':') && path.is_char_boundary(2) {
        &path[2..]
    } else {
        path
    };
    rest.rsplit(is_separator).next().unwrap_or(rest)
}

/// O nome mostrado para um caminho: o do arquivo, ou o texto inteiro.
pub fn display_name(path: &str) -> &str {
    let name = basename(path);
    if name.is_empty() { path } else { name }
}

/// `os.path.splitext(name)[0]`: pontos no começo do nome não são extensão.
pub fn file_stem(name: &str) -> &str {
    let body = name.trim_start_matches('.');
    match body.rfind('.') {
        Some(position) => &name[..name.len() - body.len() + position],
        None => name,
    }
}

/// O caminho completo, sem `.` nem `..` e sem consultar o disco (`os.path.abspath`).
pub fn absolute(path: &str) -> PathBuf {
    let full = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    let mut result = PathBuf::new();
    for component in full.components() {
        match component {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => {}
            other => result.push(other),
        }
    }
    result
}

/// A chave que identifica um arquivo: no Windows, maiúsculas e barras não contam.
pub fn file_key(path: &str) -> String {
    let full = absolute(path).to_string_lossy().into_owned();
    if cfg!(windows) { full.replace('/', "\\").to_lowercase() } else { full }
}

/// A pasta onde está o programa em execução.
pub fn program_dir() -> Option<PathBuf> {
    Some(env::current_exe().ok()?.parent()?.to_path_buf())
}

/// As pastas da variável PATH. Uma pasta relativa fica de fora: ela seria a pasta atual,
/// que pode ser qualquer uma.
pub fn path_folders() -> Vec<PathBuf> {
    let folders = env::var_os("PATH").map(|path| env::split_paths(&path).collect::<Vec<_>>()).unwrap_or_default();
    folders.into_iter().filter(|folder| folder.is_absolute()).collect()
}

/// A pasta do programa quando ele roda no modo portátil.
pub fn portable_dir() -> Option<PathBuf> {
    if let Some(raw) = env::var_os(PORTABLE_ENV) {
        let path = PathBuf::from(raw);
        if path.is_dir() {
            return Some(path);
        }
    }
    let folder = program_dir()?;
    folder.join(PORTABLE_MARKER).is_file().then_some(folder)
}

fn storage_base() -> PathBuf {
    let home = || env::home_dir().unwrap_or_else(|| PathBuf::from("."));
    if cfg!(windows) {
        env::var_os("APPDATA").map_or_else(home, PathBuf::from)
    } else {
        env::var_os("XDG_CONFIG_HOME").map_or_else(|| home().join(".config"), PathBuf::from)
    }
}

/// A pasta de dados do instalado, na pasta `base`.
fn storage_dir_in(base: &Path) -> PathBuf {
    let current = base.join(STORAGE_DIR);
    let legacy = base.join(LEGACY_STORAGE_DIR);
    if !current.exists() && legacy.is_dir() { legacy } else { current }
}

/// Onde ficam configurações, sessão e biblioteca: os mesmos arquivos do Python.
///
/// Na cópia portátil é a pasta `data`; se ela não aceita gravação (um pen drive protegido,
/// uma pasta de programas), os dados ficam no computador, como no Python.
pub fn storage_dir() -> PathBuf {
    match portable_dir() {
        Some(folder) if portable_storage_warning().is_none() => folder.join(PORTABLE_DATA_DIR),
        Some(_) => storage_base().join(STORAGE_DIR),
        None => storage_dir_in(&storage_base()),
    }
}

/// O motivo de a pasta não aceitar gravação, se não aceitar: cria a pasta e grava um arquivo de prova.
fn write_error(data_dir: &Path) -> Option<String> {
    let probe = data_dir.join(format!("keytune-probe-{}", std::process::id()));
    let result = fs::create_dir_all(data_dir).and_then(|()| fs::write(&probe, [0u8]));
    let _ = fs::remove_file(&probe);
    result.err().map(|error| error.to_string())
}

/// A pasta de dados portátil e o erro, quando a cópia portátil não pode gravar nela.
///
/// A resposta vale pelo processo inteiro: o lugar dos dados não muda no meio do uso.
pub fn portable_storage_warning() -> Option<(PathBuf, String)> {
    static ERROR: OnceLock<Option<String>> = OnceLock::new();
    let data_dir = portable_dir()?.join(PORTABLE_DATA_DIR);
    let error = ERROR.get_or_init(|| write_error(&data_dir)).clone()?;
    Some((data_dir, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(display_name("/a/b.mp3"), "b.mp3");
        assert_eq!(display_name("/a/"), "/a/");
        assert_eq!(file_stem("a.b.mp3"), "a.b");
        assert_eq!(file_stem(".oculto"), ".oculto");
        assert_eq!(file_stem("..x.mp3"), "..x");
    }

    #[test]
    fn the_program_folder_holds_the_executable() {
        let folder = program_dir().expect("pasta do programa");
        assert!(env::current_exe().unwrap().starts_with(&folder));
        assert!(path_folders().iter().all(|folder| folder.is_absolute()));
    }

    #[test]
    fn legacy_folder_is_used_only_when_alone() {
        let base = tempfile::tempdir().unwrap();
        std::fs::create_dir(base.path().join(LEGACY_STORAGE_DIR)).unwrap();
        assert!(storage_dir_in(base.path()).ends_with(LEGACY_STORAGE_DIR));
        std::fs::create_dir(base.path().join(STORAGE_DIR)).unwrap();
        assert!(storage_dir_in(base.path()).ends_with(STORAGE_DIR));
    }

    #[test]
    fn a_writable_folder_is_created_and_left_clean() {
        let base = tempfile::tempdir().unwrap();
        let data = base.path().join("data");
        assert_eq!(write_error(&data), None);
        assert!(data.is_dir());
        assert_eq!(std::fs::read_dir(&data).unwrap().count(), 0);
    }

    #[test]
    fn a_folder_that_cannot_be_written_gives_the_reason() {
        let base = tempfile::tempdir().unwrap();
        // "data" existe, mas é um arquivo: nem criar a pasta nem gravar dentro dela funciona.
        let blocked = base.path().join("data");
        std::fs::write(&blocked, "arquivo").unwrap();
        assert!(write_error(&blocked).is_some_and(|error| !error.is_empty()));
        assert_eq!(std::fs::read_to_string(&blocked).unwrap(), "arquivo");
    }
}
