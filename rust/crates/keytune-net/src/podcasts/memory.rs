//! O que os podcasts guardam de um pedido para o outro: os feeds lidos há pouco, que
//! não são baixados de novo, e o que já se soube de cada podcast (`PodcastService`
//! do Python: `FEED_CACHE_SECONDS`, `_feeds` e `_known_shows`).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::{Episode, Show};

/// Um feed lido há menos disto não é baixado outra vez.
const FEED_CACHE: Duration = Duration::from_secs(15 * 60);
/// Quantos feeds ficam guardados; o mais antigo sai primeiro.
const MAX_CACHED_FEEDS: usize = 300;

/// O podcast e os episódios, como o feed os trouxe.
pub(super) type Feed = (Show, Vec<Episode>);

#[derive(Default)]
pub(super) struct Memory {
    /// Do mais antigo para o mais novo: a chave do feed, quando foi lido e o que veio.
    feeds: Vec<(String, Instant, Feed)>,
    /// O que cada podcast já disse de si (nome, descrição, site), pela chave do feed.
    known: HashMap<String, Show>,
}

impl Memory {
    /// O feed guardado, se foi lido há menos de 15 minutos.
    pub(super) fn fresh(&self, key: &str, now: Instant) -> Option<Feed> {
        let (_, read, feed) = self.feeds.iter().find(|(saved, ..)| saved == key)?;
        (now.saturating_duration_since(*read) < FEED_CACHE).then(|| feed.clone())
    }

    /// Guarda o feed lido e o que ele diz do podcast.
    pub(super) fn store(&mut self, key: &str, now: Instant, feed: Feed) {
        self.feeds.retain(|(saved, ..)| saved != key);
        self.remember(feed.0.clone());
        self.feeds.push((key.to_owned(), now, feed));
        if self.feeds.len() > MAX_CACHED_FEEDS {
            self.feeds.remove(0);
        }
    }

    /// Junta ao que já se sabia do podcast o que `show` traz preenchido.
    pub(super) fn remember(&mut self, show: Show) {
        let key = show.key();
        let merged = match self.known.remove(&key) {
            Some(old) => old.merged_with(show),
            None => show,
        };
        self.known.insert(key, merged);
    }

    /// Faz o próximo pedido ler o feed de novo: o de `key` ou, sem ela, todos.
    pub(super) fn forget(&mut self, key: Option<&str>) {
        match key {
            Some(key) => self.feeds.retain(|(saved, ..)| saved != key),
            None => self.feeds.clear(),
        }
    }

    /// `show` com o que o diretório e o feed já disseram dele; o que já foi lido ganha.
    pub(super) fn known(&self, show: &Show) -> Show {
        match self.known.get(&show.key()) {
            Some(known) => show.clone().merged_with(known.clone()),
            None => show.clone(),
        }
    }
}

static MEMORY: LazyLock<Mutex<Memory>> = LazyLock::new(Mutex::default);

/// Usa a memória; um erro em outra thread não a deixa de lado.
pub(super) fn with<T>(work: impl FnOnce(&mut Memory) -> T) -> T {
    work(&mut MEMORY.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(title: &str, feed: &str) -> Show {
        Show { title: title.into(), feed_url: feed.into(), ..Show::default() }
    }

    fn feed(title: &str) -> Feed {
        (Show { description: "Sobre".into(), ..show(title, "https://a.com/f") }, Vec::new())
    }

    #[test]
    fn a_feed_is_reused_for_fifteen_minutes_and_forgotten_on_request() {
        let mut memory = Memory::default();
        let start = Instant::now();
        let key = show("A", "https://a.com/f").key();
        assert!(memory.fresh(&key, start).is_none());
        memory.store(&key, start, feed("A"));
        assert!(memory.fresh(&key, start + Duration::from_secs(14 * 60)).is_some());
        assert!(memory.fresh(&key, start + Duration::from_secs(15 * 60)).is_none());
        memory.store(&show("B", "https://b.com/f").key(), start, feed("B"));
        memory.forget(Some(&key));
        assert!(memory.fresh(&key, start).is_none());
        assert!(memory.fresh(&show("B", "https://b.com/f").key(), start).is_some());
        memory.forget(None);
        assert!(memory.fresh(&show("B", "https://b.com/f").key(), start).is_none());
    }

    #[test]
    fn the_oldest_feed_leaves_when_there_are_too_many() {
        let mut memory = Memory::default();
        let now = Instant::now();
        for number in 0..=MAX_CACHED_FEEDS {
            memory.store(&format!("feed{number}"), now, feed("A"));
        }
        assert_eq!(memory.feeds.len(), MAX_CACHED_FEEDS);
        assert!(memory.fresh("feed0", now).is_none());
        assert!(memory.fresh(&format!("feed{MAX_CACHED_FEEDS}"), now).is_some());
    }

    #[test]
    fn what_was_read_completes_a_podcast_without_erasing_its_name() {
        let mut memory = Memory::default();
        // O feed colado tem o próprio endereço como nome até ser lido.
        let pasted = Show::custom("https://a.com/f").unwrap();
        assert_eq!(memory.known(&pasted), pasted);
        memory.store(&pasted.key(), Instant::now(), feed("Nome do feed"));
        let known = memory.known(&pasted);
        assert_eq!((known.title.as_str(), known.description.as_str()), ("Nome do feed", "Sobre"));
        // Um feed sem nome usa o endereço, e isso não apaga o nome que já se tinha.
        memory.remember(show("https://a.com/f", "https://a.com/f"));
        assert_eq!(memory.known(&pasted).title, "Nome do feed");
    }
}
