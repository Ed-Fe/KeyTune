//! Os marcadores de cada mídia, em `bookmarks.json`.
//!
//! O formato é o mesmo do programa em Python: `{"version": 1, "media": {chave:
//! {"path", "label", "bookmarks": [{"id", "position_ms", "name", "created_epoch"}]}}}`.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::pyvalue::{int, py_string};
use crate::{paths, storage};

const FILE_NAME: &str = "bookmarks.json";
/// Um marcador novo a menos disto de outro é o mesmo marcador.
const DUPLICATE_WINDOW_MS: i64 = 1000;
/// "Próximo" ignora o que está logo à frente, para não ficar parado nele.
const NEXT_MARGIN_MS: i64 = 500;
/// "Anterior" pula o que acabou de tocar, senão a tecla repetida não sai do lugar.
const PREVIOUS_MARGIN_MS: i64 = 1500;
const MAX_NAME_LENGTH: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct Bookmark {
    pub id: String,
    pub position_ms: i64,
    pub name: String,
    pub created_epoch: i64,
}

impl Bookmark {
    fn from_value(value: &Value) -> Option<Self> {
        // Como no Python: o que não é texto passa por `str()` (um id 5 vira "5").
        let id = py_string(value.as_object()?.get("id")).trim().to_owned();
        let position_ms = int(value.get("position_ms")?)?.max(0);
        (!id.is_empty()).then(|| Self {
            id,
            position_ms,
            name: clean_name(&py_string(value.get("name"))),
            created_epoch: value.get("created_epoch").and_then(int).unwrap_or(0),
        })
    }

    fn to_value(&self) -> Value {
        json!({
            "id": self.id,
            "position_ms": self.position_ms,
            "name": self.name,
            "created_epoch": self.created_epoch,
        })
    }
}

fn clean_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME_LENGTH).collect()
}

/// O id de um vídeo do YouTube num link, em qualquer dos formatos dele.
pub fn youtube_video_id(link: &str) -> Option<&str> {
    let rest = link.split_once("://")?.1;
    let rest = rest.split('#').next()?;
    // O endereço acaba na primeira barra ou interrogação: "youtube.com?v=ID" também vale.
    let (host, tail) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let host = host.rsplit('@').next()?.split(':').next()?.to_lowercase();
    let tail = tail.strip_prefix('/').unwrap_or(tail);
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    let is_youtube = matches!(
        host.as_str(),
        "youtube.com"
            | "www.youtube.com"
            | "m.youtube.com"
            | "music.youtube.com"
            | "youtube-nocookie.com"
            | "www.youtube-nocookie.com"
    );
    let candidate = if host == "youtu.be" {
        path.split('/').find(|part| !part.is_empty())?
    } else if is_youtube {
        // Um `v=` vazio não conta (o `parse_qs` do Python o ignora): vale o próximo.
        let from_query = query.split('&').filter_map(|pair| pair.strip_prefix("v=")).find(|id| !id.is_empty());
        from_query.or_else(|| {
            let mut parts = path.split('/').filter(|part| !part.is_empty());
            matches!(parts.next()?, "shorts" | "embed" | "live" | "v").then(|| parts.next())?
        })?
    } else {
        return None;
    };
    let is_id = candidate.len() == 11 && candidate.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    is_id.then_some(candidate)
}

/// A chave que liga os marcadores à mídia.
fn media_key(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() {
        return String::new();
    }
    // Para o Python, tudo o que tem "://" é endereço, seja qual for o começo dele.
    if path.contains("://") {
        return youtube_video_id(path).map_or_else(|| path.to_owned(), |id| format!("youtube:{id}"));
    }
    paths::file_key(path)
}

/// O nome do marcador, ou "Marcador N" pela ordem na faixa.
pub fn display_name(bookmarks: &[Bookmark], index: usize) -> String {
    match bookmarks.get(index) {
        Some(bookmark) if !bookmark.name.is_empty() => bookmark.name.clone(),
        _ => crate::tr!("Marcador {number}", number = index + 1),
    }
}

/// O índice de um marcador bem perto de `position_ms`.
pub fn near(bookmarks: &[Bookmark], position_ms: i64) -> Option<usize> {
    bookmarks.iter().position(|bookmark| (bookmark.position_ms - position_ms).abs() < DUPLICATE_WINDOW_MS)
}

pub fn next(bookmarks: &[Bookmark], position_ms: i64) -> Option<usize> {
    bookmarks.iter().position(|bookmark| bookmark.position_ms > position_ms.max(0) + NEXT_MARGIN_MS)
}

pub fn previous(bookmarks: &[Bookmark], position_ms: i64) -> Option<usize> {
    bookmarks.iter().rposition(|bookmark| bookmark.position_ms < position_ms.max(0) - PREVIOUS_MARGIN_MS)
}

struct Entry {
    path: String,
    label: String,
    bookmarks: Vec<Bookmark>,
}

/// Os marcadores guardados. Um arquivo estragado é posto de lado, e um que não
/// pôde ser lido nunca é sobrescrito.
pub struct Bookmarks {
    file: PathBuf,
    media: std::collections::BTreeMap<String, Entry>,
    read_only: bool,
}

impl Bookmarks {
    pub fn load(folder: &std::path::Path) -> Self {
        let file = folder.join(FILE_NAME);
        let mut read_only = false;
        let data = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes).unwrap_or_else(|_| {
                read_only = fs::rename(&file, folder.join("bookmarks.damaged.json")).is_err();
                Value::Null
            }),
            Err(error) => {
                read_only = error.kind() != io::ErrorKind::NotFound;
                Value::Null
            }
        };
        let text = |entry: &Value, key: &str| py_string(entry.get(key));
        let media = data.get("media").and_then(Value::as_object).into_iter().flatten().filter_map(|(key, entry)| {
            let list = entry.get("bookmarks")?.as_array()?;
            let mut bookmarks: Vec<Bookmark> = list.iter().filter_map(Bookmark::from_value).collect();
            sort(&mut bookmarks);
            (!bookmarks.is_empty())
                .then(|| (key.clone(), Entry { path: text(entry, "path"), label: text(entry, "label"), bookmarks }))
        });
        Self { media: media.collect(), file, read_only }
    }

    /// Os marcadores de uma mídia, pela ordem na faixa.
    pub fn of(&self, path: &str) -> &[Bookmark] {
        self.media.get(&media_key(path)).map_or(&[], |entry| &entry.bookmarks)
    }

    /// Cria um marcador. O erro diz que ele só existe até o programa fechar.
    pub fn add(&mut self, path: &str, position_ms: i64, label: &str) -> io::Result<()> {
        let key = media_key(path);
        // Sem mídia não há onde pôr o marcador.
        if key.is_empty() {
            return Ok(());
        }
        let entry = self.media.entry(key).or_insert_with(|| Entry {
            path: String::new(),
            label: String::new(),
            bookmarks: Vec::new(),
        });
        entry.path = path.to_owned();
        if !label.is_empty() {
            entry.label = label.to_owned();
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64);
        entry.bookmarks.push(Bookmark {
            id: uuid::Uuid::new_v4().simple().to_string()[..12].to_owned(),
            position_ms: position_ms.max(0),
            name: String::new(),
            created_epoch: now,
        });
        sort(&mut entry.bookmarks);
        self.save()
    }

    pub fn rename(&mut self, path: &str, id: &str, name: &str) -> io::Result<()> {
        if let Some(entry) = self.media.get_mut(&media_key(path)) {
            for bookmark in entry.bookmarks.iter_mut().filter(|bookmark| bookmark.id == id) {
                bookmark.name = clean_name(name);
            }
        }
        self.save()
    }

    pub fn remove(&mut self, path: &str, id: &str) -> io::Result<()> {
        let key = media_key(path);
        if let Some(entry) = self.media.get_mut(&key) {
            entry.bookmarks.retain(|bookmark| bookmark.id != id);
            if entry.bookmarks.is_empty() {
                self.media.remove(&key);
            }
        }
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        if self.read_only {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let media: Map<String, Value> = self
            .media
            .iter()
            .map(|(key, entry)| {
                let bookmarks: Vec<Value> = entry.bookmarks.iter().map(Bookmark::to_value).collect();
                (key.clone(), json!({"path": entry.path, "label": entry.label, "bookmarks": bookmarks}))
            })
            .collect();
        storage::write_json(&self.file, &json!({"version": 1, "media": media}))
    }
}

fn sort(bookmarks: &mut [Bookmark]) {
    bookmarks.sort_by(|a, b| (a.position_ms, a.created_epoch, &a.id).cmp(&(b.position_ms, b.created_epoch, &b.id)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_video_shares_bookmarks_across_links() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Bookmarks::load(folder.path());
        store.add("https://youtu.be/dQw4w9WgXcQ?t=3", 60_000, "Vídeo").unwrap();
        store.add("https://music.youtube.com/watch?list=x&v=dQw4w9WgXcQ", 5_000, "").unwrap();
        let store = Bookmarks::load(folder.path());
        let found = store.of("https://www.youtube.com/shorts/dQw4w9WgXcQ");
        assert_eq!(found.iter().map(|bookmark| bookmark.position_ms).collect::<Vec<_>>(), [5_000, 60_000]);
        assert_eq!(next(found, 4_600), Some(1));
        assert_eq!(previous(found, 60_000), Some(0));
        assert_eq!(near(found, 59_500), Some(1));
        assert!(youtube_video_id("https://exemplo.com/watch?v=dQw4w9WgXcQ").is_none());
    }

    fn marks(positions: &[(&str, i64, &str)]) -> Vec<Bookmark> {
        let mut list: Vec<Bookmark> = positions
            .iter()
            .enumerate()
            .map(|(order, (id, position_ms, name))| Bookmark {
                id: (*id).to_owned(),
                position_ms: *position_ms,
                name: (*name).to_owned(),
                created_epoch: order as i64 + 1,
            })
            .collect();
        sort(&mut list);
        list
    }

    #[test]
    fn every_youtube_link_of_a_video_gives_one_key() {
        let links = [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD",
            "https://m.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
        ];
        assert!(links.iter().all(|link| media_key(link) == "youtube:dQw4w9WgXcQ"));
        assert_eq!(media_key("https://example.com/ep1.mp3"), "https://example.com/ep1.mp3");
        // Um id que não tem 11 caracteres não é de vídeo.
        let short = "https://www.youtube.com/watch?v=curto";
        assert_eq!(media_key(short), short);
    }

    #[test]
    fn names_fall_back_to_their_order_and_are_cleaned() {
        let list = marks(&[("c", 300_000, ""), ("a", 10_000, "Começo da entrevista"), ("b", 120_000, "")]);
        assert_eq!(display_name(&list, 2), "Marcador 3");
        assert_eq!(display_name(&list, 0), "Começo da entrevista");
        assert_eq!(display_name(&list, 1), "Marcador 2");
        assert_eq!(clean_name("  um\n nome   "), "um nome");
        assert_eq!(clean_name(&"x".repeat(500)).chars().count(), 200);
    }

    #[test]
    fn near_next_and_previous_follow_the_margins() {
        let list = marks(&[("c", 300_000, ""), ("a", 10_000, ""), ("b", 120_000, "")]);
        assert_eq!(near(&list, 10_600).map(|index| list[index].id.as_str()), Some("a"));
        assert_eq!(near(&list, 11_500), None);
        let id = |index: Option<usize>| index.map(|index| list[index].id.clone());
        assert_eq!(id(next(&list, 0)).as_deref(), Some("a"));
        // Parado em cima de um marcador, "próximo" vai ao seguinte.
        assert_eq!(id(next(&list, 10_000)).as_deref(), Some("b"));
        assert_eq!(next(&list, 300_000), None);
        assert_eq!(id(previous(&list, 400_000)).as_deref(), Some("c"));
        // Logo depois de chegar a um marcador, "anterior" vai ao de trás.
        assert_eq!(id(previous(&list, 120_800)).as_deref(), Some("a"));
        assert_eq!(previous(&list, 10_500), None);
        assert_eq!((next(&[], 0), previous(&[], 0)), (None, None));
    }

    #[test]
    fn invalid_entries_are_skipped_and_empty_media_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let key = media_key("/a.mp3");
        let data = json!({
            "version": 1,
            "media": {
                key: {"path": "/a.mp3", "bookmarks": [
                    {"id": "ok", "position_ms": 1000, "name": "bom"},
                    {"id": "", "position_ms": 2000},
                    {"id": "sem-posicao"},
                    "texto",
                ]},
                "vazio": {"bookmarks": []},
                "ruim": "texto",
            },
        });
        fs::write(folder.path().join(FILE_NAME), data.to_string()).unwrap();
        let store = Bookmarks::load(folder.path());
        let found: Vec<(&str, &str)> =
            store.of("/a.mp3").iter().map(|bookmark| (bookmark.id.as_str(), bookmark.name.as_str())).collect();
        assert_eq!(found, [("ok", "bom")]);
        assert!(store.of("/b.mp3").is_empty());
    }

    #[test]
    fn an_unwritable_place_reports_the_failure_but_keeps_the_bookmark() {
        let folder = tempfile::tempdir().unwrap();
        let blocker = folder.path().join("arquivo");
        fs::write(&blocker, "x").unwrap();
        let mut store = Bookmarks::load(&blocker);
        assert!(store.add("/a.mp3", 1_000, "").is_err());
        assert_eq!(store.of("/a.mp3").len(), 1);
    }

    #[test]
    fn damaged_file_is_set_aside() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE_NAME), "{quebrado").unwrap();
        let mut store = Bookmarks::load(folder.path());
        store.add("/a.mp3", 1, "").unwrap();
        assert_eq!(fs::read_to_string(folder.path().join("bookmarks.damaged.json")).unwrap(), "{quebrado");
        let id = store.of("/b/../a.mp3")[0].id.clone();
        store.rename("/a.mp3", &id, "  Refrão   bom ").unwrap();
        assert_eq!(display_name(store.of("/a.mp3"), 0), "Refrão bom");
        store.remove("/a.mp3", &id).unwrap();
        assert!(store.of("/a.mp3").is_empty());
    }

    /// O arquivo foi editado à mão: o Python lê cada valor com `str()` e `int()`. O resultado esperado
    /// vem de `BookmarkStore` (Python 3.13) com este mesmo arquivo, e a regravação também.
    #[test]
    fn values_that_are_not_text_are_read_as_python_reads_them() {
        let folder = tempfile::tempdir().unwrap();
        let data = json!({"version": 1, "media": {
            "ftp://exemplo/a.mp3": {"path": 12, "label": ["x"], "bookmarks": [
                {"id": 5, "position_ms": 3000, "name": 7, "created_epoch": 2},
                {"id": 1.5, "position_ms": "7000", "name": true},
                {"id": true, "position_ms": 1000.9, "name": ["a", "b"]},
                {"id": 0, "position_ms": 3},
                {"id": "  texto  ", "position_ms": 9000, "name": "  um   nome "},
            ]},
        }});
        fs::write(folder.path().join(FILE_NAME), data.to_string()).unwrap();
        let mut store = Bookmarks::load(folder.path());
        let found: Vec<(String, i64, String, i64)> = store
            .of("ftp://exemplo/a.mp3")
            .iter()
            .map(|bookmark| (bookmark.id.clone(), bookmark.position_ms, bookmark.name.clone(), bookmark.created_epoch))
            .collect();
        let expected = [
            ("True", 1000, "['a', 'b']", 0),
            ("5", 3000, "7", 2),
            ("1.5", 7000, "True", 0),
            ("texto", 9000, "um nome", 0),
        ];
        assert_eq!(found, expected.map(|(id, at, name, epoch)| (id.to_owned(), at, name.to_owned(), epoch)));
        store.rename("ftp://exemplo/a.mp3", "5", "novo").unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(folder.path().join(FILE_NAME)).unwrap()).unwrap();
        let entry = &saved["media"]["ftp://exemplo/a.mp3"];
        assert_eq!((entry["path"].as_str(), entry["label"].as_str()), (Some("12"), Some("['x']")));
        assert_eq!(entry["bookmarks"][1]["name"], "novo");
    }

    /// Para o Python, qualquer coisa com "://" é endereço (`bookmark_media_key`).
    #[test]
    fn anything_with_a_scheme_is_a_link() {
        for link in ["ftp://x/y.mp3", "rtmp://a/b", "smb://servidor/pasta/a.mp3", "ws://x/y", "RTMPS://Servidor/A"] {
            assert_eq!(media_key(link), link);
        }
        // Sem "://", é um arquivo: o caminho completo, em minúsculas no Windows.
        #[cfg(windows)]
        assert_eq!(media_key("c:\\x\\..\\A.mp3"), "c:\\a.mp3");
        // Sem mídia, não há chave: nenhum marcador vale para ela.
        assert_eq!(media_key("  "), "");
    }

    #[test]
    fn the_video_may_come_right_after_the_host() {
        // O `urlparse` do Python separa o endereço na interrogação, sem barra antes dela.
        assert_eq!(youtube_video_id("https://www.youtube.com?v=dQw4w9WgXcQ"), Some("dQw4w9WgXcQ"));
        // Um `v=` vazio é ignorado pelo `parse_qs`.
        assert_eq!(youtube_video_id("https://www.youtube.com/watch?v=&v=dQw4w9WgXcQ"), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_video_id("https://www.youtube.com/watch?v="), None);
        assert_eq!(
            youtube_video_id("https://usuario:senha@www.youtube.com:443/watch?v=dQw4w9WgXcQ#t=3"),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(youtube_video_id("https://youtu.be"), None);
    }
}
