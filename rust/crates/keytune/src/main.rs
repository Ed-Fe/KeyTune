//! O KeyTune para Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod account;
mod announcer;
mod app;
mod autodj;
mod background;
mod chapters;
mod commands;
mod copies;
mod dialogs;
mod download_dialog;
mod downloads;
mod easter_eggs;
mod equalizer;
mod explorer;
mod extras;
mod files;
mod form;
mod help;
mod instance;
mod keyboard;
mod keys;
mod library;
mod local_time;
mod lyrics;
mod marks;
mod marks_dialog;
mod media_keys;
mod menu;
mod menu_state;
mod monitor;
mod online;
mod paste;
mod playback;
mod plugins;
mod preferences;
mod quick;
mod radio_dialogs;
mod radio_language;
mod related;
mod remote_playlist;
mod retrospective;
mod smart;
mod sleep_timer_dialog;
mod sounds;
mod speech;
mod subtitle_speech;
mod tags;
mod task_failures;
mod task_progress;
mod tasks;
mod tray;
mod updates;
mod window;
mod yt_details;
mod yt_live;
mod yt_live_stream;
mod yt_live_toast;
mod yt_playing_chapters;
mod yt_playlist_link;
mod yt_resume;
mod yt_shorts;
mod yt_sponsor;

use std::path::PathBuf;
use std::time::Instant;

use keytune_core::settings::Settings;
use keytune_core::{i18n, paths, storage};

/// A pasta das traduções: ao lado do programa ou, no desenvolvimento, no repositório.
fn locale_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("locale")));
    beside
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../locale")))
}

fn system_language() -> String {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .or_else(platform_language)
        .unwrap_or_default()
}

#[cfg(windows)]
fn platform_language() -> Option<String> {
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, size: i32) -> i32;
    }
    let mut name = [0u16; 85];
    // SAFETY: o tamanho passado é o do vetor; a função escreve no máximo isso.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    usize::try_from(length - 1)
        .ok()
        .filter(|length| *length > 0)
        .map(|length| String::from_utf16_lossy(&name[..length]))
}

#[cfg(not(windows))]
fn platform_language() -> Option<String> {
    None
}

fn main() {
    let start = Instant::now();
    let (flags, paths): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|argument| argument.starts_with("--"));
    let folder = paths::storage_dir();
    let settings = Settings::load(&folder);
    help::prepare(&folder, &settings);
    let language = match settings.text("language") {
        "" => system_language(),
        chosen => chosen.to_owned(),
    };
    i18n::activate(&locale_dir(), &language);
    // Com o KeyTune de navegador padrão, o link que não é do YouTube vai direto para um navegador de verdade.
    if updates::route_link(&paths, &folder) {
        return;
    }
    let enqueue = flags.iter().any(|flag| flag == "--enqueue");
    let Some(_instance) = instance::claim(&folder, &paths, enqueue) else { return };
    // Antes da primeira gravação: é o caminho de volta para a versão em Python.
    if let Err(error) = storage::backup_once(&folder) {
        eprintln!("cópia de segurança: {error}");
    }
    // De novo: quem estava aberto antes pode ter gravado mais alguma coisa ao sair.
    let settings = Settings::load(&folder);
    let startup = window::Startup::new(start, flags.iter().any(|flag| flag == "--startup-times"));
    if let Err(error) = wxdragon::main(move |_| {
        // Um arquivo solto aberto pelo Windows não precisa das playlists.
        let quick = quick::paths_for(&paths, &settings);
        if quick.is_empty() {
            window::open(settings, folder, paths, startup, None);
        } else {
            quick::open(settings, folder, quick);
        }
    }) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
