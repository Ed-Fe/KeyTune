//! A conta no YouTube Music: playlists, curtidas, histórico e avaliações.
//!
//! São os mesmos pedidos que a página music.youtube.com faz. As respostas são
//! fundas e mudam de lugar: aqui se procura cada peça pelo nome dela.

use keytune_core::i18n::{language, tr};
use keytune_core::text::civil_date;
use serde_json::{Value, json};

use crate::Page;
use crate::account::{Account, now};
use crate::http::{Error, Result, post_json, with_query};
use crate::youtube::Video;

const API: &str = "https://music.youtube.com/youtubei/v1/";
/// Quantas contas Google uma sessão pode ter, no máximo, para o KeyTune.
const MAX_ACCOUNTS: u32 = 6;

/// Por onde uma lista continua.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// As faixas de uma playlist.
    Body(String),
    /// A grade de playlists.
    Query(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    /// Quem criou e quantas faixas tem, como o YouTube escreve.
    pub detail: String,
}

impl Playlist {
    /// Os mixes e rádios (RD...) são montados pelo YouTube e não aceitam faixas.
    pub fn is_editable(&self) -> bool {
        !self.id.starts_with("RD")
    }
}

/// Uma lista de faixas da conta.
#[derive(Debug, Clone, PartialEq)]
pub enum List {
    Liked,
    History,
    Playlist(String),
}

impl List {
    fn browse_id(&self) -> String {
        match self {
            Self::Liked => "VLLM".into(),
            Self::History => "FEmusic_history".into(),
            Self::Playlist(id) => format!("VL{}", id.trim_start_matches("VL")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Like,
    Dislike,
}

fn request(endpoint: &str, mut body: Value, query: &[(&str, &str)], account: Option<&Account>) -> Result<Value> {
    let (year, month, day) = civil_date((now() / 86_400) as i64);
    let language = if language() == "pt_BR" { "pt" } else { language() };
    body["context"] = json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": format!("1.{year}{month:02}{day:02}.01.00"),
            "hl": language,
        },
        "user": {},
    });
    let headers = match account {
        Some(account) => account.request_headers(),
        None => vec![("origin", "https://music.youtube.com".to_owned())],
    };
    let query = [&[("alt", "json")], query].concat();
    let answer = post_json(&with_query(&format!("{API}{endpoint}"), &query), &headers, &body);
    match (answer, account) {
        (Err(Error::Status(401)), Some(_)) => Err(Error::SignedOut),
        // Com os cookies vencidos a resposta vem inteira, mas como a de um visitante.
        (Ok(answer), Some(_)) if logged_in(&answer) == Some(false) => Err(Error::SignedOut),
        (answer, _) => answer,
    }
}

/// O que o YouTube declara na resposta. `None` quando não diz.
fn logged_in(answer: &Value) -> Option<bool> {
    let services = answer.pointer("/responseContext/serviceTrackingParams")?.as_array()?;
    let mut params = services.iter().filter_map(|service| service.get("params")?.as_array()).flatten();
    let found = params.find(|param| param.get("key").and_then(Value::as_str) == Some("logged_in"))?;
    Some(found.get("value")?.as_str()? == "1")
}

/// Todos os valores guardados com este nome, na ordem da página. Não procura
/// dentro do que já achou.
fn find_all<'a>(node: &'a Value, name: &str, found: &mut Vec<&'a Value>) {
    match node {
        Value::Object(entries) => {
            for (key, value) in entries {
                if key == name { found.push(value) } else { find_all(value, name, found) }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| find_all(item, name, found)),
        _ => {}
    }
}

fn every<'a>(node: &'a Value, name: &str) -> Vec<&'a Value> {
    let mut found = Vec::new();
    find_all(node, name, &mut found);
    found
}

fn first<'a>(node: &'a Value, name: &str) -> Option<&'a Value> {
    every(node, name).into_iter().next()
}

/// O texto de um rótulo, juntando os pedaços.
fn text(label: Option<&Value>) -> String {
    let Some(label) = label else { return String::new() };
    if let Some(simple) = label.get("simpleText").and_then(Value::as_str) {
        return simple.trim().to_owned();
    }
    let runs = label.get("runs").and_then(Value::as_array).into_iter().flatten();
    runs.filter_map(|run| run.get("text")?.as_str()).collect::<String>().trim().to_owned()
}

/// "3:45" ou "1:02:03" em milissegundos.
fn duration(text: &str) -> Option<i64> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let digits = |part: &&str| !part.is_empty() && part.len() <= 3 && part.bytes().all(|byte| byte.is_ascii_digit());
    parts
        .iter()
        .all(digits)
        .then(|| parts.iter().fold(0, |total, part| total * 60 + part.parse::<i64>().unwrap_or(0)) * 1000)
}

fn track(row: &Value) -> Option<Video> {
    let policy = row.get("musicItemRendererDisplayPolicy").and_then(Value::as_str).unwrap_or_default();
    if policy.ends_with("GREY_OUT") {
        return None;
    }
    let id = row
        .pointer("/playlistItemData/videoId")
        .or_else(|| first(row.get("overlay")?, "watchEndpoint")?.get("videoId"))
        .and_then(Value::as_str)?;
    let columns: Vec<&Value> =
        row.get("flexColumns")?.as_array()?.iter().filter_map(|column| first(column, "text")).collect();
    let texts: Vec<String> = columns.iter().map(|label| text(Some(label))).collect();
    let fixed = row.get("fixedColumns").and_then(|columns| first(columns, "text"));
    let duration_ms = duration(&text(fixed)).or_else(|| texts.iter().skip(1).find_map(|text| duration(text)));
    // O artista é a coluna que leva a uma página de artista ou canal; sem link, a segunda.
    let leads_to_artist = |label: &&Value| {
        let page = first(label, "pageType").and_then(Value::as_str).unwrap_or_default();
        ["_ARTIST", "_USER_CHANNEL", "_UNKNOWN"].iter().any(|kind| page.ends_with(kind))
    };
    let artist = columns.iter().skip(1).position(leads_to_artist).map_or(1, |position| position + 1);
    let artist = texts.get(artist).filter(|text| duration(text).is_none()).cloned().unwrap_or_default();
    Some(Video {
        id: id.to_owned(),
        title: texts.first().filter(|title| !title.is_empty())?.clone(),
        channel: artist.split(" • ").next().unwrap_or_default().to_owned(),
        duration_ms: duration_ms.unwrap_or(0),
        music: true,
    })
}

/// O endereço da página seguinte, que vem depois da última faixa.
fn next_token(items: &Value) -> Option<Token> {
    let last = items.as_array()?.last()?.get("continuationItemRenderer")?;
    let command = every(last, "continuationCommand").into_iter().find(|command| {
        // Junto pode vir um pedido de outra coisa, como os votos da playlist.
        command.get("request").and_then(Value::as_str).is_none_or(|kind| kind.ends_with("_BROWSE"))
    })?;
    Some(Token::Body(command.get("token")?.as_str()?.to_owned()))
}

fn parse_tracks(answer: &Value) -> Page<Video> {
    // As sugestões também são faixas: só vale o que está na lista da playlist.
    let continued = every(answer, "continuationItems");
    let shelves = if !continued.is_empty() {
        continued
    } else {
        let contents = answer.get("contents").unwrap_or(&Value::Null);
        let playlist = every(contents, "musicPlaylistShelfRenderer");
        let shelves = if playlist.is_empty() { every(contents, "musicShelfRenderer") } else { playlist };
        shelves.into_iter().filter_map(|shelf| shelf.get("contents")).collect()
    };
    let rows = shelves.iter().flat_map(|items| every(items, "musicResponsiveListItemRenderer"));
    let items = rows.filter_map(track).collect();
    let next = shelves.last().and_then(|items| next_token(items));
    Page { items, has_more: next.is_some(), next }
}

/// As faixas de uma lista, uma página por vez.
pub fn list(list: &List, token: Option<&Token>, account: Option<&Account>) -> Result<Page<Video>> {
    let body = match token {
        Some(Token::Body(token) | Token::Query(token)) => json!({ "continuation": token }),
        None => json!({ "browseId": list.browse_id() }),
    };
    Ok(parse_tracks(&request("browse", body, &[], account)?))
}

fn parse_playlists(answer: &Value) -> Page<Playlist> {
    let read = |tile: &Value| {
        let title = tile.get("title");
        // O endereço fica no quadro ou no título. "Nova playlist" não tem nenhum dos dois.
        let endpoint = [tile.get("navigationEndpoint"), title]
            .into_iter()
            .flatten()
            .find_map(|place| first(place, "browseEndpoint")?.get("browseId")?.as_str()?.strip_prefix("VL"))?;
        Some(Playlist { id: endpoint.to_owned(), title: text(title), detail: text(tile.get("subtitle")) })
    };
    let items = every(answer, "musicTwoRowItemRenderer").into_iter().filter_map(read).collect();
    let grid = first(answer, "gridRenderer").or_else(|| first(answer, "gridContinuation"));
    let next = grid
        .and_then(|grid| grid.pointer("/continuations/0/nextContinuationData/continuation")?.as_str())
        .map(|token| Token::Query(token.to_owned()));
    Page { items, has_more: next.is_some(), next }
}

/// As playlists guardadas na biblioteca, uma página por vez.
pub fn playlists(token: Option<&Token>, account: &Account) -> Result<Page<Playlist>> {
    let body = json!({ "browseId": "FEmusic_liked_playlists" });
    let answer = match token {
        Some(Token::Body(token) | Token::Query(token)) => {
            request("browse", body, &[("ctoken", token), ("continuation", token)], Some(account))
        }
        None => request("browse", body, &[], Some(account)),
    };
    Ok(parse_playlists(&answer?))
}

/// Todas as playlists, para escolher uma.
pub fn all_playlists(account: &Account) -> Result<Vec<Playlist>> {
    const MAX_PAGES: usize = 40;
    let mut page = playlists(None, account)?;
    let mut found = std::mem::take(&mut page.items);
    for _ in 0..MAX_PAGES {
        let Some(token) = page.next.take() else { break };
        page = playlists(Some(&token), account)?;
        found.append(&mut page.items);
    }
    Ok(found)
}

/// O nome da conta que responde; vazio quando o menu não o traz.
pub fn account_name(account: &Account) -> Result<String> {
    let answer = request("account/account_menu", json!({}), &[], Some(account))?;
    let header = first(&answer, "activeAccountHeaderRenderer");
    if header.is_none() && logged_in(&answer).is_none() {
        return Err(Error::Unreadable(tr("A resposta da conta do YouTube veio em formato inválido.")));
    }
    let names = ["accountName", "channelHandle"].map(|key| text(header.and_then(|header| header.get(key))));
    Ok(names.into_iter().find(|name| !name.is_empty()).unwrap_or_default())
}

/// Confere uma sessão recém-entregue e devolve o nome da conta.
pub fn check(account: &Account) -> Result<String> {
    match account_name(account) {
        Err(Error::SignedOut) if !account.has_login_info() => Err(Error::Refused(tr(
            "Os cookies informados não trazem o LOGIN_INFO, e sem ele o YouTube não reconhece a conta. Isso acontece ao copiar os cookies pelo console do navegador ou com um exportador que deixa de fora os cookies protegidos. Exporte todos os cookies de youtube.com em um arquivo cookies.txt.",
        ))),
        Err(Error::SignedOut) => Err(Error::Refused(tr(
            "O YouTube recebeu os cookies, mas respondeu como se ninguém estivesse conectado. Eles já venceram ou foram trocados pelo navegador depois da exportação. Exporte de novo por uma janela anônima e feche essa janela logo em seguida.",
        ))),
        answer => answer,
    }
}

/// As contas Google da sessão. O YouTube responde como desconectado a um
/// número que não existe, e a lista para aí.
pub fn session_accounts(account: &Account) -> Vec<(u32, String)> {
    (0..MAX_ACCOUNTS).map_while(|index| Some((index, account_name(&account.with_index(index)).ok()?))).collect()
}

pub fn rate(id: &str, rating: Rating, account: &Account) -> Result<()> {
    let endpoint = match rating {
        Rating::Like => "like/like",
        Rating::Dislike => "like/dislike",
    };
    request(endpoint, json!({ "target": { "videoId": id } }), &[], Some(account)).map(|_| ())
}

/// Põe faixas numa playlist da conta e devolve quantas entraram.
pub fn add_to_playlist(playlist: &str, ids: &[String], account: &Account) -> Result<usize> {
    let actions: Vec<Value> =
        ids.iter().map(|id| json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": id })).collect();
    let body = json!({ "playlistId": playlist.trim_start_matches("VL"), "actions": actions });
    let answer = request("browse/edit_playlist", body, &[], Some(account))?;
    let status = answer.get("status").and_then(Value::as_str).unwrap_or_default();
    if !status.contains("SUCCEEDED") {
        return Err(Error::Refused(tr(
            "O YouTube Music não adicionou as faixas. Elas já podem estar na playlist ou a playlist não permite edição.",
        )));
    }
    let added = every(&answer, "playlistEditVideoAddedResultData").len();
    Ok(if added == 0 { ids.len() } else { added })
}

/// Cria uma playlist privada já com as faixas.
pub fn create_playlist(title: &str, ids: &[String], account: &Account) -> Result<()> {
    let body = json!({ "title": title, "description": "", "privacyStatus": "PRIVATE", "videoIds": ids });
    let answer = request("playlist/create", body, &[], Some(account))?;
    match answer.get("playlistId").and_then(Value::as_str) {
        Some(id) if !id.is_empty() => Ok(()),
        _ => Err(Error::Refused(tr("O YouTube Music não confirmou a criação da playlist. Tente novamente."))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, title: &str, artist: &str, time: &str) -> Value {
        let column = |label: Value| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": label } });
        let artist_link = json!({ "browseEndpoint": { "browseId": "UC1", "browseEndpointContextSupportedConfigs": {
            "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" } } } });
        json!({ "musicResponsiveListItemRenderer": {
            "playlistItemData": { "videoId": id },
            "flexColumns": [
                column(json!({ "runs": [{ "text": title }] })),
                column(json!({ "runs": [{ "text": artist, "navigationEndpoint": artist_link }, { "text": " e Bia" }] })),
                column(json!({ "runs": [{ "text": "Disco" }] })),
            ],
            "fixedColumns": [{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": time }] } } }],
        }})
    }

    #[test]
    fn reads_a_playlist_and_its_next_page() {
        let mut grey = row("ccccccccccc", "Fora do ar", "Ana", "1:00");
        grey["musicResponsiveListItemRenderer"]["musicItemRendererDisplayPolicy"] =
            json!("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT");
        let more = json!({ "continuationItemRenderer": { "continuationEndpoint": { "commandExecutorCommand": { "commands": [
            { "continuationCommand": { "request": "CONTINUATION_REQUEST_TYPE_OTHER", "token": "votos" } },
            { "continuationCommand": { "request": "CONTINUATION_REQUEST_TYPE_BROWSE", "token": "pagina2" } },
        ]}}}});
        let answer = json!({ "contents": { "twoColumnBrowseResultsRenderer": { "secondaryContents": { "sectionListRenderer": {
            "contents": [
                { "musicPlaylistShelfRenderer": { "contents": [row("aaaaaaaaaaa", "Canção", "Ana", "1:02:03"), grey, more] } },
                { "musicShelfRenderer": { "contents": [row("bbbbbbbbbbb", "Sugestão", "Caio", "2:00")] } },
            ]
        }}}}});
        let page = parse_tracks(&answer);
        let labels: Vec<_> = page.items.iter().map(Video::label).collect();
        assert_eq!(labels, ["Canção — Ana e Bia — 1:02:03"]);
        assert_eq!(page.items[0].url(), "https://music.youtube.com/watch?v=aaaaaaaaaaa");
        assert_eq!(page.next, Some(Token::Body("pagina2".into())));
        let answer = json!({ "onResponseReceivedActions": [{ "appendContinuationItemsAction": {
            "continuationItems": [row("ddddddddddd", "Fim", "Ana", "0:59")] } }] });
        let page = parse_tracks(&answer);
        assert_eq!((page.items.len(), page.items[0].duration_ms, page.has_more), (1, 59_000, false));
    }

    #[test]
    fn history_joins_every_day() {
        let shelf = |id: &str| json!({ "musicShelfRenderer": { "contents": [row(id, "T", "A", "1:00")] } });
        let answer = json!({ "contents": { "sectionListRenderer": { "contents": [shelf("aaaaaaaaaaa"), shelf("bbbbbbbbbbb")] } } });
        assert_eq!(parse_tracks(&answer).items.len(), 2);
        assert!(parse_tracks(&json!({})).items.is_empty());
    }

    #[test]
    fn reads_the_playlists_of_the_library() {
        let tile = |title: &str, id: Option<&str>| {
            let mut tile = json!({ "title": { "runs": [{ "text": title }] }, "subtitle": { "runs": [{ "text": "Ana" }, { "text": " • 5 músicas" }] } });
            if let Some(id) = id {
                tile["title"]["runs"][0]["navigationEndpoint"] = json!({ "browseEndpoint": { "browseId": id } });
            }
            json!({ "musicTwoRowItemRenderer": tile })
        };
        let grid = json!({
            "items": [tile("Nova playlist", None), tile("Rock", Some("VLPL1")), tile("Mix", Some("VLRDTMAK1"))],
            "continuations": [{ "nextContinuationData": { "continuation": "mais" } }],
        });
        let page = parse_playlists(&json!({ "contents": { "gridRenderer": grid } }));
        assert_eq!(
            page.items[0],
            Playlist { id: "PL1".into(), title: "Rock".into(), detail: "Ana • 5 músicas".into() }
        );
        assert_eq!((page.items.len(), page.items[0].is_editable(), page.items[1].is_editable()), (2, true, false));
        assert_eq!(page.next, Some(Token::Query("mais".into())));
        let page = parse_playlists(
            &json!({ "continuationContents": { "gridContinuation": { "items": [tile("Jazz", Some("VLPL2"))] } } }),
        );
        assert_eq!((page.items.len(), page.has_more), (1, false));
    }

    #[test]
    fn notices_a_signed_out_answer() {
        let answer = |value: &str| {
            json!({ "responseContext": { "serviceTrackingParams": [{ "service": "GFEEDBACK", "params": [
                { "key": "e", "value": "1" }, { "key": "logged_in", "value": value }] }] } })
        };
        assert_eq!(logged_in(&answer("0")), Some(false));
        assert_eq!(logged_in(&answer("1")), Some(true));
        assert_eq!(logged_in(&json!({})), None);
        assert_eq!((duration("3:45"), duration("Ana"), duration("12:")), (Some(225_000), None, None));
    }
}
