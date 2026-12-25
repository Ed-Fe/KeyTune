//! Confere se cada texto da ajuda existe no catálogo de tradução do programa em Python.
//!
//! Faz o mesmo que `rust/tools/check_texts.py`, com a mesma lista de frases que só
//! existem em Rust (`rust/tools/only_here.json`): um texto fora do catálogo não
//! tem tradução e, em geral, quer dizer que a frase ficou diferente da original.

use std::collections::HashSet;
use std::path::Path;

use regex::Regex;

/// Frases que só existem na versão em Rust, a mesma lista de `check_texts.py`.
fn only_here() -> HashSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/only_here.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn unescape(text: &str) -> String {
    let mut result = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            result.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => result.push('\n'),
            Some('t') => result.push('\t'),
            Some(other) => result.push(other),
            None => result.push('\\'),
        }
    }
    result
}

fn catalog() -> HashSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../locale/keytune.pot");
    let text = std::fs::read_to_string(path).unwrap();
    let entry = Regex::new(r#"(?m)^(?:msgid|msgid_plural) ((?:"(?:[^"\\]|\\.)*"\s*)+)"#).unwrap();
    let part = Regex::new(r#""((?:[^"\\]|\\.)*)""#).unwrap();
    entry
        .captures_iter(&text)
        .map(|found| part.captures_iter(&found[1]).map(|piece| unescape(&piece[1])).collect::<String>())
        .collect()
}

#[test]
fn every_text_of_the_help_is_in_the_catalog() {
    let known = catalog();
    assert!(known.len() > 1000);
    let only_here = only_here();
    let call = Regex::new(r#"\b(?:tr|trn|tr!)\(\s*"((?:[^"\\]|\\.)*)"(?:\s*,\s*"((?:[^"\\]|\\.)*)")?"#).unwrap();
    let mut missing = Vec::new();
    let mut checked = 0;
    for file in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().flatten() {
        let source = std::fs::read_to_string(file.path()).unwrap();
        // Os testes escrevem textos de exemplo, que não são da tela.
        let source = source.split("#[cfg(test)]").next().unwrap_or_default();
        for found in call.captures_iter(source) {
            let plural = found[0].starts_with("trn");
            for text in
                [Some(found[1].to_owned()), found.get(2).filter(|_| plural).map(|text| text.as_str().to_owned())]
                    .into_iter()
                    .flatten()
            {
                let text = unescape(&text);
                checked += 1;
                if !text.is_empty() && !known.contains(&text) && !only_here.contains(&text) {
                    missing.push(format!("{}: {text:?}", file.file_name().to_string_lossy()));
                }
            }
        }
    }
    assert!(checked > 50, "só {checked} textos conferidos");
    assert!(missing.is_empty(), "fora do catálogo:\n{}", missing.join("\n"));
}
