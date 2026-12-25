//! Pedaços do Python que o `regex` do Rust não tem: quebra de linhas e os
//! trechos entre asteriscos ou sublinhados, que usam lookaround.
//!
//! Cada função faz a mesma conta do trecho em Python que ela substitui, para o
//! texto do manual e do histórico de mudanças sair igual nas duas versões.

use std::sync::OnceLock;

use regex::Regex;

/// Se o caractere é de palavra no `\w` do Python (letra, dígito ou sublinhado).
pub fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// O que `str.splitlines()` do Python considera quebra de linha.
fn is_line_break(character: char) -> bool {
    matches!(character, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Igual a `str.splitlines()`: sem a quebra no fim das linhas e sem linha vazia sobrando no final.
pub fn splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if !is_line_break(character) {
            continue;
        }
        lines.push(&text[start..index]);
        let mut end = index + character.len_utf8();
        // "\r\n" é uma quebra só.
        if character == '\r' && characters.peek().is_some_and(|(_, next)| *next == '\n') {
            characters.next();
            end += 1;
        }
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// A próxima marca de fechar, sem passar da quebra de linha (o `.` do Python não passa dela).
fn first_close(characters: &[char], from: usize, mark: char) -> Option<usize> {
    let mut index = from;
    while index < characters.len() && characters[index] != '\n' {
        if characters[index] == mark {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// `re.sub(r"(?<!\w)([*_])(.+?)\1", r"\2", text)`: tira o par de marcas que não começa no meio de uma palavra.
pub fn strip_marks_after_non_word(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        let allowed = index == 0 || !is_word(characters[index - 1]);
        if allowed && (character == '*' || character == '_') {
            // O conteúdo tem pelo menos um caractere, que não é a quebra de linha.
            let content_start = index + 1;
            if content_start < characters.len() && characters[content_start] != '\n' {
                if let Some(close) = first_close(&characters, content_start + 1, character) {
                    result.extend(&characters[content_start..close]);
                    index = close + 1;
                    continue;
                }
            }
        }
        result.push(character);
        index += 1;
    }
    result
}

/// As regras de um trecho em itálico do Markdown: `*texto*` ou `_texto_`.
struct Emphasis {
    mark: char,
    /// Caracteres que não podem vir antes da marca de abrir.
    before: fn(char) -> bool,
    /// Caracteres que não podem vir depois da marca de fechar.
    after: fn(char) -> bool,
}

/// `(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])`.
const STAR: Emphasis = Emphasis { mark: '*', before: |c| is_word(c) || c == '*', after: |c| is_word(c) || c == '*' };
/// `(?<!\w)_(?!\s)(.+?)(?<!\s)_(?!\w)`.
const UNDERSCORE: Emphasis = Emphasis { mark: '_', before: is_word, after: is_word };

fn strip_emphasis(text: &str, rule: &Emphasis) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        if let Some(close) = find_emphasis(&characters, index, rule) {
            result.extend(&characters[index + 1..close]);
            index = close + 1;
        } else {
            result.push(characters[index]);
            index += 1;
        }
    }
    result
}

/// O fim do trecho em itálico que começa em `start`, se houver um.
fn find_emphasis(characters: &[char], start: usize, rule: &Emphasis) -> Option<usize> {
    if characters[start] != rule.mark || (start > 0 && (rule.before)(characters[start - 1])) {
        return None;
    }
    // Depois da marca vem algo que não é espaço, e o conteúdo tem ao menos um caractere.
    let first = *characters.get(start + 1)?;
    if first.is_whitespace() || first == '\n' {
        return None;
    }
    let mut close = start + 2;
    while close < characters.len() && characters[close - 1] != '\n' {
        let closes = characters[close] == rule.mark
            && !characters[close - 1].is_whitespace()
            && characters.get(close + 1).is_none_or(|next| !(rule.after)(*next));
        if closes {
            return Some(close);
        }
        close += 1;
    }
    None
}

fn bold() -> &'static Regex {
    static BOLD: OnceLock<Regex> = OnceLock::new();
    // `(\*\*|__)(.+?)\1`, sem referência: cada marca tem o seu par.
    BOLD.get_or_init(|| Regex::new(r"\*\*(.+?)\*\*|__(.+?)__").expect("regex do negrito"))
}

/// Tira `**negrito**` e `__negrito__`.
pub fn strip_bold(text: &str) -> String {
    bold().replace_all(text, "${1}${2}").into_owned()
}

/// Tira `*itálico*`.
pub fn strip_star_emphasis(text: &str) -> String {
    strip_emphasis(text, &STAR)
}

/// Tira `_itálico_`.
pub fn strip_underscore_emphasis(text: &str) -> String {
    strip_emphasis(text, &UNDERSCORE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_python() {
        assert_eq!(splitlines("a\nb\r\nc\rd"), ["a", "b", "c", "d"]);
        assert_eq!(splitlines("a\n"), ["a"]);
        assert_eq!(splitlines("a\n\n"), ["a", ""]);
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(splitlines("a\u{2028}b\u{85}c\x0cd"), ["a", "b", "c", "d"]);
        assert_eq!(splitlines("\n"), [""]);
    }

    #[test]
    fn bold_is_stripped_with_either_mark() {
        assert_eq!(strip_bold("um **dois** e __três__ fim"), "um dois e três fim");
        assert_eq!(strip_bold("**a** **b**"), "a b");
        assert_eq!(strip_bold("**aberto"), "**aberto");
        // As marcas diferentes não se misturam: era `\1` no Python.
        assert_eq!(strip_bold("**a__"), "**a__");
    }

    #[test]
    fn star_emphasis_follows_the_python_rules() {
        assert_eq!(strip_star_emphasis("um *dois* três"), "um dois três");
        // Espaço depois da abertura ou antes do fechamento: não é itálico.
        assert_eq!(strip_star_emphasis("2 * 3 * 4"), "2 * 3 * 4");
        // No meio de uma palavra, também não.
        assert_eq!(strip_star_emphasis("a*b*c"), "a*b*c");
        assert_eq!(strip_star_emphasis("*a*b"), "*a*b");
        // O negrito é tirado antes; o que sobrar aqui perde só o par de fora.
        assert_eq!(strip_star_emphasis("**negrito sobra**"), "*negrito sobra*");
        assert_eq!(strip_star_emphasis("*um* e *dois*"), "um e dois");
        assert_eq!(strip_star_emphasis("*sem fim"), "*sem fim");
    }

    #[test]
    fn underscore_emphasis_keeps_snake_case() {
        assert_eq!(strip_underscore_emphasis("um _dois_ três"), "um dois três");
        assert_eq!(strip_underscore_emphasis("nome_do_arquivo"), "nome_do_arquivo");
        assert_eq!(strip_underscore_emphasis("_a_b"), "_a_b");
        assert_eq!(strip_underscore_emphasis("_ a _"), "_ a _");
    }

    #[test]
    fn marks_after_non_word_are_removed() {
        assert_eq!(strip_marks_after_non_word("um *dois* e _três_"), "um dois e três");
        assert_eq!(strip_marks_after_non_word("snake_case_name"), "snake_case_name");
        assert_eq!(strip_marks_after_non_word("*a*"), "a");
        assert_eq!(strip_marks_after_non_word("* a *"), " a ");
        assert_eq!(strip_marks_after_non_word("*sem fim"), "*sem fim");
    }
}
