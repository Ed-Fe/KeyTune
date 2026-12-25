//! Os arquivos que o KeyTune em Python grava e que a versão em Rust precisa ler e regravar igual.
//!
//! Os exemplos em `tests/data/python_*` foram gerados pelo próprio código em Python
//! (`save_settings`, `BookmarkStore` e `save_playlist`), não escritos à mão.

use std::fs;
use std::path::{Path, PathBuf};

use keytune_core::bookmarks::{Bookmarks, display_name};
use keytune_core::media::{read_m3u, write_m3u};
use keytune_core::playlist::AutoDjOverrides;
use keytune_core::settings::Settings;
use serde_json::{Value, json};

fn example(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    fs::read(&path).expect(&path)
}

/// O `settings.json` de um KeyTune em Python numa pasta de dados nova.
fn folder_with_python_settings() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("settings.json"), example("python_settings.json")).unwrap();
    folder
}

#[test]
fn settings_written_by_python_are_read_with_every_value() {
    let folder = folder_with_python_settings();
    let settings = Settings::load(folder.path());
    assert_eq!(settings.text("language"), "es");
    assert_eq!(settings.int("volume_step"), 7);
    assert!(!settings.bool("announcements_enabled"));
    assert_eq!(settings.list("announcements_disabled"), ["navigation", "chapters"]);
    assert_eq!(settings.int("interface_sounds_volume"), 35);
    assert_eq!(settings.list("interface_sounds_disabled"), ["success", "failure"]);
    assert_eq!(
        settings.value("custom_shortcuts"),
        &json!({"stop": "Ctrl+Alt+X", "announce_time": "", "toggle_shuffle": "Q"})
    );
    assert_eq!(settings.value("global_hotkeys"), &json!({"play_pause": "Ctrl+Alt+Space"}));
    assert_eq!(settings.list("recent_media_files"), ["C:\\Música\\Álbum\\faixa & um.mp3", "D:\\sons\\dois.flac"]);
    assert_eq!(settings.list("recent_folders"), ["C:\\Música"]);
    assert_eq!(settings.list("recent_playlists"), ["C:\\Música\\favoritas.m3u8"]);
    assert_eq!(settings.text("last_open_dir"), "C:\\Música");
    assert_eq!(settings.text("update_channel"), "alpha");
    assert!(settings.bool("sponsorblock_enabled"));
    assert_eq!(settings.list("sponsorblock_categories"), ["sponsor", "intro"]);
    assert_eq!(settings.text("autodj_profile"), "party");
    let rules = settings.value("smart_library_smart_playlists");
    assert_eq!(rules[0]["name"], "Só favoritos");
    assert_eq!(rules[0]["favorites_only"], true);
    assert_eq!(rules[0]["sort_order"], "recently_played");
}

#[test]
fn settings_saved_again_are_byte_for_byte_what_python_wrote() {
    // Mesmos nomes, mesma ordem, mesma indentação e acentos sem escape: quem voltar para o
    // Python não vê o arquivo mudar à toa.
    let folder = folder_with_python_settings();
    Settings::load(folder.path()).save(folder.path()).unwrap();
    // O git pode trocar o fim de linha do exemplo ao copiá-lo; o Python grava só `\n`.
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
    let saved = fs::read(folder.path().join("settings.json")).unwrap();
    assert_eq!(text(saved), text(example("python_settings.json")));
}

#[test]
fn an_option_this_version_does_not_know_survives_and_python_ignores_nothing_else() {
    let folder = folder_with_python_settings();
    let mut written: Value = serde_json::from_slice(&example("python_settings.json")).unwrap();
    written["opcao_de_outra_versao"] = json!({"a": [1, 2, 3]});
    fs::write(folder.path().join("settings.json"), serde_json::to_vec(&written).unwrap()).unwrap();
    let mut settings = Settings::load(folder.path());
    settings.set("volume_step", 9);
    settings.save(folder.path()).unwrap();

    let saved: Value = serde_json::from_slice(&fs::read(folder.path().join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["opcao_de_outra_versao"], json!({"a": [1, 2, 3]}));
    assert_eq!(saved["volume_step"], 9);
    // O resto continua como o Python gravou.
    let python: Value = serde_json::from_slice(&example("python_settings.json")).unwrap();
    for (key, value) in python.as_object().unwrap().iter().filter(|(key, _)| *key != "volume_step") {
        assert_eq!(&saved[key], value, "{key}");
    }
}

#[test]
fn a_settings_file_with_nothing_usable_gives_the_defaults() {
    for text in ["", "isto não é json", "[1, 2]", "null", "\"texto\""] {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("settings.json"), text).unwrap();
        assert_eq!(Settings::load(folder.path()).to_value(), Settings::default().to_value(), "{text:?}");
    }
}

/// A pasta de um exemplo de playlist: `lista/` com a playlist e uma faixa, e `fora.mp3` ao lado.
fn playlist_folder() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let list = root.path().join("lista");
    fs::create_dir(&list).unwrap();
    fs::write(list.join("faixa um.mp3"), b"x").unwrap();
    fs::write(root.path().join("fora.mp3"), b"x").unwrap();
    fs::write(list.join("lista.m3u8"), example("python_playlist.m3u8")).unwrap();
    (root, list)
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

#[cfg(windows)]
#[test]
fn a_playlist_written_by_python_is_read_with_names_and_autodj() {
    let (root, list) = playlist_folder();
    let playlist = read_m3u(&list.join("lista.m3u8")).unwrap();
    let place = |path: &Path| path.to_string_lossy().into_owned();
    assert_eq!(
        playlist.items,
        [
            (place(&list.join("faixa um.mp3")), None),
            (place(&root.path().join("fora.mp3")), Some("Música de fora com espaços".to_owned())),
            ("https://exemplo.com/radio/stream".to_owned(), Some("Rádio Exemplo".to_owned())),
            ("https://youtu.be/abc123".to_owned(), Some("Vídeo do YouTube".to_owned())),
        ]
    );
    assert_eq!(playlist.autodj.as_deref(), Some("#KEYTUNE-AUTODJ:enabled=on;profile=party;beats=32"));
}

#[cfg(windows)]
#[test]
fn a_playlist_saved_by_rust_is_the_same_text_python_wrote() {
    let (root, list) = playlist_folder();
    let playlist = read_m3u(&list.join("lista.m3u8")).unwrap();
    let labels = ["faixa um.mp3", "Música de fora  com   espaços", "Rádio Exemplo", "Vídeo do YouTube"];
    let items: Vec<(&str, &str)> =
        playlist.items.iter().map(|(path, _)| path.as_str()).zip(labels).collect::<Vec<(&str, &str)>>();
    let autodj = AutoDjOverrides::from_m3u(playlist.autodj.as_deref().unwrap()).to_m3u();
    let target = list.join("regravada.m3u8");
    write_m3u(&target, items, autodj.as_deref()).unwrap();
    let written = String::from_utf8(fs::read(&target).unwrap()).unwrap();
    let python = String::from_utf8(example("python_playlist.m3u8")).unwrap();
    // Só o fim de linha pode mudar (o Python grava CRLF no Windows).
    assert_eq!(lines(&written), lines(&python));
    drop(root);
}

#[test]
fn bookmarks_written_by_python_are_read_in_track_order_and_saved_back_the_same() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("bookmarks.json"), example("python_bookmarks.json")).unwrap();
    let mut bookmarks = Bookmarks::load(folder.path());

    let episode = bookmarks.of("https://example.com/podcast/ep1.mp3");
    let positions: Vec<i64> = episode.iter().map(|bookmark| bookmark.position_ms).collect();
    assert_eq!(positions, [1000, 90000]);
    assert_eq!(display_name(episode, 0), "Marcador 1");
    assert_eq!(display_name(episode, 1), "Refrão bom");
    assert_eq!(bookmarks.of("https://example.com/live/radio")[0].name, "Início");
    assert!(bookmarks.of("https://example.com/outra").is_empty());

    // Renomear um marcador que não existe só regrava o arquivo: nada pode mudar.
    bookmarks.rename("https://example.com/live/radio", "inexistente", "x").unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
    let saved = fs::read(folder.path().join("bookmarks.json")).unwrap();
    assert_eq!(text(saved), text(example("python_bookmarks.json")));
}
