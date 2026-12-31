//! O YouTube Music: a busca, os artistas e álbuns, e a conta, com playlists,
//! curtidas, histórico e avaliações.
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

/// Uma lista de faixas. Só as da conta pedem login.
#[derive(Debug, Clone, PartialEq)]
pub enum List {
    Liked,
    History,
    Playlist(String),
    Album(String),
}

/// O que se busca no YouTube Music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl SearchKind {
    /// O filtro da busca, no código que a página usa.
    pub(crate) fn params(self) -> &'static str {
        match self {
            Self::Songs => "EgWKAQIIAWoMEA4QChADEAQQCRAF",
            Self::Videos => "EgWKAQIQAWoMEA4QChADEAQQCRAF",
            Self::Albums => "EgWKAQIYAWoMEA4QChADEAQQCRAF",
            Self::Artists => "EgWKAQIgAWoMEA4QChADEAQQCRAF",
            Self::Playlists => "Eg-KAQwIABAAGAAgACgBMABqChAEEAMQCRAFEAo%3D",
        }
    }
}

/// Aonde um resultado leva.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    List(List),
    Artist(String),
    /// A lista completa de uma parte da página do artista.
    More {
        id: String,
        params: String,
    },
    /// Uma parte que já veio inteira na página do artista.
    Items(Vec<Found>),
}

/// Um item da busca ou da página de um artista.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Track(Video),
    Page { target: Target, title: String, detail: String },
}

impl List {
    fn browse_id(&self) -> String {
        match self {
            Self::Liked => "VLLM".into(),
            Self::History => "FEmusic_history".into(),
            Self::Playlist(id) => format!("VL{}", id.trim_start_matches("VL")),
            Self::Album(id) => id.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Like,
    Dislike,
}

pub(crate) fn request(endpoint: &str, body: Value, query: &[(&str, &str)], account: Option<&Account>) -> Result<Value> {
    request_in(if language() == "pt_BR" { "pt" } else { language() }, endpoint, body, query, account)
}

/// Como `request`, pedindo as frases da resposta num idioma escolhido (`hl`).
pub(crate) fn request_in(
    language: &str,
    endpoint: &str,
    mut body: Value,
    query: &[(&str, &str)],
    account: Option<&Account>,
) -> Result<Value> {
    let (year, month, day) = civil_date((now() / 86_400) as i64);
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

/// Um pedido que também funciona sem conta: um login vencido não o impede.
pub(crate) fn public_request(
    endpoint: &str,
    body: Value,
    query: &[(&str, &str)],
    account: Option<&Account>,
) -> Result<Value> {
    match request(endpoint, body.clone(), query, account) {
        Err(Error::SignedOut) => request(endpoint, body, query, None),
        answer => answer,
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

pub(crate) fn every<'a>(node: &'a Value, name: &str) -> Vec<&'a Value> {
    let mut found = Vec::new();
    find_all(node, name, &mut found);
    found
}

pub(crate) fn first<'a>(node: &'a Value, name: &str) -> Option<&'a Value> {
    every(node, name).into_iter().next()
}

/// O texto de um rótulo, juntando os pedaços.
pub(crate) fn text(label: Option<&Value>) -> String {
    let Some(label) = label else { return String::new() };
    if let Some(simple) = label.get("simpleText").and_then(Value::as_str) {
        return simple.trim().to_owned();
    }
    let runs = label.get("runs").and_then(Value::as_array).into_iter().flatten();
    runs.filter_map(|run| run.get("text")?.as_str()).collect::<String>().trim().to_owned()
}

/// "3:45" ou "1:02:03" em milissegundos.
pub(crate) fn duration(text: &str) -> Option<i64> {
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
    let duration_ms =
        duration(&text(fixed)).or_else(|| texts.iter().skip(1).find_map(|text| text.split(" • ").find_map(duration)));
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

pub(crate) fn parse_tracks(answer: &Value) -> Page<Video> {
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
    match list {
        List::Liked | List::History => Ok(parse_tracks(&request("browse", body, &[], account)?)),
        List::Playlist(_) => match request("browse", body.clone(), &[], account) {
            // Uma playlist pública abre mesmo com o login vencido; uma particular volta vazia.
            Err(Error::SignedOut) => match request("browse", body, &[], None).map(|answer| parse_tracks(&answer)) {
                Ok(page) if !page.items.is_empty() => Ok(page),
                _ => Err(Error::SignedOut),
            },
            answer => Ok(parse_tracks(&answer?)),
        },
        List::Album(_) => Ok(parse_album(&public_request("browse", body, &[], account)?)),
    }
}

/// As faixas de um álbum só trazem o artista quando ele muda de uma para outra.
fn parse_album(answer: &Value) -> Page<Video> {
    let artist = text(first(answer, "straplineTextOne"));
    let mut page = parse_tracks(answer);
    for video in page.items.iter_mut().filter(|video| video.channel.is_empty()) {
        video.channel.clone_from(&artist);
    }
    page
}

fn target(id: &str) -> Option<Target> {
    if let Some(id) = id.strip_prefix("VL") {
        return Some(Target::List(List::Playlist(id.to_owned())));
    }
    if id.starts_with("MPRE") {
        return Some(Target::List(List::Album(id.to_owned())));
    }
    id.starts_with("UC").then(|| Target::Artist(id.to_owned()))
}

/// Uma linha ou um quadro. `None` para o que o KeyTune não abre, como podcasts.
fn found(entry: &Value) -> Option<Found> {
    let page_id = |item: &Value| {
        let id = item.pointer("/navigationEndpoint/browseEndpoint/browseId")?;
        id.as_str().map(str::to_owned)
    };
    if let Some(row) = entry.get("musicResponsiveListItemRenderer") {
        let Some(id) = page_id(row) else { return track(row).map(Found::Track) };
        let columns = row.get("flexColumns")?;
        let column = |index: usize| text(columns.get(index).and_then(|column| first(column, "text")));
        let title = column(0);
        return if title.is_empty() {
            None
        } else {
            Some(Found::Page { target: target(&id)?, title, detail: column(1) })
        };
    }
    let tile = entry.get("musicTwoRowItemRenderer")?;
    let (title, detail) = (text(tile.get("title")), text(tile.get("subtitle")));
    if title.is_empty() {
        return None;
    }
    if let Some(id) = page_id(tile) {
        return Some(Found::Page { target: target(&id)?, title, detail });
    }
    let id = tile.pointer("/navigationEndpoint/watchEndpoint/videoId")?.as_str()?.to_owned();
    let channel = detail.split(" • ").next().unwrap_or_default().to_owned();
    Some(Found::Track(Video { id, title, channel, duration_ms: 0, music: true }))
}

pub(crate) fn found_in(contents: Option<&Value>) -> Vec<Found> {
    contents.and_then(Value::as_array).into_iter().flatten().filter_map(found).collect()
}

/// A continuação das listas que a pedem pelo endereço.
fn query_token(shelf: &Value) -> Option<Token> {
    let token = shelf.pointer("/continuations/0/nextContinuationData/continuation")?.as_str()?;
    Some(Token::Query(token.to_owned()))
}

fn parse_search(answer: &Value) -> Page<Found> {
    let mut shelves = every(answer, "musicShelfRenderer");
    shelves.extend(every(answer, "musicShelfContinuation"));
    let items = shelves.iter().flat_map(|shelf| found_in(shelf.get("contents"))).collect();
    let next = shelves.iter().find_map(|shelf| query_token(shelf));
    Page { items, has_more: next.is_some(), next }
}

/// Busca no YouTube Music, uma página por vez. Não precisa de conta.
pub fn search(query: &str, kind: SearchKind, token: Option<&Token>, account: Option<&Account>) -> Result<Page<Found>> {
    let body = json!({ "query": query, "params": kind.params() });
    let answer = match token {
        Some(Token::Body(token) | Token::Query(token)) => {
            public_request("search", body, &[("ctoken", token), ("continuation", token)], account)
        }
        None => public_request("search", body, &[], account),
    };
    Ok(parse_search(&answer?))
}

/// As partes da página de um artista: músicas, álbuns, vídeos e o que mais houver.
pub(crate) fn parse_artist(answer: &Value) -> Vec<Found> {
    let sections = first(answer, "sectionListRenderer").and_then(|list| list.get("contents")?.as_array());
    parse_section_rows(sections.map_or(&[], Vec::as_slice))
}

/// As fileiras de uma lista de seções: cada uma vira uma pasta que abre as faixas e playlists dela.
pub(crate) fn parse_section_rows(sections: &[Value]) -> Vec<Found> {
    let read = |section: &Value| {
        let shelf = section.get("musicShelfRenderer").or_else(|| section.get("musicCarouselShelfRenderer"))?;
        let title = shelf.get("title").or_else(|| first(shelf.get("header")?, "title"));
        let name = text(title);
        let items = found_in(shelf.get("contents"));
        if name.is_empty() || items.is_empty() {
            return None;
        }
        let more = title.and_then(|title| first(title, "browseEndpoint")).and_then(|endpoint| {
            let id = endpoint.get("browseId")?.as_str()?;
            if id.starts_with("VL") {
                return target(id);
            }
            let params = endpoint.get("params")?.as_str()?;
            Some(Target::More { id: id.to_owned(), params: params.to_owned() })
        });
        Some(Found::Page { target: more.unwrap_or(Target::Items(items)), title: name, detail: String::new() })
    };
    sections.iter().filter_map(read).collect()
}

pub fn artist(id: &str, account: Option<&Account>) -> Result<Vec<Found>> {
    Ok(parse_artist(&public_request("browse", json!({ "browseId": id }), &[], account)?))
}

fn parse_grid(answer: &Value) -> Page<Found> {
    let mut grids = every(answer, "gridRenderer");
    grids.extend(every(answer, "gridContinuation"));
    let items = grids.iter().flat_map(|grid| found_in(grid.get("items"))).collect();
    let next = grids.iter().find_map(|grid| query_token(grid));
    Page { items, has_more: next.is_some(), next }
}

/// A lista completa de uma parte da página do artista.
pub fn more(id: &str, params: &str, token: Option<&Token>, account: Option<&Account>) -> Result<Page<Found>> {
    let body = json!({ "browseId": id, "params": params });
    let answer = match token {
        Some(Token::Body(token) | Token::Query(token)) => {
            public_request("browse", body, &[("ctoken", token), ("continuation", token)], account)
        }
        None => public_request("browse", body, &[], account),
    };
    Ok(parse_grid(&answer?))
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
    let next = grid.and_then(query_token);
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

/// Como o arquivo de avaliações identifica a conta (`_account_key` do Python):
/// pelo @ do canal e, sem ele, pelo nome.
pub fn account_key(account: &Account) -> Result<String> {
    let answer = request("account/account_menu", json!({}), &[], Some(account))?;
    let header = first(&answer, "activeAccountHeaderRenderer");
    let read = |key: &str| text(header.and_then(|header| header.get(key))).to_lowercase();
    let (handle, name) = (read("channelHandle"), read("accountName"));
    Ok(match (handle.is_empty(), name.is_empty()) {
        (false, _) => format!("handle:{handle}"),
        (true, false) => format!("name:{name}"),
        (true, true) => String::new(),
    })
}

/// As avaliações que o histórico e as curtidas mostram: `true` é não gostei.
/// O YouTube não tem uma lista dos "não gostei".
pub fn seen_ratings(account: &Account) -> Result<Vec<(String, bool)>> {
    let mut seen = Vec::new();
    let mut failure = None;
    for list in [List::History, List::Liked] {
        match request("browse", json!({ "browseId": list.browse_id() }), &[], Some(account)) {
            Ok(answer) => seen.extend(parse_seen_ratings(&answer)),
            Err(error) => failure = Some(error),
        }
    }
    match failure {
        Some(error) if seen.is_empty() => Err(error),
        _ => Ok(seen),
    }
}

/// Só o que é explícito: nessas listas, "sem avaliação" às vezes esconde um "não gostei".
fn parse_seen_ratings(answer: &Value) -> Vec<(String, bool)> {
    let buttons = every(answer, "likeButtonRenderer").into_iter();
    let seen = buttons.filter_map(|button| {
        let disliked = match button.get("likeStatus")?.as_str()? {
            "DISLIKE" => true,
            "LIKE" => false,
            _ => return None,
        };
        Some((button.pointer("/target/videoId")?.as_str()?.to_owned(), disliked))
    });
    seen.collect()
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

/// Como a conta avaliou um vídeo: `Some(None)` é sem avaliação, e `None`, que a
/// página não diz.
fn parse_rating(answer: &Value, id: &str) -> Option<Option<Rating>> {
    let same = |target: Option<&Value>| target.and_then(Value::as_str) == Some(id);
    let buttons = every(answer.get("playerOverlays").unwrap_or(&Value::Null), "likeButtonRenderer");
    if let Some(button) = buttons.into_iter().find(|button| same(button.pointer("/target/videoId"))) {
        return Some(match button.get("likeStatus")?.as_str()? {
            "LIKE" => Some(Rating::Like),
            "DISLIKE" => Some(Rating::Dislike),
            _ => None,
        });
    }
    // Sem o botão, o menu da faixa diz o que "Gostei" faria: tirar a curtida é já ter curtido.
    let rows = every(answer, "playlistPanelVideoRenderer");
    let row = rows.into_iter().find(|row| same(row.get("videoId")))?;
    let next =
        every(row, "defaultServiceEndpoint").into_iter().find_map(|next| next.pointer("/likeEndpoint/status"))?;
    Some((next.as_str()? == "INDIFFERENT").then_some(Rating::Like))
}

fn radio_track(entry: &Value) -> Option<Video> {
    // Uma música com clipe vem embrulhada, com as duas versões: vale a principal.
    let row = entry
        .get("playlistPanelVideoRenderer")
        .or_else(|| entry.pointer("/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer"))?;
    if row.get("unplayableText").is_some() {
        return None;
    }
    Some(Video {
        id: row.get("videoId")?.as_str()?.to_owned(),
        title: Some(text(row.get("title"))).filter(|title| !title.is_empty())?,
        channel: text(row.get("longBylineText")).split(" • ").next().unwrap_or_default().to_owned(),
        duration_ms: duration(&text(row.get("lengthText"))).unwrap_or(0),
        music: true,
    })
}

pub(crate) fn parse_radio(answer: &Value) -> (Vec<Video>, Option<String>) {
    let panel = first(answer, "playlistPanelRenderer").or_else(|| first(answer, "playlistPanelContinuation"));
    let Some(panel) = panel else { return Default::default() };
    let rows = panel.get("contents").and_then(Value::as_array).into_iter().flatten();
    let next = panel.get("continuations").and_then(|next| first(next, "continuation")).and_then(Value::as_str);
    (rows.filter_map(radio_track).collect(), next.map(str::to_owned))
}

/// A rádio que o YouTube Music monta a partir de uma faixa, e por onde ela continua.
/// Com `next`, traz as faixas seguintes de uma rádio já aberta.
pub fn radio(id: &str, next: Option<&str>) -> Result<(Vec<Video>, Option<String>)> {
    let mut body = json!({
        "enablePersistentPlaylistPanel": true,
        "isAudioOnly": true,
        "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
    });
    let answer = match next {
        Some(next) => request("next", body, &[("ctoken", next), ("continuation", next), ("type", "next")], None),
        None => {
            body["videoId"] = json!(id);
            body["playlistId"] = json!(format!("RDAMVM{id}"));
            body["params"] = json!("wAEB");
            request("next", body, &[], None)
        }
    };
    answer.map(|answer| parse_radio(&answer))
}

/// O que aconteceu ao pedir uma avaliação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// A conta já o tinha avaliado assim.
    Already,
    Sent,
    /// Enviada sem conseguir ver como estava antes; traz o motivo.
    Unchecked(String),
}

/// Avalia um vídeo. `known` é a avaliação que esta sessão já fez, e se foi agora
/// há pouco. Curtir de novo não desfaz a curtida: o pedido de tirar é outro.
pub fn change_rating(id: &str, rating: Rating, known: Option<(Rating, bool)>, account: &Account) -> Result<Outcome> {
    // O YouTube leva um instante para mostrar o que acabou de receber.
    if known == Some((rating, true)) {
        return Ok(Outcome::Already);
    }
    let body = json!({ "videoId": id, "playlistId": format!("RDAMVM{id}"), "isAudioOnly": true });
    let (current, unchecked) = match request("next", body, &[], Some(account)) {
        Ok(answer) => match parse_rating(&answer, id) {
            Some(current) => (current, None),
            None => (None, Some("a resposta do YouTube não trouxe a avaliação".to_owned())),
        },
        Err(error) => (None, Some(error.to_string())),
    };
    // Sem resposta, vale o que a sessão lembra.
    let current = current.or_else(|| known.filter(|_| unchecked.is_some()).map(|(known, _)| known));
    if current == Some(rating) {
        return Ok(Outcome::Already);
    }
    rate(id, rating, account)?;
    Ok(unchecked.map_or(Outcome::Sent, Outcome::Unchecked))
}

fn rate(id: &str, rating: Rating, account: &Account) -> Result<()> {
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

    #[test]
    fn reads_a_radio_and_where_it_continues() {
        let run = |text: &str| json!({ "runs": [{ "text": text }] });
        let row = |id: &str, title: &str| {
            json!({ "playlistPanelVideoRenderer": {
                "videoId": id, "title": run(title), "longBylineText": run("Ana • Disco • 2020"), "lengthText": run("2:25"),
            } })
        };
        let mut blocked = row("ccccccccccc", "Bloqueada");
        blocked["playlistPanelVideoRenderer"]["unplayableText"] = run("Indisponível");
        let wrapped = json!({ "playlistPanelVideoWrapperRenderer": {
            "primaryRenderer": row("bbbbbbbbbbb", "Música"),
            "counterpart": [{ "counterpartRenderer": row("ddddddddddd", "Clipe") }],
        } });
        let answer = json!({ "contents": { "playlistPanelRenderer": {
            "contents": [row("aaaaaaaaaaa", "Canção"), wrapped, blocked],
            "continuations": [{ "nextRadioContinuationData": { "continuation": "adiante" } }],
        } } });
        let (items, next) = parse_radio(&answer);
        assert_eq!(items.iter().map(Video::label).collect::<Vec<_>>(), ["Canção — Ana — 2:25", "Música — Ana — 2:25"]);
        assert_eq!(next.as_deref(), Some("adiante"));
        assert_eq!(parse_radio(&json!({})), (Vec::new(), None));
    }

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

    fn link(id: &str) -> Value {
        json!({ "browseEndpoint": { "browseId": id, "params": "p" } })
    }

    fn page_row(id: &str, title: &str, detail: &str) -> Value {
        let column = |text: &str| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": text }] } } });
        json!({ "musicResponsiveListItemRenderer": {
            "navigationEndpoint": link(id), "flexColumns": [column(title), column(detail)] } })
    }

    #[test]
    fn reads_every_kind_of_search_result() {
        let mut song = row("aaaaaaaaaaa", "Canção", "Ana", "");
        let renderer = &mut song["musicResponsiveListItemRenderer"];
        renderer.as_object_mut().unwrap().remove("fixedColumns");
        // Na busca, artista, álbum e duração vêm na mesma coluna.
        let runs = &mut renderer["flexColumns"][1]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"];
        runs[1]["text"] = json!(" • Disco • 5:03");
        let shelf = json!({
            "contents": [
                song,
                page_row("MPREb_1", "Dois", "Álbum • Ana • 1986"),
                page_row("UC1", "Ana", "Artista"),
                page_row("VLPL1", "Mistura", "Bia"),
                page_row("MPSP1", "Podcast", "Bia"),
            ],
            "continuations": [{ "nextContinuationData": { "continuation": "mais" } }],
        });
        let page = parse_search(&json!({ "contents": { "musicShelfRenderer": shelf } }));
        let place =
            |target, title: &str, detail: &str| Found::Page { target, title: title.into(), detail: detail.into() };
        let Found::Track(video) = &page.items[0] else { panic!("{page:?}") };
        assert_eq!(video.label(), "Canção — Ana — 5:03");
        assert_eq!(
            page.items[1..],
            [
                place(Target::List(List::Album("MPREb_1".into())), "Dois", "Álbum • Ana • 1986"),
                place(Target::Artist("UC1".into()), "Ana", "Artista"),
                place(Target::List(List::Playlist("PL1".into())), "Mistura", "Bia"),
            ]
        );
        assert_eq!(page.next, Some(Token::Query("mais".into())));
        let last = json!({ "continuationContents": { "musicShelfContinuation": { "contents": [page_row("UC2", "Bia", "")] } } });
        let page = parse_search(&last);
        assert_eq!((page.items.len(), page.has_more), (1, false));
        assert!(parse_search(&json!({ "contents": {} })).items.is_empty());
    }

    #[test]
    fn reads_the_page_of_an_artist() {
        let title = |text: &str, id: Option<&str>| {
            let mut run = json!({ "text": text });
            if let Some(id) = id {
                run["navigationEndpoint"] = link(id);
            }
            json!({ "runs": [run] })
        };
        let tile = json!({ "musicTwoRowItemRenderer": {
            "title": title("Clipe", None), "subtitle": { "runs": [{ "text": "Ana" }, { "text": " • 2 mi" }] },
            "navigationEndpoint": { "watchEndpoint": { "videoId": "bbbbbbbbbbb" } } } });
        let carousel = |name: &str, id: Option<&str>| {
            json!({ "musicCarouselShelfRenderer": {
                "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": title(name, id) } }, "contents": [tile] } })
        };
        let answer = json!({ "contents": { "sectionListRenderer": { "contents": [
            { "musicShelfRenderer": { "title": title("Músicas", Some("VLPL1")), "contents": [row("aaaaaaaaaaa", "T", "Ana", "1:00")] } },
            carousel("Álbuns", Some("MPADUC1")),
            carousel("Vídeos", None),
            { "musicDescriptionShelfRenderer": {} },
        ] } } });
        let sections = parse_artist(&answer);
        let targets: Vec<_> = sections
            .iter()
            .map(|section| match section {
                Found::Page { target, title, .. } => (title.as_str(), target.clone()),
                Found::Track(_) => panic!("{section:?}"),
            })
            .collect();
        let video = Video {
            id: "bbbbbbbbbbb".into(),
            title: "Clipe".into(),
            channel: "Ana".into(),
            duration_ms: 0,
            music: true,
        };
        assert_eq!(
            targets,
            [
                ("Músicas", Target::List(List::Playlist("PL1".into()))),
                ("Álbuns", Target::More { id: "MPADUC1".into(), params: "p".into() }),
                ("Vídeos", Target::Items(vec![Found::Track(video)])),
            ]
        );
        assert_eq!(parse_grid(&json!({ "gridRenderer": { "items": [tile] } })).items.len(), 1);
    }

    #[test]
    fn tracks_of_an_album_get_its_artist() {
        let mut track = row("aaaaaaaaaaa", "Canção", "", "1:00");
        track["musicResponsiveListItemRenderer"]["flexColumns"][1] =
            json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": {} } });
        let answer = json!({
            "header": { "straplineTextOne": { "runs": [{ "text": "Ana" }] } },
            "contents": { "musicShelfRenderer": { "contents": [track] } },
        });
        assert_eq!(parse_album(&answer).items[0].channel, "Ana");
    }

    #[test]
    fn a_list_only_tells_the_explicit_ratings() {
        let button = |id: &str, status: &str| json!({ "likeButtonRenderer": { "target": { "videoId": id }, "likeStatus": status } });
        let answer = json!([button("um", "DISLIKE"), button("dois", "INDIFFERENT"), button("tres", "LIKE")]);
        assert_eq!(parse_seen_ratings(&answer), [("um".to_owned(), true), ("tres".to_owned(), false)]);
    }

    #[test]
    fn reads_the_rating_of_the_right_video() {
        let button = |id: &str, status: &str| json!({ "likeButtonRenderer": { "target": { "videoId": id }, "likeStatus": status } });
        let answer = json!({ "playerOverlays": { "playerOverlayRenderer": { "actions": [
            button("aaaaaaaaaaa", "LIKE"), button("bbbbbbbbbbb", "INDIFFERENT"), button("ccccccccccc", "DISLIKE"),
        ] } } });
        let rating = |id: &str| parse_rating(&answer, id);
        assert_eq!(
            (rating("aaaaaaaaaaa"), rating("ccccccccccc")),
            (Some(Some(Rating::Like)), Some(Some(Rating::Dislike)))
        );
        assert_eq!((rating("bbbbbbbbbbb"), rating("ddddddddddd")), (Some(None), None));
        let row = |id: &str, status: &str| {
            json!({ "playlistPanelVideoRenderer": { "videoId": id, "menu": { "toggleMenuServiceItemRenderer": {
                "defaultServiceEndpoint": { "likeEndpoint": { "status": status } } } } } })
        };
        let answer = json!({ "contents": [row("aaaaaaaaaaa", "INDIFFERENT"), row("bbbbbbbbbbb", "LIKE")] });
        assert_eq!(parse_rating(&answer, "aaaaaaaaaaa"), Some(Some(Rating::Like)));
        assert_eq!(parse_rating(&answer, "bbbbbbbbbbb"), Some(None));
        assert_eq!(parse_rating(&json!({}), "aaaaaaaaaaa"), None);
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
