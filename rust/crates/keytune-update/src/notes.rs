//! As notas da versão: de Markdown para texto simples e para uma árvore de tópicos
//! (`changelog_topics.py` e `release_notes_to_plain_text` do `service.py`), mais o
//! tamanho de arquivo em palavras.

/// O tamanho com a unidade: `0 B`, `1,5 KB`, `12,0 MB`.
pub fn format_byte_count(byte_count: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = byte_count as f64;
    for (index, unit) in UNITS.iter().enumerate() {
        if size < 1024.0 || index == UNITS.len() - 1 {
            if index == 0 {
                return format!("{byte_count} B");
            }
            return format!("{size:.1} {unit}").replace('.', ",");
        }
        size /= 1024.0;
    }
    format!("{byte_count} B")
}

/// Um achado de `replace_matches`: onde o trecho acaba e o que entra no lugar.
type Found = (usize, Vec<char>);

/// Troca cada trecho que `find` reconhece, da esquerda para a direita, sem
/// sobreposição (como `re.sub`).
fn replace_matches(text: &str, find: impl Fn(&[char], usize) -> Option<Found>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        match find(&chars, index) {
            Some((end, replacement)) if end > index => {
                result.extend(replacement);
                index = end;
            }
            _ => {
                result.push(chars[index]);
                index += 1;
            }
        }
    }
    result
}

fn at_line_start(chars: &[char], index: usize) -> bool {
    index == 0 || chars[index - 1] == '\n'
}

fn is_blank(letter: char) -> bool {
    letter == ' ' || letter == '\t'
}

fn skip_whitespace(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    index
}

/// `(?m)^[ \t]{0,3}#{1,6}[ \t]*`: a marcação de título no começo da linha.
fn heading_marker(chars: &[char], index: usize) -> Option<Found> {
    if !at_line_start(chars, index) {
        return None;
    }
    let mut end = index;
    while end < chars.len() && end - index < 3 && is_blank(chars[end]) {
        end += 1;
    }
    let hashes = chars[end..].iter().take(6).take_while(|letter| **letter == '#').count();
    if hashes == 0 {
        return None;
    }
    end += hashes;
    while end < chars.len() && is_blank(chars[end]) {
        end += 1;
    }
    Some((end, Vec::new()))
}

/// `(?m)^\s*>\s?`: o sinal de citação. O `\s*` do original também come linhas vazias.
fn quote_marker(chars: &[char], index: usize) -> Option<Found> {
    if !at_line_start(chars, index) {
        return None;
    }
    let start = skip_whitespace(chars, index);
    if chars.get(start) != Some(&'>') {
        return None;
    }
    let mut end = start + 1;
    if chars.get(end).is_some_and(|letter| letter.is_whitespace()) {
        end += 1;
    }
    Some((end, Vec::new()))
}

/// `(?m)^\s*```.*$`: a linha que abre ou fecha um bloco de código.
fn fence_line(chars: &[char], index: usize) -> Option<Found> {
    if !at_line_start(chars, index) {
        return None;
    }
    let start = skip_whitespace(chars, index);
    if chars.len() < start + 3 || chars[start..start + 3] != ['`', '`', '`'] {
        return None;
    }
    let mut end = start + 3;
    while end < chars.len() && chars[end] != '\n' {
        end += 1;
    }
    Some((end, Vec::new()))
}

/// `\[([^\]]+)\]\(([^)]+)\)` vira `texto (endereço)`.
fn link(chars: &[char], index: usize) -> Option<Found> {
    if chars[index] != '[' {
        return None;
    }
    let close = chars[index + 1..].iter().position(|letter| *letter == ']')? + index + 1;
    if close == index + 1 || chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let url_start = close + 2;
    let url_end = chars.get(url_start..)?.iter().position(|letter| *letter == ')')? + url_start;
    if url_end == url_start {
        return None;
    }
    let mut text: Vec<char> = chars[index + 1..close].to_vec();
    text.push(' ');
    text.push('(');
    text.extend(&chars[url_start..url_end]);
    text.push(')');
    Some((url_end + 1, text))
}

/// `` `([^`\r\n]+)` ``: código no meio da frase fica só com o texto.
fn inline_code(chars: &[char], index: usize) -> Option<Found> {
    if chars[index] != '`' {
        return None;
    }
    let length = chars[index + 1..].iter().take_while(|letter| !['`', '\r', '\n'].contains(letter)).count();
    let end = index + 1 + length;
    (length > 0 && chars.get(end) == Some(&'`')).then(|| (end + 1, chars[index + 1..end].to_vec()))
}

/// O primeiro lugar depois de `from` onde `delimiter` começa, sem passar por uma
/// quebra de linha (o `.` do original não cobre `\n`).
fn closing(chars: &[char], from: usize, delimiter: &[char]) -> Option<usize> {
    let mut position = from;
    while position + delimiter.len() <= chars.len() {
        if chars[position..position + delimiter.len()] == *delimiter {
            return Some(position);
        }
        if chars[position] == '\n' {
            return None;
        }
        position += 1;
    }
    None
}

/// `(\*\*|__)(.+?)\1`: negrito.
fn bold(chars: &[char], index: usize) -> Option<Found> {
    let delimiter = match chars.get(index..index + 2)? {
        ['*', '*'] => ['*', '*'],
        ['_', '_'] => ['_', '_'],
        _ => return None,
    };
    // O conteúdo tem ao menos uma letra, e uma quebra de linha não entra nele.
    if chars.get(index + 2) == Some(&'\n') {
        return None;
    }
    let end = closing(chars, index + 3, &delimiter)?;
    Some((end + 2, chars[index + 2..end].to_vec()))
}

/// `(?<!\w)([*_])(.+?)\1`: itálico, que não começa no meio de uma palavra.
fn italic(chars: &[char], index: usize) -> Option<Found> {
    let delimiter = chars[index];
    if delimiter != '*' && delimiter != '_' {
        return None;
    }
    if index > 0 && (chars[index - 1].is_alphanumeric() || chars[index - 1] == '_') {
        return None;
    }
    if chars.get(index + 1) == Some(&'\n') {
        return None;
    }
    let end = closing(chars, index + 2, &[delimiter])?;
    Some((end + 1, chars[index + 1..end].to_vec()))
}

/// `(?m)^\[(\d+(?:\.\d+)*)\]`: `[1.2.1]` no começo da linha vira `1.2.1`.
fn bracketed_version(chars: &[char], index: usize) -> Option<Found> {
    if !at_line_start(chars, index) || chars[index] != '[' {
        return None;
    }
    let mut end = index + 1;
    let digits = |from: usize| chars[from..].iter().take_while(|letter| letter.is_ascii_digit()).count();
    let first = digits(end);
    if first == 0 {
        return None;
    }
    end += first;
    while chars.get(end) == Some(&'.') && digits(end + 1) > 0 {
        end += 1 + digits(end + 1);
    }
    (chars.get(end) == Some(&']')).then(|| (end + 1, chars[index + 1..end].to_vec()))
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

/// O Markdown das notas como texto simples, para leitor de tela.
pub fn release_notes_to_plain_text(release_notes: &str) -> String {
    let text = release_notes.trim();
    if text.is_empty() {
        return String::new();
    }
    let text = replace_matches(text, heading_marker);
    let text = replace_matches(&text, quote_marker);
    let text = replace_matches(&text, fence_line);
    let text = replace_matches(&text, link);
    let text = replace_matches(&text, inline_code);
    let text = replace_matches(&text, bold);
    let text = replace_matches(&text, italic);
    let text = replace_matches(&text, bracketed_version);
    let lines: Vec<&str> = splitlines(&text).into_iter().map(str::trim_end).collect();
    lines.join("\n").trim().to_owned()
}

/// Um tópico das notas: o título, o texto até o próximo título e os subtópicos.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topic {
    pub title: String,
    pub lines: Vec<String>,
    pub children: Vec<Topic>,
}

impl Topic {
    pub fn body(&self) -> String {
        self.lines.join("\n").trim().to_owned()
    }
}

/// `^[ \t]{0,3}` e o que vem depois.
fn after_indent(line: &str) -> &str {
    let blanks = line.chars().take(3).take_while(|letter| is_blank(*letter)).count();
    &line[blanks..]
}

/// O título de uma linha `###` a `######`, sem os `#` do fim.
fn topic_title(line: &str) -> Option<(usize, String)> {
    let rest = after_indent(line);
    let level = rest.chars().take_while(|letter| *letter == '#').count();
    if !(3..=6).contains(&level) {
        return None;
    }
    let rest = &rest[level..];
    if !rest.starts_with(is_blank) {
        return None;
    }
    let text = rest.trim_start_matches(is_blank).trim_end_matches(is_blank);
    let without_hashes = text.trim_end_matches('#');
    let before = without_hashes.trim_end_matches(is_blank);
    let title = if without_hashes.len() < text.len() && before.len() < without_hashes.len() && !before.is_empty() {
        before
    } else {
        text
    };
    let title = title.trim();
    (!title.is_empty()).then(|| (level, title.to_owned()))
}

/// `^[ \t]{0,3}#{1,2}[ \t]+`: o título da versão, que não entra no texto.
fn is_version_heading(line: &str) -> bool {
    let rest = after_indent(line);
    let hashes = rest.chars().take_while(|letter| *letter == '#').count();
    (1..=2).contains(&hashes) && rest[hashes..].starts_with(is_blank)
}

/// A cerca de código no começo da linha: o texto dela e o que vem depois.
fn code_fence(line: &str) -> Option<(&str, &str)> {
    let rest = after_indent(line);
    let first = rest.chars().next().filter(|letter| *letter == '`' || *letter == '~')?;
    let run = rest.chars().take_while(|letter| *letter == first).count();
    (run >= 3).then(|| rest.split_at(run))
}

struct Node {
    title: String,
    lines: Vec<String>,
    children: Vec<usize>,
}

fn build(nodes: &mut [Node], index: usize) -> Topic {
    let children = std::mem::take(&mut nodes[index].children);
    Topic {
        title: std::mem::take(&mut nodes[index].title),
        lines: std::mem::take(&mut nodes[index].lines),
        children: children.into_iter().map(|child| build(nodes, child)).collect(),
    }
}

/// Separa as notas nos tópicos `###` a `######`. Títulos de versão (`#` e `##`)
/// e títulos dentro de blocos de código não viram tópico.
pub fn parse_topics(markdown: &str) -> Topic {
    let mut nodes = vec![Node { title: String::new(), lines: Vec::new(), children: Vec::new() }];
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    let mut fence = String::new();
    for line in splitlines(markdown) {
        let current = stack.last().map_or(0, |(_, node)| *node);
        if let Some((run, rest)) = code_fence(line) {
            if fence.is_empty() {
                fence = run.to_owned();
            } else if run.starts_with(fence.chars().next().unwrap_or('`'))
                && run.len() >= fence.len()
                && rest.trim().is_empty()
            {
                fence.clear();
            }
            nodes[current].lines.push(line.to_owned());
            continue;
        }
        let heading = if fence.is_empty() { topic_title(line) } else { None };
        if let Some((level, title)) = heading {
            while stack.last().is_some_and(|(open, _)| *open >= level) {
                stack.pop();
            }
            let parent = stack.last().map_or(0, |(_, node)| *node);
            nodes.push(Node { title, lines: Vec::new(), children: Vec::new() });
            let created = nodes.len() - 1;
            nodes[parent].children.push(created);
            stack.push((level, created));
        } else if !fence.is_empty() || !is_version_heading(line) {
            nodes[current].lines.push(line.to_owned());
        }
    }
    build(&mut nodes, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_changelog_markdown_to_plain_text() {
        let notes = "## [1.2.1] - 2026-07-27\n\n### Corrigido\n- **Reprodução automática de playlists**: volta a iniciar corretamente.\n- Use `yt-dlp` ou consulte a [documentação](https://example.com).\n";
        assert_eq!(
            release_notes_to_plain_text(notes),
            "1.2.1 - 2026-07-27\n\nCorrigido\n- Reprodução automática de playlists: volta a iniciar corretamente.\n- Use yt-dlp ou consulte a documentação (https://example.com)."
        );
    }

    #[test]
    fn preserves_empty_release_notes() {
        assert_eq!(release_notes_to_plain_text(""), "");
        assert_eq!(release_notes_to_plain_text("  \n "), "");
    }

    #[test]
    fn quotes_and_code_blocks_lose_their_marks() {
        let notes = "> Aviso importante\n```\ncomando --x\n```\n*Itálico* e _outro_ sem snake_case_aqui";
        assert_eq!(
            release_notes_to_plain_text(notes),
            "Aviso importante\n\ncomando --x\n\nItálico e outro sem snake_case_aqui"
        );
    }

    #[test]
    fn unfinished_marks_stay_as_they_are() {
        assert_eq!(
            release_notes_to_plain_text("Um [link](sem fim e `código aberto"),
            "Um [link](sem fim e `código aberto"
        );
        assert_eq!(release_notes_to_plain_text("**sem fim"), "**sem fim");
    }

    #[test]
    fn trailing_spaces_and_line_endings_are_cleaned() {
        assert_eq!(release_notes_to_plain_text("um   \r\ndois\t\rtrês"), "um\ndois\ntrês");
    }

    #[test]
    fn lines_split_like_python() {
        assert_eq!(splitlines("a\nb\r\nc\rd"), ["a", "b", "c", "d"]);
        assert_eq!(splitlines("a\n"), ["a"]);
        assert_eq!(splitlines("a\n\n"), ["a", ""]);
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(splitlines("a\u{2028}b\u{85}c\x0cd"), ["a", "b", "c", "d"]);
        assert_eq!(splitlines("\n"), [""]);
    }

    #[test]
    fn byte_counts_use_a_decimal_comma() {
        assert_eq!(format_byte_count(0), "0 B");
        assert_eq!(format_byte_count(1023), "1023 B");
        assert_eq!(format_byte_count(1536), "1,5 KB");
        assert_eq!(format_byte_count(12 * 1024 * 1024), "12,0 MB");
        assert_eq!(format_byte_count(5 * 1024 * 1024 * 1024 * 1024 * 1024), "5120,0 TB");
    }

    #[test]
    fn topics_follow_the_heading_levels() {
        let notes = "## [3.0.0] - 2026-01-01\n\nTexto solto.\n\n### Novidades\nUma.\n#### Detalhe\nOutra.\n### Correções\nTerceira.";
        let root = parse_topics(notes);
        assert_eq!(root.body(), "Texto solto.");
        let titles: Vec<&str> = root.children.iter().map(|topic| topic.title.as_str()).collect();
        assert_eq!(titles, ["Novidades", "Correções"]);
        assert_eq!(root.children[0].body(), "Uma.");
        assert_eq!(root.children[0].children[0].title, "Detalhe");
        assert_eq!(root.children[0].children[0].body(), "Outra.");
        assert_eq!(root.children[1].body(), "Terceira.");
    }

    #[test]
    fn headings_inside_code_blocks_are_text() {
        let root = parse_topics("### Um\n```\n### Falso\n```\nDepois");
        assert_eq!(root.children.len(), 1);
        assert_eq!(root.children[0].body(), "```\n### Falso\n```\nDepois");
    }

    #[test]
    fn closing_hashes_leave_the_title() {
        assert_eq!(parse_topics("### Título ###").children[0].title, "Título");
        assert_eq!(parse_topics("### Item #2").children[0].title, "Item #2");
        assert!(parse_topics("##### ").children.is_empty());
        assert!(parse_topics("####### sete").children.is_empty());
    }
}
