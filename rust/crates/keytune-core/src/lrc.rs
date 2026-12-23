//! Letra sincronizada, no formato LRC: `[mm:ss.xx]texto` em cada linha.

/// Um verso e quando ele começa, em milissegundos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub start_ms: i64,
    pub text: String,
}

/// Lê "mm:ss", "mm:ss.xx" ou "mm:ss:xx".
fn time(text: &str) -> Option<i64> {
    let digits = |text: &str, most: usize| {
        let valid = (1..=most).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
        valid.then(|| text.parse::<i64>().ok()).flatten()
    };
    let (minutes, rest) = text.split_once(':')?;
    let (seconds, fraction) = rest.split_once(['.', ':']).map_or((rest, None), |(s, f)| (s, Some(f)));
    let fraction = match fraction {
        // "5" é um décimo, "12" são centésimos, "123" milésimos.
        Some(text) => digits(text, 3)? * 10_i64.pow(3 - text.len() as u32),
        None => 0,
    };
    Some((digits(minutes, 3)? * 60 + digits(seconds, 2)?) * 1000 + fraction)
}

/// O texto sem as marcas `<mm:ss.xx>` de cada palavra e sem espaços sobrando.
fn clean(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').map(|end| start + end);
        match end.filter(|end| time(&rest[start + 1..*end]).is_some()) {
            Some(end) => {
                result.push_str(&rest[..start]);
                rest = &rest[end + 1..];
            }
            None => {
                result.push_str(&rest[..=start]);
                rest = &rest[start + 1..];
            }
        }
    }
    result.push_str(rest);
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Os versos com tempo, em ordem. Um verso vazio marca uma pausa no canto.
pub fn parse(text: &str) -> Vec<Line> {
    let mut offset = 0;
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim();
        let tag = rest.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).and_then(|tag| tag.split_once(':'));
        if let Some((name, value)) = tag
            && name.trim().eq_ignore_ascii_case("offset")
        {
            // Positivo adianta a letra.
            offset = value.trim().parse::<i64>().unwrap_or(0).clamp(-3_600_000, 3_600_000);
            continue;
        }
        // Um refrão repetido traz vários tempos na mesma linha.
        let mut starts = Vec::new();
        while let Some((stamp, after)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            let Some(start) = time(stamp) else { break };
            starts.push(start);
            rest = after.trim_start();
        }
        let text = clean(rest);
        lines.extend(starts.into_iter().map(|start_ms| Line { start_ms, text: text.clone() }));
    }
    lines.sort_by_key(|line| line.start_ms);
    for line in &mut lines {
        line.start_ms = (line.start_ms - offset).max(0);
    }
    lines
}

/// O verso que está sendo cantado, ou `None` antes do primeiro.
pub fn line_at(lines: &[Line], position_ms: i64) -> Option<usize> {
    lines.partition_point(|line| line.start_ms <= position_ms).checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_variants_found_in_the_wild() {
        let text =
            "[ar:Ana]\n[offset:+500]\n[00:10.5]Um <00:11.00>dois\n[00:20][01:02:03]Refrão\n[00:15.123]\nsolto\n[xx]a";
        let lines = parse(text);
        let found: Vec<(i64, &str)> = lines.iter().map(|line| (line.start_ms, line.text.as_str())).collect();
        assert_eq!(found, [(10_000, "Um dois"), (14_623, ""), (19_500, "Refrão"), (61_530, "Refrão")]);
        assert_eq!(
            [0, 10_000, 14_700, 99_999].map(|position| line_at(&lines, position)),
            [None, Some(0), Some(1), Some(3)]
        );
        assert_eq!(clean("a < b <3 <c>"), "a < b <3 <c>");
        assert!(parse("[é:ã]x\n[").is_empty());
    }
}
