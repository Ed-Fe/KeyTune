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

/// Se os dois caminhos são a mesma mídia (`_media_paths_match`): um endereço só muda se as letras
/// mudarem além da caixa; um arquivo, pela chave de [`file_key`]. Vazio só combina com vazio.
pub fn same_media(first: &str, second: &str) -> bool {
    let key = |path: &str| {
        let path = path.trim();
        if path.is_empty() {
            String::new()
        } else if path.contains("://") {
            path.to_lowercase()
        } else {
            file_key(path)
        }
    };
    key(first) == key(second)
}

/// `os.path.expandvars` do Windows (`ntpath.expandvars`): troca `%NOME%`, `$NOME` e `${NOME}` pelo valor da
/// variável de ambiente. Uma variável que não existe fica como está, e nada muda entre aspas simples.
pub fn expand_vars(text: &str) -> String {
    expand_vars_with(text, |name| {
        // O Windows não aceita nome vazio nem com "=", e o `var` não gosta deles.
        if name.is_empty() || name.contains(['=', '\0']) { None } else { env::var(name).ok() }
    })
}

/// [`expand_vars`] com a busca da variável nas mãos de quem chama.
pub fn expand_vars_with(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    if !text.contains(['$', '%']) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        let next = chars.get(index + 1).copied();
        match character {
            '\'' => match chars[index + 1..].iter().position(|other| *other == '\'') {
                Some(offset) => {
                    result.extend(&chars[index..=index + 1 + offset]);
                    index += 1 + offset;
                }
                None => {
                    result.extend(&chars[index..]);
                    index = chars.len() - 1;
                }
            },
            '%' if next == Some('%') => {
                result.push('%');
                index += 1;
            }
            '%' => match chars[index + 1..].iter().position(|other| *other == '%') {
                Some(offset) => {
                    let name: String = chars[index + 1..index + 1 + offset].iter().collect();
                    result.push_str(&lookup(&name).unwrap_or_else(|| format!("%{name}%")));
                    index += 1 + offset;
                }
                None => {
                    result.extend(&chars[index..]);
                    index = chars.len() - 1;
                }
            },
            '$' if next == Some('$') => {
                result.push('$');
                index += 1;
            }
            '$' if next == Some('{') => match chars[index + 2..].iter().position(|other| *other == '}') {
                Some(offset) => {
                    let name: String = chars[index + 2..index + 2 + offset].iter().collect();
                    result.push_str(&lookup(&name).unwrap_or_else(|| format!("${{{name}}}")));
                    index += 2 + offset;
                }
                None => {
                    result.extend(&chars[index..]);
                    index = chars.len() - 1;
                }
            },
            '$' => {
                let mut name = String::new();
                index += 1;
                while let Some(letter) =
                    chars.get(index).filter(|c| c.is_ascii_alphanumeric() || **c == '_' || **c == '-')
                {
                    name.push(*letter);
                    index += 1;
                }
                result.push_str(&lookup(&name).unwrap_or_else(|| format!("${name}")));
                // O que parou o nome ainda precisa ser lido.
                if index < chars.len() {
                    index -= 1;
                }
            }
            other => result.push(other),
        }
        index += 1;
    }
    result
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

    /// Os resultados vêm de `ntpath.expandvars` (Python 3.13) com este ambiente.
    #[test]
    fn variables_are_expanded_like_python_does_on_windows() {
        let lookup = |name: &str| {
            let name = name.to_uppercase();
            [("MUSICA", "D:\\Sons"), ("A-B", "x"), ("NOME", "Álbum"), ("VAZIA", "")]
                .into_iter()
                .find_map(|(key, value)| (key == name).then(|| value.to_owned()))
        };
        for (text, expected) in [
            ("%MUSICA%\\a.mp3", "D:\\Sons\\a.mp3"),
            ("%musica%\\a.mp3", "D:\\Sons\\a.mp3"),
            ("%DESCONHECIDA%\\a.mp3", "%DESCONHECIDA%\\a.mp3"),
            ("100%%\\a.mp3", "100%\\a.mp3"),
            ("50% de %MUSICA%", "50% de %MUSICA%"),
            ("%MUSICA\\a.mp3", "%MUSICA\\a.mp3"),
            ("$MUSICA\\a.mp3", "D:\\Sons\\a.mp3"),
            ("${MUSICA}\\a.mp3", "D:\\Sons\\a.mp3"),
            ("${MUSICA\\a.mp3", "${MUSICA\\a.mp3"),
            ("$DESCONHECIDA\\a.mp3", "$DESCONHECIDA\\a.mp3"),
            ("$$MUSICA", "$MUSICA"),
            ("$", "$"),
            ("a$", "a$"),
            ("%", "%"),
            ("'%MUSICA%'\\a", "'%MUSICA%'\\a"),
            ("'%MUSICA%", "'%MUSICA%"),
            ("x'y%MUSICA%'z%MUSICA%", "x'y%MUSICA%'zD:\\Sons"),
            ("%A-B%", "x"),
            ("$A-B\\z", "x\\z"),
            ("%NOME%\\b", "Álbum\\b"),
            ("%VAZIA%\\b", "\\b"),
            ("%%MUSICA%%", "%MUSICA%"),
            ("sem variavel.mp3", "sem variavel.mp3"),
            ("${DESC}", "${DESC}"),
            ("%MUSICA%%NOME%", "D:\\SonsÁlbum"),
            ("$NOME.mp3", "Álbum.mp3"),
            ("$NOME-x", "$NOME-x"),
            ("%MUSICA%\\%NOME%\\f.mp3", "D:\\Sons\\Álbum\\f.mp3"),
        ] {
            assert_eq!(expand_vars_with(text, lookup), expected, "{text}");
        }
    }

    #[test]
    fn a_real_variable_is_found_and_odd_names_are_safe() {
        assert_eq!(expand_vars("%=%"), "%=%");
        assert_eq!(expand_vars("${}"), "${}");
        assert_eq!(expand_vars("$"), "$");
        let (name, _) = env::vars()
            .find(|(name, value)| {
                !name.is_empty()
                    && !name.contains('=')
                    && !value.is_empty()
                    && name.is_ascii()
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
            .unwrap();
        assert_eq!(expand_vars(&format!("%{name}%")), env::var(&name).unwrap());
    }

    #[test]
    fn the_same_media_may_be_written_in_other_ways() {
        assert!(same_media("https://Youtu.be/ABC", "  https://youtu.be/abc "));
        assert!(!same_media("https://youtu.be/abc", "https://youtu.be/abd"));
        assert!(same_media("", "  "));
        assert!(!same_media("", "a.mp3"));
        assert!(same_media("pasta/./a.mp3", "pasta/a.mp3"));
        assert!(same_media("pasta/x/../a.mp3", "pasta/a.mp3"));
        assert!(!same_media("pasta/a.mp3", "pasta/b.mp3"));
        #[cfg(windows)]
        assert!(same_media(r"C:\Musica\A.MP3", "c:/musica/a.mp3"));
    }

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
