//! Playlists `.m3u`/`.m3u8` que estão num endereço, não num arquivo: colar o link de uma
//! abre os itens dela, com os caminhos relativos lidos a partir do endereço
//! (`load_playlist_document` e `playlist_display_name` do Python).

use keytune_core::media::{M3u, decode, is_remote, parse_m3u};
use keytune_core::tr;
use keytune_net::http;

/// Uma playlist maior do que isto não é uma playlist.
const MAX_BYTES: u64 = 5 * 1024 * 1024;
const ACCEPT: &str = "audio/x-mpegurl, application/vnd.apple.mpegurl, text/plain, */*";

/// Lê a playlist do endereço (`http`, `https`, `ftp` ou `file`).
pub fn read(source: &str) -> Result<M3u, String> {
    let bytes = if source.to_lowercase().starts_with("file://") {
        std::fs::read(file_path(source)).map_err(|error| error.to_string())
    } else {
        http::get_bytes(source, ACCEPT, MAX_BYTES).map_err(|error| error.to_string())
    };
    let bytes = bytes.map_err(|error| tr!("Não foi possível abrir a playlist remota: {error}.", error = error))?;
    Ok(parse_m3u(&decode(&bytes), |entry| Some(if is_remote(entry) { entry.to_owned() } else { join(source, entry) })))
}

/// O nome da playlist: o do arquivo no endereço, sem a extensão, ou o do servidor.
pub fn display_name(source: &str) -> String {
    let source = source.trim();
    let (_, rest) = source.split_once("://").unwrap_or(("", source));
    let (server, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let name = percent_decode(path.trim_end_matches('/').rsplit('/').next().unwrap_or_default());
    let stem = keytune_core::paths::file_stem(&name);
    if !stem.is_empty() {
        return stem.to_owned();
    }
    if server.is_empty() { "Playlist".to_owned() } else { server.to_owned() }
}

/// O endereço de `entry` visto de `base`, como `urllib.parse.urljoin`.
fn join(base: &str, entry: &str) -> String {
    let entry = entry.trim();
    let Some((scheme, rest)) = base.split_once("://") else { return entry.to_owned() };
    let has_scheme = entry.split_once("://").is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme.chars().all(|character| character.is_ascii_alphanumeric() || "+-.".contains(character))
    });
    if has_scheme {
        return entry.to_owned();
    }
    if entry.starts_with("//") {
        return format!("{scheme}:{entry}");
    }
    let (server, path) = rest.split_once('/').map_or((rest, ""), |(server, path)| (server, path));
    let without_fragment = base.split('#').next().unwrap_or(base);
    let origin = format!("{scheme}://{server}");
    if let Some(query) = entry.strip_prefix('?') {
        return format!("{}?{query}", without_fragment.split('?').next().unwrap_or(without_fragment));
    }
    if entry.starts_with('#') {
        return format!("{without_fragment}{entry}");
    }
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let merged = if entry.starts_with('/') {
        entry.to_owned()
    } else {
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        format!("/{folder}/{entry}")
    };
    format!("{origin}{}", remove_dot_segments(&merged))
}

/// "/a/b/../c/./d" vira "/a/c/d"; a consulta e o fragmento ficam como estão.
fn remove_dot_segments(path: &str) -> String {
    let (path, tail) = path.find(['?', '#']).map_or((path, ""), |at| path.split_at(at));
    let mut kept: Vec<&str> = Vec::new();
    let segments: Vec<&str> = path.split('/').collect();
    for (index, segment) in segments.iter().enumerate() {
        match *segment {
            "." => {}
            ".." => {
                if kept.len() > 1 {
                    kept.pop();
                }
            }
            "" if index > 0 && index + 1 < segments.len() => {}
            _ => kept.push(segment),
        }
    }
    let mut text = kept.join("/");
    // Terminar em "." ou ".." deixa a barra final, como no urljoin.
    if matches!(segments.last(), Some(&"." | &"..")) && !text.ends_with('/') {
        text.push('/');
    }
    if !text.starts_with('/') {
        text.insert(0, '/');
    }
    format!("{text}{tail}")
}

/// O arquivo de um endereço `file://`: `file:///C:/a%20b.m3u8` vira `C:/a b.m3u8`.
fn file_path(url: &str) -> String {
    let path = percent_decode(url["file://".len()..].split(['?', '#']).next().unwrap_or_default());
    let path = path.strip_prefix("localhost").unwrap_or(&path).to_owned();
    let drive = path.as_bytes().get(1..3).is_some_and(|part| part[0].is_ascii_alphabetic() && part[1] == b':');
    if drive { path[1..].to_owned() } else { path }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok());
        match (bytes[index], hex.and_then(|pair| u8::from_str_radix(pair, 16).ok())) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_entries_are_read_from_the_playlist_address() {
        let base = "https://exemplo.com/radio/listas/hoje.m3u8?token=1";
        assert_eq!(join(base, "faixa.mp3"), "https://exemplo.com/radio/listas/faixa.mp3");
        assert_eq!(join(base, "../musicas/a b.mp3"), "https://exemplo.com/radio/musicas/a b.mp3");
        assert_eq!(join(base, "./x.mp3"), "https://exemplo.com/radio/listas/x.mp3");
        assert_eq!(join(base, "/raiz.mp3"), "https://exemplo.com/raiz.mp3");
        assert_eq!(join(base, "//outro.com/y.mp3"), "https://outro.com/y.mp3");
        assert_eq!(join(base, "rtmp://servidor/radio"), "rtmp://servidor/radio");
        assert_eq!(join(base, "?parte=2"), "https://exemplo.com/radio/listas/hoje.m3u8?parte=2");
        assert_eq!(join("https://exemplo.com/hoje.m3u8", "../../x.mp3"), "https://exemplo.com/x.mp3");
        assert_eq!(join("https://exemplo.com", "x.mp3"), "https://exemplo.com/x.mp3");
        assert_eq!(join(base, "sub/"), "https://exemplo.com/radio/listas/sub/");
    }

    #[test]
    fn the_name_comes_from_the_file_in_the_address_or_from_the_server() {
        assert_eq!(display_name("https://exemplo.com/listas/Minha%20lista.m3u8?x=1"), "Minha lista");
        assert_eq!(display_name("http://exemplo.com/"), "exemplo.com");
        assert_eq!(display_name("file:///C:/Users/ana/boa.m3u"), "boa");
    }

    #[test]
    fn a_file_address_becomes_a_windows_path() {
        assert_eq!(file_path("file:///C:/Users/ana/a%20b.m3u8"), "C:/Users/ana/a b.m3u8");
        assert_eq!(file_path("file:///home/ana/a.m3u8"), "/home/ana/a.m3u8");
    }

    #[test]
    fn a_playlist_file_address_is_read_with_titles_and_entries_from_its_own_folder() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("lista.m3u8");
        std::fs::write(&file, "#EXTM3U\n#EXTINF:-1,Rádio Boa\nhttps://x/y\n#EXTINF:-1,Um\nmusicas/um.mp3\n").unwrap();
        let address = format!("file:///{}", file.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
        let found = read(&address).unwrap();
        assert_eq!(found.items[0], ("https://x/y".to_owned(), Some("Rádio Boa".to_owned())));
        assert_eq!(found.items[1].1.as_deref(), Some("Um"));
        assert!(found.items[1].0.ends_with("/musicas/um.mp3") && found.items[1].0.starts_with("file://"));
        assert!(
            read("file:///nao/existe/lista.m3u8").unwrap_err().starts_with("Não foi possível abrir a playlist remota")
        );
    }
}
