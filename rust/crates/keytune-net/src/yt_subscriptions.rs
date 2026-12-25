//! Inscrições da conta do YouTube: os vídeos novos, os canais, inscrever-se e o sino.
//!
//! Só o YouTube.js faz isso, com os cookies que a conta do YouTube já salvou.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::Page;
use crate::account::Account;
use crate::yt_live::{Locale, call, text};

/// Um item das listas de inscrições.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Video(VideoEntry),
    Channel(ChannelEntry),
}

/// Um vídeo novo de um canal em que a conta está inscrita.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoEntry {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub channel_id: String,
    /// "ao vivo · 14:15 · 652 mil visualizações · há 2 dias".
    pub detail: String,
    /// Uma transmissão que está no ar agora: tem chat ao vivo.
    pub live: bool,
    pub duration_seconds: u64,
    /// Onde a conta parou o vídeo, em segundos; 0 quando não há o que retomar.
    pub resume_seconds: u64,
}

/// Um canal em que a conta está inscrita.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelEntry {
    pub channel_id: String,
    pub title: String,
    /// "433 mil inscritos".
    pub detail: String,
}

impl VideoEntry {
    pub fn url(&self) -> String {
        if self.id.starts_with("http") {
            self.id.clone()
        } else {
            format!("https://www.youtube.com/watch?v={}", self.id)
        }
    }

    /// "Vídeo novo — YouTube · vídeo · Canal · 14:15 · 652 mil visualizações · há 2 dias".
    pub fn label(&self) -> String {
        let mut details = vec!["YouTube".to_owned(), tr("vídeo")];
        details.extend([self.channel.clone(), self.detail.clone()].into_iter().filter(|part| !part.is_empty()));
        format!("{} — {}", self.title, details.join(" · "))
    }
}

impl ChannelEntry {
    /// "Canal — YouTube · canal · 433 mil inscritos".
    pub fn label(&self) -> String {
        let mut details = vec!["YouTube".to_owned(), tr("canal")];
        if !self.detail.is_empty() {
            details.push(self.detail.clone());
        }
        format!("{} — {}", self.title, details.join(" · "))
    }
}

/// Um número inteiro com pontos de milhar e o complemento, como "1.234 visualizações".
fn count_text(value: Option<&Value>, suffix: &str) -> String {
    let number = match value {
        Some(Value::Number(number)) => number.as_i64().or_else(|| number.as_f64().map(|float| float as i64)),
        Some(Value::String(text)) => text.trim().parse::<i64>().ok(),
        _ => None,
    };
    let Some(number) = number.filter(|number| *number > 0) else { return String::new() };
    let digits = number.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    format!("{grouped}{suffix}")
}

fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

fn duration_seconds(entry: &Value) -> u64 {
    let from_number = match entry.get("duration") {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0) as i64,
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0) as i64,
        _ => 0,
    };
    if from_number > 0 {
        return from_number as u64;
    }
    let shown = text(entry, "duration_text");
    let parts: Vec<&str> = shown.split(':').collect();
    if !(2..=3).contains(&parts.len())
        || !parts.iter().all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    {
        return 0;
    }
    parts.iter().fold(0, |total, part| total * 60 + part.parse::<u64>().unwrap_or(0))
}

fn resume_seconds(entry: &Value, duration: u64) -> u64 {
    let percent = match entry.get("watched_percent") {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    };
    if !(percent > 0.0 && percent < 100.0) || text(entry, "live_status") == "is_live" {
        return 0;
    }
    (duration as f64 * percent / 100.0) as u64
}

/// Um item da resposta como vídeo ou canal; `None` sem título ou sem identificação.
pub fn entry_from_json(entry: &Value) -> Option<Entry> {
    if !entry.is_object() {
        return None;
    }
    let (id, url, title) = (text(entry, "id"), text(entry, "url"), text(entry, "title"));
    if title.is_empty() || (id.is_empty() && url.is_empty()) {
        return None;
    }
    if url.contains("/channel/") || (url.is_empty() && id.starts_with("UC")) {
        let detail = match text(entry, "detail_text") {
            shown if shown.is_empty() => count_text(entry.get("channel_follower_count"), &tr(" inscritos")),
            shown => shown,
        };
        let channel_id = match text(entry, "channel_id") {
            shown if !shown.is_empty() => shown,
            _ if !id.is_empty() => id,
            _ => url
                .split("/channel/")
                .nth(1)
                .and_then(|rest| rest.split(['/', '?']).next())
                .unwrap_or_default()
                .to_owned(),
        };
        if channel_id.is_empty() {
            return None;
        }
        return Some(Entry::Channel(ChannelEntry { channel_id, title, detail }));
    }
    if url.contains("list=") {
        // As listas de inscrições só trazem vídeos e canais.
        return None;
    }
    let live = text(entry, "live_status") == "is_live";
    let mut parts = Vec::new();
    if live {
        parts.push(tr("ao vivo"));
    }
    let duration = duration_seconds(entry);
    let duration_text = match text(entry, "duration_text") {
        shown if shown.is_empty() && duration > 0 => clock(duration),
        shown => shown,
    };
    if !duration_text.is_empty() {
        parts.push(duration_text);
    }
    let mut views = match text(entry, "view_count_text") {
        shown if shown.is_empty() => count_text(entry.get("view_count"), &tr(" visualizações")),
        shown => shown,
    };
    if views.is_empty() && !text(entry, "view_count_number_text").is_empty() {
        // Só o número, já abreviado ("652 mil"): falta dizer do que ele é.
        views = tr!("{count} visualizações", count = text(entry, "view_count_number_text"));
    }
    if !views.is_empty() {
        parts.push(views);
    }
    let published = text(entry, "published");
    if !published.is_empty() {
        parts.push(published);
    }
    let video_id = if id.is_empty() { url } else { id };
    let channel = match text(entry, "channel") {
        shown if shown.is_empty() => text(entry, "uploader"),
        shown => shown,
    };
    Some(Entry::Video(VideoEntry {
        id: video_id,
        title,
        channel_id: if channel.is_empty() { String::new() } else { text(entry, "channel_id") },
        channel,
        detail: parts.join(" · "),
        live,
        duration_seconds: duration,
        resume_seconds: resume_seconds(entry, duration),
    }))
}

fn page(response: &Value) -> Page<Entry> {
    let items =
        response.get("entries").and_then(Value::as_array).into_iter().flatten().filter_map(entry_from_json).collect();
    Page { items, has_more: response.get("has_more").and_then(Value::as_bool).unwrap_or(false), next: None }
}

/// Os vídeos novos dos canais em que a conta está inscrita, do mais recente para o mais antigo.
pub fn videos_page(start: usize, count: usize, account: &Account, locale: &Locale) -> Result<Page<Entry>, String> {
    call("subscription_videos", json!({"start": start, "count": count}), Some(account), locale)
        .map(|response| page(&response))
}

/// Os canais em que a conta está inscrita.
pub fn channels_page(start: usize, count: usize, account: &Account, locale: &Locale) -> Result<Page<Entry>, String> {
    call("subscribed_channels", json!({"start": start, "count": count}), Some(account), locale)
        .map(|response| page(&response))
}

/// O que o sino de um canal avisa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bell {
    All,
    Personalized,
    None,
}

impl Bell {
    pub const ALL: [Bell; 3] = [Bell::All, Bell::Personalized, Bell::None];

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "all" => Some(Self::All),
            "personalized" => Some(Self::Personalized),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Personalized => "personalized",
            Self::None => "none",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::All => tr("todas as notificações"),
            Self::Personalized => tr("notificações personalizadas"),
            Self::None => tr("nenhuma notificação"),
        }
    }
}

/// Se a conta está inscrita num canal e o que o sino dele avisa (`None` sem inscrição).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Subscription {
    pub subscribed: bool,
    pub bell: Option<Bell>,
}

pub fn subscription_from_response(response: &Value) -> Subscription {
    Subscription {
        subscribed: response.get("subscribed").and_then(Value::as_bool).unwrap_or(false),
        bell: Bell::from_key(&text(response, "notifications")),
    }
}

/// A inscrição da conta em `channel_id`.
pub fn channel_subscription(channel_id: &str, account: &Account, locale: &Locale) -> Result<Subscription, String> {
    call("channel_state", json!({"channel_id": channel_id.trim()}), Some(account), locale)
        .map(|response| subscription_from_response(&response))
}

/// Uma mudança na inscrição.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Subscribe,
    Unsubscribe,
    Bell(Bell),
}

impl Change {
    pub fn operation(self) -> String {
        match self {
            Self::Subscribe => "subscribe".to_owned(),
            Self::Unsubscribe => "unsubscribe".to_owned(),
            Self::Bell(bell) => format!("notify_{}", bell.key()),
        }
    }
}

pub fn change_channel(channel_id: &str, change: Change, account: &Account, locale: &Locale) -> Result<(), String> {
    call(
        "channel_action",
        json!({"channel_id": channel_id.trim(), "operation": change.operation()}),
        Some(account),
        locale,
    )
    .map(|_| ())
}

/// A página "Sobre" de um canal: descrição, números, país e links.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    pub title: String,
    pub description: String,
    pub subscribers: String,
    pub video_count: String,
    pub view_count: String,
    pub joined: String,
    pub country: String,
    pub url: String,
    pub links: Vec<String>,
}

pub fn about_from_response(response: &Value) -> About {
    About {
        title: text(response, "title"),
        description: text(response, "description"),
        subscribers: text(response, "subscribers"),
        video_count: text(response, "video_count"),
        view_count: text(response, "view_count"),
        joined: text(response, "joined"),
        country: text(response, "country"),
        url: text(response, "url"),
        links: response
            .get("links")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|link| link.as_str().map(|link| link.trim().to_owned()))
            .filter(|link| !link.is_empty())
            .collect(),
    }
}

/// O "Sobre" de `channel_id`. Só o YouTube.js o lê; não precisa da conta.
pub fn channel_about(channel_id: &str, locale: &Locale) -> Result<About, String> {
    call("channel_about", json!({"channel_id": channel_id.trim()}), None, locale)
        .map(|response| about_from_response(&response))
}

/// O "Sobre" em texto, para a caixa de leitura.
pub fn about_reading_text(about: &About) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !about.title.is_empty() {
        lines.push(about.title.clone());
    }
    let numbers: Vec<&str> = [&about.subscribers, &about.video_count, &about.view_count]
        .into_iter()
        .map(String::as_str)
        .filter(|part| !part.is_empty())
        .collect();
    if !numbers.is_empty() {
        lines.push(numbers.join(" · "));
    }
    if !about.joined.is_empty() {
        lines.push(about.joined.clone());
    }
    if !about.country.is_empty() {
        lines.push(tr!("País: {country}", country = about.country));
    }
    if !about.description.is_empty() {
        lines.extend([String::new(), about.description.clone()]);
    }
    if !about.links.is_empty() {
        lines.extend([String::new(), tr("Links:")]);
        lines.extend(about.links.iter().cloned());
    }
    if !about.url.is_empty() {
        lines.extend([String::new(), about.url.clone()]);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL_ID: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn the_new_videos_come_with_duration_views_and_date() {
        let response = json!({"entries": [{
            "id": "video000001",
            "title": "Vídeo novo",
            "channel": "Canal Um e Canal Dois",
            "duration_text": "14:15",
            "view_count_number_text": "652 mil",
            "published": "há 2 dias",
            "channel_id": CHANNEL_ID,
        }], "has_more": true});
        let page = page(&response);
        assert!(page.has_more);
        let Entry::Video(video) = &page.items[0] else { panic!("era para ser um vídeo") };
        assert_eq!(video.channel, "Canal Um e Canal Dois");
        assert_eq!(video.detail, "14:15 · 652 mil visualizações · há 2 dias");
        // Do vídeo dá para ir ao canal dele.
        assert_eq!(video.channel_id, CHANNEL_ID);
        assert_eq!(video.url(), "https://www.youtube.com/watch?v=video000001");
        assert_eq!(
            video.label(),
            "Vídeo novo — YouTube · vídeo · Canal Um e Canal Dois · 14:15 · 652 mil visualizações · há 2 dias"
        );
    }

    #[test]
    fn a_live_video_says_so_and_has_no_resume_point() {
        let entry = json!({"id": "video000002", "title": "Jornal", "channel": "Canal", "live_status": "is_live",
            "duration": 600, "watched_percent": 50});
        let Some(Entry::Video(video)) = entry_from_json(&entry) else { panic!() };
        assert!(video.live);
        assert_eq!(video.detail, "ao vivo · 10:00");
        assert_eq!(video.resume_seconds, 0);
        let recorded = json!({"id": "video000003", "title": "Gravado", "duration": 600, "watched_percent": 50, "view_count": 1234567});
        let Some(Entry::Video(video)) = entry_from_json(&recorded) else { panic!() };
        assert_eq!((video.resume_seconds, video.duration_seconds), (300, 600));
        assert_eq!(video.detail, "10:00 · 1.234.567 visualizações");
    }

    #[test]
    fn the_subscribed_channels_open_like_any_channel() {
        let response = json!({"entries": [{
            "id": CHANNEL_ID,
            "title": "Canal",
            "url": format!("https://www.youtube.com/channel/{CHANNEL_ID}"),
            "channel_id": CHANNEL_ID,
            "detail_text": "433 mil inscritos",
        }]});
        let page = page(&response);
        let Entry::Channel(channel) = &page.items[0] else { panic!("era para ser um canal") };
        assert_eq!((channel.channel_id.as_str(), channel.detail.as_str()), (CHANNEL_ID, "433 mil inscritos"));
        assert_eq!(channel.label(), "Canal — YouTube · canal · 433 mil inscritos");
        assert!(!page.has_more);
    }

    #[test]
    fn entries_without_title_or_identity_are_dropped() {
        assert_eq!(entry_from_json(&json!({"id": "x", "title": ""})), None);
        assert_eq!(entry_from_json(&json!({"title": "Sem id"})), None);
        assert_eq!(entry_from_json(&json!("texto")), None);
        assert_eq!(
            entry_from_json(&json!({"id": "PL1", "url": "https://www.youtube.com/playlist?list=PL1", "title": "L"})),
            None
        );
    }

    #[test]
    fn a_channel_known_only_by_its_address_gets_the_id_from_it() {
        let entry = json!({"title": "Canal", "url": format!("https://www.youtube.com/channel/{CHANNEL_ID}/videos")});
        let Some(Entry::Channel(channel)) = entry_from_json(&entry) else { panic!() };
        assert_eq!(channel.channel_id, CHANNEL_ID);
        assert_eq!(entry_from_json(&json!({"title": "Sem", "url": "https://www.youtube.com/channel/"})), None);
    }

    #[test]
    fn the_follower_count_is_written_with_dots() {
        let entry = json!({"id": CHANNEL_ID, "title": "Canal", "channel_follower_count": 1234567});
        let Some(Entry::Channel(channel)) = entry_from_json(&entry) else { panic!() };
        assert_eq!(channel.detail, "1.234.567 inscritos");
        assert_eq!(count_text(Some(&json!(0)), " x"), "");
        assert_eq!(count_text(Some(&json!(999)), " x"), "999 x");
        assert_eq!(count_text(None, " x"), "");
    }

    #[test]
    fn the_state_says_if_subscribed_and_what_the_bell_does() {
        let subscription = subscription_from_response(&json!({"subscribed": true, "notifications": "personalized"}));
        assert!(subscription.subscribed);
        assert_eq!(subscription.bell, Some(Bell::Personalized));
        assert_eq!(Bell::Personalized.label(), "notificações personalizadas");
        assert_eq!(
            subscription_from_response(&json!({"subscribed": false, "notifications": ""})),
            Subscription::default()
        );
    }

    #[test]
    fn each_change_is_one_operation_on_the_channel() {
        let operations: Vec<String> =
            [Change::Subscribe, Change::Unsubscribe, Change::Bell(Bell::None), Change::Bell(Bell::All)]
                .iter()
                .map(|c| c.operation())
                .collect();
        assert_eq!(operations, ["subscribe", "unsubscribe", "notify_none", "notify_all"]);
        assert_eq!(Change::Bell(Bell::Personalized).operation(), "notify_personalized");
    }

    #[test]
    fn the_about_page_reads_in_a_fixed_order() {
        let about = about_from_response(&json!({
            "title": "Canal", "subscribers": "433 mil inscritos", "video_count": "120 vídeos", "view_count": "",
            "joined": "Inscreveu-se em 1 de jan. de 2015", "country": "Brasil", "description": "Um canal.\nSegunda linha.",
            "links": ["https://exemplo.com", " ", "https://outro.com"], "url": "https://www.youtube.com/@canal",
        }));
        assert_eq!(
            about_reading_text(&about),
            "Canal\n433 mil inscritos · 120 vídeos\nInscreveu-se em 1 de jan. de 2015\nPaís: Brasil\n\nUm canal.\nSegunda linha.\n\nLinks:\nhttps://exemplo.com\nhttps://outro.com\n\nhttps://www.youtube.com/@canal"
        );
        assert_eq!(about_reading_text(&About { title: "Só".into(), ..About::default() }), "Só");
    }
}
