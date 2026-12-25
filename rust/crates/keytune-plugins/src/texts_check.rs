//! Confere se cada texto em português deste crate existe no catálogo do Python
//! (`locale/keytune.pot`). Um texto fora do catálogo não tem tradução e, em geral,
//! quer dizer que a frase ficou diferente da original.

use std::fs;
use std::path::Path;

/// Frases que só existem na versão em Rust.
const ONLY_HERE: &[&str] = &[
    "O plugin {name} roda dentro do processo do player e só funciona na versão em Python do KeyTune.",
    "Estes plugins rodam dentro do processo do player e só funcionam na versão em Python do KeyTune: {names}.",
    "Esta função ainda não está na versão em Rust.",
    "Só na versão em Python",
    "Não foi possível encontrar o Python 3.10 ou mais novo. Instale o Python, ou indique o programa na variável de ambiente KEYTUNE_PYTHON, para usar plugins em Python.",
];

/// Lê um texto entre aspas a partir de `source[start..]` (o `"` de abertura já passou).
fn string_literal(source: &str, start: usize) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut chars = source[start..].char_indices();
    while let Some((offset, c)) = chars.next() {
        match c {
            '"' => return Some((text, start + offset + 1)),
            '\\' => match chars.next()?.1 {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                other => text.push(other),
            },
            other => text.push(other),
        }
    }
    None
}

/// Os textos passados a `tr(`, `tr!(` e `trn(` (os dois primeiros argumentos).
fn texts_in(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for name in ["tr(", "tr!(", "trn("] {
        let mut from = 0;
        while let Some(position) = source[from..].find(name) {
            let at = from + position;
            from = at + name.len();
            let before = source[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let rest = source[from..].trim_start();
            let Some(after_quote) = rest.strip_prefix('"') else { continue };
            let start = source.len() - after_quote.len();
            let Some((first, end)) = string_literal(source, start) else { continue };
            found.push(first);
            if name == "trn(" {
                let tail = source[end..].trim_start().strip_prefix(',').map(str::trim_start);
                if let Some(second) = tail.and_then(|tail| tail.strip_prefix('"')) {
                    let start = source.len() - second.len();
                    if let Some((plural, _)) = string_literal(source, start) {
                        found.push(plural);
                    }
                }
            }
        }
    }
    found
}

fn rust_files(folder: &Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") && !path.ends_with("texts_check.rs") {
            files.push(path);
        }
    }
}

#[test]
fn every_text_exists_in_the_python_catalog() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let template = fs::read_to_string(root.join("../../../locale/keytune.pot")).unwrap();
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    let mut missing = Vec::new();
    for path in files {
        for text in texts_in(&fs::read_to_string(&path).unwrap()) {
            let quoted = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t");
            let known = template.contains(&format!("msgid \"{quoted}\""))
                || template.contains(&format!("msgid_plural \"{quoted}\""));
            // Textos longos ficam em várias linhas no catálogo.
            let multiline = quoted.len() > 70
                && template.contains(&format!(
                    "\"{}",
                    &quoted[..quoted.char_indices().nth(40).map_or(quoted.len(), |(index, _)| index)]
                ));
            if !text.is_empty() && !known && !multiline && !ONLY_HERE.contains(&text.as_str()) {
                missing.push(format!("{}: {text}", path.file_name().unwrap().to_string_lossy()));
            }
        }
    }
    assert!(missing.is_empty(), "textos fora do catálogo:\n{}", missing.join("\n"));
}

#[test]
fn the_text_reader_understands_the_macros() {
    let source = "let a = tr(\"Um\"); let b = tr!(\"Dois {x}\", x = 1); let c = trn(\"Um item\", \"{count} itens\", 2); let d = other_tr(\"Nao\");";
    assert_eq!(texts_in(source), ["Um", "Dois {x}", "Um item", "{count} itens"]);
}
