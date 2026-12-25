//! A API que os plugins enxergam do player (`PluginHostAdapter` do Python).
//!
//! As chamadas chegam pela linha de leitura de cada plugin, nunca pela da janela. O que
//! só a janela pode fazer (reprodução, listas, área de transferência) é entregue à thread
//! da tela e espera até 30 segundos pela resposta.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use keytune_core::i18n::tr;
use keytune_plugins::contract::{ErrorKind, HostError};
use keytune_plugins::host_api::{self, text_argument};
use keytune_plugins::manifest::PluginManifest;
use keytune_plugins::service::{Contribution, Host};
use serde_json::{Value, json};
use wxdragon::prelude::Clipboard;

use super::{items, media, music, with_state};
use crate::app::{App, Notice, post};

const UI_TIMEOUT: Duration = Duration::from_secs(30);
const UI_METHODS: [&str; 9] = [
    "library.search",
    "playback.state",
    "playback.control",
    "library.playlists",
    "library.active_playlist",
    "library.add_to_playlist",
    "notifications.show",
    "clipboard.read_text",
    "clipboard.write_text",
];

pub struct UiHost {
    data_dir: PathBuf,
    /// A pasta de dados do programa: onde estão a conta do YouTube e os ajustes.
    storage: PathBuf,
}

impl UiHost {
    pub fn new(storage: PathBuf) -> Self {
        Self { data_dir: storage.join("plugin-data"), storage }
    }
}

/// O que ainda não existe na versão em Rust: o plugin recebe um erro claro.
fn unavailable() -> HostError {
    HostError::new(ErrorKind::NotImplemented, tr("Esta função ainda não está na versão em Rust."))
}

impl Host for UiHost {
    fn dispatch(&self, method: &str, arguments: &Value, manifest: &PluginManifest) -> Result<Value, HostError> {
        match method {
            "storage.get" => host_api::storage_get(&self.data_dir, &manifest.id, arguments),
            "storage.set" => host_api::storage_set(&self.data_dir, &manifest.id, arguments),
            "files.read_text" => host_api::files_read_text(arguments),
            "files.write_text" => host_api::files_write_text(arguments),
            "http.request" => host_api::http_request(arguments),
            method if UI_METHODS.contains(&method) => on_ui_thread(method, arguments),
            // Estas rodam na linha de leitura do plugin, como no Python: a tela só é chamada
            // para o pouco que só ela sabe.
            method if music::METHODS.contains(&method) => music::call(method, arguments, &self.storage),
            method if media::METHODS.contains(&method) => media::call(method, arguments, &self.storage),
            _ => Err(unavailable()),
        }
    }

    fn contribution_added(&self, manifest: &PluginManifest, contribution: &Contribution) {
        let (plugin_id, contribution) = (manifest.id.clone(), contribution.clone());
        post(move |app| {
            with_state(|state| items::add(state, plugin_id, contribution));
            items::sync(app);
        });
    }

    fn contributions_removed(&self, manifest: &PluginManifest, _contributions: &[Contribution]) {
        let plugin_id = manifest.id.clone();
        post(move |app| {
            with_state(|state| items::remove(state, &plugin_id));
            items::sync(app);
        });
    }

    fn plugin_failed(&self, manifest: &PluginManifest, error: &str) {
        let text = keytune_core::tr!(
            "O plugin não iniciou e voltou a ficar desativado: {error}",
            error = format!("{} — {error}", manifest.name)
        );
        post(move |app| {
            // Com o gerenciador aberto, ele mesmo mostra o erro.
            if !with_state(|state| state.manager_open) {
                app.announce(text, Notice::Errors);
            }
        });
    }
}

/// Entrega a chamada à thread da tela e espera a resposta.
fn on_ui_thread(method: &str, arguments: &Value) -> Result<Value, HostError> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let (method, arguments) = (method.to_owned(), arguments.clone());
    post(move |app| {
        if method == "library.search" {
            return search_library(app, &arguments, sender);
        }
        let _ = sender.send(ui_call(app, &method, &arguments));
    });
    receiver.recv_timeout(UI_TIMEOUT).unwrap_or_else(|_| {
        Err(HostError::new(ErrorKind::Timeout, tr("O player não respondeu ao plugin em 30 segundos.")))
    })
}

/// Uma mídia da biblioteca como o Python a entrega ao plugin (`MediaRecord`): o banco é o
/// mesmo arquivo nos dois programas, então o número e as datas também são os mesmos.
fn media_value(media: &keytune_library::Media) -> Value {
    json!({
        "media_id": media.id,
        "media_path": media.path,
        "label": media.label,
        "folder_path": media.folder,
        "is_remote": media.is_remote,
        "duration_ms": media.duration_ms,
        "favorite": media.favorite,
        "rating": media.rating,
        "play_count": media.play_count,
        "last_played_epoch": media.last_played_epoch,
        "resume_position_ms": media.resume_ms,
        "resume_updated_epoch": media.resume_updated_epoch,
    })
}

/// `library.search`: o banco responde em outra thread; sem biblioteca, a lista vem vazia.
fn search_library(app: &Rc<App>, arguments: &Value, reply: mpsc::SyncSender<Result<Value, HostError>>) {
    let limit = match host_api::clamped(arguments, "limit", 50, 1, 500) {
        Ok(limit) => limit as usize,
        Err(error) => {
            let _ = reply.send(Err(error));
            return;
        }
    };
    let query = text_argument(arguments, "query", "");
    app.ask_library_or(
        move |library| library.search(&query, keytune_library::Scope::All),
        Vec::new,
        move |_, found| {
            let list = found.iter().take(limit).map(media_value).collect();
            let _ = reply.send(Ok(Value::Array(list)));
        },
    );
}

/// O mesmo `dict` de `PluginHostAdapter._playlist_value`.
fn playlist_value(index: usize, playlist: &keytune_core::playlist::Playlist) -> Value {
    json!({
        "index": index,
        "title": playlist.title,
        "items": playlist.items(),
        "item_labels": playlist.labels(),
        "current_index": playlist.current_index(),
        "current_media_path": playlist.current_path(),
        "source_path": playlist.source_path,
        "is_folder": playlist.is_folder_tab(),
        "shuffle": playlist.shuffle(),
        "repeat_mode": playlist.repeat_mode(),
    })
}

fn playback_state(app: &Rc<App>) -> Value {
    let tab = app.playlist_tab();
    let state = app.state.borrow();
    let player = state.player();
    let playlist = &state.tabs[tab].playlist;
    // Na playlist que toca, a posição é a do player; nas outras, a que ficou guardada.
    let position = match (state.playing_tab == tab, player.position_ms) {
        (true, Some(position)) => position,
        _ => playlist.position_ms(),
    };
    json!({
        "playing": player.playing && !player.paused,
        "media_path": playlist.current_path(),
        "position_ms": position,
        "volume": state.volume,
        "rate": state.rate,
        "pitch_semitones": state.pitch,
        "playlist_index": tab,
    })
}

fn playback_control(app: &Rc<App>, arguments: &Value) -> Result<Value, HostError> {
    let command = match text_argument(arguments, "action", "").as_str() {
        "play_pause" => "play_pause",
        "stop" => "stop",
        "next" => "next_track",
        "previous" => "previous_track",
        _ => return Err(HostError::value("Ação de reprodução desconhecida.")),
    };
    app.run(command);
    Ok(Value::Bool(true))
}

fn playlists(app: &Rc<App>) -> Value {
    let state = app.state.borrow();
    let all = state.tabs.iter().enumerate().filter(|(_, tab)| tab.screen.is_none());
    Value::Array(all.map(|(index, tab)| playlist_value(index, &tab.playlist)).collect())
}

fn active_playlist(app: &Rc<App>) -> Value {
    let tab = app.playlist_tab();
    let state = app.state.borrow();
    state.tabs.get(tab).map_or(Value::Null, |entry| playlist_value(tab, &entry.playlist))
}

fn add_to_playlist(app: &Rc<App>, arguments: &Value) -> Result<Value, HostError> {
    let paths: Vec<String> = arguments
        .get("media_paths")
        .and_then(Value::as_array)
        .map(|items| {
            items.iter().map(|item| host_api::text_of(item).trim().to_owned()).filter(|text| !text.is_empty()).collect()
        })
        .unwrap_or_default();
    let tab = match arguments.get("playlist_index").filter(|value| !value.is_null()) {
        Some(index) => usize::try_from(host_api::to_int(index)?).ok(),
        None => Some(app.playlist_tab()),
    };
    let missing = || HostError::value("Playlist de destino inexistente.");
    let tab = tab
        .filter(|tab| app.state.borrow().tabs.get(*tab).is_some_and(|entry| entry.screen.is_none()))
        .ok_or_else(missing)?;
    let added = app.state.borrow_mut().tabs[tab].playlist.append(paths.into_iter().map(|path| (path, None))).len();
    app.refresh_list(tab);
    Ok(json!(added))
}

fn clipboard(app: &Rc<App>, method: &str, arguments: &Value) -> Result<Value, HostError> {
    let _ = app;
    let clipboard = Clipboard::get();
    if method == "clipboard.read_text" {
        return Ok(Value::String(clipboard.get_text().unwrap_or_default()));
    }
    if !clipboard.set_text(&text_argument(arguments, "text", "")) {
        return Err(HostError::runtime("Não foi possível alterar a área de transferência."));
    }
    Ok(Value::Bool(true))
}

/// Executa uma chamada na thread da tela.
fn ui_call(app: &Rc<App>, method: &str, arguments: &Value) -> Result<Value, HostError> {
    match method {
        "playback.state" => Ok(playback_state(app)),
        "playback.control" => playback_control(app, arguments),
        "library.playlists" => Ok(playlists(app)),
        "library.active_playlist" => Ok(active_playlist(app)),
        "library.add_to_playlist" => add_to_playlist(app, arguments),
        "notifications.show" => {
            app.announce(text_argument(arguments, "message", ""), Notice::Answer);
            Ok(Value::Null)
        }
        "clipboard.read_text" | "clipboard.write_text" => clipboard(app, method, arguments),
        _ => Err(unavailable()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os que não dependem da tela, na ordem de `dispatch`.
    const HANDLED_HERE: [&str; 6] =
        ["storage.get", "storage.set", "files.read_text", "files.write_text", "http.request", "ui.register_menu"];

    #[test]
    fn every_method_of_the_plugin_api_has_a_bridge() {
        for method in keytune_plugins::contract::METHODS {
            let known = HANDLED_HERE.contains(&method)
                || UI_METHODS.contains(&method)
                || music::METHODS.contains(&method)
                || media::METHODS.contains(&method);
            assert!(known, "{method} ainda cairia em \"Esta função ainda não está na versão em Rust.\"");
        }
        let total = HANDLED_HERE.len() + UI_METHODS.len() + music::METHODS.len() + media::METHODS.len();
        assert_eq!(total, keytune_plugins::contract::METHODS.len(), "nenhum método está em dois lugares");
    }

    #[test]
    fn the_media_and_music_bridges_never_wait_for_the_screen_to_start() {
        // Rodam na linha de leitura do plugin, como no Python: não passam por `on_ui_thread`.
        for method in music::METHODS.iter().chain(media::METHODS.iter()) {
            assert!(!UI_METHODS.contains(method), "{method}");
        }
    }
}
