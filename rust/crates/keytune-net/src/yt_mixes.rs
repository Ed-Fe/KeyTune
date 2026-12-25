//! As mixes personalizadas do YouTube Music e as listas que o próprio YouTube monta (ids "RD...").
//!
//! A versão em Python acha as mixes no início do YouTube Music (`extract_personalized_mix_summaries`)
//! e as abre como a lista "Watch Next" (`get_watch_playlist`), e não como uma playlist comum.
//! Aqui são os mesmos pedidos, só de leitura.

use keytune_core::i18n::tr;
use serde_json::{Value, json};

use crate::Page;
use crate::account::Account;
use crate::http::Error;
use crate::music::{self, List, Playlist};
use crate::youtube::Video;

/// Quantas faixas se juntam, no máximo, de uma mix (`WATCH_PLAYLIST_LIMIT` do Python).
const WATCH_LIMIT: usize = 200;
/// Quantas fileiras do início se juntam, por padrão, para achar as mixes (o `home_limit` do Python).
pub const DEFAULT_HOME_ROWS: usize = 30;
/// Quantas páginas de continuação se pedem, no máximo, para juntá-las: só uma trava contra um laço sem fim,
/// já que quem manda é o número de fileiras pedido.
const MAX_HOME_CONTINUATIONS: usize = 40;
/// Quantas vezes se pede cada página do início: um tropeço da rede não deve levar embora as mixes.
const ATTEMPTS: usize = 2;
/// Quantas páginas de continuação de uma mix se pedem, no máximo.
const WATCH_CONTINUATIONS: usize = 12;

/// Se o id é de uma lista que o YouTube monta: mix, rádio ou seleção.
pub fn is_mix_id(id: &str) -> bool {
    id.trim().to_uppercase().starts_with("RD")
}

/// Um quadro do início: o que ele abre e o que diz sobre si.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tile {
    playlist_id: String,
    title: String,
    description: String,
}

/// Uma fileira do início, com o título e os quadros que abrem uma lista.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    title: String,
    tiles: Vec<Tile>,
}

/// O id da lista que o quadro abre: a mix que ele toca ou a playlist da página dele.
fn tile_playlist_id(tile: &Value) -> Option<String> {
    let endpoint = tile.get("navigationEndpoint")?;
    if let Some(id) = endpoint.pointer("/watchPlaylistEndpoint/playlistId").and_then(Value::as_str) {
        return Some(id.to_owned());
    }
    let id = endpoint.pointer("/browseEndpoint/browseId")?.as_str()?;
    id.strip_prefix("VL").map(str::to_owned)
}

/// O quadro de uma lista. A descrição é a linha de baixo, quando tem mais de um pedaço (como no ytmusicapi).
fn read_tile(item: &Value) -> Option<Tile> {
    let tile = item.get("musicTwoRowItemRenderer")?;
    let subtitle = tile.get("subtitle");
    let pieces = subtitle.and_then(|subtitle| subtitle.get("runs")?.as_array()).map_or(0, Vec::len);
    Some(Tile {
        playlist_id: tile_playlist_id(tile)?,
        title: music::text(tile.get("title")),
        description: if pieces > 1 { music::text(subtitle) } else { String::new() },
    })
}

/// As fileiras de uma lista de seções do início.
fn read_rows(sections: &[Value]) -> Vec<Row> {
    let read = |section: &Value| {
        let shelf = section.get("musicCarouselShelfRenderer").or_else(|| section.get("musicShelfRenderer"))?;
        let title = shelf.get("title").or_else(|| music::first(shelf.get("header")?, "title"));
        let contents = shelf.get("contents")?.as_array()?;
        Some(Row { title: music::text(title), tiles: contents.iter().filter_map(read_tile).collect() })
    };
    sections.iter().filter_map(read).collect()
}

fn contains_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

/// Se o quadro é uma mix personalizada (`_looks_like_personalized_mix` do Python).
fn looks_like_a_mix(tile: &Tile, row_title: &str) -> bool {
    if !is_mix_id(&tile.playlist_id) {
        return false;
    }
    const TITLE_WORDS: [&str; 3] = ["mix", "supermix", "super mix"];
    const ROW_WORDS: [&str; 5] = ["for you", "para você", "made for you", "mixes", "mixed for you"];
    contains_any(&tile.title.to_lowercase(), &TITLE_WORDS)
        || contains_any(&tile.description.to_lowercase(), &TITLE_WORDS)
        || contains_any(&row_title.to_lowercase(), &ROW_WORDS)
}

/// As mixes das fileiras, sem repetir e em ordem alfabética, prontas para a lista da biblioteca.
fn mixes_in(rows: &[Row]) -> Vec<Playlist> {
    let mut mixes: Vec<Playlist> = Vec::new();
    for row in rows {
        for tile in &row.tiles {
            let title = tile.title.trim();
            let id = tile.playlist_id.trim();
            if title.is_empty() || id.is_empty() || !looks_like_a_mix(tile, &row.title) {
                continue;
            }
            if mixes.iter().any(|mix| mix.id == id) {
                continue;
            }
            mixes.push(Playlist { id: id.to_owned(), title: title.to_owned(), detail: mix_detail(&tile.description) });
        }
    }
    mixes.sort_by_key(|mix| mix.title.to_lowercase());
    mixes
}

/// O texto depois do título: a marca "mix personalizada" e, se o YouTube disse, o que mais ele diz.
fn mix_detail(description: &str) -> String {
    match description.trim() {
        "" => tr("mix personalizada"),
        description => format!("{} · {description}", tr("mix personalizada")),
    }
}

fn section_continuation(list: &Value) -> Option<String> {
    let token = list.pointer("/continuations/0/nextContinuationData/continuation")?.as_str()?;
    Some(token.to_owned())
}

/// Uma página do início, com uma segunda tentativa se a primeira falhar.
fn home_request(body: &Value, query: &[(&str, &str)], account: &Account) -> Result<Value, Error> {
    let mut last = Error::Network(String::new());
    for _ in 0..ATTEMPTS {
        match music::public_request("browse", body.clone(), query, Some(account)) {
            Ok(answer) => return Ok(answer),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Junta as fileiras do início, uma página por vez, até haver `limit` delas ou o YouTube não ter mais.
/// `more` pede a página que um código de continuação leva e devolve `None` se ela não veio.
fn collect_rows(first: &Value, limit: usize, mut more: impl FnMut(&str) -> Option<Value>) -> Vec<Row> {
    let list = music::first(first, "sectionListRenderer");
    let sections = list.and_then(|list| list.get("contents")?.as_array());
    let mut rows = read_rows(sections.map_or(&[], Vec::as_slice));
    let mut next = list.and_then(section_continuation);
    for _ in 0..MAX_HOME_CONTINUATIONS {
        let Some(token) = next.take().filter(|_| rows.len() < limit) else { break };
        let Some(answer) = more(&token) else { break };
        let Some(list) = answer.pointer("/continuationContents/sectionListContinuation") else { break };
        rows.extend(read_rows(list.get("contents").and_then(Value::as_array).map_or(&[][..], Vec::as_slice)));
        next = section_continuation(list);
    }
    rows
}

/// As fileiras do início do YouTube Music, seguindo as continuações até juntar `limit` (o `get_home(limit)`
/// do Python, que traz ao menos tantas fileiras quantas se pedem).
fn home_rows(account: &Account, limit: usize) -> Result<Vec<Row>, String> {
    let body = json!({ "browseId": "FEmusic_home" });
    let first = home_request(&body, &[], account).map_err(|error| error.to_string())?;
    Ok(collect_rows(&first, limit.max(1), |token| {
        let query = [("ctoken", token), ("continuation", token)];
        home_request(&body, &query, account).ok()
    }))
}

/// As mixes personalizadas que o início do YouTube Music mostra à conta, em ordem alfabética. `rows` é
/// quantas fileiras do início se varrem em busca delas.
pub fn personalized_mixes(account: &Account, rows: usize) -> Result<Vec<Playlist>, String> {
    Ok(mixes_in(&home_rows(account, rows)?))
}

/// As playlists da biblioteca com as mixes que ainda não estão nelas, em ordem alfabética.
pub fn merge(playlists: Vec<Playlist>, mixes: Vec<Playlist>) -> Vec<Playlist> {
    let mut merged = playlists;
    for mix in mixes {
        if !merged.iter().any(|playlist| playlist.id == mix.id) {
            merged.push(mix);
        }
    }
    merged.sort_by_key(|playlist| playlist.title.to_lowercase());
    merged
}

/// O corpo do pedido da lista que o YouTube monta, ou da continuação dela.
fn watch_request(id: &str, next: Option<&str>, account: Option<&Account>) -> Result<Value, Error> {
    let mut body = json!({
        "enablePersistentPlaylistPanel": true,
        "isAudioOnly": true,
        "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
    });
    match next {
        Some(next) => {
            let query = [("ctoken", next), ("continuation", next), ("type", "next")];
            music::public_request("next", body, &query, account)
        }
        None => {
            body["playlistId"] = json!(id.trim());
            music::public_request("next", body, &[], account)
        }
    }
}

/// As faixas de uma mix, como o YouTube as entrega (no máximo `WATCH_LIMIT`).
pub fn watch_tracks(id: &str, account: Option<&Account>) -> Result<Vec<Video>, String> {
    let mut tracks: Vec<Video> = Vec::new();
    let mut next: Option<String> = None;
    for _ in 0..=WATCH_CONTINUATIONS {
        let answer = watch_request(id, next.as_deref(), account).map_err(|error| error.to_string())?;
        let (page, token) = music::parse_radio(&answer);
        let before = tracks.len();
        let fresh: Vec<Video> =
            page.into_iter().filter(|video| !tracks.iter().any(|known| known.id == video.id)).collect();
        tracks.extend(fresh);
        next = token;
        if next.is_none() || tracks.len() >= WATCH_LIMIT || tracks.len() == before {
            break;
        }
    }
    tracks.truncate(WATCH_LIMIT);
    Ok(tracks)
}

/// Uma lista do YouTube Music que abre como página da aba: a mix inteira, de uma vez.
pub fn watch_page(id: &str, account: Option<&Account>) -> Result<Page<Video>, String> {
    Ok(Page::whole(watch_tracks(id, account)?))
}

/// Uma playlist lida: o nome que o YouTube dá a ela e as faixas.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    pub title: String,
    pub tracks: Vec<Video>,
}

/// O nome que o cabeçalho de uma playlist traz, ou vazio.
fn header_title(answer: &Value) -> String {
    ["musicResponsiveHeaderRenderer", "musicDetailHeaderRenderer", "musicEditablePlaylistDetailHeaderRenderer"]
        .iter()
        .find_map(|name| music::first(answer, name))
        .map(|header| music::text(header.get("title")))
        .unwrap_or_default()
}

/// O nome que vale: o do YouTube, senão o já conhecido, senão o texto de sempre.
fn shown_title(found: &str, fallback: &str) -> String {
    [found, fallback]
        .iter()
        .map(|title| title.trim())
        .find(|title| !title.is_empty())
        .map_or_else(|| tr("Playlist do YouTube Music"), str::to_owned)
}

/// O primeiro pedido de uma playlist, que já traz o nome. Uma playlist pública abre mesmo com o login vencido.
fn first_answer(id: &str, account: Option<&Account>) -> Result<Value, Error> {
    let body = json!({ "browseId": format!("VL{}", id.trim().trim_start_matches("VL")) });
    match music::request("browse", body.clone(), &[], account) {
        Err(Error::SignedOut) => music::request("browse", body, &[], None),
        answer => answer,
    }
}

/// As faixas de uma playlist comum, página a página, e o nome dela.
fn playlist_tracks(id: &str, account: Option<&Account>, limit: usize) -> Result<(String, Vec<Video>), String> {
    let answer = first_answer(id, account).map_err(|error| error.to_string())?;
    let title = header_title(&answer);
    let mut page = music::parse_tracks(&answer);
    let mut tracks = std::mem::take(&mut page.items);
    let list = List::Playlist(id.to_owned());
    while let Some(token) = page.next.take().filter(|_| tracks.len() < limit) {
        page = music::list(&list, Some(&token), account).map_err(|error| error.to_string())?;
        tracks.append(&mut page.items);
    }
    Ok((title, tracks))
}

/// A playlist `id` inteira, como `get_playlist_content` do Python: uma mix do YouTube vem como a lista
/// "Watch Next" e se chama "Seleção do YouTube Music"; as outras, pelo nome do cabeçalho, senão
/// `fallback_title`, senão "Playlist do YouTube Music".
pub fn playlist_content(
    id: &str,
    fallback_title: &str,
    account: Option<&Account>,
    limit: usize,
) -> Result<Content, String> {
    if is_mix_id(id) {
        let tracks = watch_tracks(id, account)?;
        return Ok(Content { title: tr("Seleção do YouTube Music"), tracks });
    }
    let (found, tracks) = playlist_tracks(id, account, limit)?;
    Ok(Content { title: shown_title(&found, fallback_title), tracks })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_row_tile(title: &str, subtitle: &[&str], endpoint: Value) -> Value {
        let runs: Vec<Value> = subtitle.iter().map(|text| json!({ "text": text })).collect();
        json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [{ "text": title }] },
            "subtitle": { "runs": runs },
            "navigationEndpoint": endpoint,
        } })
    }

    fn watch(id: &str) -> Value {
        json!({ "watchPlaylistEndpoint": { "playlistId": id } })
    }

    fn browse(id: &str) -> Value {
        json!({ "browseEndpoint": { "browseId": id } })
    }

    fn shelf(title: &str, tiles: Vec<Value>) -> Value {
        json!({ "musicCarouselShelfRenderer": {
            "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": { "runs": [{ "text": title }] } } },
            "contents": tiles,
        } })
    }

    #[test]
    fn only_lists_the_youtube_builds_are_mixes() {
        assert!(is_mix_id("RDAMVMdQw4w9WgXcQ"));
        assert!(is_mix_id(" rdclak5uy_x "));
        assert!(!is_mix_id("PLabc123"));
        assert!(!is_mix_id("OLAK5uy_x"));
    }

    #[test]
    fn a_tile_names_the_list_it_opens() {
        let mix = read_tile(&two_row_tile("Meu Supermix", &[], watch("RDTMAK5uy_x"))).unwrap();
        assert_eq!(
            (mix.playlist_id.as_str(), mix.title.as_str(), mix.description.as_str()),
            ("RDTMAK5uy_x", "Meu Supermix", "")
        );
        let playlist = read_tile(&two_row_tile("Rock", &["Playlist", "Ana"], browse("VLPLabc123"))).unwrap();
        assert_eq!(playlist.playlist_id, "PLabc123");
        assert_eq!(playlist.description, "PlaylistAna");
        // O que abre um artista ou um vídeo não é lista.
        assert!(read_tile(&two_row_tile("Ana", &["Artista"], browse("UCaaaaaaaaaaaaaaaaaaaaaa"))).is_none());
        assert!(read_tile(&json!({ "musicResponsiveListItemRenderer": {} })).is_none());
    }

    #[test]
    fn a_mix_is_told_by_its_title_its_description_or_its_row() {
        let tile = |title: &str, description: &str, id: &str| Tile {
            playlist_id: id.into(),
            title: title.into(),
            description: description.into(),
        };
        assert!(looks_like_a_mix(&tile("Meu Supermix", "", "RDx"), ""));
        assert!(looks_like_a_mix(&tile("Descobertas", "Uma MIX só sua", "RDx"), ""));
        assert!(looks_like_a_mix(&tile("Descobertas", "", "RDx"), "Feito para você, Mixed for you"));
        assert!(looks_like_a_mix(&tile("Descobertas", "", "RDx"), "Mixes"));
        assert!(!looks_like_a_mix(&tile("Descobertas", "", "RDx"), "Ouvir de novo"));
        // Só as listas montadas pelo YouTube valem.
        assert!(!looks_like_a_mix(&tile("Meu Supermix", "", "PLabc123"), "Mixes"));
    }

    #[test]
    fn the_mixes_of_the_home_come_without_repeats_in_alphabetical_order() {
        let sections = vec![
            shelf(
                "Mixes para você",
                vec![
                    two_row_tile("Zen Mix", &[], watch("RDz")),
                    two_row_tile("Alegria Mix", &[], watch("RDa")),
                    two_row_tile("Zen Mix de novo", &[], watch("RDz")),
                    two_row_tile("Rock", &["Playlist", "Ana"], browse("VLPLabc123")),
                ],
            ),
            shelf(
                "Ouvir de novo",
                vec![two_row_tile("Faixas", &[], watch("RDq")), two_row_tile("Meu Mix", &[], watch("RDm"))],
            ),
        ];
        let mixes = mixes_in(&read_rows(&sections));
        let ids: Vec<&str> = mixes.iter().map(|mix| mix.id.as_str()).collect();
        assert_eq!(ids, ["RDa", "RDm", "RDz"]);
        assert_eq!(mixes[0].detail, "mix personalizada");
        assert_eq!(mixes[0].title, "Alegria Mix");
    }

    /// A primeira resposta do início: `rows` fileiras e a continuação `next`, se houver.
    fn home_page(rows: Vec<Value>, next: Option<&str>) -> Value {
        let mut list = json!({ "contents": rows });
        if let Some(token) = next {
            list["continuations"] = json!([{ "nextContinuationData": { "continuation": token } }]);
        }
        json!({ "contents": { "singleColumnBrowseResultsRenderer": { "tabs": [
            { "tabRenderer": { "content": { "sectionListRenderer": list } } }
        ] } } })
    }

    /// Uma página de continuação do início.
    fn home_continuation(rows: Vec<Value>, next: Option<&str>) -> Value {
        let mut list = json!({ "contents": rows });
        if let Some(token) = next {
            list["continuations"] = json!([{ "nextContinuationData": { "continuation": token } }]);
        }
        json!({ "continuationContents": { "sectionListContinuation": list } })
    }

    fn two_rows(page: usize) -> Vec<Value> {
        (0..2).map(|row| shelf(&format!("Fileira {page}.{row}"), vec![])).collect()
    }

    /// Uma cadeia de `pages` continuações de duas fileiras cada, que o pedido `more` percorre.
    fn chain(pages: usize) -> impl Fn(&str) -> Option<Value> {
        move |token: &str| {
            let page: usize = token.trim_start_matches('T').parse().ok()?;
            let next = format!("T{}", page + 1);
            Some(home_continuation(two_rows(page), (page < pages).then_some(next.as_str())))
        }
    }

    #[test]
    fn the_home_is_followed_until_the_rows_asked_for_are_there() {
        let first = home_page(two_rows(0), Some("T1"));
        let asked = std::cell::Cell::new(0);
        let more = |token: &str| {
            asked.set(asked.get() + 1);
            chain(10)(token)
        };
        // Com 30 fileiras pedidas, passa das 6 continuações de antes: só pára quando o YouTube não tem mais.
        let rows = collect_rows(&first, 30, more);
        assert_eq!((rows.len(), asked.get()), (22, 10));
        // Com poucas pedidas, pára assim que há o bastante.
        asked.set(0);
        let more = |token: &str| {
            asked.set(asked.get() + 1);
            chain(10)(token)
        };
        let rows = collect_rows(&first, 5, more);
        assert_eq!((rows.len(), asked.get()), (6, 2));
    }

    #[test]
    fn a_home_page_that_does_not_come_ends_the_search_with_what_there_is() {
        let first = home_page(two_rows(0), Some("T1"));
        assert_eq!(collect_rows(&first, 30, |_| None).len(), 2);
        // Uma resposta que não é de continuação também encerra.
        assert_eq!(collect_rows(&first, 30, |_| Some(json!({}))).len(), 2);
        // Sem continuação, as fileiras da primeira página bastam.
        assert_eq!(collect_rows(&home_page(two_rows(0), None), 30, |_| unreachable!()).len(), 2);
    }

    #[test]
    fn the_mixes_of_every_page_of_the_home_are_found() {
        let mix = |title: &str, id: &str| two_row_tile(title, &[], watch(id));
        let first = home_page(vec![shelf("Mixes para você", vec![mix("Zen Mix", "RDz")])], Some("T1"));
        let more =
            |_: &str| Some(home_continuation(vec![shelf("Feitas para você", vec![mix("Alegria Mix", "RDa")])], None));
        let rows = collect_rows(&first, 30, more);
        let ids: Vec<String> = mixes_in(&rows).into_iter().map(|mix| mix.id).collect();
        assert_eq!(ids, ["RDa", "RDz"]);
    }

    #[test]
    fn the_description_follows_the_badge() {
        assert_eq!(mix_detail(""), "mix personalizada");
        assert_eq!(mix_detail(" Mix • 50 músicas "), "mix personalizada · Mix • 50 músicas");
    }

    #[test]
    fn a_mix_already_in_the_library_is_not_repeated() {
        let playlist = |id: &str, title: &str| Playlist { id: id.into(), title: title.into(), detail: String::new() };
        let merged = merge(
            vec![playlist("PLb", "bossa"), playlist("RDa", "Meu mix")],
            vec![playlist("RDa", "Meu mix (de novo)"), playlist("RDc", "Alegria Mix")],
        );
        let titles: Vec<&str> = merged.iter().map(|playlist| playlist.title.as_str()).collect();
        assert_eq!(titles, ["Alegria Mix", "bossa", "Meu mix"]);
    }

    #[test]
    fn the_header_gives_the_name_of_a_playlist() {
        let answer = json!({ "header": { "musicDetailHeaderRenderer": { "title": { "runs": [{ "text": "Rock dos anos 80" }] } } } });
        assert_eq!(header_title(&answer), "Rock dos anos 80");
        let new_layout =
            json!({ "contents": [{ "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Jazz" }] } } }] });
        assert_eq!(header_title(&new_layout), "Jazz");
        assert_eq!(header_title(&json!({})), "");
    }

    #[test]
    fn the_name_shown_falls_back_step_by_step() {
        assert_eq!(shown_title("Rock", "PLabc"), "Rock");
        assert_eq!(shown_title(" ", "PLabc"), "PLabc");
        assert_eq!(shown_title("", ""), "Playlist do YouTube Music");
    }
}
