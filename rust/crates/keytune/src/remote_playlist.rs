//! Playlists `.m3u`/`.m3u8` que estão num endereço, não num arquivo: colar o link de uma
//! abre os itens dela, com os caminhos relativos lidos a partir do endereço
//! (`load_playlist_document` e `playlist_display_name` do Python).

use keytune_core::media::{M3u, decode, is_remote, parse_m3u};
use keytune_core::tr;
use keytune_core::url;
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
    Ok(parse_m3u(&decode(&bytes), |entry| {
        Some(if is_remote(entry) { entry.to_owned() } else { url::join(source, entry.trim()) })
    }))
}

/// O nome da playlist: o do arquivo no endereço, sem a extensão, ou o do servidor.
pub fn display_name(source: &str) -> String {
    let source = source.trim();
    let (_, rest) = source.split_once("://").unwrap_or(("", source));
    let (server, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let name = url::unquote(path.trim_end_matches('/').rsplit('/').next().unwrap_or_default());
    let stem = keytune_core::paths::file_stem(&name);
    if !stem.is_empty() {
        return stem.to_owned();
    }
    if server.is_empty() { "Playlist".to_owned() } else { server.to_owned() }
}

/// O arquivo de um endereço `file://`: `file:///C:/a%20b.m3u8` vira `C:/a b.m3u8`.
fn file_path(url: &str) -> String {
    let path = url::unquote(url["file://".len()..].split(['?', '#']).next().unwrap_or_default());
    let path = path.strip_prefix("localhost").unwrap_or(&path).to_owned();
    let drive = path.as_bytes().get(1..3).is_some_and(|part| part[0].is_ascii_alphabetic() && part[1] == b':');
    if drive { path[1..].to_owned() } else { path }
}

#[cfg(test)]
mod tests {
    use super::*;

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
