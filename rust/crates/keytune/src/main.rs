//! O KeyTune para Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod account;
mod announcer;
mod app;
#[cfg(test)]
mod audit;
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
mod finder;
mod form;
mod help;
mod icon;
mod instance;
mod item_menu;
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
mod queue_window;
mod quick;
mod radio_dialogs;
mod radio_language;
mod recents;
mod related;
mod remote_playlist;
mod retrospective;
mod sleep_timer_dialog;
mod smart;
mod smart_dialogs;
mod sounds;
mod speech;
mod status;
mod subtitle_speech;
mod subtitle_tracks;
mod tags;
mod task_failures;
mod task_progress;
mod tasks;
mod title;
mod tray;
mod updates;
mod window;
mod youtube_menu;
mod youtube_selection;
mod yt_details;
mod yt_library_lists;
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
    let beside = paths::program_dir().map(|folder| folder.join("locale"));
    beside
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../locale")))
}

fn main() {
    let start = Instant::now();
    let (flags, paths) = instance::split_arguments(std::env::args().skip(1));
    let folder = paths::storage_dir();
    let settings = Settings::load(&folder);
    help::prepare(&folder, &settings);
    let language = match settings.text("language") {
        "" => i18n::system_language(),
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
