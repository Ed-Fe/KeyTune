//! A anotação de que uma atualização foi entregue ao instalador (`pending_update.json`).
//!
//! No próximo início, `take_failed_update` compara com a versão em execução para
//! saber se o instalador concluiu o trabalho.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::channels::{is_newer_version, normalize_version};

const FILE_NAME: &str = "pending_update.json";

/// Uma atualização que não se completou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingUpdate {
    pub target_version: String,
    pub current_version: String,
}

fn path(storage: &Path) -> PathBuf {
    storage.join(FILE_NAME)
}

/// Anota a versão que o instalador deve deixar. Falhar ao gravar não impede a atualização.
pub fn record(storage: &Path, target_version: &str, current_version: &str) {
    let data = json!({
        "target_version": normalize_version(target_version),
        "from_version": normalize_version(current_version),
    });
    let _ = std::fs::create_dir_all(storage);
    let _ = std::fs::write(path(storage), data.to_string());
}

pub fn clear(storage: &Path) {
    let _ = std::fs::remove_file(path(storage));
}

/// Lê e apaga a anotação; devolve os dados só se a atualização não se completou.
pub fn take_failed_update(storage: &Path, current_version: &str) -> Option<PendingUpdate> {
    let data: Value = serde_json::from_slice(&std::fs::read(path(storage)).ok()?).ok()?;
    clear(storage);
    let target = data.get("target_version").and_then(Value::as_str).map(normalize_version).unwrap_or_default();
    let current = normalize_version(current_version);
    if target.is_empty() || !is_newer_version(&target, &current) {
        return None;
    }
    Some(PendingUpdate { target_version: target, current_version: current })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_marker_means_nothing_to_report() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(take_failed_update(folder.path(), "3.0.0"), None);
    }

    #[test]
    fn marker_for_newer_version_reports_failure_once() {
        let folder = tempfile::tempdir().unwrap();
        record(folder.path(), "2.4.0", "2.3.1");
        let failed = take_failed_update(folder.path(), "2.3.1").unwrap();
        assert_eq!((failed.target_version.as_str(), failed.current_version.as_str()), ("2.4.0", "2.3.1"));
        assert_eq!(take_failed_update(folder.path(), "2.3.1"), None);
    }

    #[test]
    fn marker_for_installed_version_is_discarded() {
        let folder = tempfile::tempdir().unwrap();
        record(folder.path(), "v2.4.0", "2.3.1");
        assert_eq!(take_failed_update(folder.path(), "2.4.0"), None);
        assert!(!folder.path().join(FILE_NAME).exists());
    }

    #[test]
    fn pending_update_to_an_alpha_is_compared_with_prerelease() {
        let folder = tempfile::tempdir().unwrap();
        record(folder.path(), "v2.7.0-alpha.5", "2.7.0-alpha.4");
        assert_eq!(take_failed_update(folder.path(), "2.7.0-alpha.4").unwrap().target_version, "2.7.0-alpha.5");
        record(folder.path(), "v2.7.0-alpha.5", "2.7.0-alpha.4");
        assert_eq!(take_failed_update(folder.path(), "2.7.0-alpha.5"), None);
    }

    #[test]
    fn a_damaged_marker_is_ignored() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join(FILE_NAME), "isto não é json").unwrap();
        assert_eq!(take_failed_update(folder.path(), "3.0.0"), None);
    }
}
