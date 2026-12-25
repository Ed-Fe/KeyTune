//! O chat de uma transmissão ao vivo do YouTube: ler o que chega e enviar mensagens.
//!
//! O YouTube.js devolve, a cada pedido, só as mensagens que chegaram desde o
//! anterior. Sem a conta dá para ler; enviar precisa dela.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::account::Account;
use crate::yt_live::{Locale, call, text as field};

/// De quanto em quanto tempo se pedem as mensagens novas, no mínimo; o YouTube pode
/// pedir mais espera (até o teto abaixo) e isso é respeitado.
pub const POLL_SECONDS: f64 = 4.0;
pub const MAX_POLL_SECONDS: f64 = 15.0;
/// Quantas mensagens a lista guarda; as mais antigas saem.
pub const MAX_MESSAGES: usize = 500;
/// Num chat movimentado, quantas das mensagens novas são faladas a cada vez.
pub const SPOKEN_MESSAGES: usize = 3;

/// Uma mensagem do chat na lista: Enter lê o texto inteiro.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessage {
    pub id: String,
    pub author: String,
    pub text: String,
    /// O valor de uma mensagem paga (Super Chat), como o YouTube o escreve.
    pub amount: String,
}

impl ChatMessage {
    /// A linha da lista: quem escreveu e o quê, numa linha só.
    pub fn label(&self) -> String {
        let text = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let text = if self.amount.is_empty() { text } else { format!("{} {text}", self.amount).trim().to_owned() };
        format!("{}: {text}", self.author)
    }

    /// A mensagem inteira, para a caixa de leitura.
    pub fn reading_text(&self) -> String {
        let mut lines: Vec<&str> = Vec::new();
        if !self.text.is_empty() {
            lines.push(&self.text);
        }
        if !self.amount.is_empty() {
            lines.push(&self.amount);
        }
        lines.extend(["", &self.author]);
        lines.join("\n")
    }
}

/// O que um pedido ao chat trouxe: as mensagens novas, se dá para enviar e se acabou.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatUpdate {
    pub messages: Vec<ChatMessage>,
    pub can_send: bool,
    pub ended: bool,
    /// Como a conta aparece no chat; vazio sem conta ou quando o YouTube não diz.
    pub viewer: String,
    /// O motivo que o YouTube dá para a conta não poder escrever (chat só de inscritos, por exemplo).
    pub restriction: String,
    /// Quanto esperar até o próximo pedido.
    pub poll_seconds: f64,
}

impl Default for ChatUpdate {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            can_send: false,
            ended: false,
            viewer: String::new(),
            restriction: String::new(),
            poll_seconds: POLL_SECONDS,
        }
    }
}

/// O som de uma ou mais mensagens que chegaram.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatSound {
    Message,
    Paid,
    Mention,
}

/// Quanto esperar até o próximo pedido: o que o YouTube pediu, entre o mínimo e o teto.
pub fn poll_seconds_for(timeout_ms: &Value) -> f64 {
    let requested = match timeout_ms {
        Value::Number(number) => number.as_f64().unwrap_or(0.0),
        Value::String(text) => text.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    } / 1000.0;
    requested.max(POLL_SECONDS).min(MAX_POLL_SECONDS)
}

/// Uma mensagem da resposta; `None` sem identificação ou sem conteúdo.
pub fn message_from_entry(entry: &Value) -> Option<ChatMessage> {
    if !entry.is_object() {
        return None;
    }
    let (id, text, amount) = (field(entry, "id"), field(entry, "text"), field(entry, "amount"));
    if id.is_empty() || (text.is_empty() && amount.is_empty()) {
        return None;
    }
    let author = field(entry, "author");
    let author = if author.is_empty() { tr("Autor desconhecido") } else { author };
    Some(ChatMessage { id, author, text, amount })
}

/// A resposta do pedido de mensagens do chat.
pub fn update_from_response(response: &Value) -> ChatUpdate {
    let entries = response.get("entries").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let can_send = response.get("can_send").and_then(Value::as_bool).unwrap_or(false);
    ChatUpdate {
        messages: entries.iter().filter_map(message_from_entry).collect(),
        can_send,
        ended: response.get("ended").and_then(Value::as_bool).unwrap_or(false),
        viewer: field(response, "viewer"),
        restriction: if can_send { String::new() } else { field(response, "restriction") },
        poll_seconds: poll_seconds_for(response.get("timeout_ms").unwrap_or(&Value::Null)),
    }
}

/// As mensagens que chegaram no chat de `media_url`; `restart` recomeça das mais recentes.
/// Sem conta o chat só pode ser lido.
pub fn update(
    media_url: &str,
    restart: bool,
    account: Option<&Account>,
    locale: &Locale,
) -> Result<ChatUpdate, String> {
    let response = call("live_chat", json!({"media_url": media_url, "restart": restart}), account, locale)?;
    Ok(update_from_response(&response))
}

/// O texto como vai para o chat: espaços juntos, sem as pontas.
pub fn clean_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Envia uma mensagem ao chat com a conta.
pub fn send(media_url: &str, text: &str, account: Option<&Account>, locale: &Locale) -> Result<(), String> {
    let text = clean_text(text);
    if text.is_empty() {
        return Err(tr("A mensagem está vazia."));
    }
    let Some(account) = account else {
        return Err(tr("Conecte a conta do YouTube para fazer isto."));
    };
    call("live_chat_send", json!({"media_url": media_url, "text": text}), Some(account), locale).map(|_| ())
}

/// O título da lista do chat.
pub fn view_title(media_title: &str) -> String {
    let media_title = media_title.trim();
    if media_title.is_empty() { tr("Chat ao vivo") } else { tr!("Chat ao vivo de {title}", title = media_title) }
}

/// Se `message`, escrita por outra pessoa, cita o nome de `viewer`.
pub fn mentions_viewer(message: &ChatMessage, viewer: &str) -> bool {
    let name = viewer.trim().trim_start_matches('@').to_lowercase();
    if name.is_empty() || message.author.trim().trim_start_matches('@').to_lowercase() == name {
        return false;
    }
    message.text.to_lowercase().contains(&name)
}

/// O som das mensagens que chegaram: o da mais importante entre elas.
pub fn messages_sound(messages: &[ChatMessage], viewer: &str) -> ChatSound {
    if messages.iter().any(|message| mentions_viewer(message, viewer)) {
        ChatSound::Mention
    } else if messages.iter().any(|message| !message.amount.is_empty()) {
        ChatSound::Paid
    } else {
        ChatSound::Message
    }
}

/// O que falar das mensagens que chegaram: as últimas, cada uma com quem escreveu.
pub fn spoken_messages(messages: &[ChatMessage]) -> Vec<String> {
    let from = messages.len().saturating_sub(SPOKEN_MESSAGES);
    messages[from..].iter().map(ChatMessage::label).collect()
}

/// Junta as mensagens novas às que já estão na lista, sem repetir nenhuma, e guarda só as `max` mais recentes.
pub fn merged(shown: &[ChatMessage], arrived: &[ChatMessage], max: usize) -> (Vec<ChatMessage>, Vec<ChatMessage>) {
    let mut all: Vec<ChatMessage> = shown.to_vec();
    let mut new = Vec::new();
    for message in arrived {
        if !all.iter().any(|known| known.id == message.id) {
            all.push(message.clone());
            new.push(message.clone());
        }
    }
    let drop = all.len().saturating_sub(max);
    all.drain(..drop);
    (all, new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(index: usize, extra: &[(&str, &str)]) -> ChatMessage {
        let mut entry = json!({"id": format!("m{index}"), "author": format!("@pessoa{index}"), "text": format!("Mensagem {index}")});
        for (key, value) in extra {
            entry[*key] = json!(value);
        }
        message_from_entry(&entry).unwrap()
    }

    #[test]
    fn the_wait_follows_what_the_youtube_asks_within_limits() {
        assert_eq!(poll_seconds_for(&json!(0)), POLL_SECONDS);
        assert_eq!(poll_seconds_for(&json!(1000)), POLL_SECONDS);
        assert_eq!(poll_seconds_for(&json!(8000)), 8.0);
        assert_eq!(poll_seconds_for(&json!(120_000)), MAX_POLL_SECONDS);
        assert_eq!(poll_seconds_for(&json!("lixo")), POLL_SECONDS);
        assert_eq!(poll_seconds_for(&Value::Null), POLL_SECONDS);
    }

    #[test]
    fn the_row_says_who_wrote_and_what() {
        assert_eq!(message(1, &[("text", "Oi\n gente")]).label(), "@pessoa1: Oi gente");
        assert_eq!(message(2, &[("amount", "R$ 10,00")]).label(), "@pessoa2: R$ 10,00 Mensagem 2");
        assert_eq!(message(1, &[]).reading_text(), "Mensagem 1\n\n@pessoa1");
        assert_eq!(message(2, &[("amount", "R$ 10,00")]).reading_text(), "Mensagem 2\nR$ 10,00\n\n@pessoa2");
    }

    #[test]
    fn entries_without_id_or_content_are_dropped() {
        assert_eq!(message_from_entry(&json!({"id": "m1", "text": " "})), None);
        assert_eq!(message_from_entry(&json!({"text": "sem id"})), None);
        assert_eq!(message_from_entry(&json!("texto")), None);
        assert!(message_from_entry(&json!({"id": "m1", "amount": "R$ 5,00"})).is_some());
        assert_eq!(message_from_entry(&json!({"id": "m1", "text": "oi"})).unwrap().author, "Autor desconhecido");
    }

    #[test]
    fn without_the_account_the_chat_is_read_only() {
        let response = json!({"entries": [{"id": "m1", "author": "@a", "text": "Oi"}, {"id": ""}], "can_send": false, "ended": false});
        let update = update_from_response(&response);
        assert_eq!(update.messages.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m1"]);
        assert!(!update.can_send);
        assert_eq!(update.poll_seconds, POLL_SECONDS);
    }

    #[test]
    fn a_restricted_chat_says_why_the_account_cannot_write() {
        let response =
            json!({"entries": [], "can_send": false, "viewer": "@eu", "restriction": "Modo exclusivo para inscritos"});
        let update = update_from_response(&response);
        assert_eq!(update.viewer, "@eu");
        assert_eq!(update.restriction, "Modo exclusivo para inscritos");
        let allowed = update_from_response(&json!({"can_send": true, "restriction": "ignorada", "timeout_ms": 9000}));
        assert!(allowed.can_send);
        assert_eq!(allowed.restriction, "");
        assert_eq!(allowed.poll_seconds, 9.0);
    }

    #[test]
    fn the_end_of_the_broadcast_is_in_the_update() {
        assert!(update_from_response(&json!({"ended": true})).ended);
        assert!(!update_from_response(&json!({})).ended);
    }

    #[test]
    fn sending_needs_the_account_and_some_text() {
        let locale = Locale::default();
        assert_eq!(
            send("https://www.youtube.com/watch?v=x", "   ", None, &locale),
            Err("A mensagem está vazia.".to_owned())
        );
        assert_eq!(
            send("https://www.youtube.com/watch?v=x", "oi", None, &locale),
            Err("Conecte a conta do YouTube para fazer isto.".to_owned())
        );
        assert_eq!(clean_text("  boa   noite "), "boa noite");
    }

    #[test]
    fn the_sound_is_the_one_of_the_most_important_message() {
        let plain = message(1, &[]);
        let paid = message(2, &[("amount", "R$ 10,00")]);
        let mention = message(3, &[("text", "oi @EU, tudo bem?")]);
        let own = message_from_entry(&json!({"id": "m4", "author": "@eu", "text": "eu sou @eu"})).unwrap();
        assert_eq!(messages_sound(std::slice::from_ref(&plain), "@eu"), ChatSound::Message);
        assert_eq!(messages_sound(&[plain.clone(), paid.clone()], "@eu"), ChatSound::Paid);
        assert_eq!(messages_sound(&[paid, mention.clone()], "@eu"), ChatSound::Mention);
        assert_eq!(messages_sound(&[mention], ""), ChatSound::Message);
        assert_eq!(messages_sound(&[own], "@eu"), ChatSound::Message);
    }

    #[test]
    fn only_the_latest_messages_are_spoken() {
        let messages: Vec<ChatMessage> = (1..=6).map(|index| message(index, &[])).collect();
        assert_eq!(
            spoken_messages(&messages),
            ["@pessoa4: Mensagem 4", "@pessoa5: Mensagem 5", "@pessoa6: Mensagem 6"]
        );
        assert!(spoken_messages(&[]).is_empty());
    }

    #[test]
    fn merging_keeps_the_latest_messages_without_repeating() {
        let first: Vec<ChatMessage> = (1..=2).map(|index| message(index, &[])).collect();
        let arrived: Vec<ChatMessage> = (2..=5).map(|index| message(index, &[])).collect();
        let (all, new) = merged(&first, &arrived, 3);
        assert_eq!(all.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m3", "m4", "m5"]);
        assert_eq!(new.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m3", "m4", "m5"]);
        let (same, none) = merged(&all, &arrived[2..], 500);
        assert_eq!(same.len(), 3);
        assert!(none.is_empty());
    }

    #[test]
    fn the_title_names_the_broadcast() {
        assert_eq!(view_title("Jornal"), "Chat ao vivo de Jornal");
        assert_eq!(view_title("  "), "Chat ao vivo");
    }
}
