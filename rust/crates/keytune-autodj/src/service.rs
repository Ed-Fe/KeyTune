//! O serviço de análise (`service.py`): uma faixa por vez, com cache, cancelamento e prazo.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;

use crate::analysis::AudioAnalysis;
use crate::analyzer::{self, Cancelled};
use crate::cache::{AnalysisCache, REMOTE_MAX_AGE};
use crate::decode::{self, DecodeError, Source};

const STATUS_LIMIT: usize = 512;

/// A análise é pesada: uma por vez em todo o programa, aconteça o que acontecer.
static ANALYSIS_LOCK: Mutex<()> = Mutex::new(());

/// O último resultado visto de uma faixa. `Unknown` não quer dizer que ela esteja analisada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Unknown,
    Pending,
    Ready,
    Failed,
}

/// O pedido de uma análise: quem pediu pode cancelar, ou dar um prazo.
#[derive(Debug, Clone)]
pub struct Request {
    cancel: Arc<AtomicBool>,
    deadline: Option<Instant>,
}

impl Request {
    pub fn new() -> Self {
        Self { cancel: Arc::new(AtomicBool::new(false)), deadline: None }
    }

    pub fn with_timeout(timeout: Duration) -> Self {
        Self { cancel: Arc::new(AtomicBool::new(false)), deadline: Some(Instant::now() + timeout) }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst) || self.deadline.is_some_and(|deadline| Instant::now() >= deadline)
    }

    /// Alguém pediu para parar: o prazo estourado não conta.
    pub fn was_stopped(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

impl Default for Request {
    fn default() -> Self {
        Self::new()
    }
}

/// Um endereço já resolvido para uma mídia online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    Failed(String),
}

impl Error {
    pub fn message(&self) -> String {
        match self {
            Error::Cancelled => tr("A análise do AutoDJ foi cancelada porque o resultado não é mais necessário."),
            Error::Failed(text) => text.clone(),
        }
    }
}

impl From<Cancelled> for Error {
    fn from(_: Cancelled) -> Self {
        Error::Cancelled
    }
}

impl From<DecodeError> for Error {
    fn from(error: DecodeError) -> Self {
        match error {
            DecodeError::Cancelled => Error::Cancelled,
            DecodeError::Failed(text) => Error::Failed(text),
        }
    }
}

#[derive(Default)]
struct Statuses {
    values: HashMap<String, Status>,
    order: VecDeque<String>,
}

/// Quem analisa as faixas e guarda o resultado. Barato de clonar.
#[derive(Clone)]
pub struct Service {
    cache: Option<AnalysisCache>,
    statuses: Arc<Mutex<Statuses>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Service {
    /// `cache` é o `autodj-analysis.db`; sem ele, nada é guardado.
    pub fn new(cache: Option<AnalysisCache>) -> Self {
        Self { cache, statuses: Arc::new(Mutex::new(Statuses::default())) }
    }

    pub fn status(&self, media: &str) -> Status {
        lock(&self.statuses).values.get(media.trim()).copied().unwrap_or_default()
    }

    fn set_status(&self, media: &str, status: Status) {
        let mut statuses = lock(&self.statuses);
        if statuses.values.insert(media.to_owned(), status).is_some() {
            statuses.order.retain(|item| item != media);
        }
        statuses.order.push_back(media.to_owned());
        while statuses.order.len() > STATUS_LIMIT {
            if let Some(oldest) = statuses.order.pop_front() {
                statuses.values.remove(&oldest);
            }
        }
    }

    /// A análise já guardada de uma mídia, sem gastar nada. `None` se ainda não há.
    pub fn cached(&self, media: &str) -> Option<AudioAnalysis> {
        let media = media.trim();
        let cache = self.cache.as_ref()?;
        if media.is_empty() {
            return None;
        }
        if Path::new(media).is_file() {
            cache.get(Path::new(media)).ok().flatten()
        } else {
            cache.get_remote(media, REMOTE_MAX_AGE).ok().flatten()
        }
    }

    /// Analisa uma mídia. Espera a vez, se outra análise está em andamento.
    pub fn analyze(
        &self,
        media: &str,
        ffmpeg: &Path,
        remote: Option<&Remote>,
        request: &Request,
    ) -> Result<AudioAnalysis, Error> {
        let media = media.trim();
        let _turn = loop {
            match ANALYSIS_LOCK.try_lock() {
                Ok(guard) => break guard,
                Err(std::sync::TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if request.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        };
        if request.is_cancelled() {
            return Err(Error::Cancelled);
        }
        self.set_status(media, Status::Pending);
        let result = self.analyze_serialized(media, ffmpeg, remote, request);
        self.set_status(
            media,
            match &result {
                Ok(_) => Status::Ready,
                Err(Error::Cancelled) => Status::Unknown,
                Err(Error::Failed(_)) => Status::Failed,
            },
        );
        result
    }

    fn analyze_serialized(
        &self,
        media: &str,
        ffmpeg: &Path,
        remote: Option<&Remote>,
        request: &Request,
    ) -> Result<AudioAnalysis, Error> {
        if media.is_empty() {
            return Err(Error::Failed("O caminho da mídia é obrigatório.".to_owned()));
        }
        let cancelled = || request.is_cancelled();
        if Path::new(media).is_file() {
            if let Some(cached) = self.cached(media) {
                return Ok(cached);
            }
            let (samples, truncated) = decode::decode(ffmpeg, &Source::file(media), &cancelled)?;
            let analysis = analyzer::analyze_samples(&samples, truncated, &cancelled)?;
            if let Some(cache) = &self.cache {
                let _ = cache.put(Path::new(media), &analysis);
            }
            return Ok(analysis);
        }
        if let Some(cached) = self.cached(media) {
            return Ok(cached);
        }
        let Some(remote) = remote else {
            return Err(Error::Failed(tr("A mídia não é local e nenhum resolvedor remoto está disponível.")));
        };
        if remote.live {
            return Err(Error::Failed(tr("Transmissões ao vivo não podem ser analisadas pelo AutoDJ.")));
        }
        if remote.url.trim().is_empty() {
            return Err(Error::Failed(tr("O resolvedor remoto não retornou uma URL reproduzível.")));
        }
        let source = Source { input: remote.url.clone(), headers: remote.headers.clone() };
        let (samples, truncated) = decode::decode(ffmpeg, &source, &cancelled)?;
        let analysis = analyzer::analyze_samples(&samples, truncated, &cancelled)?;
        if let Some(cache) = &self.cache {
            let _ = cache.put_remote(media, &analysis);
        }
        Ok(analysis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancelled_request_is_noticed() {
        let request = Request::new();
        assert!(!request.is_cancelled());
        request.cancel();
        assert!(request.is_cancelled());
        assert!(Request::with_timeout(Duration::ZERO).is_cancelled());
        assert!(!Request::with_timeout(Duration::from_secs(60)).is_cancelled());
        // O prazo vencido para o trabalho, mas ninguém o cancelou.
        let late = Request::with_timeout(Duration::ZERO);
        assert!(late.is_cancelled() && !late.was_stopped());
        late.cancel();
        assert!(late.was_stopped());
    }

    #[test]
    fn statuses_start_unknown_and_follow_the_last_result() {
        let service = Service::new(None);
        assert_eq!(service.status("a.mp3"), Status::Unknown);
        service.set_status("a.mp3", Status::Pending);
        assert_eq!(service.status(" a.mp3 "), Status::Pending);
        service.set_status("a.mp3", Status::Ready);
        assert_eq!(service.status("a.mp3"), Status::Ready);
    }

    #[test]
    fn only_the_latest_statuses_are_kept() {
        let service = Service::new(None);
        for index in 0..STATUS_LIMIT + 10 {
            service.set_status(&format!("{index}.mp3"), Status::Ready);
        }
        assert_eq!(service.status("0.mp3"), Status::Unknown);
        assert_eq!(service.status(&format!("{}.mp3", STATUS_LIMIT + 9)), Status::Ready);
    }

    #[test]
    fn a_cancelled_analysis_leaves_the_status_unknown() {
        let service = Service::new(None);
        let request = Request::new();
        request.cancel();
        let error = service.analyze("a.mp3", Path::new("ffmpeg"), None, &request).unwrap_err();
        assert_eq!(error, Error::Cancelled);
        assert_eq!(service.status("a.mp3"), Status::Unknown);
    }

    #[test]
    fn online_media_without_a_stream_is_refused() {
        let service = Service::new(None);
        let error = service.analyze("https://example.test/a", Path::new("ffmpeg"), None, &Request::new()).unwrap_err();
        assert!(matches!(error, Error::Failed(_)));
        assert_eq!(service.status("https://example.test/a"), Status::Failed);
    }

    #[test]
    fn live_streams_are_refused() {
        let service = Service::new(None);
        let remote = Remote { url: "https://example.test/live".into(), headers: Vec::new(), live: true };
        let error = service
            .analyze("https://example.test/live", Path::new("ffmpeg"), Some(&remote), &Request::new())
            .unwrap_err();
        assert_eq!(error, Error::Failed("Transmissões ao vivo não podem ser analisadas pelo AutoDJ.".into()));
    }

    #[test]
    fn a_cached_analysis_is_served_without_decoding() {
        let folder = tempfile::tempdir().unwrap();
        let media = folder.path().join("a.mp3");
        std::fs::write(&media, b"x").unwrap();
        let cache = AnalysisCache::open(folder.path().join(crate::cache::FILE_NAME)).unwrap();
        let saved = AudioAnalysis::new(120.0, vec![0, 500], 0.9, 0.5);
        cache.put(&media, &saved).unwrap();
        let service = Service::new(Some(cache));
        let name = media.to_string_lossy().into_owned();
        assert_eq!(service.cached(&name), Some(saved.clone()));
        let found = service.analyze(&name, Path::new("not-used"), None, &Request::new()).unwrap();
        assert_eq!(found, saved);
        assert_eq!(service.status(&name), Status::Ready);
    }
}
