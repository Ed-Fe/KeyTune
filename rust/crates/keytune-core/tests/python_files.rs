//! Os arquivos que o KeyTune em Python grava e que a versão em Rust precisa ler e regravar igual.
//!
//! Os exemplos em `tests/data/python_*` foram gerados pelo próprio código em Python
//! (`save_settings`, `BookmarkStore`, `save_playlist` e `save_session`), não escritos à mão.

use std::fs;
use std::path::{Path, PathBuf};

use keytune_core::bookmarks::{Bookmarks, display_name};
use keytune_core::media::{read_m3u, write_m3u};
use keytune_core::playlist::AutoDjOverrides;
use keytune_core::session::Session;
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

/// A pasta de dados com a sessão que o Python gravou.
fn folder_with_python_session(name: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("session.json"), example(name)).unwrap();
    folder
}

fn saved_session(folder: &Path) -> Value {
    serde_json::from_slice(&fs::read(folder.join("session.json")).unwrap()).unwrap()
}

#[test]
fn the_radio_recents_of_a_python_session_are_read_and_kept() {
    let folder = folder_with_python_session("python_session.json");
    let mut session = Session::load(folder.path()).unwrap();
    assert_eq!(session.volume(), 65);
    assert_eq!(session.monitor_volume(), 40);
    assert_eq!(session.radio_recent(), ["dQw4w9WgXcQ", "9bZkp7q19f0", "kJQP7kiw5Fk"]);
    // Uma faixa que já estava vai para o fim; uma nova entra no fim.
    session.remember_radio_video("dQw4w9WgXcQ");
    session.remember_radio_video("zzzzzzzzzzz");
    assert_eq!(session.radio_recent(), ["9bZkp7q19f0", "kJQP7kiw5Fk", "dQw4w9WgXcQ", "zzzzzzzzzzz"]);
}

#[test]
fn the_radio_recents_are_cleaned_like_python_restores_them() {
    let folder = tempfile::tempdir().unwrap();
    let many: Vec<String> = (0..250).map(|number| format!("id{number}")).collect();
    let mut written = json!({"youtube_music_radio_recent_video_ids": ["  a ", "", "b", "a", 7, null]});
    fs::write(folder.path().join("session.json"), written.to_string()).unwrap();
    // Duplicadas e vazias saem; o que não é texto passa por `str(value or "")`.
    assert_eq!(Session::load(folder.path()).unwrap().radio_recent(), ["a", "b", "7"]);
    written["youtube_music_radio_recent_video_ids"] = json!(many);
    fs::write(folder.path().join("session.json"), written.to_string()).unwrap();
    let recent = Session::load(folder.path()).unwrap().radio_recent();
    assert_eq!((recent.len(), recent[0].as_str(), recent[199].as_str()), (200, "id50", "id249"));
    // Um valor que não é lista vale por nenhuma.
    written["youtube_music_radio_recent_video_ids"] = json!("abc");
    fs::write(folder.path().join("session.json"), written.to_string()).unwrap();
    assert!(Session::load(folder.path()).unwrap().radio_recent().is_empty());
}

fn key_order(value: &Value) -> Vec<&str> {
    value.as_object().unwrap().keys().map(String::as_str).collect()
}

const PYTHON_SESSION_ORDER: [&str; 9] = [
    "selected_tab",
    "volume",
    "monitor_volume",
    "playback_rate",
    "pitch_semitones",
    "playlists",
    "explorer",
    "youtube_music_radio_recent_video_ids",
    "window_size",
];

#[test]
fn a_session_read_and_saved_again_is_the_same_file_python_wrote() {
    for name in ["python_session.json", "python_session_no_window.json"] {
        let folder = folder_with_python_session(name);
        Session::load(folder.path()).unwrap().save(folder.path()).unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
        let saved = fs::read(folder.path().join("session.json")).unwrap();
        assert_eq!(text(saved), text(example(name)), "{name}");
    }
}

#[test]
fn a_session_is_saved_with_the_keys_in_the_order_python_writes_them() {
    // A ordem em que o programa preenche a sessão (`save_session`) não é a do Python.
    let mut session = Session::default();
    session.set("volume", 65);
    session.set("monitor_volume", 40);
    session.set("playback_rate", 1.0);
    session.set("pitch_semitones", 0);
    session.set("explorer", json!({"visible": false}));
    session.set("selected_tab", 1);
    session.set("window_size", vec![1000, 700]);
    session.write_radio_recent();
    session.set_playlists([]);
    // A chave tirada e posta de novo vai para o fim da lista de quem as guarda.
    session.remove("window_size");
    session.set("window_size", vec![1000, 700]);
    let folder = tempfile::tempdir().unwrap();
    session.save(folder.path()).unwrap();
    let saved = saved_session(folder.path());
    assert_eq!(key_order(&saved), PYTHON_SESSION_ORDER);

    // Sem tamanho de janela, ou com uma chave que esta versão não conhece, a ordem se mantém.
    session.remove("window_size");
    session.set("chave_nova", true);
    session.save(folder.path()).unwrap();
    let saved = saved_session(folder.path());
    assert_eq!(key_order(&saved), [&PYTHON_SESSION_ORDER[..8], &["chave_nova"]].concat());
}

#[test]
fn a_saved_session_always_carries_the_radio_recents_and_the_window_only_when_asked() {
    // Sem a opção de lembrar o tamanho, o Python grava a sessão sem `window_size`: o que veio de
    // uma sessão antiga não pode ficar.
    let folder = folder_with_python_session("python_session.json");
    let mut session = Session::load(folder.path()).unwrap();
    session.remove("window_size");
    session.write_radio_recent();
    session.save(folder.path()).unwrap();
    let python: Value = serde_json::from_slice(&example("python_session_no_window.json")).unwrap();
    assert_eq!(saved_session(folder.path()), python);

    // Uma sessão sem a chave a ganha, vazia.
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("session.json"), json!({"volume": 10}).to_string()).unwrap();
    let mut session = Session::load(folder.path()).unwrap();
    session.write_radio_recent();
    session.save(folder.path()).unwrap();
    assert_eq!(saved_session(folder.path()), json!({"volume": 10, "youtube_music_radio_recent_video_ids": []}));
}
