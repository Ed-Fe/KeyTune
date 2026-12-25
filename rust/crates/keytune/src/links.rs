//! Abrir no navegador um link que o próprio KeyTune mostra (`links.py` do Python).
//!
//! Só abre endereços `http`/`https` e arquivos que ficam dentro das pastas de
//! documentação indicadas; qualquer outra coisa é recusada. Um arquivo `.md` abre
//! na versão `.html` que a release gera, quando ela existe.

use std::path::{Component, Path, PathBuf};

use wxdragon::utils::{BrowserLaunchFlags, launch_default_browser};

/// O endereço (`scheme://servidor...`) se é web com servidor.
fn web_address(target: &str) -> Option<&str> {
    let (scheme, rest) = target.split_once("://")?;
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    let server = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (web && !server.is_empty()).then_some(target)
}

/// Se o texto começa com um esquema (`algo:`), como `mailto:` ou `file:`.
fn has_scheme(target: &str) -> bool {
    let Some((scheme, _)) = target.split_once(':') else { return false };
    let mut letters = scheme.chars();
    letters.next().is_some_and(|first| first.is_ascii_alphabetic())
        && letters.all(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(letter))
}

/// O endereço que o navegador deve abrir para `target`, ou `None` se não der.
pub fn resolve_link(target: &str, base_directories: &[PathBuf]) -> Option<String> {
    let target = target.trim();
    if target.is_empty() || target.starts_with('#') {
        return None;
    }
    // Um endereço do Windows (`C:\pasta`) não é um esquema.
    if has_scheme(target) && target.chars().nth(1) != Some(':') {
        return web_address(target).map(str::to_owned);
    }
    let path_part = target.split(['?', '#']).next().unwrap_or_default();
    let relative = Path::new(path_part);
    let climbs = relative.components().any(|part| matches!(part, Component::ParentDir));
    if relative.is_absolute() || relative.has_root() || climbs || path_part.is_empty() {
        return None;
    }
    let mut candidates = Vec::new();
    if relative.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("md")) {
        candidates.push(relative.with_extension("html"));
    }
    candidates.push(relative.to_path_buf());
    for directory in base_directories {
        for candidate in &candidates {
            let path = directory.join(candidate);
            if path.is_file() {
                let full = path.canonicalize().unwrap_or(path);
                return Some(file_uri(&full));
            }
        }
    }
    None
}

/// `file:///C:/pasta/arquivo.html`, com o que precisa de escape.
fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy();
    // O prefixo `\\?\` que o Windows põe nos caminhos completos não é do endereço.
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text).replace('\\', "/");
    let encoded: String = text
        .bytes()
        .map(|byte| match byte {
            b'/' | b':' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            byte if byte.is_ascii_alphanumeric() => (byte as char).to_string(),
            byte => format!("%{byte:02X}"),
        })
        .collect();
    if encoded.starts_with('/') { format!("file://{encoded}") } else { format!("file:///{encoded}") }
}

/// Abre `target` no navegador padrão; `false` se o link não vale ou não abriu.
pub fn open_link(target: &str, base_directories: &[PathBuf]) -> bool {
    resolve_link(target, base_directories)
        .is_some_and(|address| launch_default_browser(&address, BrowserLaunchFlags::Default))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_with_a_server_are_opened() {
        assert_eq!(resolve_link("https://example.com/a?b=1#c", &[]).as_deref(), Some("https://example.com/a?b=1#c"));
        assert_eq!(resolve_link("  HTTP://example.com ", &[]).as_deref(), Some("HTTP://example.com"));
        for refused in
            ["", "#topo", "ftp://example.com", "mailto:a@b.c", "file:///C:/x.html", "http://", "javascript:alert(1)"]
        {
            assert_eq!(resolve_link(refused, &[]), None, "{refused}");
        }
    }

    #[test]
    fn a_document_is_found_only_inside_the_given_folders() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("manual.html"), "<p>").unwrap();
        std::fs::write(folder.path().join("manual.md"), "#").unwrap();
        std::fs::write(folder.path().join("notas.txt"), "x").unwrap();
        let base = [folder.path().to_path_buf()];
        // O .md abre na versão .html da release.
        let manual = resolve_link("manual.md#instalacao", &base).unwrap();
        assert!(manual.starts_with("file:///") && manual.ends_with("/manual.html"), "{manual}");
        assert!(resolve_link("notas.txt", &base).unwrap().ends_with("/notas.txt"));
        assert_eq!(resolve_link("../fora.html", &base), None);
        assert_eq!(resolve_link("naoexiste.html", &base), None);
        assert_eq!(resolve_link("manual.md", &[]), None);
        assert_eq!(resolve_link("C:\\Windows\\system.ini", &base), None);
    }

    #[test]
    fn spaces_and_accents_in_a_path_are_escaped() {
        assert_eq!(file_uri(Path::new("C:\\Meus Docs\\ação.html")), "file:///C:/Meus%20Docs/a%C3%A7%C3%A3o.html");
        assert_eq!(file_uri(Path::new("/home/a b.html")), "file:///home/a%20b.html");
    }
}
