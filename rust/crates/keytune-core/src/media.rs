//! Arquivos de mídia: tipos, pastas e playlists M3U.
//!
//! Porte de `library/media_scan.py` e `library/playlist_io.py`. Tudo aqui lê o
//! disco: é para rodar fora da thread da tela.

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use crate::constants::{AUDIO_EXTENSIONS, VIDEO_EXTENSIONS};
use crate::paths::{basename, display_name, expand_vars, file_stem};

const REMOTE_PREFIXES: [&str; 7] = ["http://", "https://", "rtsp://", "rtmp://", "mms://", "ftp://", "file://"];

pub fn is_remote(path: &str) -> bool {
    let path = path.trim().to_lowercase();
    REMOTE_PREFIXES.iter().any(|prefix| path.starts_with(prefix))
}

fn extension(path: &str) -> String {
    let name = basename(path);
    name[file_stem(name).len()..].trim_start_matches('.').to_lowercase()
}

pub fn is_audio(path: &str) -> bool {
    AUDIO_EXTENSIONS.contains(&extension(path).as_str())
}

pub fn is_media(path: &str) -> bool {
    is_audio(path) || VIDEO_EXTENSIONS.contains(&extension(path).as_str())
}

pub fn is_playlist(path: &str) -> bool {
    let path = if is_remote(path) { path.split(['?', '#']).next().unwrap_or(path) } else { path };
    ["m3u", "m3u8"].contains(&extension(path.trim()).as_str())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Name,
    Modified,
    Created,
    Type,
    Size,
}

impl Sort {
    pub fn from_id(id: &str) -> Self {
        match id {
            "modified" => Self::Modified,
            "created" => Self::Created,
            "type" => Self::Type,
            "size" => Self::Size,
            _ => Self::Name,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Modified => "modified",
            Self::Created => "created",
            Self::Type => "type",
            Self::Size => "size",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
    pub modified: SystemTime,
    pub created: SystemTime,
}

/// As pastas e as mídias de uma pasta, pastas primeiro.
pub fn list_folder(folder: &Path, sort: Sort, descending: bool) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(folder)? {
        // Um item ilegível não esconde os outros.
        let Ok(item) = item else { continue };
        let Ok(metadata) = item.metadata() else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if metadata.is_dir() || (metadata.is_file() && is_media(&name)) {
            let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            entries.push(Entry {
                path: item.path(),
                name,
                is_folder: metadata.is_dir(),
                size: if metadata.is_file() { metadata.len() } else { 0 },
                modified,
                created: metadata.created().unwrap_or(modified),
            });
        }
    }
    sort_entries(&mut entries, sort, descending);
    Ok(entries)
}

pub fn sort_entries(entries: &mut Vec<Entry>, sort: Sort, descending: bool) {
    let mut keyed: Vec<(String, Entry)> =
        std::mem::take(entries).into_iter().map(|entry| (entry.name.to_lowercase(), entry)).collect();
    keyed.sort_by(|(left_name, left), (right_name, right)| {
        let by_field = match sort {
            Sort::Name => Ordering::Equal,
            Sort::Modified => left.modified.cmp(&right.modified),
            Sort::Created => left.created.cmp(&right.created),
            Sort::Type if left.is_folder => Ordering::Equal,
            Sort::Type => extension(&left.name).cmp(&extension(&right.name)),
            Sort::Size => left.size.cmp(&right.size),
        };
        let order = by_field.then_with(|| left_name.cmp(right_name));
        right.is_folder.cmp(&left.is_folder).then(if descending { order.reverse() } else { order })
    });
    entries.extend(keyed.into_iter().map(|(_, entry)| entry));
}

/// Todas as mídias de uma pasta e das pastas dentro dela, em ordem de nome.
pub fn collect_media(folder: &Path) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    let entries = list_folder(folder, Sort::Name, false)?;
    for entry in entries.iter().filter(|entry| !entry.is_folder) {
        found.push(entry.path.to_string_lossy().into_owned());
    }
    for entry in entries.iter().filter(|entry| entry.is_folder) {
        // Atalhos de pasta podem apontar para cima e nunca acabar.
        let is_link = fs::symlink_metadata(&entry.path).is_ok_and(|metadata| metadata.is_symlink());
        if !is_link {
            // Uma subpasta sem permissão não impede as demais.
            found.extend(collect_media(&entry.path).unwrap_or_default());
        }
    }
    Ok(found)
}

/// Uma playlist lida: cada item com o nome gravado nela, se houver.
#[derive(Debug, Default, PartialEq)]
pub struct M3u {
    pub items: Vec<(String, Option<String>)>,
    /// A linha com o AutoDJ da playlist, como estava no arquivo.
    pub autodj: Option<String>,
}

/// Tira `.` e `..` sem consultar o disco (`os.path.normpath`).
fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if matches!(result.components().next_back(), Some(Component::Normal(_))) => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

/// O texto de uma playlist: UTF-8, com ou sem BOM, ou Windows-1252.
pub fn decode(data: &[u8]) -> String {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    match std::str::from_utf8(data) {
        Ok(text) => text.to_owned(),
        // Playlists antigas do Windows vêm em Windows-1252.
        Err(_) => data.iter().map(|byte| windows_1252(*byte)).collect(),
    }
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// O título de uma linha `#EXTINF:`: vem depois da primeira vírgula fora de aspas.
fn extinf_title(line: &str) -> Option<String> {
    let mut quoted = false;
    let comma = line.char_indices().find(|(_, character)| {
        quoted ^= *character == '"';
        *character == ',' && !quoted
    });
    let title = line[comma?.0 + 1..].trim();
    (!title.is_empty()).then(|| title.to_owned())
}

pub fn read_m3u(path: &Path) -> io::Result<M3u> {
    let text = decode(&fs::read(path)?);
    let folder = path.parent().unwrap_or(Path::new(""));
    Ok(parse_m3u(&text, |entry| resolve_entry(folder, entry, expand_vars)))
}

/// O que uma linha da playlist é: um endereço, como está, ou um arquivo que existe. Uma linha
/// com `%VARIAVEL%` passa por `expand` antes, como o `os.path.expandvars` do Python; o que é
/// relativo conta a partir da pasta da playlist.
fn resolve_entry(folder: &Path, entry: &str, expand: impl Fn(&str) -> String) -> Option<String> {
    if is_remote(entry) {
        return Some(entry.to_owned());
    }
    let full = normalize(&folder.join(expand(entry)));
    full.exists().then(|| full.to_string_lossy().into_owned())
}

pub fn parse_m3u(text: &str, resolve: impl Fn(&str) -> Option<String>) -> M3u {
    let mut playlist = M3u::default();
    let mut title = None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with('#') {
            let upper = line.to_ascii_uppercase();
            if upper.starts_with("#EXTINF:") {
                title = extinf_title(line);
            } else if upper.starts_with("#KEYTUNE-AUTODJ:") {
                playlist.autodj = Some(line.to_owned());
            }
            continue;
        }
        let title = title.take();
        if let Some(item) = resolve(line) {
            playlist.items.push((item, title));
        }
    }
    playlist
}

/// O caminho de `target` visto de `base`; o próprio quando estão em unidades diferentes.
fn relative(target: &Path, base: &Path) -> PathBuf {
    let (target_parts, base_parts): (Vec<_>, Vec<_>) = (target.components().collect(), base.components().collect());
    let same = |left: &Component, right: &Component| {
        left == right
            || cfg!(windows)
                && left.as_os_str().to_string_lossy().to_lowercase()
                    == right.as_os_str().to_string_lossy().to_lowercase()
    };
    let shared = target_parts.iter().zip(&base_parts).take_while(|(left, right)| same(left, right)).count();
    if shared == 0 {
        return target.to_owned();
    }
    let up = base_parts[shared..].iter().map(|_| Component::ParentDir);
    up.chain(target_parts[shared..].iter().copied()).collect()
}

/// Grava uma playlist com caminhos relativos, igual ao KeyTune em Python e no Android.
pub fn write_m3u<'a>(
    path: &Path,
    items: impl IntoIterator<Item = (&'a str, &'a str)>,
    autodj: Option<&str>,
) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut text = String::from("#EXTM3U\n");
    if let Some(line) = autodj {
        text.push_str(line);
        text.push('\n');
    }
    for (item, label) in items {
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        if !label.is_empty() && label != display_name(item) {
            text.push_str(&format!("#EXTINF:-1,{label}\n"));
        }
        if is_remote(item) {
            text.push_str(item);
        } else {
            let entry = relative(&normalize(Path::new(item)), folder);
            let entry = entry.to_string_lossy();
            // Uma linha que começa com "#" seria lida como comentário.
            if entry.starts_with('#') {
                text.push_str(if cfg!(windows) { ".\\" } else { "./" });
            }
            text.push_str(&entry);
        }
        text.push('\n');
    }
    // O Python grava em modo texto: no Windows cada linha termina com \r\n.
    fs::write(path, if cfg!(windows) { text.replace('\n', "\r\n") } else { text })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use crate::paths::expand_vars_with;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn kinds() {
        assert!(is_media("A.MP3") && is_media("/x/b.mkv") && !is_media("mp3") && !is_media(".mp3"));
        assert!(is_playlist("https://x/y.m3u8?z=1.mp3") && is_playlist("C.M3U") && !is_playlist("a.mp3"));
    }

    #[test]
    fn folders_come_first_in_both_directions() {
        let base = tempfile::tempdir().unwrap();
        for name in ["b.mp3", "A.mp3", "c.txt", "z/1.mp3", "y/2.mp3", "y/x/3.mp3"] {
            touch(&base.path().join(name));
        }
        let names = |descending| -> Vec<String> {
            let entries = list_folder(base.path(), Sort::Name, descending).unwrap();
            entries.into_iter().map(|entry| entry.name).collect()
        };
        assert_eq!(names(false), ["y", "z", "A.mp3", "b.mp3"]);
        assert_eq!(names(true), ["z", "y", "b.mp3", "A.mp3"]);
        let all = collect_media(base.path()).unwrap();
        let all: Vec<&str> = all.iter().map(|path| basename(path)).collect();
        assert_eq!(all, ["A.mp3", "b.mp3", "2.mp3", "3.mp3", "1.mp3"]);
    }

    #[test]
    fn playlist_round_trip_uses_relative_paths() {
        let base = tempfile::tempdir().unwrap();
        let base = base.path().canonicalize().unwrap();
        let (one, two) = (base.join("músicas/1.mp3"), base.join("2.mp3"));
        touch(&one);
        touch(&two);
        let file = base.join("listas/minha.m3u8");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let (one, two) = (one.to_string_lossy().into_owned(), two.to_string_lossy().into_owned());
        let items = [(one.as_str(), "Um,  dois"), (two.as_str(), "2.mp3"), ("https://x/y", "Rádio")];
        write_m3u(&file, items, Some("#KEYTUNE-AUTODJ:enabled=on")).unwrap();
        let text = fs::read_to_string(&file).unwrap().replace("\r\n", "\n").replace('\\', "/");
        assert_eq!(
            text,
            "#EXTM3U\n#KEYTUNE-AUTODJ:enabled=on\n#EXTINF:-1,Um, dois\n../músicas/1.mp3\n../2.mp3\n#EXTINF:-1,Rádio\nhttps://x/y\n"
        );
        let read = read_m3u(&file).unwrap();
        assert_eq!(
            read.items,
            [(one, Some("Um, dois".into())), (two, None), ("https://x/y".into(), Some("Rádio".into()))]
        );
    }

    #[test]
    fn playlist_keeps_odd_names_and_streams() {
        let base = tempfile::tempdir().unwrap();
        let base = base.path().canonicalize().unwrap();
        let song = base.join("#41.mp3");
        touch(&song);
        let song = song.to_string_lossy().into_owned();
        let file = base.join("minha.m3u8");
        write_m3u(&file, [(song.as_str(), ""), ("rtmp://servidor/radio", "")], None).unwrap();
        let items: Vec<String> = read_m3u(&file).unwrap().items.into_iter().map(|(item, _)| item).collect();
        assert_eq!(items, [song, "rtmp://servidor/radio".to_owned()]);
    }

    #[test]
    fn old_windows_playlist() {
        let playlist =
            parse_m3u(&decode(b"#EXTINF:3 tvg=\"a,b\",Can\xe7\xe3o\r\nx.mp3\r\n"), |entry| Some(entry.into()));
        assert_eq!(playlist.items, [("x.mp3".to_owned(), Some("Canção".to_owned()))]);
    }

    #[cfg(windows)]
    #[test]
    fn environment_variables_in_a_playlist_line_are_expanded() {
        let base = tempfile::tempdir().unwrap();
        let base = base.path().canonicalize().unwrap();
        touch(&base.join("sons/um.mp3"));
        touch(&base.join("lista/dois.mp3"));
        let folder = base.join("lista");
        let sons = base.join("sons").to_string_lossy().into_owned();
        let expand =
            |text: &str| expand_vars_with(text, |name| name.eq_ignore_ascii_case("KT_SONS").then(|| sons.clone()));
        let found = |entry: &str| resolve_entry(&folder, entry, expand);
        let place = |path: PathBuf| path.to_string_lossy().into_owned();
        assert_eq!(found("%KT_SONS%\\um.mp3"), Some(place(base.join("sons/um.mp3"))));
        assert_eq!(found("$KT_SONS\\um.mp3"), Some(place(base.join("sons/um.mp3"))));
        // Uma variável que não existe fica no nome, e o arquivo não é achado.
        assert_eq!(found("%KT_NADA%\\um.mp3"), None);
        // O que é relativo continua valendo a partir da pasta da playlist, e os endereços não mudam.
        assert_eq!(found("dois.mp3"), Some(place(base.join("lista/dois.mp3"))));
        assert_eq!(found("https://x/%KT_SONS%.mp3").as_deref(), Some("https://x/%KT_SONS%.mp3"));
    }
}
