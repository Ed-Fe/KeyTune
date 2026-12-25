//! A busca do YouTube Music que os plugins fazem (`youtube_music.search`), com os mesmos campos que a
//! versão em Python devolve (`normalize_music_search_results`): quem canta, o álbum, as reproduções,
//! os códigos para salvar na biblioteca e o artista de cada faixa.
//!
//! O Python lê a busca com o ytmusicapi, que pede as respostas em inglês: é dessa forma que o
//! texto das reproduções ("1.1M plays") e das playlists ("12 songs") chega e é reescrito em
//! português. Aqui o pedido também sai em inglês, e as contas são as mesmas.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::account::Account;
use crate::http::{Error, Result};
use crate::music::{self, SearchKind};
use crate::song_runs::{self, Song};
use crate::youtube;

/// O idioma em que as respostas são pedidas (o do ytmusicapi).
const LANGUAGE: &str = "en";

/// Um resultado da busca, como o Python o entrega ao plugin.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    /// `youtube_music` ou `youtube`.
    pub source: &'static str,
    /// `song`, `video`, `album`, `artist` ou `playlist`.
    pub result_type: &'static str,
    pub title: String,
    pub subtitle: String,
    pub detail_text: String,
    pub video_id: String,
    pub playlist_id: String,
    pub browse_id: String,
    pub feedback_add_token: String,
    pub feedback_remove_token: String,
    pub in_library: bool,
    pub owner_browse_id: String,
    pub owner_title: String,
    pub is_live: bool,
    pub duration_seconds: i64,
}

/// O que o pedido devolveu: as linhas lidas, quantas eram e por onde a lista continua.
struct Page {
    items: Vec<Item>,
    rows: usize,
    next: Option<String>,
}

/// Pede a busca em inglês. Um login vencido não a impede: ela vale sem a conta.
fn ask(body: &Value, query: &[(&str, &str)], account: Option<&Account>) -> Result<Value> {
    match music::request_in(LANGUAGE, "search", body.clone(), query, account) {
        Err(Error::SignedOut) => music::request_in(LANGUAGE, "search", body.clone(), query, None),
        answer => answer,
    }
}

/// Os resultados de uma busca, de página em página até juntar `limit` linhas (o `limit` do ytmusicapi):
/// a última página pode passar do limite, e nada é cortado.
pub fn search(query: &str, kind: SearchKind, limit: usize, account: Option<&Account>) -> Result<Vec<Item>> {
    let body = json!({ "query": query, "params": kind.params() });
    let mut page = parse(&ask(&body, &[], account)?, kind);
    let mut items = std::mem::take(&mut page.items);
    let mut rows = page.rows;
    while rows < limit {
        let Some(token) = page.next.take() else { break };
        page = parse(&ask(&body, &[("ctoken", &token), ("continuation", &token)], account)?, kind);
        // Uma página sem linhas encerra a busca, como no ytmusicapi.
        if page.rows == 0 {
            break;
        }
        rows += page.rows;
        items.append(&mut page.items);
    }
    Ok(items)
}

fn parse(answer: &Value, kind: SearchKind) -> Page {
    let mut shelves = music::every(answer, "musicShelfRenderer");
    shelves.extend(music::every(answer, "musicShelfContinuation"));
    let rows: Vec<&Value> = shelves
        .iter()
        .filter_map(|shelf| shelf.get("contents")?.as_array())
        .flatten()
        .filter_map(|entry| entry.get("musicResponsiveListItemRenderer"))
        .collect();
    let next = shelves.iter().find_map(|shelf| {
        let token = shelf.pointer("/continuations/0/nextContinuationData/continuation")?.as_str()?;
        Some(token.to_owned())
    });
    Page { rows: rows.len(), items: rows.into_iter().filter_map(|row| item(row, kind)).collect(), next }
}

fn item(row: &Value, kind: SearchKind) -> Option<Item> {
    match kind {
        SearchKind::Songs => track(row, "song"),
        SearchKind::Videos => track(row, "video"),
        SearchKind::Albums => album(row),
        SearchKind::Artists => artist(row),
        SearchKind::Playlists => playlist(row),
    }
}

/// Os pedaços de texto de uma das colunas de uma linha.
fn column(row: &Value, index: usize) -> &[Value] {
    let runs = row.pointer(&format!("/flexColumns/{index}/musicResponsiveListItemFlexColumnRenderer/text/runs"));
    runs.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// O primeiro pedaço de uma coluna, sem espaços nas pontas (`get_item_text`).
fn first_text(row: &Value, index: usize) -> String {
    column(row, index)
        .first()
        .and_then(|run| run.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn trimmed(node: Option<&Value>) -> String {
    node.and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

/// A linha de detalhes: a segunda coluna e, se há, a terceira, depois de um separador vazio.
fn details(row: &Value) -> Song {
    let mut runs = column(row, 1).to_vec();
    let third = column(row, 2);
    if !third.is_empty() {
        runs.push(json!({ "text": "" }));
        runs.extend_from_slice(third);
    }
    song_runs::parse(&runs, true)
}

/// Os nomes dos artistas, separados por vírgula (`_artists_text`).
fn artists_text(song: &Song) -> String {
    let names = song.artists.iter().map(|artist| artist.name.trim()).filter(|name| !name.is_empty());
    names.collect::<Vec<_>>().join(", ")
}

/// "1.1M" ou "2B", como o YouTube Music conta em inglês, vira "1,1 mi de" ou "2 bi de", pronto para
/// receber "reproduções" ou "visualizações" em seguida (`_localized_short_count`). Vazio se o texto
/// não é uma contagem.
fn short_count(text: &str) -> String {
    let text = text.trim();
    let number_end =
        text.find(|letter: char| !(letter.is_ascii_digit() || letter == '.' || letter == ',')).unwrap_or(text.len());
    let (number, rest) = text.split_at(number_end);
    if number.is_empty() {
        return String::new();
    }
    // A grandeza pode vir depois de espaços; o que sobra é, no máximo, uma palavra ("plays").
    let after_space = rest.trim_start();
    let (unit, rest) = match after_space.chars().next() {
        Some(unit @ ('K' | 'M' | 'B')) => (Some(unit), &after_space[1..]),
        _ => (None, rest),
    };
    let one_word = |rest: &str| {
        let word = rest.trim_start();
        word.len() < rest.len() && word.chars().all(|letter| letter.is_alphanumeric() || letter == '_')
    };
    if !rest.is_empty() && !one_word(rest) {
        return String::new();
    }
    // A vírgula decimal é traduzida: em inglês volta a ser ponto.
    let number = number.replace('.', &tr(","));
    match unit {
        Some('K') => tr!("{number} mil", number = number),
        Some('M') => tr!("{number} mi de", number = number),
        Some('B') => tr!("{number} bi de", number = number),
        _ => number,
    }
}

/// O que o menu de uma música diz da biblioteca: se está nela e os códigos para pôr e tirar.
#[derive(Default)]
struct Library {
    saved: bool,
    add: String,
    remove: String,
}

fn library(row: &Value) -> Library {
    let mut library = Library::default();
    let items = row.pointer("/menu/menuRenderer/items").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    for entry in items {
        let Some(item) = entry.get("toggleMenuServiceItemRenderer").or_else(|| entry.get("menuServiceItemRenderer"))
        else {
            continue;
        };
        let icon =
            item.pointer("/defaultIcon/iconType").or_else(|| item.pointer("/icon/iconType")).and_then(Value::as_str);
        let toggled = item.get("isToggled").and_then(Value::as_bool).unwrap_or(false);
        let token = |endpoint: &str| trimmed(item.pointer(&format!("/{endpoint}/feedbackEndpoint/feedbackToken")));
        match icon {
            Some("BOOKMARK_BORDER") => {
                (library.saved, library.add, library.remove) =
                    (toggled, token("defaultServiceEndpoint"), token("toggledServiceEndpoint"));
            }
            Some("BOOKMARK") => {
                (library.saved, library.add, library.remove) =
                    (true, token("toggledServiceEndpoint"), token("defaultServiceEndpoint"));
            }
            _ => {}
        }
    }
    library
}

/// Uma música ou um vídeo (`_normalize_music_track_result`).
fn track(row: &Value, kind: &'static str) -> Option<Item> {
    let button = row.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer");
    let video_id = trimmed(button.and_then(|button| button.pointer("/playNavigationEndpoint/watchEndpoint/videoId")));
    let title = first_text(row, 0);
    if video_id.is_empty() || title.is_empty() {
        return None;
    }
    let song = details(row);
    let mut parts = Vec::new();
    if let Some(duration) = song.duration.as_deref().map(str::trim).filter(|duration| !duration.is_empty()) {
        parts.push(duration.to_owned());
    }
    let album = song.album.as_ref().map(|album| album.name.trim()).filter(|name| !name.is_empty());
    if let (Some(album), "song") = (album, kind) {
        parts.push(album.to_owned());
    }
    let count = song.views.as_deref().map(short_count).unwrap_or_default();
    if !count.is_empty() {
        // Faixas contam reproduções; vídeos, visualizações.
        parts.push(if kind == "song" {
            tr!("{count} reproduções", count = count)
        } else {
            tr!("{count} visualizações", count = count)
        });
    }
    // Só as músicas trazem o menu com a biblioteca.
    let library = if kind == "song" { library(row) } else { Library::default() };
    let first = song.artists.first();
    Some(Item {
        source: "youtube_music",
        result_type: kind,
        title,
        subtitle: artists_text(&song),
        detail_text: parts.join(" · "),
        video_id,
        feedback_add_token: library.add.clone(),
        feedback_remove_token: library.remove.clone(),
        in_library: library.saved || (!library.remove.is_empty() && library.add.is_empty()),
        owner_browse_id: first.and_then(|artist| artist.id.as_deref()).unwrap_or_default().trim().to_owned(),
        owner_title: first.map(|artist| artist.name.trim().to_owned()).unwrap_or_default(),
        ..Item::default()
    })
}

/// Um álbum, single ou EP (`normalize_music_album_result`).
fn album(row: &Value) -> Option<Item> {
    let title = first_text(row, 0);
    let browse_id = trimmed(row.pointer("/navigationEndpoint/browseEndpoint/browseId"));
    let play = row
        .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint");
    let playlist_id = ["/watchPlaylistEndpoint/playlistId", "/watchEndpoint/playlistId"]
        .iter()
        .map(|path| trimmed(play.and_then(|play| play.pointer(path))))
        .find(|id| !id.is_empty())
        .unwrap_or_default();
    if title.is_empty() || (playlist_id.is_empty() && browse_id.is_empty()) {
        return None;
    }
    let song = details(row);
    let parts = [first_text(row, 1), song.year.clone().unwrap_or_default().trim().to_owned()];
    Some(Item {
        source: "youtube_music",
        result_type: "album",
        title,
        subtitle: artists_text(&song),
        detail_text: parts.iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join(" · "),
        playlist_id,
        browse_id,
        ..Item::default()
    })
}

/// Um artista (`normalize_music_artist_result`). Na busca, o YouTube Music não traz os inscritos.
fn artist(row: &Value) -> Option<Item> {
    let name = first_text(row, 0);
    let browse_id = trimmed(row.pointer("/navigationEndpoint/browseEndpoint/browseId"));
    if name.is_empty() || browse_id.is_empty() {
        return None;
    }
    Some(Item { source: "youtube_music", result_type: "artist", title: name, browse_id, ..Item::default() })
}

/// "VLPL..." é a playlist PL...; as rádios (RD) e os mixes (VM) ficam como vêm.
fn playlist_id_of(browse_id: &str) -> String {
    if let Some(id) = browse_id.strip_prefix("VL") {
        id.to_owned()
    } else if browse_id.starts_with("RD") || browse_id.starts_with("VM") {
        browse_id.to_owned()
    } else {
        String::new()
    }
}

/// Uma playlist (`_normalize_music_playlist_result`): "Autor • 12 itens".
fn playlist(row: &Value) -> Option<Item> {
    let browse_id = trimmed(row.pointer("/navigationEndpoint/browseEndpoint/browseId"));
    let playlist_id = playlist_id_of(&browse_id);
    let title = first_text(row, 0);
    if playlist_id.is_empty() || title.is_empty() {
        return None;
    }
    // Com o autor, a linha tem três pedaços ("Autor • 12 songs"); sem ele, só o último.
    let runs = column(row, 1);
    let has_author = runs.len() == 3;
    let run_text =
        |index: usize| runs.get(index).and_then(|run| run.get("text")).and_then(Value::as_str).unwrap_or_default();
    let author = if has_author { run_text(0).trim().to_owned() } else { String::new() };
    let words: Vec<&str> = run_text(if has_author { 2 } else { 0 }).split(' ').collect();
    // O texto só é uma quantidade quando a segunda palavra é "songs" (a resposta é em inglês).
    let count = match words.as_slice() {
        [count, "songs", ..] => count.trim().to_owned(),
        _ => String::new(),
    };
    let count_text = match count.parse::<u64>() {
        Ok(0) => String::new(),
        Ok(1) => "1 item".to_owned(),
        Ok(number) => format!("{number} itens"),
        Err(_) => count,
    };
    let parts = [author, count_text];
    Some(Item {
        source: "youtube_music",
        result_type: "playlist",
        title,
        detail_text: parts.iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join(" · "),
        playlist_id,
        browse_id,
        ..Item::default()
    })
}

/// Os vídeos de uma busca no YouTube comum (`search_youtube_videos`): o yt-dlp lista os resultados e os
/// canais e as playlists que vêm junto ficam de fora.
pub fn youtube(query: &str, limit: usize) -> Result<Vec<Item>> {
    let end = limit.to_string();
    let target = format!("ytsearch{limit}:{query}");
    // `--` impede que o texto digitado vire uma opção do programa.
    let answer = youtube::run(&["--flat-playlist", "--playlist-end", &end, "--", &target])?;
    Ok(youtube_items(&answer))
}

fn youtube_items(answer: &Value) -> Vec<Item> {
    let entries = answer.get("entries").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    entries.iter().filter_map(youtube_video).collect()
}

/// Um número escrito como número ou como texto (o `float()` do Python lê os dois).
fn number(node: Option<&Value>) -> Option<f64> {
    let node = node?;
    node.as_f64().or_else(|| node.as_str()?.trim().parse().ok()).filter(|number| number.is_finite())
}

/// "3:05" ou "1:02:03"; vazio sem duração (`_format_duration`).
fn duration_text(seconds: i64) -> String {
    if seconds <= 0 {
        return String::new();
    }
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// "1.234.567 visualizações" (`_format_view_count`); vazio sem contagem.
fn views_text(views: Option<f64>) -> String {
    let Some(views) = views.map(|views| views as i64).filter(|views| *views > 0) else { return String::new() };
    let digits = views.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped + &tr(" visualizações")
}

/// Um vídeo do YouTube comum (`normalize_youtube_entry`).
fn youtube_video(entry: &Value) -> Option<Item> {
    let id = trimmed(entry.get("id"));
    let url = trimmed(entry.get("url"));
    let title = trimmed(entry.get("title"));
    if title.is_empty() || (id.is_empty() && url.is_empty()) {
        return None;
    }
    // Canais e playlists também aparecem na busca, mas o plugin só recebe vídeos.
    if url.contains("/channel/") || (url.is_empty() && id.starts_with("UC")) || url.contains("list=") {
        return None;
    }
    let named = |key: &str| entry.get(key).and_then(Value::as_str).filter(|name| !name.is_empty());
    let owner = named("channel").or_else(|| named("uploader")).unwrap_or_default().trim().to_owned();
    let is_live = trimmed(entry.get("live_status")) == "is_live";
    let seconds = number(entry.get("duration")).map_or(0, |seconds| seconds as i64).max(0);
    let mut parts = Vec::new();
    if is_live {
        parts.push(tr("ao vivo"));
    }
    parts.push(duration_text(seconds));
    parts.push(views_text(number(entry.get("view_count"))));
    parts.retain(|part| !part.is_empty());
    Some(Item {
        source: "youtube",
        result_type: "video",
        title,
        subtitle: owner.clone(),
        detail_text: parts.join(" · "),
        video_id: if id.is_empty() { url } else { id },
        owner_browse_id: if owner.is_empty() { String::new() } else { trimmed(entry.get("channel_id")) },
        owner_title: owner,
        is_live,
        duration_seconds: seconds,
        ..Item::default()
    })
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

    fn columns(columns: Vec<Vec<Value>>) -> Vec<Value> {
        columns
            .into_iter()
            .map(|runs| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } }))
            .collect()
    }

    fn shelf(rows: Vec<Value>, next: Option<&str>) -> Value {
        let contents: Vec<Value> =
            rows.into_iter().map(|row| json!({ "musicResponsiveListItemRenderer": row })).collect();
        let mut shelf = json!({ "contents": contents });
        if let Some(token) = next {
            shelf["continuations"] = json!([{ "nextContinuationData": { "continuation": token } }]);
        }
        json!({ "contents": { "tabbedSearchResultsRenderer": { "tabs": [{ "tabRenderer": { "content": {
            "sectionListRenderer": { "contents": [{ "musicShelfRenderer": shelf }] }
        } } }] } } })
    }

    fn song_row(id: &str, title: &str, details: Vec<Value>, menu: Value) -> Value {
        json!({
            "overlay": { "musicItemThumbnailOverlayRenderer": { "content": { "musicPlayButtonRenderer": {
                "playNavigationEndpoint": { "watchEndpoint": { "videoId": id } }
            } } } },
            "flexColumns": columns(vec![vec![run(title)], details]),
            "menu": { "menuRenderer": { "items": menu } },
        })
    }

    fn toggle(icon: &str, toggled: bool, default_token: &str, toggled_token: &str) -> Value {
        let endpoint = |token: &str| json!({ "feedbackEndpoint": { "feedbackToken": token } });
        json!({ "toggleMenuServiceItemRenderer": {
            "defaultIcon": { "iconType": icon },
            "isToggled": toggled,
            "defaultServiceEndpoint": endpoint(default_token),
            "toggledServiceEndpoint": endpoint(toggled_token),
        } })
    }

    #[test]
    fn short_counts_are_written_in_portuguese() {
        assert_eq!(short_count("1.1M"), "1,1 mi de");
        assert_eq!(short_count("386M"), "386 mi de");
        assert_eq!(short_count("12K"), "12 mil");
        assert_eq!(short_count("2B"), "2 bi de");
        assert_eq!(short_count("824"), "824");
        assert_eq!(short_count("1.1M plays"), "1,1 mi de");
        assert_eq!(short_count(" 3,4 K "), "3,4 mil");
        assert_eq!(short_count("824 views"), "824");
        // O que não é uma contagem fica de fora.
        assert_eq!(short_count(""), "");
        assert_eq!(short_count("Oasis"), "");
        assert_eq!(short_count("1.1Mplays"), "");
        assert_eq!(short_count("1,7\u{a0}Mrd."), "");
        assert_eq!(short_count("17억회"), "");
    }

    #[test]
    fn a_song_has_artists_album_views_and_the_library_tokens() {
        let details = vec![
            linked("Oasis", "UCoasis"),
            run(" & "),
            linked("Noel", "UCnoel"),
            run(" • "),
            linked("Morning Glory", "MPREb_1"),
            run(" • "),
            run("4:19"),
        ];
        let menu = json!([
            { "menuNavigationItemRenderer": {} },
            toggle("BOOKMARK_BORDER", false, "ADD", "REMOVE"),
        ]);
        let answer = shelf(vec![song_row("bx1Bh8ZvH84", " Wonderwall ", details, menu)], None);
        let page = parse(&answer, SearchKind::Songs);
        assert_eq!((page.rows, page.next), (1, None));
        assert_eq!(
            page.items,
            [Item {
                source: "youtube_music",
                result_type: "song",
                title: "Wonderwall".into(),
                subtitle: "Oasis, Noel".into(),
                detail_text: "4:19 · Morning Glory".into(),
                video_id: "bx1Bh8ZvH84".into(),
                feedback_add_token: "ADD".into(),
                feedback_remove_token: "REMOVE".into(),
                in_library: false,
                owner_browse_id: "UCoasis".into(),
                owner_title: "Oasis".into(),
                ..Item::default()
            }]
        );
    }

    #[test]
    fn a_saved_song_and_a_song_that_only_has_the_remove_token_are_in_the_library() {
        let line = || vec![linked("Ana", "UC1"), run(" • "), run("3:05")];
        let saved = song_row("aaaaaaaaaaa", "A", line(), json!([toggle("BOOKMARK", true, "REMOVE", "ADD")]));
        let toggled = song_row("bbbbbbbbbbb", "B", line(), json!([toggle("BOOKMARK_BORDER", true, "ADD", "REMOVE")]));
        let only_remove = song_row("ccccccccccc", "C", line(), json!([toggle("BOOKMARK_BORDER", false, "", "REMOVE")]));
        let other_icon = song_row("ddddddddddd", "D", line(), json!([toggle("KEEP", true, "PIN", "UNPIN")]));
        let no_menu = json!({ "overlay": song_row("eeeeeeeeeee", "E", line(), json!([]))["overlay"], "flexColumns": columns(vec![vec![run("E")], line()]) });
        let page = parse(&shelf(vec![saved, toggled, only_remove, other_icon, no_menu], None), SearchKind::Songs);
        let state =
            |item: &Item| (item.in_library, item.feedback_add_token.clone(), item.feedback_remove_token.clone());
        assert_eq!(state(&page.items[0]), (true, "ADD".into(), "REMOVE".into()));
        assert_eq!(state(&page.items[1]), (true, "ADD".into(), "REMOVE".into()));
        assert_eq!(state(&page.items[2]), (true, String::new(), "REMOVE".into()));
        assert_eq!(state(&page.items[3]), (false, String::new(), String::new()));
        assert_eq!(state(&page.items[4]), (false, String::new(), String::new()));
    }

    #[test]
    fn a_video_counts_views_without_the_album_or_the_library() {
        let details = vec![linked("Canal", "UCcanal"), run(" • "), run("1.1M views"), run(" • "), run("3:05")];
        let menu = json!([toggle("BOOKMARK_BORDER", false, "ADD", "REMOVE")]);
        let page = parse(
            &shelf(vec![song_row("vvvvvvvvvvv", "Clipe", details.clone(), menu.clone())], None),
            SearchKind::Videos,
        );
        let video = &page.items[0];
        assert_eq!((video.result_type, video.subtitle.as_str()), ("video", "Canal"));
        assert_eq!(video.detail_text, "3:05 · 1,1 mi de visualizações");
        assert_eq!((video.owner_browse_id.as_str(), video.owner_title.as_str()), ("UCcanal", "Canal"));
        assert_eq!((video.in_library, video.feedback_add_token.as_str()), (false, ""));
        // Uma música com reproduções as conta como reproduções, depois da duração e do álbum.
        let song = vec![
            linked("Ana", "UC1"),
            run(" • "),
            linked("Disco", "MPREb_2"),
            run(" • "),
            run("386M plays"),
            run(" • "),
            run("3:05"),
        ];
        let page = parse(&shelf(vec![song_row("sssssssssss", "Faixa", song, json!([]))], None), SearchKind::Songs);
        assert_eq!(page.items[0].detail_text, "3:05 · Disco · 386 mi de reproduções");
    }

    #[test]
    fn a_row_without_a_video_or_a_title_is_left_out_and_the_rest_keeps_the_order() {
        let ok = |id: &str, title: &str| song_row(id, title, vec![linked("Ana", "UC1")], json!([]));
        let no_video = json!({ "flexColumns": columns(vec![vec![run("Sem vídeo")], vec![linked("Ana", "UC1")]]) });
        let page = parse(
            &shelf(vec![ok("aaaaaaaaaaa", "A"), no_video, ok("bbbbbbbbbbb", " "), ok("ccccccccccc", "C")], None),
            SearchKind::Songs,
        );
        assert_eq!(page.rows, 4);
        assert_eq!(
            page.items.iter().map(|item| item.video_id.as_str()).collect::<Vec<_>>(),
            ["aaaaaaaaaaa", "ccccccccccc"]
        );
    }

    #[test]
    fn an_album_has_its_type_year_artists_and_playlist() {
        let row = json!({
            "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_abc" } },
            "overlay": { "musicItemThumbnailOverlayRenderer": { "content": { "musicPlayButtonRenderer": {
                "playNavigationEndpoint": { "watchPlaylistEndpoint": { "playlistId": "OLAK5uy_x" } }
            } } } },
            "flexColumns": columns(vec![
                vec![run("Morning Glory")],
                vec![run("Album"), run(" • "), linked("Oasis", "UC1"), run(" • "), run("1995")],
            ]),
        });
        let page = parse(&shelf(vec![row.clone()], None), SearchKind::Albums);
        assert_eq!(
            page.items,
            [Item {
                source: "youtube_music",
                result_type: "album",
                title: "Morning Glory".into(),
                subtitle: "Oasis".into(),
                detail_text: "Album · 1995".into(),
                playlist_id: "OLAK5uy_x".into(),
                browse_id: "MPREb_abc".into(),
                ..Item::default()
            }]
        );
        // A playlist também pode vir pelo botão de tocar, e o álbum precisa de uma das duas pontas.
        let mut by_watch = row.clone();
        by_watch["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"] =
            json!({ "watchEndpoint": { "playlistId": "OLAK5uy_y" } });
        assert_eq!(parse(&shelf(vec![by_watch], None), SearchKind::Albums).items[0].playlist_id, "OLAK5uy_y");
        let mut bare = row;
        bare["navigationEndpoint"] = json!({});
        bare["overlay"] = json!({});
        assert!(parse(&shelf(vec![bare], None), SearchKind::Albums).items.is_empty());
    }

    #[test]
    fn an_artist_has_a_name_and_a_page() {
        let row = |name: &str, id: &str| {
            json!({
                "navigationEndpoint": { "browseEndpoint": { "browseId": id } },
                "flexColumns": columns(vec![vec![run(name)], vec![run("Artist")]]),
            })
        };
        let page = parse(
            &shelf(vec![row("Oasis", "UCoasis"), row("", "UC2"), row("Sem página", "")], None),
            SearchKind::Artists,
        );
        assert_eq!(
            page.items,
            [Item {
                source: "youtube_music",
                result_type: "artist",
                title: "Oasis".into(),
                browse_id: "UCoasis".into(),
                ..Item::default()
            }]
        );
        assert_eq!(page.rows, 3);
    }

    #[test]
    fn a_playlist_has_its_author_and_how_many_items() {
        let row = |browse: &str, details: Vec<Value>| {
            json!({
                "navigationEndpoint": { "browseEndpoint": { "browseId": browse } },
                "flexColumns": columns(vec![vec![run("Rock clássico")], details]),
            })
        };
        let with_author = row("VLPLabc", vec![run("Ana"), run(" • "), run("12 songs")]);
        let one_song = row("VLPLone", vec![run("Ana"), run(" • "), run("1 songs")]);
        let no_author = row("VLPLno", vec![run("300 songs")]);
        let mix = row("RDCLAKabc", vec![run("YouTube Music")]);
        let odd_count = row("VLPLodd", vec![run("Ana"), run(" • "), run("1,234 songs")]);
        let not_a_playlist = row("UCartist", vec![run("Ana")]);
        let page = parse(
            &shelf(vec![with_author, one_song, no_author, mix, odd_count, not_a_playlist], None),
            SearchKind::Playlists,
        );
        let found: Vec<(&str, &str, &str, &str)> = page
            .items
            .iter()
            .map(|item| {
                (item.playlist_id.as_str(), item.browse_id.as_str(), item.detail_text.as_str(), item.result_type)
            })
            .collect();
        assert_eq!(
            found,
            [
                ("PLabc", "VLPLabc", "Ana · 12 itens", "playlist"),
                ("PLone", "VLPLone", "Ana · 1 item", "playlist"),
                ("PLno", "VLPLno", "300 itens", "playlist"),
                ("RDCLAKabc", "RDCLAKabc", "", "playlist"),
                ("PLodd", "VLPLodd", "Ana · 1,234", "playlist"),
            ]
        );
    }

    #[test]
    fn the_search_continues_while_it_has_fewer_rows_than_the_limit() {
        let first =
            parse(&shelf(vec![song_row("aaaaaaaaaaa", "A", vec![], json!([]))], Some("TOKEN")), SearchKind::Songs);
        assert_eq!(first.next.as_deref(), Some("TOKEN"));
        // Uma continuação traz a lista pelo `musicShelfContinuation`.
        let more = json!({ "continuationContents": { "musicShelfContinuation": {
            "contents": [{ "musicResponsiveListItemRenderer": song_row("bbbbbbbbbbb", "B", vec![], json!([])) }],
        } } });
        let page = parse(&more, SearchKind::Songs);
        assert_eq!((page.rows, page.items[0].video_id.as_str(), page.next), (1, "bbbbbbbbbbb", None));
        assert_eq!(parse(&json!({}), SearchKind::Songs).rows, 0);
    }

    #[test]
    fn youtube_videos_have_the_owner_the_length_the_views_and_the_live_flag() {
        let answer = json!({ "entries": [
            { "id": "dQw4w9WgXcQ", "title": " Aula ", "channel": "Canal", "uploader": "Outro", "channel_id": "UCcanal",
              "duration": 3725.4, "view_count": 1234567, "live_status": "not_live" },
            { "id": "liveliveliv", "title": "Ao vivo", "uploader": "Rádio", "channel_id": "UCradio", "duration": null,
              "view_count": 12, "live_status": "is_live" },
            { "id": "UCcanalcanalcanalcanalc", "url": "https://www.youtube.com/channel/UCcanal", "title": "Um canal" },
            { "id": "PLlista", "url": "https://www.youtube.com/playlist?list=PLlista", "title": "Uma playlist" },
            { "id": "semtitulo11", "title": "  " },
            { "title": "Sem id nem endereço" },
            { "url": "https://www.youtube.com/watch?v=soumaurl111", "title": "Só o endereço" },
            { "id": "semcanal111", "title": "Sem dono", "channel_id": "UCnao", "duration": 59 },
            "not an entry",
        ] });
        let found = youtube_items(&answer);
        let ids: Vec<&str> = found.iter().map(|item| item.video_id.as_str()).collect();
        assert_eq!(ids, ["dQw4w9WgXcQ", "liveliveliv", "https://www.youtube.com/watch?v=soumaurl111", "semcanal111"]);
        assert_eq!(
            found[0],
            Item {
                source: "youtube",
                result_type: "video",
                title: "Aula".into(),
                subtitle: "Canal".into(),
                detail_text: "1:02:05 · 1.234.567 visualizações".into(),
                video_id: "dQw4w9WgXcQ".into(),
                owner_browse_id: "UCcanal".into(),
                owner_title: "Canal".into(),
                is_live: false,
                duration_seconds: 3725,
                ..Item::default()
            }
        );
        // O que tem de ao vivo vem antes da duração e das visualizações, e o uploader serve de dono.
        assert_eq!(
            (found[1].detail_text.as_str(), found[1].is_live, found[1].duration_seconds),
            ("ao vivo · 12 visualizações", true, 0)
        );
        assert_eq!((found[1].owner_title.as_str(), found[1].owner_browse_id.as_str()), ("Rádio", "UCradio"));
        // Sem dono, o canal também não é dito.
        assert_eq!(
            (found[3].owner_title.as_str(), found[3].owner_browse_id.as_str(), found[3].detail_text.as_str()),
            ("", "", "0:59")
        );
        assert!(youtube_items(&json!({})).is_empty());
    }

    #[test]
    fn counts_and_lengths_are_written_like_python_does() {
        assert_eq!(views_text(Some(999.0)), "999 visualizações");
        assert_eq!(views_text(Some(1000.0)), "1.000 visualizações");
        assert_eq!(views_text(Some(12_345_678.0)), "12.345.678 visualizações");
        assert_eq!((views_text(Some(0.0)), views_text(None)), (String::new(), String::new()));
        assert_eq!(
            (duration_text(0), duration_text(59), duration_text(61), duration_text(3600)),
            (String::new(), "0:59".into(), "1:01".into(), "1:00:00".into())
        );
        assert_eq!(number(Some(&json!("12.5"))), Some(12.5));
        assert_eq!(number(Some(&json!("abc"))), None);
    }

    #[test]
    fn the_request_asks_for_english_like_ytmusicapi_does() {
        assert_eq!(LANGUAGE, "en");
        assert_eq!(SearchKind::Songs.params(), "EgWKAQIIAWoMEA4QChADEAQQCRAF");
    }
}
