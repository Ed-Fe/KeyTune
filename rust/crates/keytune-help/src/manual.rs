//! Leitura do manual do usuário, dividido em seções e tópicos para a janela de ajuda.
//!
//! O manual é o `docs/manual.md` (ou `manual.<idioma>.md`). Os títulos `##` são
//! as seções; os `###` de cada uma são os tópicos. O texto que vem logo depois
//! do `##`, antes do primeiro `###`, é o tópico de abertura da seção. O
//! Markdown vira texto simples, pensado para o leitor de tela: sem símbolos de
//! formatação, tabelas em linhas "item: descrição" e cada parágrafo numa linha só.
//!
//! Igual a `src/player/manual/service.py`. Posições no texto são em caracteres.

use std::path::PathBuf;
use std::sync::OnceLock;

use keytune_core::i18n::tr;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::docs;
use crate::pytext::{splitlines, strip_bold, strip_star_emphasis, strip_underscore_emphasis};

fn pattern(cell: &'static OnceLock<Regex>, source: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(source).expect("regex do manual"))
}

fn heading_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^(#{1,6})[ \t]+(.*?)[ \t#]*$")
}

fn raw_heading_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^(#{1,6})\s+(.*)$")
}

fn table_row_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^\s*\|.*\|\s*$")
}

fn table_separator_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^\s*\|?[\s:|-]+\|[\s:|-]*$")
}

fn link_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"\[([^\]]+)\]\(([^)\s]+)\)")
}

fn code_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"`([^`]*)`")
}

fn quote_pattern() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(&CELL, r"^\s*>\s?")
}

/// Um link do manual: o texto dele e para onde ele leva.
///
/// `target` é uma âncora (`#recursos-de-acessibilidade`), que leva a outro
/// trecho do próprio manual, ou um endereço, que abre no navegador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualLink {
    pub text: String,
    pub target: String,
}

impl ManualLink {
    pub fn new(text: &str, target: &str) -> Self {
        Self { text: text.to_owned(), target: target.to_owned() }
    }

    pub fn is_internal(&self) -> bool {
        self.target.starts_with('#')
    }

    /// A âncora do link interno, sem o `#`; vazia para um endereço.
    pub fn anchor(&self) -> &str {
        if self.is_internal() { &self.target[1..] } else { "" }
    }

    /// Como o link aparece no texto do tópico (ver `plain_inline`).
    pub fn rendered_text(&self) -> String {
        if self.is_internal() { self.text.clone() } else { format!("{} ({})", self.text, self.target) }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualTopic {
    pub title: String,
    pub text: String,
    /// Os links do tópico, na ordem em que aparecem, sem repetir.
    pub links: Vec<ManualLink>,
    /// As âncoras que levam a este tópico: a do título dele, as dos `####` de
    /// dentro e, na abertura de uma seção, a do título da seção.
    pub anchors: Vec<String>,
    /// A abertura da seção (o texto entre o `##` e o primeiro `###`).
    pub is_overview: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualSection {
    pub title: String,
    pub topics: Vec<ManualTopic>,
}

impl ManualSection {
    /// Os tópicos que viram filhos da seção na árvore.
    ///
    /// A abertura é mostrada pelo próprio nó da seção, para não aparecer duas
    /// vezes; sem abertura, todos os tópicos são filhos.
    pub fn child_topics(&self) -> std::ops::Range<usize> {
        let start = usize::from(self.topics.first().is_some_and(|topic| topic.is_overview));
        start..self.topics.len()
    }
}

/// As seções do manual, ou nenhuma se nenhum arquivo for encontrado.
pub fn load_manual(language: &str, folders: &[PathBuf]) -> Vec<ManualSection> {
    for path in docs::manual_candidates(language, folders) {
        if !path.is_file() {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            return parse_manual(&text);
        }
    }
    Vec::new()
}

/// O tópico que está sendo montado, com as linhas dele.
struct Builder {
    sections: Vec<ManualSection>,
    topic: Option<ManualTopic>,
    lines: Vec<String>,
    used_slugs: std::collections::HashMap<String, usize>,
}

impl Builder {
    fn close_topic(&mut self) {
        if let Some(mut topic) = self.topic.take() {
            topic.text = lines_to_text(&self.lines);
            topic.links = links_in(&self.lines);
            if let Some(section) = self.sections.last_mut() {
                section.topics.push(topic);
            }
        }
        self.lines.clear();
    }

    fn open_section(&mut self, title: &str, opening: String, anchor: String) {
        self.close_topic();
        self.sections.push(ManualSection { title: plain_inline(title), topics: Vec::new() });
        self.topic =
            Some(ManualTopic { title: opening, anchors: vec![anchor], is_overview: true, ..Default::default() });
    }
}

pub fn parse_manual(markdown: &str) -> Vec<ManualSection> {
    let mut builder =
        Builder { sections: Vec::new(), topic: None, lines: Vec::new(), used_slugs: std::collections::HashMap::new() };
    for line in splitlines(markdown) {
        let heading = heading_pattern().captures(line);
        let level = heading.as_ref().map_or(0, |found| found[1].len());
        let anchor = if heading.is_some() { heading_anchor(line, &mut builder.used_slugs) } else { String::new() };
        let title = heading.as_ref().map_or("", |found| found.get(2).map_or("", |text| text.as_str()));
        match level {
            1 => builder.open_section(title, tr("Apresentação"), anchor),
            2 => builder.open_section(title, tr("Visão geral da seção"), anchor),
            3 if !builder.sections.is_empty() => {
                builder.close_topic();
                builder.topic =
                    Some(ManualTopic { title: plain_inline(title), anchors: vec![anchor], ..Default::default() });
            }
            _ => {
                // Títulos mais fundos (####) ficam como uma linha de texto do tópico.
                if level > 3 {
                    if let Some(topic) = builder.topic.as_mut() {
                        topic.anchors.push(anchor);
                    }
                    builder.lines.push(title.to_owned());
                } else {
                    builder.lines.push(line.to_owned());
                }
            }
        }
    }
    builder.close_topic();
    drop_empty_openings(builder.sections)
}

/// A abertura que ficou sem texto some; as âncoras dela passam para o tópico
/// seguinte, para o link continuar levando ao começo da seção.
fn drop_empty_openings(sections: Vec<ManualSection>) -> Vec<ManualSection> {
    let mut result = Vec::new();
    for mut section in sections {
        let mut kept: Vec<ManualTopic> = Vec::new();
        let mut orphans: Vec<String> = Vec::new();
        for mut topic in std::mem::take(&mut section.topics) {
            orphans.append(&mut topic.anchors);
            if !topic.text.is_empty() {
                topic.anchors = std::mem::take(&mut orphans);
                kept.push(topic);
            }
        }
        if let (false, Some(last)) = (orphans.is_empty(), kept.last_mut()) {
            last.anchors.append(&mut orphans);
        }
        if !kept.is_empty() {
            section.topics = kept;
            result.push(section);
        }
    }
    result
}

/// A âncora de um título, igual à que `scripts/render_manual.py` gera no HTML.
pub fn slugify_heading(title: &str) -> String {
    let ascii: String = title.nfkd().filter(char::is_ascii).collect::<String>().to_lowercase();
    let mut slug = String::new();
    let mut separated = false;
    for character in ascii.chars() {
        if character.is_ascii_alphanumeric() {
            if separated && !slug.is_empty() {
                slug.push('-');
            }
            separated = false;
            slug.push(character);
        } else {
            separated = true;
        }
    }
    if slug.is_empty() { "section".to_owned() } else { slug }
}

/// Mesma conta do HTML: o título cru, e um número a partir do segundo repetido.
fn heading_anchor(line: &str, used_slugs: &mut std::collections::HashMap<String, usize>) -> String {
    let Some(found) = raw_heading_pattern().captures(line) else { return String::new() };
    let base = slugify_heading(found[2].trim());
    let occurrence = used_slugs.entry(base.clone()).or_insert(0);
    *occurrence += 1;
    if *occurrence == 1 { base } else { format!("{base}-{occurrence}") }
}

fn links_in(lines: &[String]) -> Vec<ManualLink> {
    let mut links: Vec<ManualLink> = Vec::new();
    for line in lines {
        for found in link_pattern().captures_iter(line) {
            let link = ManualLink { text: plain_inline(&found[1]), target: found[2].to_owned() };
            if !links.contains(&link) {
                links.push(link);
            }
        }
    }
    links
}

/// `(seção, tópico)` do tópico que tem a âncora `anchor`.
pub fn find_anchor(sections: &[ManualSection], anchor: &str) -> Option<(usize, usize)> {
    let anchor = anchor.trim_start_matches('#');
    sections.iter().enumerate().find_map(|(section_index, section)| {
        let topic_index = section.topics.iter().position(|topic| topic.anchors.iter().any(|known| known == anchor))?;
        Some((section_index, topic_index))
    })
}

/// O link que aparece na linha `line`, o mais perto da coluna `column`.
///
/// Um link cujo texto contém a coluna ganha; sem nenhum, vale o primeiro da linha.
pub fn link_in_line<'a>(links: &'a [ManualLink], line: &str, column: usize) -> Option<&'a ManualLink> {
    let characters: Vec<char> = line.chars().collect();
    let mut found: Vec<(usize, usize, &ManualLink)> = Vec::new();
    for link in links {
        let rendered: Vec<char> = link.rendered_text().chars().collect();
        if rendered.is_empty() || rendered.len() > characters.len() {
            continue;
        }
        for start in 0..=characters.len() - rendered.len() {
            if characters[start..start + rendered.len()] == rendered[..] {
                found.push((start, start + rendered.len(), link));
            }
        }
    }
    if let Some((_, _, link)) = found.iter().find(|(start, end, _)| *start <= column && column <= *end) {
        return Some(link);
    }
    found.iter().min_by_key(|(start, _, _)| *start).map(|(_, _, link)| *link)
}

fn lines_to_text(lines: &[String]) -> String {
    let mut output: Vec<String> = Vec::new();
    let mut header: Option<Vec<String>> = None;
    let mut table_started = false;
    for raw in lines {
        if table_row_pattern().is_match(raw) {
            let cells: Vec<String> = raw.trim().trim_matches('|').split('|').map(plain_inline).collect();
            if !table_started {
                header = Some(cells);
                table_started = true;
                continue;
            }
            if table_separator_pattern().is_match(raw) {
                continue;
            }
            output.push(table_row_text(header.as_deref().unwrap_or_default(), &cells));
            continue;
        }
        table_started = false;
        header = None;
        let text = quote_pattern().replace(raw, "");
        let indent: String = text.chars().take_while(|character| character.is_whitespace()).collect();
        output.push(format!("{indent}{}", plain_inline(text.trim())));
    }
    squeeze_blank_lines(&output)
}

fn table_row_text(header: &[String], cells: &[String]) -> String {
    match cells {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first}: {second}"),
        [first, rest @ ..] => {
            let pairs: Vec<String> = rest
                .iter()
                .enumerate()
                .map(|(offset, cell)| match header.get(offset + 1).filter(|label| !label.is_empty()) {
                    Some(label) => format!("{label}: {cell}"),
                    None => cell.clone(),
                })
                .collect();
            format!("{first}. {}.", pairs.join("; "))
        }
    }
}

fn squeeze_blank_lines(lines: &[String]) -> String {
    let mut cleaned: Vec<&str> = Vec::new();
    for line in lines {
        let line = line.trim_end();
        if line.is_empty() && cleaned.last().is_none_or(|last| last.is_empty()) {
            continue;
        }
        cleaned.push(line);
    }
    cleaned.join("\n").trim().to_owned()
}

/// Uma linha de Markdown em texto simples.
///
/// Link interno (`#âncora`): fica só o texto. Link externo: texto e endereço.
pub fn plain_inline(text: &str) -> String {
    let text = link_pattern().replace_all(text, |found: &regex::Captures| {
        if found[2].starts_with('#') { found[1].to_owned() } else { format!("{} ({})", &found[1], &found[2]) }
    });
    let text = code_pattern().replace_all(&text, "${1}");
    let text = strip_bold(&text);
    let text = strip_star_emphasis(&text);
    strip_underscore_emphasis(&text).trim().to_owned()
}

/// Minúsculas e sem acento, com o mesmo tamanho do original (posição por posição).
pub fn fold(text: &str) -> String {
    text.chars()
        .map(|character| {
            let base = character.to_string().nfd().next().unwrap_or(character);
            let mut lowered = base.to_lowercase();
            match (lowered.next(), lowered.next()) {
                (Some(single), None) => single,
                _ => character,
            }
        })
        .collect()
}

pub fn query_words(query: &str) -> Vec<String> {
    fold(query).split_whitespace().map(str::to_owned).collect()
}

/// O tópico tem todas as palavras, somando o título da seção, o dele e o texto.
pub fn topic_matches(section: &ManualSection, topic: &ManualTopic, words: &[String]) -> bool {
    let haystack = fold(&format!("{}\n{}\n{}", section.title, topic.title, topic.text));
    words.iter().all(|word| haystack.contains(word.as_str()))
}

/// Cópias das seções só com os tópicos que casam; seção sem nenhum some.
pub fn search_manual(sections: &[ManualSection], query: &str) -> Vec<ManualSection> {
    let words = query_words(query);
    if words.is_empty() {
        return sections.to_vec();
    }
    sections
        .iter()
        .filter_map(|section| {
            let topics: Vec<ManualTopic> =
                section.topics.iter().filter(|topic| topic_matches(section, topic, &words)).cloned().collect();
            (!topics.is_empty()).then(|| ManualSection { title: section.title.clone(), topics })
        })
        .collect()
}

/// Posição, em caracteres, do começo da primeira linha com alguma das palavras (0 se não houver).
pub fn first_match_line_start(text: &str, query: &str) -> usize {
    let words = query_words(query);
    let folded = fold(text);
    let best = words.iter().filter_map(|word| folded.find(word.as_str())).min();
    let Some(byte_index) = best else { return 0 };
    let position = folded[..byte_index].chars().count();
    let characters: Vec<char> = folded.chars().collect();
    characters[..position].iter().rposition(|character| *character == '\n').map_or(0, |newline| newline + 1)
}

/// O número (de 0) da linha em que o texto deve abrir para mostrar a primeira palavra achada.
///
/// O campo de texto do Windows conta as posições à sua maneira (a quebra de linha
/// vale por dois), por isso a tela pede a linha e não a posição em caracteres.
pub fn first_match_line(text: &str, query: &str) -> usize {
    let start = first_match_line_start(text, query);
    text.chars().take(start).filter(|character| *character == '\n').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Manual de teste

Abertura do manual.

## Reproduzir

Texto da seção, **antes** dos tópicos.

### Atalhos

| Tecla | O que faz |
| --- | --- |
| `Espaço` | Reproduzir ou pausar |
| `Ctrl+.` | Parar |

Depois da tabela, veja [Atualizações](#atualizacoes) e o [site](https://exemplo.org).

### Modos

1. Primeiro passo com `código`.
2. Segundo passo com *ênfase*.

#### Detalhe fundo

Linha do detalhe.

## Vazia

### Só um título sem texto
";

    fn titles(section: &ManualSection) -> Vec<&str> {
        section.topics.iter().map(|topic| topic.title.as_str()).collect()
    }

    fn real(name: &str) -> String {
        let path = format!("{}/../../../docs/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn sections_come_from_the_headings_in_order() {
        let sections = parse_manual(SAMPLE);
        let names: Vec<&str> = sections.iter().map(|section| section.title.as_str()).collect();
        assert_eq!(names, ["Manual de teste", "Reproduzir"]);
    }

    #[test]
    fn text_before_the_first_subheading_is_the_opening_topic() {
        let sections = parse_manual(SAMPLE);
        assert_eq!(titles(&sections[1])[1..], ["Atalhos", "Modos"]);
        assert_eq!(sections[1].topics[0].text, "Texto da seção, antes dos tópicos.");
        let overview: Vec<bool> = sections[1].topics.iter().map(|topic| topic.is_overview).collect();
        assert_eq!(overview, [true, false, false]);
        assert!(sections[0].topics[0].is_overview);
        assert_eq!(sections[1].child_topics(), 1..3);
    }

    #[test]
    fn tables_become_item_colon_description_lines() {
        let sections = parse_manual(SAMPLE);
        let shortcuts = &sections[1].topics[1].text;
        assert!(shortcuts.contains("Espaço: Reproduzir ou pausar"), "{shortcuts}");
        assert!(shortcuts.contains("Ctrl+.: Parar"));
        assert!(!shortcuts.contains('|') && !shortcuts.contains("---"));
    }

    #[test]
    fn internal_links_keep_only_the_text_and_external_ones_the_address() {
        let sections = parse_manual(SAMPLE);
        let text = &sections[1].topics[1].text;
        assert!(text.contains("veja Atualizações e o site (https://exemplo.org)."), "{text}");
        assert!(!text.contains("#atualizacoes"));
    }

    #[test]
    fn inline_marks_disappear_and_lists_keep_their_numbers() {
        let sections = parse_manual(SAMPLE);
        let text = &sections[1].topics[2].text;
        assert!(text.contains("1. Primeiro passo com código."), "{text}");
        assert!(text.contains("2. Segundo passo com ênfase."));
        assert!(text.contains("Linha do detalhe."));
        assert!(!text.contains('#'));
    }

    #[test]
    fn a_three_column_table_names_the_columns() {
        let sections = parse_manual("## S\n\n### T\n\n| Para | A | B |\n| --- | --- | --- |\n| x | 1 | 2 |\n");
        assert_eq!(sections[0].topics[0].text, "x. A: 1; B: 2.");
    }

    #[test]
    fn a_topic_keeps_its_links_in_order() {
        let sections = parse_manual(SAMPLE);
        assert_eq!(
            sections[1].topics[1].links,
            [ManualLink::new("Atualizações", "#atualizacoes"), ManualLink::new("site", "https://exemplo.org")]
        );
    }

    #[test]
    fn headings_become_anchors_of_their_topics() {
        let sections = parse_manual(SAMPLE);
        assert_eq!(find_anchor(&sections, "manual-de-teste"), Some((0, 0)));
        assert_eq!(find_anchor(&sections, "#reproduzir"), Some((1, 0)));
        assert_eq!(find_anchor(&sections, "atalhos"), Some((1, 1)));
        assert_eq!(find_anchor(&sections, "detalhe-fundo"), Some((1, 2)));
        assert_eq!(find_anchor(&sections, "vazia"), None);
    }

    #[test]
    fn an_empty_opening_hands_its_anchor_to_the_next_topic() {
        let sections = parse_manual("## Seção\n\n### Primeiro\n\nTexto.\n");
        assert_eq!(find_anchor(&sections, "secao"), Some((0, 0)));
    }

    #[test]
    fn repeated_headings_are_numbered_like_the_html() {
        let sections = parse_manual("## A\n\n### Dicas\n\nUm.\n\n## B\n\n### Dicas\n\nDois.\n");
        assert_eq!(find_anchor(&sections, "dicas"), Some((0, 0)));
        assert_eq!(find_anchor(&sections, "dicas-2"), Some((1, 0)));
    }

    #[test]
    fn slugs_drop_accents_and_symbols() {
        assert_eq!(slugify_heading("Ação & Reação"), "acao-reacao");
        assert_eq!(slugify_heading("  Já!  "), "ja");
        assert_eq!(slugify_heading("???"), "section");
        assert_eq!(slugify_heading("Atalhos de abas e itens"), "atalhos-de-abas-e-itens");
    }

    #[test]
    fn the_link_in_a_line_is_the_one_under_the_cursor() {
        let sections = parse_manual(SAMPLE);
        let links = &sections[1].topics[1].links;
        let line = "Depois da tabela, veja Atualizações e o site (https://exemplo.org).";
        let column = line.find("site").map(|byte| line[..byte].chars().count() + 1).unwrap();
        assert_eq!(link_in_line(links, line, column).unwrap().target, "https://exemplo.org");
        assert_eq!(link_in_line(links, line, 0).unwrap().target, "#atualizacoes");
        assert!(link_in_line(links, "Sem link aqui.", 0).is_none());
    }

    #[test]
    fn every_internal_link_of_the_real_manuals_has_a_destination() {
        for name in ["manual.md", "manual.en.md", "manual.es.md"] {
            let sections = parse_manual(&real(name));
            for section in &sections {
                for topic in &section.topics {
                    for link in topic.links.iter().filter(|link| link.is_internal()) {
                        assert!(find_anchor(&sections, link.anchor()).is_some(), "{name}: {}", link.target);
                    }
                }
            }
        }
    }

    #[test]
    fn the_portuguese_manual_has_no_markdown_marks_left() {
        let sections = parse_manual(&real("manual.md"));
        assert!(sections.len() > 10);
        for section in &sections {
            for topic in &section.topics {
                for line in topic.text.lines() {
                    assert!(
                        !line.contains("**")
                            && !line.contains('`')
                            && !line.contains("](")
                            && !line.trim_start().starts_with('|'),
                        "{} / {}: {line}",
                        section.title,
                        topic.title
                    );
                }
            }
        }
    }

    #[test]
    fn translations_have_the_same_sections_and_topic_count() {
        let count = |name: &str| -> Vec<usize> { parse_manual(&real(name)).iter().map(|s| s.topics.len()).collect() };
        let reference = count("manual.md");
        assert_eq!(count("manual.en.md"), reference);
        assert_eq!(count("manual.es.md"), reference);
    }

    #[test]
    fn fold_ignores_case_and_accents_without_changing_the_length() {
        let text = "Seção ÁÉÍ Ação ß";
        assert_eq!(fold(text).chars().count(), text.chars().count());
        assert_eq!(fold("Ação"), "acao");
        assert_eq!(fold("ÁÉÍÓÚ ç"), "aeiou c");
    }

    #[test]
    fn a_search_ignores_accents_and_case() {
        let sections = parse_manual(SAMPLE);
        let found = search_manual(&sections, "ATUALIZACOES");
        let topics: Vec<&str> = found.iter().flat_map(|s| s.topics.iter().map(|t| t.title.as_str())).collect();
        assert_eq!(topics, ["Atalhos"]);
    }

    #[test]
    fn all_the_words_must_appear_in_the_same_topic() {
        let sections = parse_manual(SAMPLE);
        assert_eq!(search_manual(&sections, "parar espaço").len(), 1);
        assert!(search_manual(&sections, "parar ênfase").is_empty());
    }

    #[test]
    fn the_section_title_counts_for_every_topic_in_it() {
        let sections = parse_manual(SAMPLE);
        let counts: Vec<usize> = search_manual(&sections, "reproduzir").iter().map(|s| s.topics.len()).collect();
        assert_eq!(counts, [3]);
    }

    #[test]
    fn an_empty_search_gives_back_the_whole_manual() {
        let sections = parse_manual(SAMPLE);
        assert_eq!(search_manual(&sections, "   "), sections);
    }

    #[test]
    fn the_text_opens_on_the_line_with_the_first_match() {
        let text = ["Primeira linha.", "Segunda linha com Atenção aqui.", "Terceira."].join("\n");
        let start = first_match_line_start(&text, "atencao");
        let rest: String = text.chars().skip(start).collect();
        assert_eq!(rest.lines().next().unwrap(), "Segunda linha com Atenção aqui.");
        assert_eq!(first_match_line_start(&text, "nada disso"), 0);
        assert_eq!(first_match_line_start(&text, ""), 0);
    }

    #[test]
    fn the_real_manual_finds_cookies() {
        let sections = parse_manual(&real("manual.md"));
        let found = search_manual(&sections, "cookies exportar");
        assert!(!found.is_empty());
        for section in &found {
            for topic in &section.topics {
                assert!(fold(&format!("{}{}{}", topic.text, topic.title, section.title)).contains("cookies"));
            }
        }
    }

    #[test]
    fn falls_back_to_portuguese_when_the_translation_is_missing() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("manual.md"), "## A\n\nTexto.\n").unwrap();
        let sections = load_manual("es", &[folder.path().to_path_buf()]);
        assert_eq!(sections.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["A"]);
    }

    #[test]
    fn no_file_means_no_sections() {
        let folder = tempfile::tempdir().unwrap();
        assert!(load_manual("pt_BR", &[folder.path().to_path_buf()]).is_empty());
    }

    #[test]
    fn the_text_opens_on_the_line_of_the_first_match_counted_in_lines() {
        let text = "primeira\nsegunda linha\nterceira com cookies\nquarta";
        assert_eq!(first_match_line(text, "cookies"), 2);
        assert_eq!(first_match_line(text, "COOKIES"), 2);
        assert_eq!(first_match_line(text, "primeira"), 0);
        assert_eq!(first_match_line(text, "nada"), 0);
        assert_eq!(first_match_line(text, ""), 0);
    }
}
