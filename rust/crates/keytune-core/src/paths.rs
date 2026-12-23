//! Pastas do KeyTune e nomes de arquivo (`session.py` e `portable.py`).

use std::env;
use std::path::{Component, Path, PathBuf};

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

/// A pasta do programa quando ele roda no modo portátil.
pub fn portable_dir() -> Option<PathBuf> {
    if let Some(raw) = env::var_os(PORTABLE_ENV) {
        let path = PathBuf::from(raw);
        if path.is_dir() {
            return Some(path);
        }
    }
    let folder = env::current_exe().ok()?.parent()?.to_path_buf();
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
pub fn storage_dir() -> PathBuf {
    match portable_dir() {
        Some(folder) => folder.join(PORTABLE_DATA_DIR),
        None => storage_dir_in(&storage_base()),
    }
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
    fn legacy_folder_is_used_only_when_alone() {
        let base = tempfile::tempdir().unwrap();
        std::fs::create_dir(base.path().join(LEGACY_STORAGE_DIR)).unwrap();
        assert!(storage_dir_in(base.path()).ends_with(LEGACY_STORAGE_DIR));
        std::fs::create_dir(base.path().join(STORAGE_DIR)).unwrap();
        assert!(storage_dir_in(base.path()).ends_with(STORAGE_DIR));
    }
}
