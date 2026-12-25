//! A linha de detalhes de uma faixa, vídeo ou álbum do YouTube Music ("Artista • Álbum • 3:45"),
//! lida como o ytmusicapi a lê (`parse_song_runs`): cada pedaço, de dois em dois, vira um artista,
//! o álbum, a duração, o ano ou as reproduções.

use serde_json::{Value, json};

/// Um artista ou álbum: o nome e, quando o pedaço leva a uma página, o endereço dela.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Named {
    pub name: String,
    pub id: Option<String>,
}

/// O que uma linha de detalhes diz da faixa.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Song {
    pub artists: Vec<Named>,
    pub album: Option<Named>,
    pub views: Option<String>,
    pub duration: Option<String>,
    pub year: Option<String>,
}

/// O que um pedaço da linha é.
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Album(Named),
    Artist(Named),
    Duration(String),
    Year(String),
    Views(String),
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(char::is_numeric)
}

/// "3:45" ou "1:02:03".
fn is_duration(text: &str) -> bool {
    text.split(':').count() >= 2 && text.split(':').all(is_number)
}

/// Um número de reproduções como o YouTube Music escreve ("1.1M plays", "1,7 mi de reproduções",
/// "조회수 17억회"): a parte de antes do primeiro espaço, ou `None` se o texto não é uma contagem
/// (`parse_views`).
fn views(text: &str) -> Option<String> {
    let mut text = text;
    let mut prefixed = false;
    // Sem nenhuma letra latina, uma palavra antes do número ("播放次數：4505") pode ser o rótulo.
    if !text.chars().any(|letter| letter.is_ascii_alphabetic()) {
        let separator = |letter: char| {
            letter.is_whitespace()
                || matches!(letter, ':' | '\u{ff1a}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}')
        };
        let label =
            text.char_indices().take_while(|(_, letter)| !letter.is_numeric()).find(|(_, letter)| separator(*letter));
        if let Some((start, letter)) = label {
            text = &text[start + letter.len_utf8()..];
            prefixed = true;
        }
    }
    if !text.starts_with(char::is_numeric) {
        return None;
    }
    // "2Pac" é um artista, não uma contagem a que tiraram a palavra.
    if !prefixed && text.is_ascii() && !text.contains(' ') {
        return None;
    }
    // O espaço sem quebra cola o número à grandeza ("1,7\u{a0}Mrd. Aufrufe").
    let head: Vec<&str> = text.split(' ').next().unwrap_or_default().split('\u{a0}').take(2).collect();
    Some(head.join("\u{a0}"))
}

fn part_of(run: &Value) -> Part {
    let text = run.get("text").and_then(Value::as_str).unwrap_or_default();
    if run.get("navigationEndpoint").is_some() {
        let id = run.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str);
        let named = Named { name: text.to_owned(), id: id.map(str::to_owned) };
        let is_album = id.is_some_and(|id| id.starts_with("MPRE") || id.contains("release_detail"));
        return if is_album { Part::Album(named) } else { Part::Artist(named) };
    }
    if is_duration(text) {
        Part::Duration(text.to_owned())
    } else if text.chars().count() == 4 && is_number(text) {
        Part::Year(text.to_owned())
    } else if let Some(views) = views(text) {
        Part::Views(views)
    } else {
        Part::Artist(Named { name: text.to_owned(), id: None })
    }
}

/// Lê a linha. Com `skip_type_spec`, o rótulo de tipo sem link antes dos artistas ("Música • Artista")
/// não vira um artista.
pub(crate) fn parse(runs: &[Value], skip_type_spec: bool) -> Song {
    let mut runs = runs;
    if skip_type_spec
        && runs.len() > 2
        && runs[0].get("navigationEndpoint").is_none()
        && matches!(part_of(&runs[0]), Part::Artist(_))
        && runs[1] == json!({ "text": " • " })
        && matches!(part_of(&runs[2]), Part::Artist(_) | Part::Duration(_) | Part::Views(_) | Part::Year(_))
    {
        runs = &runs[2..];
    }
    let mut song = Song::default();
    // Os pedaços de índice ímpar são os separadores.
    for run in runs.iter().step_by(2) {
        match part_of(run) {
            Part::Album(album) => song.album = Some(album),
            Part::Artist(artist) => song.artists.push(artist),
            Part::Views(count) => song.views = Some(count),
            Part::Duration(duration) => song.duration = Some(duration),
            Part::Year(year) => song.year = Some(year),
        }
    }
    song
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Value {
        json!({ "text": text })
    }

    fn linked(text: &str, id: &str) -> Value {
        json!({ "text": text, "navigationEndpoint": { "browseEndpoint": { "browseId": id } } })
    }

    fn named(name: &str, id: Option<&str>) -> Named {
        Named { name: name.into(), id: id.map(str::to_owned) }
    }

    #[test]
    fn the_kind_of_each_piece_follows_ytmusicapi() {
        assert_eq!(part_of(&linked("Álbum", "MPREb_x")), Part::Album(named("Álbum", Some("MPREb_x"))));
        assert!(matches!(part_of(&linked("Álbum", "x-release_detail-y")), Part::Album(_)));
        assert_eq!(part_of(&linked("Ana", "UC1")), Part::Artist(named("Ana", Some("UC1"))));
        assert_eq!(
            part_of(&json!({ "text": "Sem id", "navigationEndpoint": {} })),
            Part::Artist(named("Sem id", None))
        );
        assert_eq!(part_of(&run("3:05")), Part::Duration("3:05".into()));
        assert_eq!(part_of(&run("1:02:03")), Part::Duration("1:02:03".into()));
        assert_eq!(part_of(&run("2019")), Part::Year("2019".into()));
        assert_eq!(part_of(&run("1.1M plays")), Part::Views("1.1M".into()));
        assert_eq!(part_of(&run("1,7 mi de reproduções")), Part::Views("1,7".into()));
        assert_eq!(part_of(&run("386M views")), Part::Views("386M".into()));
        assert_eq!(part_of(&run("1,7\u{a0}Mrd. Aufrufe")), Part::Views("1,7\u{a0}Mrd.".into()));
        assert_eq!(part_of(&run("2Pac")), Part::Artist(named("2Pac", None)));
        assert_eq!(part_of(&run("Ana")), Part::Artist(named("Ana", None)));
        // Uma palavra com número e espaço também parece uma contagem ("Maroon 5", "21 Savage"), como no Python.
        assert!(matches!(part_of(&run("21 Savage")), Part::Views(_)));
        assert_eq!(part_of(&run("조회수 17억회")), Part::Views("17억회".into()));
        assert_eq!(part_of(&run("播放次數：4505")), Part::Views("4505".into()));
    }

    #[test]
    fn a_detail_line_gives_artists_album_duration_year_and_views() {
        let line = vec![
            linked("Oasis", "UCmMUZbaYdNH0bEd1PAlAqsA"),
            run(" & "),
            linked("Noel", "UC1"),
            run(" • "),
            linked("Morning Glory", "MPREb_IInSY5QXXrW"),
            run(" • "),
            run("4:19"),
        ];
        let song = parse(&line, true);
        assert_eq!(song.artists, [named("Oasis", Some("UCmMUZbaYdNH0bEd1PAlAqsA")), named("Noel", Some("UC1"))]);
        assert_eq!(song.album, Some(named("Morning Glory", Some("MPREb_IInSY5QXXrW"))));
        assert_eq!((song.duration.as_deref(), song.year, song.views), (Some("4:19"), None, None));
        let video = vec![linked("Canal", "UC9"), run(" • "), run("1.1M views"), run(" • "), run("3:05")];
        let song = parse(&video, true);
        assert_eq!((song.views.as_deref(), song.duration.as_deref(), song.album), (Some("1.1M"), Some("3:05"), None));
        let album = vec![run("Álbum"), run(" • "), linked("Oasis", "UC1"), run(" • "), run("1995")];
        let song = parse(&album, true);
        assert_eq!((song.artists, song.year.as_deref()), (vec![named("Oasis", Some("UC1"))], Some("1995")));
    }

    #[test]
    fn a_type_label_before_the_artists_is_not_an_artist() {
        let details = vec![run("Música"), run(" • "), linked("Ana", "UC2"), run(" • "), run("3:05")];
        assert_eq!(parse(&details, true).artists, [named("Ana", Some("UC2"))]);
        // Sem pedir para pular o rótulo, ele conta como artista sem endereço.
        assert_eq!(parse(&details, false).artists, [named("Música", None), named("Ana", Some("UC2"))]);
        // Um artista sem link, sem rótulo de tipo antes: é o primeiro mesmo.
        let plain = vec![run("Various Artists"), run(" • "), linked("Álbum", "MPREb_1"), run(" • "), run("2019")];
        assert_eq!(parse(&plain, true).artists, [named("Various Artists", None)]);
        // Sem artista nenhum, só a duração.
        assert!(parse(&[run("3:05")], true).artists.is_empty());
        // O rótulo seguido só de duração também é pulado.
        let only_duration = vec![run("Vídeo"), run(" • "), run("3:05")];
        let song = parse(&only_duration, true);
        assert_eq!((song.artists.len(), song.duration.as_deref()), (0, Some("3:05")));
    }

    #[test]
    fn a_third_column_continues_the_line_after_an_empty_separator() {
        let line = vec![linked("Ana", "UC2"), run(""), run("1,2 mi de")];
        let song = parse(&line, true);
        assert_eq!(song.artists, [named("Ana", Some("UC2"))]);
        assert_eq!(song.views.as_deref(), Some("1,2"));
    }
}
