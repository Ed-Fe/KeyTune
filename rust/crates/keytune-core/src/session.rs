//! A sessão restaurada na abertura (`session.py`): as abas e o volume.

use std::io;
use std::path::Path;

use serde_json::{Map, Value};

use crate::constants::{DEFAULT_MONITOR_VOLUME, DEFAULT_VOLUME};
use crate::playlist::Playlist;
use crate::pyvalue::int;
use crate::storage::{read_json, write_json};

pub const FILE_NAME: &str = "session.json";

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

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        write_json(&folder.join(FILE_NAME), &Value::Object(self.data.clone()))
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

    pub fn set_playlists<'a>(&mut self, playlists: impl IntoIterator<Item = &'a Playlist>) {
        let items: Vec<Value> = playlists.into_iter().map(Playlist::to_value).collect();
        self.set("playlists", items);
    }
}
