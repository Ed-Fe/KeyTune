//! Notificações da conta do YouTube: a caixa, marcar como lida e ocultar.
//!
//! O YouTube.js lê a caixa com os cookies da conta. O YouTube não avisa o KeyTune
//! quando chega uma notificação: quem quer ser avisado consulta a caixa de tempos
//! em tempos e compara com o que já viu (`unseen`). O que já foi avisado fica em
//! `youtube_notifications.json`, o mesmo arquivo da versão em Python.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use keytune_core::i18n::tr;
use keytune_core::storage;
use keytune_core::tr;
use serde_json::{Map, Value, json};

use crate::Page;
use crate::account::Account;
use crate::yt_live::{Locale, call, text};

/// Quantas notificações a consulta periódica olha: as novas chegam no topo da caixa.
pub const CHECK_COUNT: usize = 20;
pub const FILE_NAME: &str = "youtube_notifications.json";
/// Quantos ids por conta o arquivo guarda.
pub const MAX_SEEN: usize = 500;
/// Quantas contas o arquivo guarda; a que ficou mais tempo sem uso sai.
pub const MAX_ACCOUNTS: usize = 5;

/// Uma notificação na lista: Enter toca o vídeo de que ela fala.
#[derive(Debug, Clone, PartialEq)]
pub struct Notification {
    pub id: String,
    pub title: String,
    pub published: String,
    pub read: bool,
    pub video_id: String,
    /// O comentário de que a notificação fala, quando ela é de um comentário ou de uma resposta.
    pub comment_id: String,
}

impl Notification {
    /// A notificação de um comentário também abre a conversa.
    pub fn can_browse(&self) -> bool {
        !self.video_id.is_empty() && !self.comment_id.is_empty()
    }

    pub fn can_open(&self) -> bool {
        !self.video_id.is_empty()
    }

    pub fn url(&self) -> String {
        if self.video_id.is_empty() {
            String::new()
        } else {
            format!("https://www.youtube.com/watch?v={}", self.video_id)
        }
    }

    /// "há 1 hora · não lida".
    pub fn detail(&self) -> String {
        let mut parts = Vec::new();
        if !self.published.is_empty() {
            parts.push(self.published.clone());
        }
        if !self.read {
            parts.push(tr("não lida"));
        }
        parts.join(" · ")
    }

    pub fn label(&self) -> String {
        let detail = self.detail();
        if detail.is_empty() { self.title.clone() } else { format!("{} — {detail}", self.title) }
    }

    /// A mesma notificação, já lida.
    pub fn as_read(&self) -> Self {
        Self { read: true, ..self.clone() }
    }
}

/// Uma notificação da resposta; `None` sem identificação ou sem texto.
pub fn notification_from_entry(entry: &Value) -> Option<Notification> {
    if !entry.is_object() {
        return None;
    }
    let id = text(entry, "id");
    let title = text(entry, "title").split_whitespace().collect::<Vec<_>>().join(" ");
    if id.is_empty() || title.is_empty() {
        return None;
    }
    Some(Notification {
        id,
        title,
        published: text(entry, "published"),
        read: match entry.get("read") {
            Some(Value::Bool(read)) => *read,
            Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0),
            Some(Value::String(text)) => !text.is_empty(),
            _ => false,
        },
        video_id: text(entry, "video_id"),
        comment_id: text(entry, "comment_id"),
    })
}

/// As notificações da conta, da mais recente para a mais antiga.
pub fn page(start: usize, count: usize, account: &Account, locale: &Locale) -> Result<Page<Notification>, String> {
    let response = call("notifications", json!({"start": start, "count": count}), Some(account), locale)?;
    let items = response
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(notification_from_entry)
        .collect();
    let has_more = response.get("has_more").and_then(Value::as_bool).unwrap_or(false);
    Ok(Page { items, has_more, next: None })
}

fn act(notification: &Notification, operation: &str, account: &Account, locale: &Locale) -> Result<(), String> {
    call(
        "notification_action",
        json!({"notification_id": notification.id, "operation": operation}),
        Some(account),
        locale,
    )
    .map(|_| ())
}

pub fn mark_read(notification: &Notification, account: &Account, locale: &Locale) -> Result<(), String> {
    act(notification, "read", account, locale)
}

/// Tira a notificação da caixa da conta; o YouTube não a mostra mais.
pub fn hide(notification: &Notification, account: &Account, locale: &Locale) -> Result<(), String> {
    act(notification, "hide", account, locale)
}

/// As notificações não lidas de `notifications` que ainda não estão em `seen`.
pub fn unseen<'a>(notifications: &'a [Notification], seen: &HashSet<String>) -> Vec<&'a Notification> {
    notifications.iter().filter(|notification| !notification.read && !seen.contains(&notification.id)).collect()
}

/// O aviso falado quando chegam notificações; vazio sem nenhuma.
pub fn new_message(new: &[&Notification]) -> String {
    match new {
        [] => String::new(),
        [only] => tr!("Nova notificação do YouTube: {title}", title = only.title),
        [first, ..] => tr!(
            "{count} novas notificações do YouTube. A mais recente: {title}",
            count = new.len(),
            title = first.title
        ),
    }
}

// ---- O que já foi avisado --------------------------------------------------

/// Os cookies que identificam a conta e não mudam enquanto ela está conectada; os outros
/// (SIDCC, PSIDTS...) são renovados o tempo todo.
const STABLE_ACCOUNT_COOKIES: [&str; 3] = ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"];

/// Um nome estável para a conta dos cookies, sem guardar o cookie. Igual ao da versão em Python.
pub fn account_scope(cookie_header: &str, account_index: u32) -> String {
    let cookie_header = cookie_header.trim();
    if cookie_header.is_empty() {
        return String::new();
    }
    let mut cookies: HashMap<&str, &str> = HashMap::new();
    for part in cookie_header.split(';').filter(|part| part.contains('=')) {
        if let Some((name, value)) = part.trim().split_once('=') {
            cookies.insert(name, value);
        }
    }
    // Os cookies renovados não mudam o nome: a conta segue a mesma.
    let identity = STABLE_ACCOUNT_COOKIES
        .iter()
        .find_map(|name| cookies.get(name).copied().filter(|value| !value.is_empty()))
        .unwrap_or(cookie_header);
    sha256_hex(format!("{account_index}|{identity}").as_bytes())[..16].to_owned()
}

/// O nome da conta conectada; vazio sem conta.
pub fn scope_of(account: Option<&Account>) -> String {
    account.map(|account| account_scope(account.cookie_header(), account.index())).unwrap_or_default()
}

/// Os ids já avisados, separados por conta: trocar de conta não mistura nem reavisa as do outro.
#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    /// Por conta, da que ficou mais tempo sem uso para a mais recente.
    seen: Mutex<Vec<(String, Vec<String>)>>,
}

impl Store {
    /// O arquivo da pasta de dados do KeyTune.
    pub fn open_default() -> Self {
        Self::open(&keytune_core::paths::storage_dir().join(FILE_NAME))
    }

    /// Lê o arquivo; um arquivo que falta ou está estragado recomeça do zero.
    pub fn open(path: &Path) -> Self {
        Self { path: path.to_owned(), seen: Mutex::new(load(path)) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(String, Vec<String>)>> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Se a conta já teve alguma consulta anotada. Sem isso, a primeira consulta só toma nota.
    pub fn has_baseline(&self, scope: &str) -> bool {
        self.lock().iter().any(|(known, _)| known == scope)
    }

    pub fn seen_ids(&self, scope: &str) -> HashSet<String> {
        self.lock()
            .iter()
            .find(|(known, _)| known == scope)
            .map(|(_, ids)| ids.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Toma nota de `ids` como já avisadas para a conta `scope`.
    pub fn remember(&self, scope: &str, ids: &[String]) {
        let mut seen = self.lock();
        let position = seen.iter().position(|(known, _)| known == scope);
        let current: Vec<String> = position.map(|at| seen[at].1.clone()).unwrap_or_default();
        let known: HashSet<&String> = current.iter().collect();
        let new_ids: Vec<String> = ids.iter().filter(|id| !known.contains(id)).cloned().collect();
        if new_ids.is_empty() && position.is_some() {
            return;
        }
        // A conta em uso vai para o fim; passando do limite, a mais antiga sai.
        if let Some(at) = position {
            seen.remove(at);
        }
        let mut all = current;
        all.extend(new_ids);
        let extra = all.len().saturating_sub(MAX_SEEN);
        all.drain(..extra);
        seen.push((scope.to_owned(), all));
        while seen.len() > MAX_ACCOUNTS {
            seen.remove(0);
        }
        let mut accounts = Map::new();
        for (scope, ids) in seen.iter() {
            accounts.insert(scope.clone(), json!(ids));
        }
        // Se não grava, o que já foi avisado volta a ser avisado na próxima execução; não vale falhar por isso.
        let _ = storage::write_json(&self.path, &json!({ "accounts": accounts }));
    }
}

fn load(path: &Path) -> Vec<(String, Vec<String>)> {
    let Some(payload) = storage::read_json(path) else { return Vec::new() };
    let Some(payload) = payload.as_object() else { return Vec::new() };
    let legacy;
    let accounts = match payload.get("accounts").and_then(Value::as_object) {
        Some(accounts) => accounts,
        None => match payload.get("seen") {
            // O formato de antes de haver contas: valeu para a conta única do escopo vazio.
            Some(Value::Array(seen)) => {
                legacy = Map::from_iter([(String::new(), Value::Array(seen.clone()))]);
                &legacy
            }
            _ => return Vec::new(),
        },
    };
    accounts
        .iter()
        .filter_map(|(scope, ids)| {
            let ids = ids.as_array()?;
            let ids = ids
                .iter()
                .map(|id| match id {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .filter(|id| !id.trim().is_empty())
                .collect();
            Some((scope.clone(), ids))
        })
        .collect()
}

// ---- SHA-256 ---------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

/// O SHA-256 de `data`, em hexadecimal minúsculo. É só para dar nome à conta, sem uma dependência a mais.
fn sha256_hex(data: &[u8]) -> String {
    let mut state: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut words = [0u32; 64];
        for (at, bytes) in block.chunks_exact(4).enumerate() {
            words[at] = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        for at in 16..64 {
            let (a, b) = (words[at - 15], words[at - 2]);
            let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            words[at] = words[at - 16].wrapping_add(s0).wrapping_add(words[at - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for at in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let first = h.wrapping_add(s1).wrapping_add(choice).wrapping_add(K[at]).wrapping_add(words[at]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let second = s0.wrapping_add(majority);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(first), c, b, a, first.wrapping_add(second));
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(index: usize, extra: &[(&str, Value)]) -> Notification {
        let mut entry = json!({
            "id": format!("n{index}"),
            "title": format!("Canal enviou o vídeo {index}"),
            "published": "há 1 hora",
            "video_id": "dQw4w9WgXcQ",
        });
        for (key, value) in extra {
            entry[*key] = value.clone();
        }
        notification_from_entry(&entry).unwrap()
    }

    #[test]
    fn sha256_matches_the_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Passa de um bloco de 64 bytes.
        assert_eq!(sha256_hex(&[b'a'; 1000]), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    #[test]
    fn the_row_says_when_it_arrived_and_that_it_is_unread() {
        let unread = notification(1, &[]);
        assert_eq!(unread.label(), "Canal enviou o vídeo 1 — há 1 hora · não lida");
        assert_eq!(unread.url(), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert!(unread.can_open());
        assert_eq!(unread.as_read().label(), "Canal enviou o vídeo 1 — há 1 hora");
    }

    #[test]
    fn a_read_notification_without_video_only_shows_its_text() {
        let note = notification(1, &[("read", json!(true)), ("video_id", json!("")), ("published", json!(""))]);
        assert_eq!(note.label(), "Canal enviou o vídeo 1");
        assert_eq!(note.url(), "");
        assert!(!note.can_open());
    }

    #[test]
    fn a_comment_notification_leads_to_the_conversation() {
        assert!(notification(1, &[("comment_id", json!("c1.r1"))]).can_browse());
        assert!(!notification(2, &[]).can_browse());
    }

    #[test]
    fn entries_without_id_or_text_are_dropped() {
        assert_eq!(notification_from_entry(&json!({"id": "n1", "title": " "})), None);
        assert_eq!(notification_from_entry(&json!({"title": "Sem id"})), None);
        assert_eq!(notification_from_entry(&json!("texto")), None);
    }

    #[test]
    fn only_unread_ones_not_seen_before_are_new() {
        let items = [notification(1, &[]), notification(2, &[("read", json!(true))]), notification(3, &[])];
        let seen: HashSet<String> = ["n3".to_owned()].into();
        let new = unseen(&items, &seen);
        assert_eq!(new.iter().map(|note| note.id.as_str()).collect::<Vec<_>>(), ["n1"]);
    }

    #[test]
    fn the_spoken_message_counts_them() {
        let (one, two) = (notification(1, &[]), notification(2, &[]));
        assert_eq!(new_message(&[]), "");
        assert_eq!(new_message(&[&one]), "Nova notificação do YouTube: Canal enviou o vídeo 1");
        assert_eq!(
            new_message(&[&one, &two]),
            "2 novas notificações do YouTube. A mais recente: Canal enviou o vídeo 1"
        );
    }

    #[test]
    fn each_account_keeps_its_own_seen_notifications() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notifications.json");
        let (first, second) = (account_scope("SID=a", 0), account_scope("SID=b", 0));
        Store::open(&path).remember(&first, &["n1".to_owned()]);

        let reopened = Store::open(&path);
        assert_ne!(first, second);
        assert_eq!(reopened.seen_ids(&first), ["n1".to_owned()].into());
        assert!(reopened.has_baseline(&first));
        assert!(!reopened.has_baseline(&second));
        assert!(reopened.seen_ids(&second).is_empty());
    }

    #[test]
    fn renewed_cookies_keep_the_same_account() {
        let before = account_scope("SAPISID=conta; SIDCC=ontem", 0);
        let after = account_scope("SIDCC=hoje; SAPISID=conta", 0);
        assert_eq!(before, after);
        assert_ne!(before, account_scope("SAPISID=outra; SIDCC=hoje", 0));
        assert_ne!(before, account_scope("SAPISID=conta; SIDCC=hoje", 1));
    }

    #[test]
    fn the_scope_is_the_one_the_python_version_writes() {
        // hashlib.sha256(b"0|conta").hexdigest()[:16]
        assert_eq!(account_scope("SAPISID=conta; SIDCC=ontem", 0), "8cc238ce2edfa103");
        assert_eq!(account_scope("SID=secret", 1), sha256_hex(b"1|SID=secret")[..16]);
    }

    #[test]
    fn the_file_keeps_only_the_latest_accounts() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("notifications.json"));
        for index in 0..7 {
            store.remember(&format!("conta{index}"), &["n1".to_owned()]);
        }
        store.remember("conta2", &["n2".to_owned()]);

        assert!(!store.has_baseline("conta0"));
        assert!(!store.has_baseline("conta1"));
        assert_eq!(store.seen_ids("conta2"), ["n1".to_owned(), "n2".to_owned()].into());
        assert!(store.has_baseline("conta6"));
    }

    #[test]
    fn the_account_name_does_not_hold_the_cookie() {
        assert!(!account_scope("SID=secret", 1).contains("SID=secret"));
        assert_eq!(account_scope("", 0), "");
        assert_eq!(scope_of(None), "");
    }

    #[test]
    fn the_file_from_before_accounts_still_loads() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notifications.json");
        std::fs::write(&path, r#"{"seen": ["n1"]}"#).unwrap();
        assert_eq!(Store::open(&path).seen_ids(""), ["n1".to_owned()].into());
    }

    #[test]
    fn what_was_seen_survives_a_restart_and_keeps_the_python_layout() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notifications.json");
        let store = Store::open(&path);
        assert!(!store.has_baseline(""));
        store.remember("", &["n1".to_owned(), "n2".to_owned()]);
        let reopened = Store::open(&path);
        assert!(reopened.has_baseline(""));
        assert_eq!(reopened.seen_ids(""), ["n1".to_owned(), "n2".to_owned()].into());
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written, json!({"accounts": {"": ["n1", "n2"]}}));
    }

    #[test]
    fn an_empty_inbox_still_counts_as_a_baseline() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("notifications.json"));
        store.remember("", &[]);
        assert!(store.has_baseline(""));
    }

    #[test]
    fn a_broken_file_starts_over() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notifications.json");
        std::fs::write(&path, "{quebrado").unwrap();
        let store = Store::open(&path);
        assert!(!store.has_baseline(""));
        assert!(store.seen_ids("").is_empty());
    }

    #[test]
    fn only_the_latest_ids_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("notifications.json"));
        let ids: Vec<String> = (0..MAX_SEEN + 3).map(|index| format!("n{index}")).collect();
        store.remember("", &ids);
        let seen = store.seen_ids("");
        assert_eq!(seen.len(), MAX_SEEN);
        assert!(!seen.contains("n0") && seen.contains("n502"));
    }
}
