//! O plano B das letras: a letra simples do YouTube Music (`player/lyrics/ytmusic.py`).
//!
//! Quando o LRCLIB não tem nada, procura a música na busca de "músicas" do YouTube Music, pede
//! a fila "A seguir" dela, que traz o endereço da aba de letra, e lê o texto dessa página. Não
//! precisa de conta e nunca falha para quem chamou: qualquer problema vale por "não achei".

use serde_json::{Value, json};

use crate::music::{self, SearchKind};

/// A letra e o nome que o YouTube Music dá à música, para o cabeçalho.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Found {
    pub lyrics: String,
    pub title: String,
    pub artist: String,
}

/// O primeiro resultado da busca de músicas.
#[derive(Debug, Clone, PartialEq)]
struct Top {
    video_id: String,
    title: String,
    artist: String,
}

/// `Some` com a letra, o título e os artistas, ou `None` se algum passo não deu.
pub(super) fn find(query: &str) -> Option<Found> {
    let search = json!({ "query": query, "params": SearchKind::Songs.params() });
    let top = top_song(&music::request("search", search, &[], None).ok()?)?;
    let next = music::request("next", watch_body(&top.video_id), &[], None).ok()?;
    let browse_id = lyrics_browse_id(&next)?;
    let page = music::request("browse", json!({ "browseId": browse_id }), &[], None).ok()?;
    Some(Found { lyrics: description(&page)?, title: top.title, artist: top.artist })
}

/// O corpo do pedido que `get_watch_playlist(videoId=...)` do ytmusicapi faz.
fn watch_body(video_id: &str) -> Value {
    json!({
        "enablePersistentPlaylistPanel": true,
        "isAudioOnly": true,
        "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
        "videoId": video_id,
        "playlistId": format!("RDAMVM{video_id}"),
        "watchEndpointMusicSupportedConfigs": {
            "watchEndpointMusicConfig": { "hasPersistentPlaylistPanel": true, "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
        },
    })
}

/// A primeira linha da primeira lista da busca: id, título e artistas.
fn top_song(answer: &Value) -> Option<Top> {
    let row = music::first(answer, "musicShelfRenderer")?
        .get("contents")?
        .as_array()?
        .first()?
        .get("musicResponsiveListItemRenderer")?;
    let video_id = row
        .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer")
        .and_then(|button| button.pointer("/playNavigationEndpoint/watchEndpoint/videoId"))
        .or_else(|| row.pointer("/playlistItemData/videoId"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())?;
    let title = column(row, 0).first().and_then(|run| run.get("text")).and_then(Value::as_str).unwrap_or_default();
    // Um terceiro campo (visualizações, em vídeos) continua a segunda linha, depois de um separador vazio.
    let mut details = column(row, 1).to_vec();
    if !column(row, 2).is_empty() {
        details.push(json!({ "text": "" }));
        details.extend_from_slice(column(row, 2));
    }
    Some(Top { video_id: video_id.to_owned(), title: title.trim().to_owned(), artist: artists(&details).join(", ") })
}

/// Os pedaços de texto de uma das colunas de uma linha da busca.
fn column(row: &Value, index: usize) -> &[Value] {
    let runs = row.pointer(&format!("/flexColumns/{index}/musicResponsiveListItemFlexColumnRenderer/text/runs"));
    runs.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// O que um pedaço da linha de detalhes diz ser (`parse_song_run`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Album,
    Artist,
    Duration,
    Year,
    Views,
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(char::is_numeric)
}

/// "3:45" ou "1:02:03".
fn is_duration(text: &str) -> bool {
    text.split(':').count() >= 2 && text.split(':').all(is_number)
}

/// Um número de reproduções escrito como o YouTube Music escreve ("1,7 mi de", "조회수 17억회").
fn is_views(text: &str) -> bool {
    let mut text = text;
    let mut prefixed = false;
    // Sem nenhuma letra latina, uma palavra antes do número ("播放次數：4505") pode ser o rótulo.
    if !text.chars().any(|letter| letter.is_ascii_alphabetic()) {
        let separator = |letter: char| {
            letter.is_whitespace()
                || letter == ':'
                || letter == '\u{ff1a}'
                || matches!(letter, '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}')
        };
        let end =
            text.char_indices().take_while(|(_, letter)| !letter.is_numeric()).find(|(_, letter)| separator(*letter));
        if let Some((start, letter)) = end {
            text = &text[start + letter.len_utf8()..];
            prefixed = true;
        }
    }
    if !text.starts_with(char::is_numeric) {
        return false;
    }
    // "2Pac" é um artista, não uma contagem a que tiraram a palavra.
    prefixed || !text.is_ascii() || text.contains(' ')
}

fn part_of(run: &Value) -> Part {
    let text = run.get("text").and_then(Value::as_str).unwrap_or_default();
    if run.get("navigationEndpoint").is_some() {
        let id = run.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str).unwrap_or_default();
        return if id.starts_with("MPRE") || id.contains("release_detail") { Part::Album } else { Part::Artist };
    }
    if is_duration(text) {
        Part::Duration
    } else if text.chars().count() == 4 && is_number(text) {
        Part::Year
    } else if is_views(text) {
        Part::Views
    } else {
        Part::Artist
    }
}

/// Os nomes dos artistas na linha "Artista • Álbum • 3:45" (`parse_song_runs`). Um rótulo de tipo
/// sem link antes dos artistas ("Música • Artista") não é um deles.
fn artists(runs: &[Value]) -> Vec<String> {
    let separator = json!({ "text": " • " });
    let mut runs = runs;
    if runs.len() > 2
        && runs[0].get("navigationEndpoint").is_none()
        && part_of(&runs[0]) == Part::Artist
        && runs[1] == separator
        && part_of(&runs[2]) != Part::Album
    {
        runs = &runs[2..];
    }
    // Os pedaços de índice ímpar são os separadores.
    let names = runs.iter().step_by(2).filter(|run| part_of(run) == Part::Artist);
    names.filter_map(|run| run.get("text")?.as_str()).filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

/// O endereço da aba de letra da fila "A seguir". Uma música sem letra tem a aba desligada.
fn lyrics_browse_id(answer: &Value) -> Option<String> {
    let tabs = answer
        .pointer(
            "/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs",
        )?
        .as_array()?;
    let lyrics = tabs.iter().filter_map(|tab| tab.get("tabRenderer")).filter(|tab| tab.get("unselectable").is_none());
    let endpoints = lyrics.filter_map(|tab| tab.pointer("/endpoint/browseEndpoint"));
    let is_lyrics = |endpoint: &&Value| {
        let kind = endpoint.pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType");
        kind.and_then(Value::as_str) == Some("MUSIC_PAGE_TYPE_TRACK_LYRICS")
    };
    let id = endpoints.filter(is_lyrics).filter_map(|endpoint| endpoint.get("browseId")?.as_str()).last()?;
    Some(id.to_owned()).filter(|id| !id.is_empty())
}

/// O texto da letra na página dela.
fn description(answer: &Value) -> Option<String> {
    let shelf = answer.pointer("/contents/sectionListRenderer/contents/0/musicDescriptionShelfRenderer")?;
    let text = shelf.pointer("/description/runs/0/text")?.as_str()?;
    Some(text.to_owned()).filter(|text| !text.is_empty())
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

    fn row_with(video: &str, columns: Vec<Vec<Value>>) -> Value {
        let columns: Vec<Value> = columns
            .into_iter()
            .map(|runs| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } }))
            .collect();
        json!({ "musicResponsiveListItemRenderer": {
            "overlay": { "musicItemThumbnailOverlayRenderer": { "content": { "musicPlayButtonRenderer": {
                "playNavigationEndpoint": { "watchEndpoint": { "videoId": video } }
            } } } },
            "flexColumns": columns,
        } })
    }

    fn row(video: &str, title: &str, details: Vec<Value>) -> Value {
        row_with(video, vec![vec![run(title)], details])
    }

    fn search(rows: Vec<Value>) -> Value {
        json!({ "contents": { "tabbedSearchResultsRenderer": { "tabs": [{ "tabRenderer": { "content": {
            "sectionListRenderer": { "contents": [{ "musicShelfRenderer": { "contents": rows } }] }
        } } }] } } })
    }

    #[test]
    fn the_top_song_has_the_artists_joined_by_commas() {
        let details = vec![
            linked("Oasis", "UCmMUZbaYdNH0bEd1PAlAqsA"),
            run(" & "),
            linked("Noel", "UC1"),
            run(" • "),
            linked("Morning Glory", "MPREb_IInSY5QXXrW"),
            run(" • "),
            run("4:19"),
        ];
        let answer = search(vec![row("bx1Bh8ZvH84", " Wonderwall ", details), row("outra", "Outra", vec![])]);
        let top = top_song(&answer).unwrap();
        assert_eq!(
            top,
            Top { video_id: "bx1Bh8ZvH84".into(), title: "Wonderwall".into(), artist: "Oasis, Noel".into() }
        );
    }

    #[test]
    fn a_type_label_before_the_artists_is_not_an_artist() {
        let details = vec![run("Música"), run(" • "), linked("Ana", "UC2"), run(" • "), run("3:05")];
        assert_eq!(artists(&details), ["Ana"]);
        // Um artista sem link, sem rótulo de tipo antes: é o primeiro mesmo.
        let plain = vec![run("Various Artists"), run(" • "), linked("Álbum", "MPREb_1"), run(" • "), run("2019")];
        assert_eq!(artists(&plain), ["Various Artists"]);
        // Sem artista nenhum, só duração.
        assert!(artists(&[run("3:05")]).is_empty());
    }

    #[test]
    fn the_third_column_continues_the_detail_line() {
        // "Ana" e, depois do separador vazio, "1,2 mi de": o separador vazio mantém os pares certos.
        let columns = vec![vec![run("T")], vec![linked("Ana", "UC2")], vec![run("1,2 mi de")]];
        let top = top_song(&search(vec![row_with("v", columns)])).unwrap();
        assert_eq!(top.artist, "Ana");
        let details = [linked("Ana", "UC2"), run(""), run("1,2 mi de")];
        assert_eq!(artists(&details), ["Ana"]);
    }

    #[test]
    fn a_search_without_a_playable_row_finds_nothing() {
        assert_eq!(top_song(&json!({})), None);
        assert_eq!(top_song(&search(vec![])), None);
        assert_eq!(top_song(&search(vec![json!({ "itemSectionRenderer": {} })])), None);
        let no_video = json!({ "musicResponsiveListItemRenderer": { "flexColumns": [] } });
        assert_eq!(top_song(&search(vec![no_video])), None);
    }

    #[test]
    fn the_video_id_may_come_from_the_item_data() {
        let item = json!({ "musicResponsiveListItemRenderer": { "playlistItemData": { "videoId": "abc" }, "flexColumns": [] } });
        let top = top_song(&search(vec![item])).unwrap();
        assert_eq!((top.video_id.as_str(), top.title.as_str(), top.artist.as_str()), ("abc", "", ""));
    }

    #[test]
    fn the_kind_of_each_piece_follows_ytmusicapi() {
        assert_eq!(part_of(&linked("Álbum", "MPREb_x")), Part::Album);
        assert_eq!(part_of(&linked("Álbum", "x-release_detail-y")), Part::Album);
        assert_eq!(part_of(&linked("Ana", "UC1")), Part::Artist);
        assert_eq!(part_of(&run("3:05")), Part::Duration);
        assert_eq!(part_of(&run("1:02:03")), Part::Duration);
        assert_eq!(part_of(&run("2019")), Part::Year);
        assert_eq!(part_of(&run("1,7 mi de")), Part::Views);
        assert_eq!(part_of(&run("386M views")), Part::Views);
        assert_eq!(part_of(&run("2Pac")), Part::Artist);
        assert_eq!(part_of(&run("21 Savage")), Part::Views);
        assert_eq!(part_of(&run("Ana")), Part::Artist);
        assert_eq!(part_of(&run("조회수 17억회")), Part::Views);
    }

    fn watch(tabs: Vec<Value>) -> Value {
        json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": { "tabbedRenderer": {
            "watchNextTabbedResultsRenderer": { "tabs": tabs }
        } } } })
    }

    fn tab(kind: &str, id: &str) -> Value {
        json!({ "tabRenderer": { "endpoint": { "browseEndpoint": { "browseId": id, "browseEndpointContextSupportedConfigs": {
            "browseEndpointContextMusicConfig": { "pageType": kind }
        } } } } })
    }

    #[test]
    fn the_lyrics_tab_gives_the_page_to_read() {
        let up_next = json!({ "tabRenderer": { "content": {} } });
        let answer = watch(vec![
            up_next,
            tab("MUSIC_PAGE_TYPE_TRACK_LYRICS", "MPLYt_abc"),
            tab("MUSIC_PAGE_TYPE_TRACK_RELATED", "MPTRt_x"),
        ]);
        assert_eq!(lyrics_browse_id(&answer).as_deref(), Some("MPLYt_abc"));
    }

    #[test]
    fn a_song_without_lyrics_has_the_tab_turned_off() {
        let mut off = tab("MUSIC_PAGE_TYPE_TRACK_LYRICS", "MPLYt_abc");
        off["tabRenderer"]["unselectable"] = json!(true);
        assert_eq!(lyrics_browse_id(&watch(vec![off])), None);
        let related_only = watch(vec![tab("MUSIC_PAGE_TYPE_TRACK_RELATED", "MPTRt_x")]);
        assert_eq!(lyrics_browse_id(&related_only), None);
        assert_eq!(lyrics_browse_id(&watch(vec![tab("MUSIC_PAGE_TYPE_TRACK_LYRICS", "")])), None);
        assert_eq!(lyrics_browse_id(&json!({})), None);
    }

    #[test]
    fn the_lyrics_are_the_text_of_the_description() {
        let page = |text: &str| {
            json!({ "contents": { "sectionListRenderer": { "contents": [{ "musicDescriptionShelfRenderer": {
            "description": { "runs": [{ "text": text }] }, "footer": { "runs": [{ "text": "Fonte: LyricFind" }] }
        } }] } } })
        };
        assert_eq!(
            description(&page("Primeira linha\nSegunda linha")).as_deref(),
            Some("Primeira linha\nSegunda linha")
        );
        assert_eq!(description(&page("")), None);
        assert_eq!(
            description(
                &json!({ "contents": { "sectionListRenderer": { "contents": [{ "musicShelfRenderer": {} }] } } })
            ),
            None
        );
        assert_eq!(description(&json!({})), None);
    }

    #[test]
    fn the_watch_request_is_the_one_ytmusicapi_makes() {
        let body = watch_body("bx1Bh8ZvH84");
        assert_eq!(body["videoId"], "bx1Bh8ZvH84");
        assert_eq!(body["playlistId"], "RDAMVMbx1Bh8ZvH84");
        assert_eq!(body["isAudioOnly"], true);
        assert_eq!(
            body["watchEndpointMusicSupportedConfigs"]["watchEndpointMusicConfig"]["musicVideoType"],
            "MUSIC_VIDEO_TYPE_ATV"
        );
        assert_eq!(SearchKind::Songs.params(), "EgWKAQIIAWoMEA4QChADEAQQCRAF");
    }
}
