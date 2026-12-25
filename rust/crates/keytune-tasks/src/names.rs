//! O modelo do nome do arquivo baixado (`download/names.py` do Python).
//!
//! Só gera o nome, sem pasta nem extensão: quem baixa escolhe a extensão e não
//! deixa um arquivo gravar por cima de outro.

use std::collections::HashSet;

use keytune_core::i18n::tr;

/// O maior modelo aceito, em unidades UTF-16 (como o Windows conta).
pub const MAX_PATTERN_LENGTH: usize = 160;
/// O maior nome gerado, na mesma conta.
const MAX_NAME_LENGTH: usize = 120;

/// Os campos que o modelo aceita, com as grafias de cada um.
const TOKENS: [(&str, Field); 9] = [
    ("número", Field::Number),
    ("numero", Field::Number),
    ("number", Field::Number),
    ("artista", Field::Artist),
    ("artist", Field::Artist),
    ("título", Field::Title),
    ("titulo", Field::Title),
    ("title", Field::Title),
    ("playlist", Field::Playlist),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Number,
    Artist,
    Title,
    Playlist,
}

/// O modelo que a janela sugere. São grafias aceitas, não nomes traduzíveis.
pub fn default_pattern() -> String {
    tr("{artista} - {título}")
}

/// O que um item traz para o nome do arquivo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Naming {
    /// O lugar na playlist, a partir de 1. 0 para um item solto.
    pub position: usize,
    pub playlist_size: usize,
    pub playlist: String,
    pub artist: String,
    pub title: String,
}

/// Como pôr nome nos arquivos de um pedido.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    /// Pôr o número da playlist na frente do nome.
    pub number: bool,
    /// O modelo, ou vazio para o nome da mídia.
    pub pattern: String,
}

fn field_of(name: &str) -> Option<Field> {
    let name = name.to_lowercase();
    TOKENS.iter().find(|(known, _)| *known == name).map(|(_, field)| *field)
}

/// Os campos de uma parte do modelo: `(nome entre chaves, onde começa, onde termina)`.
fn tokens(pattern: &str) -> Vec<(&str, usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = pattern[from..].find('{').map(|at| at + from) {
        let rest = &pattern[start + 1..];
        match rest.find(['{', '}']) {
            // Um campo é o que está entre chaves e não tem chaves dentro.
            Some(end) if end > 0 && rest[end..].starts_with('}') => {
                found.push((&rest[..end], start, start + end + 2));
                from = start + end + 2;
            }
            _ => from = start + 1,
        }
    }
    found
}

/// Confere o modelo e diz que campos ele usa.
pub fn parse_pattern(pattern: &str) -> Result<Vec<Field>, String> {
    if pattern.trim().is_empty() || pattern.encode_utf16().count() > MAX_PATTERN_LENGTH {
        return Err(tr("Digite um modelo de nome válido."));
    }
    if pattern.contains(['/', '\\']) || pattern.contains("%(") || pattern.chars().any(char::is_control) {
        return Err(tr("O modelo deve ter apenas o nome do arquivo, sem pastas."));
    }
    let unknown = || tr("O modelo tem um campo desconhecido.");
    let mut fields = Vec::new();
    let mut remainder = String::new();
    let mut from = 0;
    for (name, start, end) in tokens(pattern) {
        remainder.push_str(&pattern[from..start]);
        from = end;
        let field = field_of(name).ok_or_else(unknown)?;
        if !fields.contains(&field) {
            fields.push(field);
        }
    }
    remainder.push_str(&pattern[from..]);
    if remainder.contains(['{', '}']) {
        return Err(unknown());
    }
    Ok(fields)
}

fn is_bad(c: char) -> bool {
    "<>:\"/\\|?*".contains(c) || c.is_control()
}

/// Se o nome é um que o Windows reserva (`CON`, `COM1`...), sozinho ou seguido de extensão.
fn is_reserved(text: &str) -> bool {
    let upper = text.to_uppercase();
    let numbered = |name: &str| {
        let rest = upper.strip_prefix(name)?;
        let mut chars = rest.chars();
        matches!(chars.next(), Some('1'..='9' | '¹' | '²' | '³')).then(|| chars.as_str())
    };
    let plain = ["CON", "PRN", "AUX", "NUL"].iter().find_map(|name| upper.strip_prefix(name));
    let rest = plain.or_else(|| numbered("COM")).or_else(|| numbered("LPT"));
    rest.is_some_and(|rest| matches!(rest.trim_start(), "" | ".") || rest.trim_start().starts_with('.'))
}

fn clean_name(text: &str) -> String {
    let replaced: String = text.chars().map(|c| if is_bad(c) { '_' } else { c }).collect();
    let joined = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = joined.trim_matches([' ', '.']);
    if is_reserved(text) { format!("_{text}") } else { text.to_owned() }
}

/// Corta em `limit` unidades UTF-16, sem partir um caractere.
fn truncate(text: &str, limit: usize) -> String {
    let mut used = 0;
    let kept: String = text
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= limit
        })
        .collect();
    kept.trim_end_matches(['.', ' ']).to_owned()
}

/// Onde o modelo separa um campo do outro: ` - `, ` – `, ` — `, ou `_ . , ; : |` com espaços em volta.
/// Devolve `(começo, fim)` em bytes do primeiro separador a partir de `from`.
fn next_separator(pattern: &str, from: usize) -> Option<(usize, usize)> {
    let chars: Vec<(usize, char)> = pattern[from..].char_indices().map(|(at, c)| (at + from, c)).collect();
    let end_of = |index: usize| chars.get(index).map_or(pattern.len(), |(at, _)| *at);
    let skip = |mut index: usize| {
        while chars.get(index).is_some_and(|(_, c)| c.is_whitespace()) {
            index += 1;
        }
        index
    };
    for start in 0..chars.len() {
        // Espaços, um traço, espaços.
        let after_spaces = skip(start);
        if after_spaces > start && chars.get(after_spaces).is_some_and(|(_, c)| "-–—".contains(*c)) {
            let after_dash = skip(after_spaces + 1);
            if after_dash > after_spaces + 1 {
                return Some((chars[start].0, end_of(after_dash)));
            }
        }
        // Espaços, um ou mais sinais, espaços.
        let mut after_marks = after_spaces;
        while chars.get(after_marks).is_some_and(|(_, c)| "_.,;:|".contains(*c)) {
            after_marks += 1;
        }
        if after_marks > after_spaces {
            return Some((chars[start].0, end_of(skip(after_marks))));
        }
    }
    None
}

/// O nome do arquivo (sem extensão) de um item. `legacy` é o nome que o item teria sem nada disto.
pub fn preferred_stem(item: &Naming, rules: &Rules, legacy: &str) -> Result<String, String> {
    let number = if rules.number && item.position > 0 {
        let width = item.position.max(item.playlist_size).to_string().len().max(2);
        format!("{:0width$}", item.position)
    } else {
        String::new()
    };
    if rules.pattern.is_empty() && number.is_empty() {
        return Ok(legacy.to_owned());
    }
    let fallback = |text: &str| if text.is_empty() { "KeyTune".to_owned() } else { text.to_owned() };
    let mut base = legacy.to_owned();
    let mut fields = Vec::new();
    if !rules.pattern.is_empty() {
        let pattern = rules.pattern.as_str();
        fields = parse_pattern(pattern)?;
        let title = match item.title.trim() {
            "" => fallback(legacy),
            title => title.to_owned(),
        };
        let value = |field: Field| match field {
            Field::Number => number.clone(),
            Field::Artist => item.artist.trim().to_owned(),
            Field::Title => title.clone(),
            Field::Playlist => item.playlist.trim().to_owned(),
        };
        // O separador do modelo fica onde ainda une dois campos que não estão vazios.
        let mut pieces = String::new();
        let mut separator = "";
        let mut start = 0;
        let render = |segment: &str, separator: &str, pieces: &mut String| {
            let mut text = String::new();
            let mut from = 0;
            for (name, begin, end) in tokens(segment) {
                text.push_str(&segment[from..begin]);
                text.push_str(&field_of(name).map(value).unwrap_or_default());
                from = end;
            }
            text.push_str(&segment[from..]);
            let text = text.trim();
            if !text.is_empty() {
                if !pieces.is_empty() {
                    pieces.push_str(separator);
                }
                pieces.push_str(text);
            }
        };
        while let Some((begin, end)) = next_separator(pattern, start) {
            render(&pattern[start..begin], separator, &mut pieces);
            separator = &pattern[begin..end];
            start = end;
        }
        render(&pattern[start..], separator, &mut pieces);
        let cleaned = clean_name(&pieces);
        base = if cleaned.is_empty() { fallback(legacy) } else { cleaned };
    }
    if !number.is_empty() && !fields.contains(&Field::Number) {
        base = format!("{number} - {}", fallback(&base));
    }
    Ok(truncate(&clean_name(&base), MAX_NAME_LENGTH))
}

/// O nome do arquivo (sem extensão) igual ao título que o KeyTune mostra.
///
/// Vazio quando não há título aproveitável (ausente ou, sem rótulo, o próprio
/// endereço da mídia): aí vale o nome que o yt-dlp escolhe.
pub fn file_stem(title: &str) -> String {
    const MAX_LENGTH: usize = 180;
    let text = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.contains("://") || text.contains("watch?v=") {
        return String::new();
    }
    let cleaned: String = text
        .chars()
        .take(MAX_LENGTH)
        .map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 32 { '_' } else { c })
        .collect();
    // O Windows recusa nomes terminados em ponto ou espaço.
    cleaned.trim_end_matches(['.', ' ']).to_owned()
}

/// Escapa o `%` do nome para o modelo de saída do yt-dlp.
pub fn output_template(stem: &str) -> String {
    format!("{}.%(ext)s", stem.replace('%', "%%"))
}

/// Dá a cada nome um que ainda não foi usado, sem diferenciar maiúsculas. Vazio fica vazio.
pub fn unique_stem(stem: &str, used: &mut HashSet<String>) -> String {
    if stem.is_empty() {
        return String::new();
    }
    let names = std::iter::once(stem.to_owned()).chain((2..).map(|number| format!("{stem} ({number})")));
    names.into_iter().find(|name| used.insert(name.to_lowercase())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Naming {
        Naming {
            position: 7,
            playlist_size: 103,
            playlist: "Minha seleção".into(),
            artist: "Artista".into(),
            title: "Canção".into(),
        }
    }

    fn render(number: bool, pattern: &str, item: &Naming) -> String {
        let rules = Rules { number, pattern: pattern.into() };
        preferred_stem(item, &rules, "Artista — Canção").unwrap()
    }

    #[test]
    fn the_name_is_unchanged_when_no_option_is_enabled() {
        assert_eq!(render(false, "", &item()), "Artista — Canção");
    }

    #[test]
    fn numbers_by_the_position_with_enough_digits() {
        assert_eq!(render(true, "", &item()), "007 - Artista — Canção");
        let short = Naming { playlist_size: 12, ..item() };
        assert_eq!(render(true, "", &short), "07 - Artista — Canção");
        // Um item solto não tem posição para numerar.
        let loose = Naming { position: 0, ..item() };
        assert_eq!(render(true, "", &loose), "Artista — Canção");
    }

    #[test]
    fn the_number_is_not_repeated_and_missing_separators_go_away() {
        assert_eq!(render(true, "{playlist} - {number} - {title}", &item()), "Minha seleção - 007 - Canção");
        let no_artist = Naming { artist: String::new(), ..item() };
        assert_eq!(render(false, "{número}_{artista} - {Título}", &no_artist), "Canção");
        assert_eq!(render(true, "{número}_{artista} - {Título}", &no_artist), "007 - Canção");
        assert_eq!(render(true, "pré-fixo - {título}", &item()), "007 - pré-fixo - Canção");
        assert_eq!(render(false, "{artista} - {título}", &item()), "Artista - Canção");
        assert_eq!(render(false, "{artist}, {title}", &item()), "Artista, Canção");
    }

    #[test]
    fn metadata_cannot_create_a_path_or_change_the_output_syntax() {
        let wild = Naming { title: "..\\pasta/100% %(id)s".into(), ..item() };
        let name = render(false, "{title}", &wild);
        assert_eq!(name, "_pasta_100% %(id)s");
        assert_eq!(output_template(&name), "_pasta_100%% %%(id)s.%(ext)s");
        let reserved = Naming { title: "nul.txt".into(), ..item() };
        assert_eq!(render(false, "{title}", &reserved), "_nul.txt");
        let control = Naming { title: "ab\u{9f}c".into(), ..item() };
        assert_eq!(render(false, "{title}", &control), "ab_c");
    }

    #[test]
    fn bad_templates_are_refused_and_long_names_are_cut() {
        let long = "🎵".repeat(81);
        for pattern in
            ["", "../{title}", "nome\\{title}", "%(title)s", "{year}", "{title", "model\u{7f}", "model\u{9f}", &long]
        {
            assert!(parse_pattern(pattern).is_err(), "{pattern:?} devia ser recusado");
        }
        assert_eq!(parse_pattern("{número} {Artista} {title} {playlist}").unwrap().len(), 4);
        let huge = Naming { title: "🎵".repeat(100), ..item() };
        let name = render(true, "{title}", &huge);
        assert!(name.starts_with("007 - "));
        assert!(name.encode_utf16().count() <= 120);
    }

    #[test]
    fn the_separator_stays_only_between_two_filled_fields() {
        fn found(text: &str) -> Option<&str> {
            next_separator(text, 0).map(|(start, end)| &text[start..end])
        }
        assert_eq!(found("a - b"), Some(" - "));
        assert_eq!(found("a_b"), Some("_"));
        assert_eq!(found("a , b"), Some(" , "));
        assert_eq!(found("a-b"), None);
        assert_eq!(found("pré-fixo"), None);
        assert_eq!(found("a — b"), Some(" — "));
    }

    #[test]
    fn reserved_names_get_a_prefix() {
        assert!(is_reserved("con"));
        assert!(is_reserved("NUL.txt"));
        assert!(is_reserved("com1"));
        assert!(is_reserved("LPT³"));
        assert!(!is_reserved("com10"));
        assert!(!is_reserved("console"));
        assert!(!is_reserved("com0"));
    }

    #[test]
    fn the_stem_is_the_title_shown_in_the_player() {
        let title = "Matheus & Kauan - Topic \u{2014} Chora De Tabela (Ao Vivo)";
        assert_eq!(file_stem(title), title);
        assert_eq!(file_stem("  AC/DC:  \"Hells\"?  "), "AC_DC_ _Hells__");
        assert_eq!(file_stem("Fim..."), "Fim");
        assert!(file_stem(&"x".repeat(500)).chars().count() <= 180);
        for value in ["", "  ", "https://www.youtube.com/watch?v=abc123DEF45", "watch?v=abc123DEF45"] {
            assert_eq!(file_stem(value), "", "{value:?}");
        }
    }

    #[test]
    fn names_are_never_repeated() {
        let mut used = HashSet::from(["fim".to_owned()]);
        assert_eq!(unique_stem("Fim", &mut used), "Fim (2)");
        assert_eq!(unique_stem("fim", &mut used), "fim (3)");
        assert_eq!(unique_stem("", &mut used), "");
    }
}
