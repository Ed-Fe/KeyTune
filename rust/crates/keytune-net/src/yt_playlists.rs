//! Gerenciar as playlists da conta no YouTube Music: criar com privacidade,
//! excluir, tirar faixas e guardar vídeos em Assistir mais tarde.
//!
//! Tudo muda a conta de verdade e não tem volta pelo player.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::account::Account;
use crate::http::{Error, Result};
use crate::{music, youtubejs};

/// O identificador fixo de "Assistir mais tarde" na conta.
pub const WATCH_LATER: &str = "WL";

/// Quem pode ver a playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Privacy {
    Private,
    Unlisted,
    Public,
}

impl Privacy {
    /// Na ordem do diálogo: a primeira é a padrão, como no YouTube Music.
    pub const ALL: [Self; 3] = [Self::Private, Self::Unlisted, Self::Public];

    /// Como o YouTube Music chama.
    pub fn api(self) -> &'static str {
        match self {
            Self::Private => "PRIVATE",
            Self::Unlisted => "UNLISTED",
            Self::Public => "PUBLIC",
        }
    }

    /// O nome na lista de escolha.
    pub fn label(self) -> String {
        match self {
            Self::Private => tr("Privada"),
            Self::Unlisted => tr("Não listada"),
            Self::Public => tr("Pública"),
        }
    }

    /// Como a frase de confirmação a chama: "playlist ... (privada)".
    pub fn adjective(self) -> String {
        match self {
            Self::Private => tr("privada"),
            Self::Unlisted => tr("não listada"),
            Self::Public => tr("pública"),
        }
    }
}

/// O endereço de um vídeo, como o YouTube.js o pede.
fn watch_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

fn refused(text: &str) -> Error {
    Error::Refused(tr(text))
}

// -- Criar --------------------------------------------------------------------------

/// O corpo do pedido de criação, já com as faixas (sem repetir nenhuma).
pub fn create_body(title: &str, privacy: Privacy, video_ids: &[String]) -> Value {
    let mut seen = std::collections::HashSet::new();
    let ids: Vec<&String> = video_ids.iter().filter(|id| seen.insert(*id)).collect();
    let mut body = json!({ "title": title.trim(), "description": "", "privacyStatus": privacy.api() });
    if !ids.is_empty() {
        body["videoIds"] = json!(ids);
    }
    body
}

/// O id da playlist que o YouTube diz ter criado.
pub fn created_id(answer: &Value) -> Option<&str> {
    answer.get("playlistId").and_then(Value::as_str).filter(|id| !id.is_empty())
}

/// Cria uma playlist e devolve o id dela.
pub fn create_playlist(title: &str, privacy: Privacy, video_ids: &[String], account: &Account) -> Result<String> {
    if title.trim().is_empty() {
        return Err(refused("Informe um nome para a nova playlist."));
    }
    let answer = music::request("playlist/create", create_body(title, privacy, video_ids), &[], Some(account))?;
    created_id(&answer)
        .map(str::to_owned)
        .ok_or_else(|| refused("O YouTube Music não confirmou a criação da playlist. Tente novamente."))
}

// -- Excluir ------------------------------------------------------------------------

/// Se a conta criou a playlist, pelo que a página dela mostra. `None` quando a
/// resposta não deixa saber: o servidor decide.
pub fn is_owned(answer: &Value) -> Option<bool> {
    let header = answer.get("header")?.as_object()?;
    Some(header.contains_key("musicEditablePlaylistDetailHeaderRenderer"))
}

/// O texto de situação de uma edição ("STATUS_SUCCEEDED"), se a resposta traz.
fn status(answer: &Value) -> &str {
    answer.get("status").and_then(Value::as_str).unwrap_or_default()
}

/// O erro de uma exclusão que o servidor não confirmou. `None` se deu certo ou não disse nada.
pub fn delete_failure(answer: &Value) -> Option<String> {
    let status = status(answer);
    (!status.is_empty() && !status.to_uppercase().contains("SUCCEEDED"))
        .then(|| tr!("O YouTube Music não excluiu a playlist (status: {status}).", status = status))
}

/// Exclui uma playlist inteira da conta. Só quem criou pode; os mixes e rádios
/// (RD...) não têm exclusão.
pub fn delete_playlist(playlist_id: &str, account: &Account) -> Result<()> {
    let id = playlist_id.trim().trim_start_matches("VL");
    if id.is_empty() {
        return Err(refused("A playlist selecionada é inválida."));
    }
    if id.starts_with("RD") {
        return Err(refused("Mixes e rádios do YouTube Music não podem ser excluídos."));
    }
    // Uma consulta só para saber se a conta é a dona, em vez de deixar o servidor falhar às cegas.
    let page = music::request("browse", json!({ "browseId": format!("VL{id}") }), &[], Some(account))?;
    if is_owned(&page) == Some(false) {
        return Err(refused("Você só pode excluir playlists que você criou."));
    }
    let answer = music::request("playlist/delete", json!({ "playlistId": id }), &[], Some(account))?;
    match delete_failure(&answer) {
        Some(text) => Err(Error::Refused(text)),
        None => Ok(()),
    }
}

// -- Tirar faixas e Assistir mais tarde ----------------------------------------------

/// Os ids de vídeo sem repetir, na ordem em que vieram.
pub fn unique_ids(ids: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ids.iter().map(|id| id.trim()).filter(|id| !id.is_empty() && seen.insert(*id)).map(str::to_owned).collect()
}

/// Tira faixas de uma playlist da conta, pelo YouTube.js, e devolve quantas saíram.
/// Se nenhuma saiu, devolve o erro da primeira.
pub fn remove_tracks(playlist_id: &str, video_ids: &[String], account: &Account) -> std::result::Result<usize, String> {
    let ids = unique_ids(video_ids);
    if ids.is_empty() {
        return Err(tr("Nenhuma faixa válida do YouTube Music foi selecionada."));
    }
    let playlist_id = playlist_id.trim().trim_start_matches("VL");
    let (mut removed, mut first_error) = (0, None);
    for id in &ids {
        match change_playlist("playlist_remove_video", playlist_id, id, account) {
            Ok(()) => removed += 1,
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match (removed, first_error) {
        (0, Some(error)) => Err(error),
        _ => Ok(removed),
    }
}

/// Guarda um vídeo em uma playlist da conta (Assistir mais tarde é [`WATCH_LATER`]).
pub fn add_video(playlist_id: &str, video_id: &str, account: &Account) -> std::result::Result<(), String> {
    change_playlist("playlist_add_video", playlist_id, video_id, account)
}

/// Tira um vídeo de uma playlist da conta.
pub fn remove_video(playlist_id: &str, video_id: &str, account: &Account) -> std::result::Result<(), String> {
    change_playlist("playlist_remove_video", playlist_id, video_id, account)
}

fn change_playlist(
    action: &str,
    playlist_id: &str,
    video_id: &str,
    account: &Account,
) -> std::result::Result<(), String> {
    let fields = json!({ "media_url": watch_url(video_id), "playlist_id": playlist_id });
    let answer = youtubejs::action(action, fields, Some(account))?;
    accepted(&answer).then_some(()).ok_or_else(|| "YouTube.js".to_owned())
}

/// Se a resposta do YouTube.js diz que a edição valeu.
fn accepted(answer: &Value) -> bool {
    answer.get("ok").and_then(Value::as_bool).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_defaults_to_private_and_names_match_the_api() {
        assert_eq!(Privacy::ALL[0], Privacy::Private);
        assert_eq!(Privacy::ALL.map(Privacy::api), ["PRIVATE", "UNLISTED", "PUBLIC"]);
        assert_eq!(Privacy::Unlisted.label(), "Não listada");
        assert_eq!(Privacy::Public.adjective(), "pública");
    }

    #[test]
    fn the_create_body_carries_the_privacy_and_the_unique_tracks() {
        let ids = ["a".to_owned(), "b".to_owned(), "a".to_owned()];
        let body = create_body("  Minha lista ", Privacy::Unlisted, &ids);
        assert_eq!(body["title"], "Minha lista");
        assert_eq!(body["privacyStatus"], "UNLISTED");
        assert_eq!(body["videoIds"], json!(["a", "b"]));
        assert!(create_body("Vazia", Privacy::Private, &[]).get("videoIds").is_none());
    }

    #[test]
    fn a_created_playlist_needs_an_id() {
        assert_eq!(created_id(&json!({ "playlistId": "PLabc" })), Some("PLabc"));
        assert_eq!(created_id(&json!({ "playlistId": "" })), None);
        assert_eq!(created_id(&json!({ "status": "STATUS_FAILED" })), None);
    }

    #[test]
    fn ownership_comes_from_the_editable_header() {
        let mine = json!({ "header": { "musicEditablePlaylistDetailHeaderRenderer": {} } });
        let theirs = json!({ "header": { "musicDetailHeaderRenderer": {} } });
        assert_eq!(is_owned(&mine), Some(true));
        assert_eq!(is_owned(&theirs), Some(false));
        // Uma resposta de outro formato não prova nada: quem decide é o servidor.
        assert_eq!(is_owned(&json!({ "contents": {} })), None);
    }

    #[test]
    fn a_delete_is_only_a_failure_when_the_server_says_so() {
        assert_eq!(delete_failure(&json!({ "status": "STATUS_SUCCEEDED" })), None);
        assert_eq!(delete_failure(&json!({})), None);
        let failure = delete_failure(&json!({ "status": "STATUS_FAILED" })).unwrap();
        assert!(failure.contains("STATUS_FAILED"), "{failure}");
    }

    #[test]
    fn ids_are_cleaned_and_kept_in_order() {
        let ids = [" a ".to_owned(), "".to_owned(), "b".to_owned(), "a".to_owned()];
        assert_eq!(unique_ids(&ids), ["a", "b"]);
    }

    #[test]
    fn the_youtubejs_request_and_answer_are_read_as_the_script_gives_them() {
        assert_eq!(watch_url("dQw4w9WgXcQ"), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert!(accepted(&json!({ "ok": true })));
        assert!(!accepted(&json!({ "ok": false })));
        assert!(!accepted(&json!({})));
    }
}
