//! Leitura e gravação dos arquivos JSON do KeyTune.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde_json::Value;

/// O conteúdo do arquivo, ou `None` se ele não existe ou está estragado.
pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Grava num arquivo ao lado e troca: uma queda no meio não estraga o que havia.
pub fn write_json(path: &Path, value: &Value) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    let mut file = fs::File::create(&temporary)?;
    file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

/// Copia uma única vez os dados do Python, antes de o Rust gravar por cima.
///
/// Devolve `true` quando a cópia foi feita agora.
pub fn backup_once(folder: &Path) -> io::Result<bool> {
    const FILES: [&str; 12] = [
        "settings.json",
        "session.json",
        "bookmarks.json",
        "smart_library.db",
        "smart_library.db-wal",
        "ytmusic_browser.json",
        "ytmusic_cookies.txt",
        "youtube_music_feedback.json",
        "youtube_notifications.json",
        "link_router.json",
        "autodj-analysis.db",
        "autodj-analysis.db-wal",
    ];
    let backup = folder.join("backup-python");
    if backup.exists() || !FILES.iter().any(|name| folder.join(name).is_file()) {
        return Ok(false);
    }
    // A pasta só ganha o nome final com a cópia completa.
    let partial = folder.join("backup-python.tmp");
    if partial.exists() {
        fs::remove_dir_all(&partial)?;
    }
    fs::create_dir_all(&partial)?;
    for name in FILES {
        let source = folder.join(name);
        if source.is_file() {
            fs::copy(&source, partial.join(name))?;
        }
    }
    fs::rename(&partial, &backup)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn write_replaces_and_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.json");
        write_json(&path, &json!({"b": 1, "a": "ção"})).unwrap();
        write_json(&path, &json!({"b": 2})).unwrap();
        assert_eq!(read_json(&path), Some(json!({"b": 2})));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn backup_runs_once() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!backup_once(folder.path()).unwrap());
        fs::write(folder.path().join("settings.json"), "original").unwrap();
        assert!(backup_once(folder.path()).unwrap());
        fs::write(folder.path().join("settings.json"), "mudado").unwrap();
        assert!(!backup_once(folder.path()).unwrap());
        let copy = fs::read_to_string(folder.path().join("backup-python/settings.json")).unwrap();
        assert_eq!(copy, "original");
    }

    #[test]
    fn backup_copies_every_file_of_a_python_install_and_leaves_the_originals_alone() {
        let folder = tempfile::tempdir().unwrap();
        let python_files = [
            ("settings.json", "{\"language\": \"en\"}"),
            ("session.json", "{}"),
            ("ytmusic_cookies.txt", "# Netscape"),
            ("youtube_notifications.json", "[]"),
            ("link_router.json", "{\"prog_id\": \"MSEdgeHTM\"}"),
            ("autodj-analysis.db", "sqlite"),
        ];
        for (name, content) in python_files {
            fs::write(folder.path().join(name), content).unwrap();
        }
        assert!(backup_once(folder.path()).unwrap());
        for (name, content) in python_files {
            assert_eq!(fs::read_to_string(folder.path().join(name)).unwrap(), content, "{name} mudou");
            assert_eq!(fs::read_to_string(folder.path().join("backup-python").join(name)).unwrap(), content, "{name}");
        }
        // A pasta de cópia não fica pela metade.
        assert!(!folder.path().join("backup-python.tmp").exists());
    }
}
