//! O histórico de mudanças, um arquivo por versão em `docs/changelog`.
//!
//! `2.1.0.md` é o texto em português (idioma de origem); `2.1.0.en.md` e
//! `2.1.0.es.md` são as traduções. `unreleased.md` guarda o que ainda não foi
//! lançado e não vai para o pacote.
//!
//! Igual a `changelog/service.py`. Os tópicos e o texto simples das notas são os
//! de `keytune_update::notes`, os mesmos da janela de atualização.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use keytune_core::i18n::{SOURCE_LANGUAGE, tr};
pub use keytune_update::notes::{Topic, parse_topics, release_notes_to_plain_text};
use regex::Regex;

use crate::docs;

pub const UNRELEASED: &str = "unreleased";

fn pattern(cell: &'static OnceLock<Regex>, source: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(source).expect("regex do histórico"))
}

fn file_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^(?P<version>\d+(?:\.\d+)*|unreleased)(?:\.(?P<language>[A-Za-z]+(?:_[A-Za-z]+)?))?\.md$")
}

fn date_heading_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^##\s*\[[^\]]+\](?:\s*-\s*(?P<date>\S+))?")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: String,
    pub path: PathBuf,
}

impl ChangelogEntry {
    pub fn is_unreleased(&self) -> bool {
        self.version == UNRELEASED
    }

    /// O Markdown do arquivo, como está: é dele que saem os tópicos.
    pub fn read_markdown(&self) -> std::io::Result<String> {
        std::fs::read_to_string(&self.path)
    }

    /// O texto do arquivo, sem as marcas do Markdown.
    pub fn read_text(&self) -> std::io::Result<String> {
        Ok(release_notes_to_plain_text(&std::fs::read_to_string(&self.path)?))
    }

    /// O nome da versão na árvore: "Não lançado", "3.0.0 (2026-12-05)" ou só "3.0.0".
    pub fn label(&self) -> String {
        if self.is_unreleased() {
            tr("Não lançado")
        } else if !self.date.is_empty() {
            keytune_core::tr!("{version} ({date})", version = self.version, date = self.date)
        } else {
            self.version.clone()
        }
    }
}

/// As pastas `docs/changelog` onde procurar.
pub fn directories() -> Vec<PathBuf> {
    docs::directories().into_iter().map(|folder| folder.join("changelog")).collect()
}

/// Versões disponíveis, da mais nova para a mais antiga, no idioma pedido.
///
/// Cada versão usa o arquivo do idioma ativo e, se ele não existir, o texto em
/// português. O que ainda não foi lançado vem primeiro.
pub fn list_entries(language: &str, folders: &[PathBuf]) -> Vec<ChangelogEntry> {
    folders.iter().map(|folder| entries_in(folder, language)).find(|entries| !entries.is_empty()).unwrap_or_default()
}

fn entries_in(folder: &Path, language: &str) -> Vec<ChangelogEntry> {
    let Ok(files) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut by_version: HashMap<String, HashMap<String, PathBuf>> = HashMap::new();
    for file in files.flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some(found) = file_pattern().captures(&name) else { continue };
        let file_language = found.name("language").map_or(SOURCE_LANGUAGE, |text| text.as_str());
        by_version.entry(found["version"].to_owned()).or_default().insert(file_language.to_owned(), file.path());
    }
    let mut entries: Vec<ChangelogEntry> = by_version
        .into_iter()
        .filter_map(|(version, mut files)| {
            let path = files.remove(language).or_else(|| files.remove(SOURCE_LANGUAGE))?;
            Some(ChangelogEntry { version, date: read_date(&path), path })
        })
        .collect();
    entries.sort_by(|a, b| {
        (b.is_unreleased(), version_key(&b.version)).cmp(&(a.is_unreleased(), version_key(&a.version)))
    });
    entries
}

fn version_key(version: &str) -> Vec<u64> {
    version.split('.').filter_map(|part| part.parse().ok()).collect()
}

fn read_date(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else { return String::new() };
    text.lines()
        .find_map(|line| date_heading_pattern().captures(line))
        .and_then(|found| found.name("date").map(|date| date.as_str().to_owned()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(folder: &Path, name: &str, text: &str) {
        std::fs::write(folder.join(name), text).unwrap();
    }

    fn sample() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "1.9.0.md", "## [1.9.0] - 2026-01-02\n\n### Adicionado\n\n- **Um**: texto.\n");
        write(folder.path(), "1.10.0.md", "## [1.10.0] - 2026-02-03\n\n### Corrigido\n\n- **Dois**: texto.\n");
        write(folder.path(), "1.10.0.en.md", "## [1.10.0] - 2026-02-03\n\n### Fixed\n\n- **Two**: text.\n");
        write(folder.path(), "unreleased.md", "## [Não lançado]\n\n### Adicionado\n\n- **Três**: texto.\n");
        folder
    }

    #[test]
    fn orders_newest_first_with_unreleased_on_top() {
        let folder = sample();
        let entries = list_entries("pt_BR", &[folder.path().to_path_buf()]);
        let versions: Vec<&str> = entries.iter().map(|entry| entry.version.as_str()).collect();
        assert_eq!(versions, ["unreleased", "1.10.0", "1.9.0"]);
        assert!(entries[0].is_unreleased());
        assert_eq!(entries[1].date, "2026-02-03");
        assert_eq!(entries[0].date, "");
    }

    #[test]
    fn uses_the_translation_when_it_exists_and_falls_back_to_portuguese() {
        let folder = sample();
        let entries = list_entries("en", &[folder.path().to_path_buf()]);
        let text = |version: &str| entries.iter().find(|e| e.version == version).unwrap().read_text().unwrap();
        assert!(text("1.10.0").contains("Fixed"));
        assert!(text("1.9.0").contains("Adicionado"));
    }

    #[test]
    fn missing_directory_gives_no_entries() {
        let folder = sample();
        assert!(list_entries("pt_BR", &[folder.path().join("nope")]).is_empty());
    }

    #[test]
    fn ignores_files_that_are_not_versions() {
        let folder = sample();
        write(folder.path(), "README.md", "# Notas\n");
        let entries = list_entries("pt_BR", &[folder.path().to_path_buf()]);
        assert!(entries.iter().all(|entry| entry.version != "README"));
        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn the_first_folder_with_entries_wins() {
        let empty = tempfile::tempdir().unwrap();
        let folder = sample();
        let entries = list_entries("pt_BR", &[empty.path().to_path_buf(), folder.path().to_path_buf()]);
        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn the_topics_come_from_the_markdown_and_not_from_the_plain_text() {
        let folder = sample();
        let entries = list_entries("pt_BR", &[folder.path().to_path_buf()]);
        let version = entries.iter().find(|entry| entry.version == "1.10.0").unwrap();
        let topics = parse_topics(&version.read_markdown().unwrap());
        assert_eq!(topics.children[0].title, "Corrigido");
        // Sem os `###`, a versão não tem mais tópicos para a árvore.
        assert!(parse_topics(&version.read_text().unwrap()).children.is_empty());
    }

    #[test]
    fn labels_say_what_each_version_is() {
        let mut entry = ChangelogEntry { version: "3.0.0".into(), date: "2026-12-05".into(), path: PathBuf::new() };
        assert_eq!(entry.label(), "3.0.0 (2026-12-05)");
        entry.date.clear();
        assert_eq!(entry.label(), "3.0.0");
        entry.version = UNRELEASED.into();
        assert_eq!(entry.label(), "Não lançado");
    }

    #[test]
    fn real_changelogs_are_listed_and_readable() {
        let folder = PathBuf::from(format!("{}/../../../docs/changelog", env!("CARGO_MANIFEST_DIR")));
        for language in ["pt_BR", "en", "es"] {
            let entries = list_entries(language, std::slice::from_ref(&folder));
            assert!(entries.len() > 10, "{language}");
            for entry in &entries {
                let text = entry.read_text().unwrap();
                assert!(
                    !text.contains("**") && !text.contains("](") && !text.contains('`'),
                    "{language} {}",
                    entry.version
                );
            }
            assert!(
                entries.iter().filter(|entry| !entry.is_unreleased()).all(|entry| !entry.date.is_empty()),
                "{language}"
            );
        }
    }
}
