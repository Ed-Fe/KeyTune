//! As consultas do KeyTune à internet. Todas esperam pela rede: quem usa roda
//! isto fora da tela.

pub mod account;
pub mod browser_login;
pub mod http;
pub mod lyrics;
pub mod music;
pub mod plugin_music;
pub mod plugin_search;
pub mod plugin_ytdlp;
pub mod podcasts;
pub mod radio;
pub mod radio_directory;
pub mod radio_languages;
pub mod radio_merge;
pub mod related;
mod song_runs;
pub mod stream_cache;
pub mod youtube;
pub mod youtubejs;

/// Quantos itens cada página de uma lista pede.
pub const PAGE_SIZE: usize = 50;

/// Um pedaço de uma lista que pode continuar.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub has_more: bool,
    /// Por onde continuar, nas listas em que a posição não basta.
    pub next: Option<music::Token>,
}

impl<T> Page<T> {
    /// Uma lista que chega inteira.
    pub fn whole(items: Vec<T>) -> Self {
        Self { items, has_more: false, next: None }
    }
}

/// Tira os itens repetidos, sem mudar a ordem.
fn unique<T>(items: impl IntoIterator<Item = T>, key: impl Fn(&T) -> String) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    items.into_iter().filter(|item| seen.insert(key(item))).collect()
}

pub mod yt_audio;
pub mod yt_channel;
pub mod yt_chapters;
pub mod yt_chat;
pub mod yt_comments;
pub mod yt_details;
pub mod yt_discover;
pub mod yt_history;
pub mod yt_live;
pub mod yt_mixes;
pub mod yt_notifications;
pub mod yt_playlists;
pub mod yt_posts;
pub mod yt_request;
pub mod yt_sponsorblock;
pub mod yt_subscriptions;
pub mod yt_transcript;
