//! A sessão restaurada na abertura (`session.py`): as abas e o volume.

use std::io;
use std::path::Path;

use serde_json::{Map, Value};

use crate::constants::{DEFAULT_MONITOR_VOLUME, DEFAULT_VOLUME, YOUTUBE_MUSIC_RADIO_RECENT_LIMIT};
use crate::playlist::Playlist;
use crate::pyvalue::{in_order, int};
use crate::storage::{read_json, write_json};

pub const FILE_NAME: &str = "session.json";
/// As últimas faixas das rádios do YouTube Music, para a rádio nova não repeti-las.
pub const RADIO_RECENT_KEY: &str = "youtube_music_radio_recent_video_ids";
/// O tamanho da janela, que só é gravado com "lembrar tamanho da janela" ligado.
pub const WINDOW_SIZE_KEY: &str = "window_size";

/// A ordem das chaves no arquivo, a do `payload` de `_save_session` no Python.
const KEY_ORDER: [&str; 9] = [
    "selected_tab",
    "volume",
    "monitor_volume",
    "playback_rate",
    "pitch_semitones",
    "playlists",
    "explorer",
    RADIO_RECENT_KEY,
    WINDOW_SIZE_KEY,
];

/// O arquivo inteiro. O que esta versão não usa é regravado como veio.
#[derive(Debug, Clone, Default)]
pub struct Session {
    data: Map<String, Value>,
}

impl Session {
    pub fn load(folder: &Path) -> Option<Self> {
        match read_json(&folder.join(FILE_NAME))? {
            Value::Object(data) => Some(Self { data }),
            _ => None,
        }
    }

    /// Grava na ordem do Python; o que esta versão não conhece fica depois, como estava.
    pub fn save(&self, folder: &Path) -> io::Result<()> {
        write_json(&folder.join(FILE_NAME), &Value::Object(in_order(self.data.clone(), &KEY_ORDER)))
    }

    fn volume_field(&self, key: &str, default: i64) -> i64 {
        self.data.get(key).and_then(int).unwrap_or(default).clamp(0, 100)
    }

    pub fn volume(&self) -> i64 {
        self.volume_field("volume", DEFAULT_VOLUME)
    }

    pub fn monitor_volume(&self) -> i64 {
        self.volume_field("monitor_volume", DEFAULT_MONITOR_VOLUME)
    }

    /// As playlists salvas. Abas de pasta das versões antigas ficam de fora:
    /// hoje as pastas vivem no explorador.
    pub fn playlists(&self) -> Vec<Playlist> {
        let Some(Value::Array(items)) = self.data.get("playlists") else {
            return Vec::new();
        };
        items.iter().map(Playlist::from_value).filter(|playlist| !playlist.is_folder_tab()).collect()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.get(key)
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.data.insert(key.to_owned(), value.into());
    }

    /// Tira uma chave. A sessão do Python é montada do zero a cada gravação: o que esta versão
    /// deixou de usar não pode continuar no arquivo.
    pub fn remove(&mut self, key: &str) {
        self.data.remove(key);
    }

    /// As faixas lembradas pelas rádios, da mais antiga à mais nova (`_restore_youtube_music_radio_recent`):
    /// sem espaços nas pontas, sem vazios nem repetidas, só as últimas 200. Um valor que não é
    /// lista vale por nenhuma.
    pub fn radio_recent(&self) -> Vec<String> {
        let mut recent: Vec<String> = Vec::new();
        for id in crate::pyvalue::string_list(self.data.get(RADIO_RECENT_KEY)) {
            if !recent.contains(&id) {
                recent.push(id);
            }
        }
        let extra = recent.len().saturating_sub(YOUTUBE_MUSIC_RADIO_RECENT_LIMIT);
        recent.drain(..extra);
        recent
    }

    /// Lembra uma faixa da rádio: ela passa a ser a mais nova (`_remember_youtube_music_radio_playback`).
    pub fn remember_radio_video(&mut self, video_id: &str) {
        let mut recent = self.radio_recent();
        recent.retain(|id| id != video_id);
        recent.push(video_id.to_owned());
        let extra = recent.len().saturating_sub(YOUTUBE_MUSIC_RADIO_RECENT_LIMIT);
        recent.drain(..extra);
        self.set(RADIO_RECENT_KEY, recent);
    }

    /// Põe as faixas lembradas no arquivo, como o Python faz a cada gravação: a chave existe
    /// sempre, mesmo vazia.
    pub fn write_radio_recent(&mut self) {
        let recent = self.radio_recent();
        self.set(RADIO_RECENT_KEY, recent);
    }

    pub fn set_playlists<'a>(&mut self, playlists: impl IntoIterator<Item = &'a Playlist>) {
        let items: Vec<Value> = playlists.into_iter().map(Playlist::to_value).collect();
        self.set("playlists", items);
    }
}
