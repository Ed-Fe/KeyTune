//! Cliente do SponsorBlock: os trechos marcados pela comunidade num vídeo do YouTube.
//!
//! A consulta usa o prefixo do SHA-256 do id do vídeo, então o servidor não fica
//! sabendo qual vídeo está tocando. Enviar trechos e votar exige um id de usuário
//! privado, gerado aqui e guardado nas preferências. Os dados são da comunidade
//! SponsorBlock (sponsor.ajay.app), sob a licença CC BY-NC-SA 4.0.
//!
//! Tudo aqui espera pela rede: quem usa roda fora da tela.

use std::hash::{BuildHasher, Hasher};
use std::sync::OnceLock;
use std::time::Duration;

use keytune_core::tr;
use serde_json::{Value, json};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

const API: &str = "https://sponsor.ajay.app/api";
const TIMEOUT: Duration = Duration::from_secs(8);
const HASH_PREFIX_LENGTH: usize = 4;
/// O que se guarda do motivo que o servidor dá para uma recusa.
const REASON_MAX_CHARS: usize = 200;
const MAX_BODY_BYTES: u64 = 8 * 1024 * 1024;

/// As categorias de trecho, na ordem das preferências.
pub const CATEGORIES: [&str; 9] =
    ["sponsor", "selfpromo", "interaction", "intro", "outro", "preview", "hook", "filler", "music_offtopic"];

/// Pular sozinho.
pub const MODE_SKIP: &str = "skip";
/// Só avisar, e deixar a pessoa decidir.
pub const MODE_NOTIFY: &str = "notify";

/// O que o player faz num trecho: capítulos e destaques ficam de fora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Skip,
    Mute,
}

impl Action {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "skip" => Some(Self::Skip),
            "mute" => Some(Self::Mute),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Mute => "mute",
        }
    }
}

/// Um trecho marcado, em segundos.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub uuid: String,
    pub category: String,
    pub action: Action,
    pub start: f64,
    pub end: f64,
}

/// O nome da categoria, como a pessoa ouve.
pub fn category_label(category: &str) -> String {
    match category {
        "sponsor" => tr!("Patrocínio"),
        "selfpromo" => tr!("Autopromoção"),
        "interaction" => tr!("Pedido de interação (curtir, inscrever-se)"),
        "intro" => tr!("Abertura"),
        "outro" => tr!("Encerramento"),
        "preview" => tr!("Prévia ou resumo"),
        "hook" => tr!("Gancho ou saudação"),
        "filler" => tr!("Enrolação fora do assunto"),
        "music_offtopic" => tr!("Trecho sem música em clipe"),
        other => other.to_owned(),
    }
}

/// As categorias conhecidas de `wanted`, sem repetir, na ordem de [`CATEGORIES`].
pub fn normalize_categories(wanted: &[String]) -> Vec<String> {
    let wanted: Vec<&str> = wanted.iter().map(|name| name.trim()).collect();
    CATEGORIES.iter().filter(|category| wanted.contains(category)).map(|category| (*category).to_owned()).collect()
}

/// "1:05" ou "1:02:03", o tempo como o SponsorBlock fala dele.
pub fn format_time(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as i64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// Um id privado novo, de 64 letras e números. O SponsorBlock pede ao menos 30.
///
/// A fonte é o sorteio que o sistema dá a cada `RandomState`, misturado com a hora.
pub fn generate_user_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or_default();
    (0..4u64)
        .map(|round| {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u64(nanos ^ round.rotate_left(32));
            format!("{:016x}", hasher.finish())
        })
        .collect()
}

fn user_agent() -> String {
    format!("{}/{}", keytune_core::constants::APP_TITLE, keytune_core::constants::APP_VERSION)
}

// -- SHA-256 ------------------------------------------------------------------

const ROUND_CONSTANTS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

fn compress(state: &mut [u32; 8], block: &[u8]) {
    let mut words = [0u32; 64];
    for (index, chunk) in block.chunks_exact(4).enumerate() {
        words[index] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    for index in 16..64 {
        let (a, b) = (words[index - 15], words[index - 2]);
        let small0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
        let small1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
        words[index] = words[index - 16].wrapping_add(small0).wrapping_add(words[index - 7]).wrapping_add(small1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for index in 0..64 {
        let big1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choose = (e & f) ^ (!e & g);
        let first =
            h.wrapping_add(big1).wrapping_add(choose).wrapping_add(ROUND_CONSTANTS[index]).wrapping_add(words[index]);
        let big0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let second = big0.wrapping_add(majority);
        (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(first), c, b, a, first.wrapping_add(second));
    }
    for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *slot = slot.wrapping_add(value);
    }
}

/// O SHA-256 de `data`, em letras minúsculas.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut state: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in padded.chunks_exact(64) {
        compress(&mut state, block);
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

/// O prefixo que vai no endereço no lugar do id do vídeo.
pub fn hash_prefix(video_id: &str) -> String {
    sha256_hex(video_id.as_bytes())[..HASH_PREFIX_LENGTH].to_owned()
}

// -- Respostas ------------------------------------------------------------------

/// Os trechos de `video_id` na resposta da busca por prefixo, em ordem de início.
pub fn parse_segments(payload: &Value, video_id: &str, categories: &[String]) -> Vec<Segment> {
    let mut segments = Vec::new();
    for video in payload.as_array().into_iter().flatten() {
        if video.get("videoID").and_then(Value::as_str) != Some(video_id) {
            continue;
        }
        for entry in video.get("segments").and_then(Value::as_array).into_iter().flatten() {
            let category = entry.get("category").and_then(Value::as_str).unwrap_or_default();
            let action = entry.get("actionType").and_then(Value::as_str).unwrap_or("skip");
            let (Some(action), true) = (Action::from_name(action), categories.iter().any(|name| name == category))
            else {
                continue;
            };
            let bounds = entry.get("segment").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            let [start, end] = bounds else { continue };
            let (Some(start), Some(end)) = (start.as_f64(), end.as_f64()) else { continue };
            if end <= start {
                continue;
            }
            let uuid = entry.get("UUID").and_then(Value::as_str).unwrap_or_default();
            segments.push(Segment { uuid: uuid.to_owned(), category: category.to_owned(), action, start, end });
        }
    }
    segments.sort_by(|a, b| a.start.total_cmp(&b.start));
    segments
}

/// O que a busca devolveu, pelo código HTTP. `None` quando a rede ou o servidor
/// falham, para quem chamou tentar de novo mais tarde; lista vazia quando o vídeo
/// simplesmente não tem trechos.
pub fn read_fetch(status: u16, body: &str, video_id: &str, categories: &[String]) -> Option<Vec<Segment>> {
    match status {
        // 404 é a resposta normal para "nenhum vídeo com esse prefixo tem trechos".
        404 => Some(Vec::new()),
        200..=299 => {
            let payload: Value = serde_json::from_str(body).ok()?;
            Some(parse_segments(&payload, video_id, categories))
        }
        _ => None,
    }
}

/// O motivo em texto que o servidor manda junto com a recusa, se houver.
pub fn server_reason(body: &str) -> String {
    let reason = body.trim();
    if reason.is_empty() || reason.starts_with(['{', '[', '<']) {
        return String::new();
    }
    reason.chars().take(REASON_MAX_CHARS).collect()
}

/// A mensagem para a pessoa quando um envio ou voto não deu certo.
/// `status` é `None` quando nem houve resposta.
pub fn contribution_error(status: Option<u16>, body: &str, refused: &str) -> String {
    match status {
        Some(429) => tr!("O SponsorBlock recebeu muitos pedidos; tente mais tarde."),
        Some(409) => tr!("Esse trecho já foi enviado."),
        Some(404) => tr!("O SponsorBlock não encontrou esse trecho."),
        Some(400 | 403) => match server_reason(body) {
            reason if reason.is_empty() => refused.to_owned(),
            reason => tr!("{message} Motivo: {reason}", message = refused, reason = reason),
        },
        _ => tr!("Não foi possível falar com o SponsorBlock agora."),
    }
}

// -- Pedidos ----------------------------------------------------------------------

/// O endereço da busca por prefixo, com as categorias e os tipos de ação pedidos.
pub fn fetch_url(video_id: &str, categories: &[String]) -> String {
    let actions = json!([Action::Skip.name(), Action::Mute.name()]).to_string();
    let categories = json!(categories).to_string();
    crate::http::with_query(
        &format!("{API}/skipSegments/{}", hash_prefix(video_id)),
        &[("categories", &categories), ("actionTypes", &actions)],
    )
}

/// O corpo do envio de um trecho novo.
pub fn submit_body(video_id: &str, user_id: &str, start: f64, end: f64, category: &str, duration: f64) -> Value {
    let round = |seconds: f64| (seconds * 1000.0).round() / 1000.0;
    let mut body = json!({
        "videoID": video_id,
        "userID": user_id,
        "userAgent": user_agent(),
        "segments": [{ "segment": [round(start), round(end)], "category": category, "actionType": "skip" }],
    });
    if duration > 0.0 {
        body["videoDuration"] = json!(round(duration));
    }
    body
}

/// O endereço do voto: `1` a favor, `0` contra.
pub fn vote_url(uuid: &str, user_id: &str, upvote: bool) -> String {
    let kind = if upvote { "1" } else { "0" };
    crate::http::with_query(&format!("{API}/voteOnSponsorTime"), &[("UUID", uuid), ("userID", user_id), ("type", kind)])
}

fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
        // O código de erro e o motivo que ele traz importam: não viram falha da chamada.
        Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .user_agent(user_agent())
            .http_status_as_error(false)
            .tls_config(tls)
            .build()
            .new_agent()
    })
}

/// O código HTTP e o texto da resposta. `Err` só quando não houve resposta.
type Answer = Result<(u16, String), String>;

fn answer(mut response: ureq::http::Response<ureq::Body>) -> Answer {
    let status = response.status().as_u16();
    let body = response.body_mut().with_config().limit(MAX_BODY_BYTES).read_to_string().unwrap_or_default();
    Ok((status, body))
}

fn get(url: &str) -> Answer {
    answer(agent().get(url).header("Accept", "application/json").call().map_err(|error| error.to_string())?)
}

fn post_json(url: &str, body: &Value) -> Answer {
    let bytes = serde_json::to_vec(body).map_err(|error| error.to_string())?;
    let request = agent().post(url).header("Accept", "application/json").header("Content-Type", "application/json");
    answer(request.send(&bytes[..]).map_err(|error| error.to_string())?)
}

fn post_empty(url: &str) -> Answer {
    answer(agent().post(url).header("Accept", "application/json").send_empty().map_err(|error| error.to_string())?)
}

/// Os trechos de `video_id` nas `categories`.
///
/// Lista vazia quando o vídeo não tem trechos; `None` quando a rede ou o servidor
/// falham, para quem chamou tentar de novo mais tarde.
pub fn fetch_segments(video_id: &str, categories: &[String]) -> Option<Vec<Segment>> {
    let video_id = video_id.trim();
    let categories = normalize_categories(categories);
    if video_id.is_empty() || categories.is_empty() {
        return Some(Vec::new());
    }
    let (status, body) = get(&fetch_url(video_id, &categories)).ok()?;
    read_fetch(status, &body, video_id, &categories)
}

fn contribute(answer: Answer, refused: &str) -> Result<(), String> {
    match answer {
        Ok((200..=299, _)) => Ok(()),
        Ok((status, body)) => Err(contribution_error(Some(status), &body, refused)),
        Err(_) => Err(contribution_error(None, "", refused)),
    }
}

/// Envia um trecho novo. O texto do erro já está pronto para a pessoa.
pub fn submit_segment(
    video_id: &str,
    user_id: &str,
    start: f64,
    end: f64,
    category: &str,
    duration: f64,
) -> Result<(), String> {
    if !CATEGORIES.contains(&category) {
        return Err(tr!("O SponsorBlock recusou o trecho."));
    }
    let body = submit_body(video_id, user_id, start, end, category, duration);
    contribute(post_json(&format!("{API}/skipSegments"), &body), &tr!("O SponsorBlock recusou o trecho."))
}

/// Vota a favor (`upvote`) ou contra um trecho.
pub fn vote_segment(uuid: &str, user_id: &str, upvote: bool) -> Result<(), String> {
    contribute(post_empty(&vote_url(uuid, user_id, upvote)), &tr!("O SponsorBlock recusou o voto."))
}

/// Conta um pulo para o trecho: é o que mostra aos autores que o trecho ajudou.
/// Uma falha aqui não interessa a ninguém.
pub fn report_skip(uuid: &str) {
    let url = crate::http::with_query(&format!("{API}/viewedVideoSponsorTime"), &[("UUID", uuid)]);
    let _ = post_empty(&url);
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &str = "dQw4w9WgXcQ";

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    fn segment(start: f64, end: f64, category: &str, uuid: &str, action: &str) -> Value {
        json!({ "segment": [start, end], "category": category, "UUID": uuid, "actionType": action })
    }

    fn payload(segments: Vec<Value>, video_id: &str) -> Value {
        json!([{ "videoID": video_id, "segments": segments }])
    }

    #[test]
    fn sha256_matches_the_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha256_hex(long.as_bytes()), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        assert_eq!(
            sha256_hex("a".repeat(1000).as_bytes()),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn the_server_only_learns_the_hash_prefix() {
        assert_eq!(hash_prefix(VIDEO), "5f6b");
        let url = fetch_url(VIDEO, &names(&["sponsor", "intro"]));
        assert!(url.starts_with("https://sponsor.ajay.app/api/skipSegments/5f6b?"), "{url}");
        assert!(!url.contains(VIDEO));
        assert!(url.contains("categories=%5B%22sponsor%22%2C%22intro%22%5D"), "{url}");
        assert!(url.contains("actionTypes=%5B%22skip%22%2C%22mute%22%5D"), "{url}");
    }

    #[test]
    fn parse_keeps_only_this_video_wanted_categories_skips_and_mutes() {
        let mut all = payload(
            vec![
                segment(30.0, 40.0, "sponsor", "b", "skip"),
                segment(5.0, 10.0, "intro", "intro", "skip"),
                segment(1.0, 2.0, "sponsor", "mute", "mute"),
                segment(3.0, 4.0, "sponsor", "poi", "poi"),
                segment(9.0, 3.0, "sponsor", "backwards", "skip"),
                segment(0.0, 4.0, "sponsor", "a", "skip"),
            ],
            VIDEO,
        );
        all.as_array_mut().unwrap().extend(
            payload(vec![segment(0.0, 9.0, "sponsor", "other", "skip")], "another").as_array().unwrap().clone(),
        );

        let found = parse_segments(&all, VIDEO, &names(&["sponsor"]));

        assert_eq!(found.iter().map(|segment| segment.uuid.as_str()).collect::<Vec<_>>(), ["a", "mute", "b"]);
        assert_eq!(found[1].action, Action::Mute);
    }

    #[test]
    fn parse_survives_a_strange_payload() {
        let categories = names(&["sponsor"]);
        assert!(parse_segments(&json!({ "videoID": VIDEO }), VIDEO, &categories).is_empty());
        assert!(parse_segments(&json!([42, null, { "videoID": VIDEO, "segments": 3 }]), VIDEO, &categories).is_empty());
        let odd = json!([{ "videoID": VIDEO, "segments": [
            { "segment": [1], "category": "sponsor" },
            { "segment": ["a", "b"], "category": "sponsor" },
            { "segment": [1, 2, 3], "category": "sponsor" },
            { "category": "sponsor" },
            { "segment": [2, 6], "category": "sponsor" },
        ] }]);
        let found = parse_segments(&odd, VIDEO, &categories);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].start, found[0].end, found[0].uuid.as_str()), (2.0, 6.0, ""));
        assert_eq!(found[0].action, Action::Skip);
    }

    #[test]
    fn hook_is_a_known_category() {
        assert!(CATEGORIES.contains(&"hook"));
        assert_ne!(category_label("hook"), "hook");
        assert_eq!(category_label("desconhecida"), "desconhecida");
    }

    #[test]
    fn categories_are_normalized_in_the_known_order() {
        let wanted = names(&[" intro ", "sponsor", "bogus", "sponsor"]);
        assert_eq!(normalize_categories(&wanted), ["sponsor", "intro"]);
        assert!(normalize_categories(&[]).is_empty());
    }

    #[test]
    fn a_failed_fetch_is_not_the_same_as_no_segments() {
        let categories = names(&["sponsor"]);
        let good = payload(vec![segment(1.0, 5.0, "sponsor", "u1", "skip")], VIDEO).to_string();
        assert_eq!(read_fetch(200, &good, VIDEO, &categories).unwrap().len(), 1);
        // 404: nenhum vídeo com esse prefixo tem trechos.
        assert_eq!(read_fetch(404, "Not Found", VIDEO, &categories), Some(Vec::new()));
        // Os outros erros valem uma nova tentativa.
        assert_eq!(read_fetch(502, "", VIDEO, &categories), None);
        assert_eq!(read_fetch(429, "", VIDEO, &categories), None);
        assert_eq!(read_fetch(200, "isto não é JSON", VIDEO, &categories), None);
    }

    #[test]
    fn nothing_is_asked_without_a_video_or_categories() {
        assert_eq!(fetch_segments("", &names(&["sponsor"])), Some(Vec::new()));
        assert_eq!(fetch_segments(VIDEO, &names(&["bogus"])), Some(Vec::new()));
    }

    #[test]
    fn a_refusal_carries_the_server_reason() {
        let refused = "O SponsorBlock recusou o trecho.";
        let text = contribution_error(Some(400), "Segments must be longer than 1 second long", refused);
        assert!(text.starts_with(refused), "{text}");
        assert!(text.contains("longer than 1 second"), "{text}");
        // Um corpo que parece dado, e não motivo, não entra.
        assert_eq!(contribution_error(Some(403), "{\"erro\":1}", refused), refused);
        assert_eq!(contribution_error(Some(403), "", refused), refused);
        assert_eq!(server_reason(&"x".repeat(500)).chars().count(), 200);
    }

    #[test]
    fn every_failure_has_its_own_message() {
        let refused = "recusado";
        let missing = contribution_error(Some(404), "", refused);
        assert!(!missing.contains("falar com"), "{missing}");
        let all = [429, 409, 404, 500].map(|status| contribution_error(Some(status), "", refused));
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), 4);
        assert!(contribution_error(None, "", refused).contains("falar com"));
        assert!(contribution_error(Some(502), "", refused).contains("falar com"));
    }

    #[test]
    fn submit_sends_the_segment() {
        let body = submit_body(VIDEO, "user", 1.23456, 5.0, "selfpromo", 200.0);
        assert_eq!(body["videoID"], VIDEO);
        assert_eq!(
            body["segments"][0],
            json!({ "segment": [1.235, 5.0], "category": "selfpromo", "actionType": "skip" })
        );
        assert_eq!(body["videoDuration"], 200.0);
        assert!(body["userAgent"].as_str().unwrap().starts_with("KeyTune/"));
        assert!(submit_body(VIDEO, "user", 1.0, 5.0, "sponsor", 0.0).get("videoDuration").is_none());
        // A categoria desconhecida nem sai do computador.
        assert!(submit_segment(VIDEO, "user", 1.0, 5.0, "bogus", 0.0).is_err());
    }

    #[test]
    fn vote_uses_the_documented_type() {
        let up = vote_url("u 1", "abc", true);
        assert!(up.starts_with("https://sponsor.ajay.app/api/voteOnSponsorTime?UUID=u%201&userID=abc&type=1"), "{up}");
        assert!(vote_url("u1", "abc", false).ends_with("type=0"));
    }

    #[test]
    fn a_generated_user_id_is_long_enough_and_new_each_time() {
        let (first, second) = (generate_user_id(), generate_user_id());
        assert!(first.len() >= 30);
        assert!(first.chars().all(|letter| letter.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn times_are_spoken_like_the_clock() {
        assert_eq!(format_time(65.9), "1:05");
        assert_eq!(format_time(3723.0), "1:02:03");
        assert_eq!(format_time(-4.0), "0:00");
    }
}
