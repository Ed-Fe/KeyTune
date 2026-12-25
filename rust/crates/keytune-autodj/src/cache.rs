//! O cache das análises (`cache.py`): `autodj-analysis.db`, o mesmo arquivo do Python.
//!
//! As faixas locais valem por caminho, tamanho e data de modificação; as
//! online, por uma chave e por sete dias. O banco guarda as análises feitas
//! pelo Python (versão 14) e as feitas aqui. As daqui ficam em tabelas à
//! parte, para um programa não apagar o trabalho do outro.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::analysis::AudioAnalysis;

pub const FILE_NAME: &str = "autodj-analysis.db";
/// A versão da análise do Python (librosa): as linhas dela também servem.
pub const PYTHON_VERSION: i64 = 14;
/// A versão da análise feita aqui. Sobe quando um número muda de significado.
pub const NATIVE_VERSION: i64 = 1;
/// Quanto tempo a análise de uma faixa online vale.
pub const REMOTE_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub type Result<T> = rusqlite::Result<T>;

/// O caminho de um arquivo como o Python o grava (`str(path.resolve())`).
pub fn resolved(path: &Path) -> String {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = full.to_string_lossy().into_owned();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => rest.to_owned(),
        _ => text,
    }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |time| time.as_secs_f64())
}

/// Tamanho e data de modificação (em nanossegundos), como o Python os lê.
fn signature(path: &Path) -> std::io::Result<(i64, i64)> {
    let metadata = std::fs::metadata(path)?;
    let modified = metadata.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
    Ok((metadata.len() as i64, modified.as_nanos() as i64))
}

fn decode(payload: &str) -> Option<AudioAnalysis> {
    serde_json::from_str(payload).ok()
}

fn encode(analysis: &AudioAnalysis) -> String {
    serde_json::to_string(analysis).unwrap_or_else(|_| "{}".to_owned())
}

#[derive(Debug, Clone)]
pub struct AnalysisCache {
    path: PathBuf,
}

impl AnalysisCache {
    /// Abre o cache, criando o arquivo e as tabelas se faltarem.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let cache = Self { path };
        let db = cache.connect()?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS analysis (path TEXT PRIMARY KEY, size INTEGER, mtime_ns INTEGER, version INTEGER, payload TEXT);
             CREATE TABLE IF NOT EXISTS remote_analysis (media_key TEXT, version INTEGER, saved_at REAL, payload TEXT, PRIMARY KEY(media_key, version));
             CREATE TABLE IF NOT EXISTS native_analysis (path TEXT, version INTEGER, size INTEGER, mtime_ns INTEGER, payload TEXT, PRIMARY KEY(path, version));",
        )?;
        Ok(cache)
    }

    fn connect(&self) -> Result<Connection> {
        let db = Connection::open(&self.path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        Ok(db)
    }

    /// A análise guardada de um arquivo, se ele não mudou desde então.
    pub fn get(&self, media_path: &Path) -> Result<Option<AudioAnalysis>> {
        let Ok((size, mtime_ns)) = signature(media_path) else { return Ok(None) };
        let key = resolved(media_path);
        let db = self.connect()?;
        let native: Option<String> = db
            .query_row(
                "SELECT payload FROM native_analysis WHERE path=?1 AND version=?2 AND size=?3 AND mtime_ns=?4",
                params![key, NATIVE_VERSION, size, mtime_ns],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(analysis) = native.as_deref().and_then(decode) {
            return Ok(Some(analysis));
        }
        let python: Option<String> = db
            .query_row(
                "SELECT payload FROM analysis WHERE path=?1 AND size=?2 AND mtime_ns=?3 AND version=?4",
                params![key, size, mtime_ns, PYTHON_VERSION],
                |row| row.get(0),
            )
            .optional()?;
        Ok(python.as_deref().and_then(decode))
    }

    pub fn put(&self, media_path: &Path, analysis: &AudioAnalysis) -> Result<()> {
        let Ok((size, mtime_ns)) = signature(media_path) else { return Ok(()) };
        self.connect()?.execute(
            "INSERT OR REPLACE INTO native_analysis (path, version, size, mtime_ns, payload) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![resolved(media_path), NATIVE_VERSION, size, mtime_ns, encode(analysis)],
        )?;
        Ok(())
    }

    /// A análise de uma mídia online, se tem menos de `max_age`.
    pub fn get_remote(&self, media_key: &str, max_age: Duration) -> Result<Option<AudioAnalysis>> {
        let db = self.connect()?;
        for version in [NATIVE_VERSION, PYTHON_VERSION] {
            let row: Option<(f64, String)> = db
                .query_row(
                    "SELECT saved_at, payload FROM remote_analysis WHERE media_key=?1 AND version=?2",
                    params![media_key, version],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            if let Some((saved_at, payload)) = row {
                if now() - saved_at <= max_age.as_secs_f64() {
                    if let Some(analysis) = decode(&payload) {
                        return Ok(Some(analysis));
                    }
                }
            }
        }
        Ok(None)
    }

    pub fn put_remote(&self, media_key: &str, analysis: &AudioAnalysis) -> Result<()> {
        self.connect()?.execute(
            "INSERT OR REPLACE INTO remote_analysis VALUES (?1, ?2, ?3, ?4)",
            params![media_key, NATIVE_VERSION, now(), encode(analysis)],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AudioAnalysis {
        AudioAnalysis {
            musical_key: Some("C".into()),
            entry_ms: Some(1000),
            ..AudioAnalysis::new(120.0, vec![0, 500, 1000], 0.8, 0.5)
        }
    }

    #[test]
    fn round_trips_a_local_analysis() {
        let folder = tempfile::tempdir().unwrap();
        let media = folder.path().join("song.mp3");
        std::fs::write(&media, b"not really audio").unwrap();
        let cache = AnalysisCache::open(folder.path().join(FILE_NAME)).unwrap();
        assert_eq!(cache.get(&media).unwrap(), None);
        cache.put(&media, &sample()).unwrap();
        assert_eq!(cache.get(&media).unwrap(), Some(sample()));
    }

    #[test]
    fn a_changed_file_misses_the_cache() {
        let folder = tempfile::tempdir().unwrap();
        let media = folder.path().join("song.mp3");
        std::fs::write(&media, b"one").unwrap();
        let cache = AnalysisCache::open(folder.path().join(FILE_NAME)).unwrap();
        cache.put(&media, &sample()).unwrap();
        std::fs::write(&media, b"longer content now").unwrap();
        assert_eq!(cache.get(&media).unwrap(), None);
    }

    #[test]
    fn reads_the_rows_written_by_the_python_version() {
        let folder = tempfile::tempdir().unwrap();
        let media = folder.path().join("song.flac");
        std::fs::write(&media, b"audio").unwrap();
        let cache = AnalysisCache::open(folder.path().join(FILE_NAME)).unwrap();
        let (size, mtime_ns) = signature(&media).unwrap();
        let payload = r#"{"bpm": 128.0, "beats_ms": [10, 478], "confidence": 0.6, "energy": 0.7}"#;
        let db = cache.connect().unwrap();
        db.execute(
            "INSERT OR REPLACE INTO analysis VALUES (?1, ?2, ?3, ?4, ?5)",
            params![resolved(&media), size, mtime_ns, PYTHON_VERSION, payload],
        )
        .unwrap();
        let found = cache.get(&media).unwrap().unwrap();
        assert_eq!(found.bpm, 128.0);
        assert_eq!(found.beats_ms, vec![10, 478]);
        // Escrever aqui não apaga a linha do Python.
        cache.put(&media, &sample()).unwrap();
        let count: i64 = db.query_row("SELECT COUNT(*) FROM analysis", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn a_native_row_wins_over_the_python_one() {
        let folder = tempfile::tempdir().unwrap();
        let media = folder.path().join("a.wav");
        std::fs::write(&media, b"audio").unwrap();
        let cache = AnalysisCache::open(folder.path().join(FILE_NAME)).unwrap();
        let (size, mtime_ns) = signature(&media).unwrap();
        cache
            .connect()
            .unwrap()
            .execute(
                "INSERT INTO analysis VALUES (?1, ?2, ?3, ?4, '{\"bpm\": 90}')",
                params![resolved(&media), size, mtime_ns, PYTHON_VERSION],
            )
            .unwrap();
        cache.put(&media, &sample()).unwrap();
        assert_eq!(cache.get(&media).unwrap().unwrap().bpm, 120.0);
    }

    #[test]
    fn remote_analyses_expire() {
        let folder = tempfile::tempdir().unwrap();
        let cache = AnalysisCache::open(folder.path().join(FILE_NAME)).unwrap();
        assert_eq!(cache.get_remote("https://example.test/a", REMOTE_MAX_AGE).unwrap(), None);
        cache.put_remote("https://example.test/a", &sample()).unwrap();
        assert_eq!(cache.get_remote("https://example.test/a", REMOTE_MAX_AGE).unwrap(), Some(sample()));
        cache.connect().unwrap().execute("UPDATE remote_analysis SET saved_at = saved_at - 864000", []).unwrap();
        assert_eq!(cache.get_remote("https://example.test/a", REMOTE_MAX_AGE).unwrap(), None);
    }

    #[test]
    fn a_missing_file_has_no_analysis() {
        let folder = tempfile::tempdir().unwrap();
        let cache = AnalysisCache::open(folder.path().join(FILE_NAME)).unwrap();
        assert_eq!(cache.get(&folder.path().join("nope.mp3")).unwrap(), None);
    }
}
