//! Pedaços do Python que o `regex` do Rust não tem: os trechos entre asteriscos ou
//! sublinhados, que usam lookaround, e a quebra de linhas (`splitlines`).
//!
//! Cada função faz a mesma conta do trecho em Python que ela substitui, para o
//! texto do manual e do histórico de mudanças sair igual nas duas versões.

use std::sync::OnceLock;

pub use keytune_update::notes::splitlines;
use regex::Regex;

/// Se o caractere é de palavra no `\w` do Python (letra, dígito ou sublinhado).
pub fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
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
}
