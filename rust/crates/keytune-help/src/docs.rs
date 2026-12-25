//! Onde ficam os documentos (manual, créditos, histórico) e como abrir um link
//! que o próprio KeyTune mostra. Igual a `manual/service.py` e `links.py`.

use std::path::{Component, Path, PathBuf};

use keytune_core::i18n::SOURCE_LANGUAGE;

/// As pastas `docs` onde procurar: ao lado do programa, no repositório e na pasta atual.
pub fn directories() -> Vec<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("docs")));
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs");
    let current = std::env::current_dir().ok().map(|folder| folder.join("docs"));
    let mut unique: Vec<PathBuf> = Vec::new();
    for folder in beside.into_iter().chain([repository]).chain(current) {
        if !unique.contains(&folder) {
            unique.push(folder);
        }
    }
    unique
}

fn is_translation(language: &str) -> bool {
    !language.is_empty() && language != SOURCE_LANGUAGE
}

/// Onde procurar o manual: o idioma ativo primeiro, depois o texto em português.
pub fn manual_candidates(language: &str, folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut names = Vec::new();
    if is_translation(language) {
        names.push(format!("manual.{language}.md"));
    }
    names.push("manual.md".to_owned());
    names.iter().flat_map(|name| folders.iter().map(move |folder| folder.join(name))).collect()
}

/// O `manual.html` gerado na release (o do idioma ativo primeiro), se existir.
pub fn manual_html(language: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    manual_candidates(language, folders).into_iter().map(|path| path.with_extension("html")).find(|path| path.is_file())
}

/// Os nomes de um documento, o do idioma ativo antes do português, o HTML antes do Markdown.
pub fn localized_names(stem: &str, language: &str) -> Vec<String> {
    let mut names = Vec::new();
    if is_translation(language) {
        names.push(format!("{stem}.{language}.html"));
        names.push(format!("{stem}.{language}.md"));
    }
    names.push(format!("{stem}.html"));
    names.push(format!("{stem}.md"));
    names
}

/// O primeiro arquivo de um documento que existe nas pastas.
pub fn find_document(stem: &str, language: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    localized_names(stem, language)
        .iter()
        .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
        .find(|path| path.is_file())
}

/// O endereço percentual de um caminho de arquivo.
pub fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy();
    // O prefixo `\\?\` do Windows não entra no endereço.
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text).replace('\\', "/");
    let mut address = String::from("file:///");
    let (drive, rest) = match text.split_once(':') {
        Some((drive, rest)) if drive.len() == 1 => (format!("{drive}:"), rest.to_owned()),
        _ => (String::new(), text.trim_start_matches('/').to_owned()),
    };
    address.push_str(&drive);
    address.push_str(&percent_encode(&rest));
    address
}

fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/_.-~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Parte de `target` antes de `?` ou `#`.
fn link_path(target: &str) -> &str {
    target.split(['?', '#']).next().unwrap_or_default()
}

/// O esquema de um endereço (`https` em `https://…`), se houver um.
fn scheme(target: &str) -> Option<&str> {
    let (scheme, _) = target.split_once(':')?;
    let mut characters = scheme.chars();
    let valid = characters.next().is_some_and(|c| c.is_ascii_alphabetic())
        && characters.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    valid.then_some(scheme)
}

/// O endereço que o navegador deve abrir para `target`, ou `None` se o link não vale.
///
/// Só passam `http` e `https` e arquivos que estão dentro das pastas de documentação.
/// Um `.md` abre na versão `.html` da release, quando ela existe.
pub fn resolve_link(target: &str, folders: &[PathBuf]) -> Option<String> {
    let target = target.trim();
    if target.is_empty() || target.starts_with('#') {
        return None;
    }
    if let Some(scheme) = scheme(target) {
        let web = matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https");
        let has_host = target[scheme.len() + 1..].strip_prefix("//").is_some_and(|rest| !rest.is_empty());
        return (web && has_host).then(|| target.to_owned());
    }
    let relative = Path::new(link_path(target));
    let escapes = relative.is_absolute()
        || relative.has_root()
        || relative.components().any(|part| matches!(part, Component::ParentDir | Component::Prefix(_)));
    if escapes || relative.as_os_str().is_empty() {
        return None;
    }
    let mut candidates = Vec::new();
    if relative.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("md")) {
        candidates.push(relative.with_extension("html"));
    }
    candidates.push(relative.to_path_buf());
    for folder in folders {
        for candidate in &candidates {
            let path = folder.join(candidate);
            if path.is_file() {
                return Some(file_uri(&path.canonicalize().unwrap_or(path)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_prefers_the_active_language() {
        let folders = [PathBuf::from("a"), PathBuf::from("b")];
        let names: Vec<_> =
            manual_candidates("en", &folders).iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(names, ["a/manual.en.md", "b/manual.en.md", "a/manual.md", "b/manual.md"]);
        let source: Vec<_> =
            manual_candidates("pt_BR", &folders).iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(source, ["a/manual.md", "b/manual.md"]);
    }

    #[test]
    fn document_names_try_html_before_markdown() {
        assert_eq!(
            localized_names("credits", "es"),
            ["credits.es.html", "credits.es.md", "credits.html", "credits.md"]
        );
        assert_eq!(localized_names("credits", "pt_BR"), ["credits.html", "credits.md"]);
    }

    #[test]
    fn finds_the_translated_document_first() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("credits.md"), "pt").unwrap();
        std::fs::write(folder.path().join("credits.en.md"), "en").unwrap();
        let folders = [folder.path().to_path_buf()];
        assert_eq!(find_document("credits", "en", &folders), Some(folder.path().join("credits.en.md")));
        assert_eq!(find_document("credits", "pt_BR", &folders), Some(folder.path().join("credits.md")));
        assert_eq!(find_document("manual", "en", &folders), None);
    }

    #[test]
    fn html_manual_follows_the_language() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("manual.html"), "").unwrap();
        let folders = [folder.path().to_path_buf()];
        assert_eq!(manual_html("en", &folders), Some(folder.path().join("manual.html")));
        std::fs::write(folder.path().join("manual.en.html"), "").unwrap();
        assert_eq!(manual_html("en", &folders), Some(folder.path().join("manual.en.html")));
        assert_eq!(manual_html("pt_BR", &[PathBuf::from("nao-existe")]), None);
    }

    #[test]
    fn only_web_addresses_and_known_files_open() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("plugins.html"), "").unwrap();
        std::fs::write(folder.path().join("outro.txt"), "").unwrap();
        let folders = [folder.path().to_path_buf()];
        assert_eq!(resolve_link("https://music.youtube.com/", &folders).as_deref(), Some("https://music.youtube.com/"));
        assert_eq!(resolve_link("HTTP://exemplo.com", &folders).as_deref(), Some("HTTP://exemplo.com"));
        assert_eq!(resolve_link("ftp://exemplo.com", &folders), None);
        assert_eq!(resolve_link("javascript:alert(1)", &folders), None);
        assert_eq!(resolve_link("https://", &folders), None);
        assert_eq!(resolve_link("#ancora", &folders), None);
        assert_eq!(resolve_link("", &folders), None);
        assert_eq!(resolve_link("../segredo.txt", &folders), None);
        assert_eq!(resolve_link("naoexiste.md", &folders), None);
        let opened = resolve_link("plugins.md", &folders).unwrap();
        assert!(opened.starts_with("file:///") && opened.ends_with("/plugins.html"), "{opened}");
        assert!(resolve_link("outro.txt#parte", &folders).unwrap().ends_with("/outro.txt"));
    }

    #[test]
    fn file_addresses_are_percent_encoded() {
        assert_eq!(file_uri(Path::new(r"C:\Meus Documentos\a b.html")), "file:///C:/Meus%20Documentos/a%20b.html");
        assert_eq!(file_uri(Path::new(r"\\?\C:\docs\manual.html")), "file:///C:/docs/manual.html");
        assert_eq!(file_uri(Path::new("/tmp/é.html")), "file:///tmp/%C3%A9.html");
    }
}
