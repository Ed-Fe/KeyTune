//! O histórico de mudanças, um arquivo por versão em `docs/changelog`.
//!
//! `2.1.0.md` é o texto em português (idioma de origem); `2.1.0.en.md` e
//! `2.1.0.es.md` são as traduções. `unreleased.md` guarda o que ainda não foi
//! lançado e não vai para o pacote.
//!
//! Igual a `changelog/service.py`, `changelog_topics.py` e a
//! `release_notes_to_plain_text` de `update/service.py`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use keytune_core::i18n::{SOURCE_LANGUAGE, tr};
use regex::Regex;

use crate::docs;
use crate::pytext::{splitlines, strip_bold, strip_marks_after_non_word};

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

fn topic_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^[ \t]{0,3}(#{3,6})[ \t]+(.+?)(?:[ \t]+#+)?[ \t]*$")
}

fn version_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^[ \t]{0,3}#{1,2}[ \t]+")
}

fn fence_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^[ \t]{0,3}(`{3,}|~{3,})")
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

/// Um tópico das notas: o título, as linhas dele e os tópicos de dentro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Topic {
    pub title: String,
    pub lines: Vec<String>,
    pub children: Vec<Topic>,
}

impl Topic {
    pub fn new(title: &str, lines: &[&str]) -> Self {
        Self {
            title: title.to_owned(),
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            children: Vec::new(),
        }
    }

    pub fn body(&self) -> String {
        self.lines.join("\n").trim().to_owned()
    }

    /// O título na árvore: sem marcas do Markdown.
    pub fn display_title(&self) -> String {
        let plain = release_notes_to_plain_text(&self.title);
        if plain.is_empty() { self.title.clone() } else { plain }
    }

    /// O texto lido ao escolher o tópico; `empty` quando não há nada a ler.
    pub fn display_text(&self, empty: &str) -> String {
        let text = release_notes_to_plain_text(&self.body());
        if text.is_empty() && !self.children.is_empty() {
            return tr("Abra este item na árvore e escolha um tópico para ler as mudanças.");
        }
        if text.is_empty() { empty.to_owned() } else { text }
    }
}

struct Node {
    topic: Topic,
    children: Vec<usize>,
}

fn build(nodes: &[Node], index: usize) -> Topic {
    let mut topic = nodes[index].topic.clone();
    topic.children = nodes[index].children.iter().map(|child| build(nodes, *child)).collect();
    topic
}

/// A estrutura das notas: cada `###` ou mais fundo abre um tópico, dentro do anterior que for mais raso.
pub fn parse_topics(markdown: &str) -> Topic {
    let mut nodes = vec![Node { topic: Topic::default(), children: Vec::new() }];
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    let mut fence = String::new();
    for line in splitlines(markdown) {
        if let Some(marker) = fence_pattern().captures(line) {
            let run = &marker[1];
            let end = marker.get(0).map_or(0, |whole| whole.end());
            if fence.is_empty() {
                fence = run.to_owned();
            } else if run.starts_with(&fence[..1]) && run.len() >= fence.len() && line[end..].trim().is_empty() {
                fence.clear();
            }
            push_line(&mut nodes, &stack, line);
            continue;
        }
        let heading = if fence.is_empty() { topic_pattern().captures(line) } else { None };
        match heading.filter(|found| !found[2].trim().is_empty()) {
            Some(found) => {
                let level = found[1].len();
                while stack.last().is_some_and(|(open, _)| *open >= level) {
                    stack.pop();
                }
                nodes.push(Node {
                    topic: Topic { title: found[2].trim().to_owned(), ..Topic::default() },
                    children: Vec::new(),
                });
                let created = nodes.len() - 1;
                if let Some((_, parent)) = stack.last() {
                    nodes[*parent].children.push(created);
                }
                stack.push((level, created));
            }
            None if !fence.is_empty() || !version_pattern().is_match(line) => push_line(&mut nodes, &stack, line),
            None => {}
        }
    }
    build(&nodes, 0)
}

fn push_line(nodes: &mut [Node], stack: &[(usize, usize)], line: &str) {
    if let Some((_, current)) = stack.last() {
        nodes[*current].topic.lines.push(line.to_owned());
    }
}

/// As notas de uma versão em texto simples, sem as marcas do Markdown.
pub fn release_notes_to_plain_text(notes: &str) -> String {
    static STEPS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let text = notes.trim();
    if text.is_empty() {
        return String::new();
    }
    let steps = STEPS.get_or_init(|| {
        [
            (r"(?m)^[ \t]{0,3}#{1,6}[ \t]*", ""),
            (r"(?m)^\s*>\s?", ""),
            (r"(?m)^\s*```.*$", ""),
            (r"\[([^\]]+)\]\(([^)]+)\)", "${1} (${2})"),
            (r"`([^`\r\n]+)`", "${1}"),
        ]
        .into_iter()
        .map(|(source, replacement)| (Regex::new(source).expect("regex das notas"), replacement))
        .collect()
    });
    let mut text = text.to_owned();
    for (expression, replacement) in steps {
        text = expression.replace_all(&text, *replacement).into_owned();
    }
    let text = strip_bold(&text);
    let text = strip_marks_after_non_word(&text);
    static VERSION: OnceLock<Regex> = OnceLock::new();
    let text = pattern(&VERSION, r"(?m)^\[(\d+(?:\.\d+)*)\]").replace_all(&text, "${1}").into_owned();
    splitlines(&text).iter().map(|line| line.trim_end()).collect::<Vec<_>>().join("\n").trim().to_owned()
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
    fn labels_say_what_each_version_is() {
        let mut entry = ChangelogEntry { version: "3.0.0".into(), date: "2026-12-05".into(), path: PathBuf::new() };
        assert_eq!(entry.label(), "3.0.0 (2026-12-05)");
        entry.date.clear();
        assert_eq!(entry.label(), "3.0.0");
        entry.version = UNRELEASED.into();
        assert_eq!(entry.label(), "Não lançado");
    }

    #[test]
    fn groups_use_heading_level_and_keep_their_own_text() {
        let topics = parse_topics(
            "Notas de teste.\n\n## [3.0.0] - 2026-12-05\n\nIntrodução.\n\n### Adicionado\n\nNota geral.\n\n\
             #### Reprodução\n- Mude uma opção.\n  Continue por aqui.\n\n#### KeyTube\n- Outro item.\n\n\
             ### Corrigido\n- Uma falha.",
        );
        assert!(topics.body().contains("Notas de teste.\n\n"));
        assert!(topics.body().contains("Introdução."));
        assert!(!topics.body().contains("3.0.0"));
        let [added, fixed] = &topics.children[..] else { panic!("{:?}", topics.children) };
        assert_eq!((added.title.as_str(), added.body().as_str()), ("Adicionado", "Nota geral."));
        let names: Vec<&str> = added.children.iter().map(|child| child.title.as_str()).collect();
        assert_eq!(names, ["Reprodução", "KeyTube"]);
        assert!(added.children[0].body().contains("\n  Continue por aqui."));
        assert_eq!((fixed.title.as_str(), fixed.body().as_str()), ("Corrigido", "- Uma falha."));
    }

    #[test]
    fn flat_notes_still_read_as_plain_notes() {
        let markdown = "Resumo antigo.\n\n- Primeira mudança.\n- Segunda mudança.";
        let topics = parse_topics(markdown);
        assert_eq!(topics.body(), markdown);
        assert!(topics.children.is_empty());
    }

    #[test]
    fn fenced_headings_do_not_create_topics() {
        let topics = parse_topics("### Código C#\n~~~markdown\n### Literal\n~~~\n\n### A seguir ###\nTexto");
        let names: Vec<&str> = topics.children.iter().map(|topic| topic.title.as_str()).collect();
        assert_eq!(names, ["Código C#", "A seguir"]);
        assert!(topics.children[0].body().contains("### Literal"));
    }

    #[test]
    fn plain_text_drops_the_marks() {
        assert_eq!(release_notes_to_plain_text(""), "");
        assert_eq!(release_notes_to_plain_text("   \n "), "");
        let notes = "## [2.0.0] - 2026-01-01\n\n### Novo\n\n- **Negrito**: use `Ctrl+O`, veja [o manual](https://x.org/a).\n- Um *itálico* e snake_case.\n> citação\n";
        assert_eq!(
            release_notes_to_plain_text(notes),
            "2.0.0 - 2026-01-01\n\nNovo\n\n- Negrito: use Ctrl+O, veja o manual (https://x.org/a).\n- Um itálico e snake_case.\ncitação"
        );
        assert_eq!(release_notes_to_plain_text("[1.2.3] lançado"), "1.2.3 lançado");
    }

    #[test]
    fn the_title_of_a_topic_loses_its_marks() {
        let topic = Topic::new("**Novo** em `Ctrl+O`", &[]);
        assert_eq!(topic.display_title(), "Novo em Ctrl+O");
        assert_eq!(Topic::new("", &[]).display_title(), "");
    }

    #[test]
    fn a_topic_without_text_points_at_its_children() {
        let mut parent = Topic::new("Pai", &[""]);
        assert_eq!(parent.display_text("Vazio."), "Vazio.");
        parent.children.push(Topic::new("Filho", &["texto"]));
        assert_eq!(parent.display_text("Vazio."), "Abra este item na árvore e escolha um tópico para ler as mudanças.");
        assert_eq!(parent.children[0].display_text("Vazio."), "texto");
    }

    #[test]
    fn real_changelogs_are_listed_and_readable() {
        let folder = PathBuf::from(format!("{}/../../../docs/changelog", env!("CARGO_MANIFEST_DIR")));
        for language in ["pt_BR", "en", "es"] {
            let entries = list_entries(language, &[folder.clone()]);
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
