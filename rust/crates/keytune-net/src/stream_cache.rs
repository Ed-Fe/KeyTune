//! Os endereços de áudio do YouTube já localizados (`YouTubeMusicStreamCache` do Python).
//!
//! O endereço da faixa seguinte é achado enquanto a atual toca, para a passagem entre as duas
//! abrir a nova sem esperar a rede. Cada endereço vale 5 minutos ou, se traz o `expire` do
//! Google, até 30 segundos antes dele. Uma transmissão ao vivo nunca entra: o endereço dela
//! envelhece, e cada reconexão pede um novo.
//!
//! Quem usa isto fala em chaves de texto; veja `yt_audio` para a chave de uma mídia.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::youtube::Stream;

/// Quanto um endereço fica guardado, no máximo.
const DEFAULT_TTL: Duration = Duration::from_secs(300);
/// Folga antes da hora em que o Google diz que o endereço vence.
const EXPIRY_SAFETY_MARGIN_SECS: i64 = 30;
/// Uma busca que falhou só se repete depois disto: quem pergunta duas vezes por segundo
/// não pode insistir num vídeo que o YouTube recusa.
const RETRY_AFTER: Duration = Duration::from_secs(60);

/// Por quanto tempo vale o endereço `url` agora (`now_unix`, em segundos desde 1970): no
/// máximo 5 minutos e, se ele traz o `expire`, até 30 segundos antes dessa hora. Zero: já venceu.
pub fn ttl(url: &str, now_unix: i64) -> Duration {
    let url = url.trim();
    let expire = url
        .split_once('?')
        .map(|(_, query)| query.split('#').next().unwrap_or_default())
        .into_iter()
        .flat_map(|query| query.split('&'))
        .find_map(|pair| pair.strip_prefix("expire="))
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite());
    let Some(expire) = expire else { return DEFAULT_TTL };
    let remaining = expire as i64 - now_unix - EXPIRY_SAFETY_MARGIN_SECS;
    if remaining <= 0 { Duration::ZERO } else { DEFAULT_TTL.min(Duration::from_secs(remaining as u64)) }
}

struct Entry {
    stream: Stream,
    expires_at: Instant,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<String, Entry>,
    /// As buscas em andamento.
    busy: HashSet<String>,
    /// Quando cada busca falhou por último.
    failed: HashMap<String, Instant>,
}

impl Cache {
    fn get(&mut self, key: &str, now: Instant) -> Option<Stream> {
        match self.entries.get(key) {
            Some(entry) if entry.expires_at > now => Some(entry.stream.clone()),
            Some(_) => {
                self.entries.remove(key);
                None
            }
            None => None,
        }
    }

    /// Guarda o endereço por `ttl`. `false` se ele não pode ser guardado: ao vivo, vazio ou vencido.
    fn insert(&mut self, key: &str, stream: &Stream, ttl: Duration, now: Instant) -> bool {
        if stream.live || stream.url.trim().is_empty() || ttl.is_zero() {
            return false;
        }
        self.entries.retain(|_, entry| entry.expires_at > now);
        self.entries.insert(key.to_owned(), Entry { stream: stream.clone(), expires_at: now + ttl });
        true
    }

    /// Pede para começar a busca de `key`. `false` se não vale: já está guardada, já está sendo
    /// buscada ou falhou há pouco.
    fn begin(&mut self, key: &str, now: Instant) -> bool {
        if self.get(key, now).is_some() || self.busy.contains(key) {
            return false;
        }
        if self.failed.get(key).is_some_and(|at| now.saturating_duration_since(*at) < RETRY_AFTER) {
            return false;
        }
        self.busy.insert(key.to_owned());
        true
    }

    fn end(&mut self, key: &str, found: bool, now: Instant) {
        self.busy.remove(key);
        if found {
            self.failed.remove(key);
        } else {
            self.failed.insert(key.to_owned(), now);
        }
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with<T>(work: impl FnOnce(&mut Cache) -> T) -> T {
    let mut guard = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    work(guard.get_or_insert_with(Cache::default))
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// O endereço guardado para `key`, se ainda vale.
pub fn cached(key: &str) -> Option<Stream> {
    with(|cache| cache.get(key, Instant::now()))
}

/// Guarda o endereço de `key`. `false` se ele não pode ser guardado (ao vivo ou já vencido).
pub fn store(key: &str, stream: &Stream) -> bool {
    let ttl = ttl(&stream.url, unix_now());
    with(|cache| cache.insert(key, stream, ttl, Instant::now()))
}

/// Esquece o endereço de `key`, por exemplo porque o MPV não conseguiu abri-lo.
pub fn forget(key: &str) {
    with(|cache| cache.entries.remove(key));
}

/// Pede para começar a busca de `key` em segundo plano. `false` se não vale buscar agora.
/// Quem recebe `true` termina com [`end`].
pub fn begin(key: &str) -> bool {
    with(|cache| cache.begin(key, Instant::now()))
}

/// A busca de `key` acabou, achando o endereço ou não.
pub fn end(key: &str, found: bool) {
    with(|cache| cache.end(key, found, Instant::now()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(url: &str) -> Stream {
        Stream { url: url.to_owned(), title: "Faixa".to_owned(), headers: Vec::new(), live: false }
    }

    #[test]
    fn an_address_without_expiry_is_kept_for_five_minutes() {
        assert_eq!(ttl("https://rr1.googlevideo.com/videoplayback?id=abc&itag=140", 1_000), DEFAULT_TTL);
        assert_eq!(ttl("", 1_000), DEFAULT_TTL);
        // Um `expire` que não é número não conta.
        assert_eq!(ttl("https://x.example/a?expire=amanha", 1_000), DEFAULT_TTL);
    }

    #[test]
    fn the_expire_of_google_shortens_the_time_but_never_extends_it() {
        let url = |expire: i64| format!("https://rr1.googlevideo.com/videoplayback?expire={expire}&id=abc");
        // Vence em 1 h: vale os 5 minutos de sempre.
        assert_eq!(ttl(&url(4_600), 1_000), DEFAULT_TTL);
        // Vence em 100 s: sobram 70 s, já descontados os 30 s de folga.
        assert_eq!(ttl(&url(1_100), 1_000), Duration::from_secs(70));
        // Vence daqui a 30 s ou menos: nem vale guardar.
        assert_eq!(ttl(&url(1_030), 1_000), Duration::ZERO);
        assert_eq!(ttl(&url(900), 1_000), Duration::ZERO);
        // O número pode vir com decimais, como o `int(float(...))` do Python aceita.
        assert_eq!(ttl("https://x.example/a?id=1&expire=1100.9&b=2#expire=5", 1_000), Duration::from_secs(70));
    }

    #[test]
    fn an_address_is_kept_until_it_expires() {
        let (mut cache, start) = (Cache::default(), Instant::now());
        let found = stream("https://x.example/a");
        assert!(cache.insert("a", &found, Duration::from_secs(60), start));
        assert_eq!(cache.get("a", start + Duration::from_secs(59)), Some(found));
        assert_eq!(cache.get("a", start + Duration::from_secs(60)), None, "venceu");
        assert!(cache.entries.is_empty(), "o vencido sai");
        assert_eq!(cache.get("b", start), None);
    }

    #[test]
    fn a_live_broadcast_or_an_expired_address_is_never_kept() {
        let (mut cache, start) = (Cache::default(), Instant::now());
        let live = Stream { live: true, ..stream("https://x.example/live.m3u8") };
        assert!(!cache.insert("live", &live, DEFAULT_TTL, start));
        assert!(!cache.insert("empty", &stream("  "), DEFAULT_TTL, start));
        assert!(!cache.insert("old", &stream("https://x.example/a"), Duration::ZERO, start));
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn storing_clears_the_entries_that_already_expired() {
        let (mut cache, start) = (Cache::default(), Instant::now());
        assert!(cache.insert("old", &stream("https://x.example/1"), Duration::from_secs(10), start));
        assert!(cache.insert(
            "new",
            &stream("https://x.example/2"),
            Duration::from_secs(10),
            start + Duration::from_secs(20)
        ));
        assert_eq!(cache.entries.keys().collect::<Vec<_>>(), ["new"]);
    }

    #[test]
    fn only_one_search_runs_per_key_and_a_failure_waits_a_minute() {
        let (mut cache, start) = (Cache::default(), Instant::now());
        assert!(cache.begin("a", start));
        assert!(!cache.begin("a", start), "já está sendo buscada");
        assert!(cache.begin("b", start), "outra chave é outra busca");
        cache.end("a", false, start + Duration::from_secs(2));
        assert!(!cache.begin("a", start + Duration::from_secs(30)), "falhou há pouco");
        assert!(cache.begin("a", start + Duration::from_secs(63)), "passou o minuto");
        // Achada, a busca não se repete enquanto o endereço vale; depois de vencer, volta.
        cache.end("a", true, start + Duration::from_secs(64));
        assert!(cache.insert(
            "a",
            &stream("https://x.example/a"),
            Duration::from_secs(100),
            start + Duration::from_secs(64)
        ));
        assert!(!cache.begin("a", start + Duration::from_secs(100)));
        assert!(cache.begin("a", start + Duration::from_secs(165)));
    }

    #[test]
    fn the_shared_cache_answers_by_key_and_forgets_on_request() {
        let key = "chave de teste do cache compartilhado";
        assert_eq!(cached(key), None);
        assert!(!store(key, &Stream { live: true, ..stream("https://x.example/live") }));
        assert!(store(key, &stream("https://x.example/a")));
        assert_eq!(cached(key).map(|found| found.url), Some("https://x.example/a".to_owned()));
        forget(key);
        assert_eq!(cached(key), None);
        assert!(begin(key));
        assert!(!begin(key));
        end(key, true);
        assert!(begin(key));
        end(key, true);
    }
}
