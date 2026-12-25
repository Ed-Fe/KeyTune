//! O trabalho pesado do AutoDJ, que roda fora da tela: analisar a faixa atual e
//! as candidatas, e escolher a próxima ou a fila da sessão.
//!
//! Aqui não há nada de janela: quem analisa vem de fora, para os testes usarem
//! uma análise de mentira.

use std::path::Path;

use keytune_autodj::{
    AudioAnalysis, Candidate, Error, Profile, QueueCandidate, QueueSelection, Remote, Request, Service, TransitionPlan,
    choose_next, plan, plan_queue,
};
use keytune_core::i18n::tr;
use keytune_core::media::is_remote;
use keytune_net::{podcasts, radio, youtube};

/// Quanto tempo uma preparação espera pelas análises.
pub const WAIT_SECONDS: u64 = 45;

/// Quem analisa uma mídia.
pub type Analyze<'a> = &'a (dyn Fn(&str, &Request) -> Result<AudioAnalysis, Error> + Sync);

/// A escolha da próxima faixa fora de uma sessão.
pub struct Transition {
    pub outgoing: String,
    /// Cada candidata e o artista dela.
    pub candidates: Vec<(String, String)>,
    pub recent_artists: Vec<String>,
    pub profile: Profile,
    pub beats: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub path: String,
    pub outgoing: AudioAnalysis,
    pub incoming: AudioAnalysis,
    pub plan: TransitionPlan,
}

/// Analisa a atual e as candidatas e escolhe a próxima. `Ok(None)` se pediram para parar.
pub fn choose_transition(job: &Transition, analyze: Analyze, request: &Request) -> Result<Option<Chosen>, String> {
    let outgoing = match analyze(&job.outgoing, request) {
        Ok(analysis) => analysis,
        Err(_) if request.was_stopped() => return Ok(None),
        Err(error) => return Err(error.message()),
    };
    let mut analyzed: Vec<(String, AudioAnalysis, TransitionPlan, Candidate)> = Vec::new();
    for (order, (path, artist)) in job.candidates.iter().enumerate() {
        if request.is_cancelled() {
            break;
        }
        // Uma candidata que falha só fica de fora: as outras ainda servem.
        let Ok(incoming) = analyze(path, request) else { continue };
        let transition = plan(&outgoing, &incoming, job.beats);
        let loudness_delta = match (outgoing.loudness_db, incoming.loudness_db) {
            (Some(from), Some(to)) => (from - to).abs(),
            _ => 0.0,
        };
        let scored = Candidate {
            artist: artist.clone(),
            energy: Some(incoming.energy),
            entry_energy: incoming.entry_energy,
            musical_key: incoming.musical_key.clone(),
            musical_mode: incoming.musical_mode.clone(),
            key_confidence: incoming.key_confidence,
            current_key: outgoing.musical_key.clone(),
            current_mode: outgoing.musical_mode.clone(),
            tempo_delta: (transition.tempo_ratio - 1.0).abs(),
            loudness_delta,
            analysis_confidence: outgoing.confidence.min(incoming.confidence),
            current_exit_vocal: outgoing.exit_vocal_probability,
            entry_vocal: incoming.entry_vocal_probability,
            order_index: order as i64,
            fallback_crossfade: transition.fallback_crossfade,
        };
        analyzed.push((path.clone(), incoming, transition, scored));
    }
    if request.was_stopped() {
        return Ok(None);
    }
    let scored: Vec<Candidate> = analyzed.iter().map(|(.., scored)| scored.clone()).collect();
    let energy = outgoing.exit_energy.unwrap_or(outgoing.energy);
    let chosen = choose_next(&scored, &job.recent_artists, Some(energy), job.profile)
        .ok_or_else(|| tr("Nenhuma próxima faixa pôde ser analisada."))?;
    let (path, incoming, plan, _) = analyzed.swap_remove(chosen);
    Ok(Some(Chosen { path, outgoing, incoming, plan }))
}

/// O preenchimento da fila de uma sessão.
pub struct Fill {
    pub current: String,
    /// Cada candidata, o artista dela e o lugar na origem.
    pub candidates: Vec<(String, String, i64)>,
    pub needed: usize,
    pub recent_artists: Vec<String>,
    pub profile: Profile,
    pub beats: i64,
}

/// Escolhe as próximas faixas da sessão. `Ok(None)` se pediram para parar.
pub fn choose_queue(job: &Fill, analyze: Analyze, request: &Request) -> Result<Option<Vec<QueueSelection>>, String> {
    let current = match analyze(&job.current, request) {
        Ok(analysis) => analysis,
        Err(_) if request.was_stopped() => return Ok(None),
        Err(error) => return Err(error.message()),
    };
    let mut candidates = Vec::new();
    for (path, artist, source_index) in &job.candidates {
        if request.is_cancelled() || candidates.len() > job.needed {
            break;
        }
        if let Ok(analysis) = analyze(path, request) {
            candidates.push(QueueCandidate {
                path: path.clone(),
                artist: artist.clone(),
                analysis,
                source_index: *source_index,
            });
        }
    }
    if request.was_stopped() {
        return Ok(None);
    }
    Ok(Some(plan_queue(&current, &candidates, job.needed, &job.recent_artists, job.beats, job.profile)))
}

/// De onde sai o áudio de uma faixa para a análise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Local,
    /// Uma rádio ao vivo: não tem fim para analisar.
    Live,
    Youtube,
    /// Um episódio de podcast, com o endereço do áudio.
    Podcast(String),
}

pub fn origin(path: &str) -> Origin {
    if path.contains(radio::MARK) {
        Origin::Live
    } else if let Some(address) = path.find(podcasts::MARK).map(|at| &path[..at]) {
        Origin::Podcast(address.to_owned())
    } else if keytune_core::bookmarks::youtube_video_id(path).is_some() {
        Origin::Youtube
    } else {
        Origin::Local
    }
}

/// Se a faixa pode entrar numa transição do AutoDJ: só áudio.
pub fn is_audio_playback(path: &str) -> bool {
    match origin(path) {
        Origin::Local => !is_remote(path) && keytune_core::media::is_audio(path),
        Origin::Live | Origin::Youtube => true,
        Origin::Podcast(address) => {
            let extension = Path::new(address.split(['?', '#']).next().unwrap_or(&address)).extension();
            let extension = extension.and_then(|extension| extension.to_str()).unwrap_or_default().to_lowercase();
            // Sem como saber, vale áudio: é o que quase todo podcast é.
            extension.is_empty() || keytune_core::constants::AUDIO_EXTENSIONS.contains(&extension.as_str())
        }
    }
}

/// O que o YouTube precisa para abrir um vídeo.
#[derive(Clone)]
pub struct Youtube {
    pub use_youtubejs: bool,
    pub account: Option<std::sync::Arc<keytune_net::account::Account>>,
}

/// Analisa uma mídia de verdade: o arquivo, ou o endereço que o YouTube dá.
pub fn analyze_media(
    service: &Service,
    ffmpeg: &Path,
    youtube_access: &Youtube,
    media: &str,
    request: &Request,
) -> Result<AudioAnalysis, Error> {
    let remote = match origin(media) {
        Origin::Local => None,
        Origin::Live => {
            return Err(Error::Failed(tr("Transmissões ao vivo não podem ser analisadas pelo AutoDJ.")));
        }
        Origin::Podcast(address) => Some(Remote { url: address, headers: Vec::new(), live: false }),
        Origin::Youtube => {
            // Um resultado guardado dispensa a internet.
            if let Some(cached) = service.cached(media) {
                return Ok(cached);
            }
            let stream = youtube::stream(media, youtube_access.use_youtubejs, youtube_access.account.as_deref())
                .map_err(|error| Error::Failed(error.to_string()))?;
            Some(Remote { url: stream.url, headers: stream.headers, live: stream.live })
        }
    };
    service.analyze(media, ffmpeg, remote.as_ref(), request)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    fn track(bpm: f64) -> AudioAnalysis {
        let beats: Vec<i64> = (0..200).map(|beat| (beat as f64 * 60_000.0 / bpm) as i64).collect();
        let mut analysis = AudioAnalysis::new(bpm, beats, 0.9, 0.5);
        analysis.entry_ms = Some(0);
        analysis.exit_ms = Some(150_000);
        analysis
    }

    struct Fake {
        tracks: HashMap<String, Result<AudioAnalysis, String>>,
        asked: Mutex<Vec<String>>,
    }

    impl Fake {
        fn new(tracks: &[(&str, Result<AudioAnalysis, &str>)]) -> Self {
            let tracks = tracks
                .iter()
                .map(|(name, result)| ((*name).to_owned(), result.clone().map_err(str::to_owned)))
                .collect();
            Self { tracks, asked: Mutex::default() }
        }

        fn ask(&self, media: &str, _: &Request) -> Result<AudioAnalysis, Error> {
            self.asked.lock().unwrap().push(media.to_owned());
            self.tracks.get(media).cloned().unwrap_or(Err("sem análise".to_owned())).map_err(Error::Failed)
        }
    }

    fn transition(candidates: &[&str]) -> Transition {
        Transition {
            outgoing: "atual".into(),
            candidates: candidates.iter().map(|name| ((*name).to_owned(), String::new())).collect(),
            recent_artists: Vec::new(),
            profile: Profile::Smooth,
            beats: 16,
        }
    }

    #[test]
    fn the_best_analyzed_candidate_is_chosen() {
        let fake = Fake::new(&[("atual", Ok(track(120.0))), ("a", Ok(track(121.0))), ("b", Err("quebrada"))]);
        let analyze = |media: &str, request: &Request| fake.ask(media, request);
        let chosen = choose_transition(&transition(&["b", "a"]), &analyze, &Request::new()).unwrap().unwrap();
        assert_eq!(chosen.path, "a");
        assert_eq!(chosen.outgoing.bpm, 120.0);
        assert!(!chosen.plan.fallback_crossfade);
    }

    #[test]
    fn without_any_analyzable_candidate_the_job_fails_with_a_reason() {
        let fake = Fake::new(&[("atual", Ok(track(120.0)))]);
        let analyze = |media: &str, request: &Request| fake.ask(media, request);
        let error = choose_transition(&transition(&["x", "y"]), &analyze, &Request::new()).unwrap_err();
        assert_eq!(error, "Nenhuma próxima faixa pôde ser analisada.");
    }

    #[test]
    fn a_failure_on_the_current_track_is_the_reason() {
        let fake = Fake::new(&[("atual", Err("o FFmpeg não conseguiu ler o áudio"))]);
        let analyze = |media: &str, request: &Request| fake.ask(media, request);
        let error = choose_transition(&transition(&["a"]), &analyze, &Request::new()).unwrap_err();
        assert_eq!(error, "o FFmpeg não conseguiu ler o áudio");
    }

    #[test]
    fn a_stopped_request_gives_no_answer() {
        let fake = Fake::new(&[("atual", Ok(track(120.0))), ("a", Ok(track(120.0)))]);
        let analyze = |media: &str, request: &Request| fake.ask(media, request);
        let request = Request::new();
        request.cancel();
        assert_eq!(choose_transition(&transition(&["a"]), &analyze, &request), Ok(None));
        assert_eq!(choose_queue(&queue(&["a"], 1), &analyze, &request), Ok(None));
    }

    fn queue(candidates: &[&str], needed: usize) -> Fill {
        Fill {
            current: "atual".into(),
            candidates: candidates
                .iter()
                .enumerate()
                .map(|(index, name)| ((*name).to_owned(), String::new(), index as i64))
                .collect(),
            needed,
            recent_artists: Vec::new(),
            profile: Profile::Smooth,
            beats: 16,
        }
    }

    #[test]
    fn the_queue_takes_what_it_needs_and_stops_asking() {
        let names = ["a", "b", "c", "d", "e"];
        let mut tracks = vec![("atual", Ok(track(120.0)))];
        tracks.extend(names.iter().map(|name| (*name, Ok(track(120.0)))));
        let fake = Fake::new(&tracks);
        let analyze = |media: &str, request: &Request| fake.ask(media, request);
        let picked = choose_queue(&queue(&names, 2), &analyze, &Request::new()).unwrap().unwrap();
        assert_eq!(picked.len(), 2);
        // A atual e mais três: uma a mais que o necessário, para haver escolha.
        assert_eq!(fake.asked.lock().unwrap().len(), 1 + 3);
    }

    #[test]
    fn a_queue_with_nothing_analyzable_is_empty_not_an_error() {
        let fake = Fake::new(&[("atual", Ok(track(120.0)))]);
        let analyze = |media: &str, request: &Request| fake.ask(media, request);
        assert!(choose_queue(&queue(&["a"], 2), &analyze, &Request::new()).unwrap().unwrap().is_empty());
        let broken = Fake::new(&[("atual", Err("ruim"))]);
        let analyze = |media: &str, request: &Request| broken.ask(media, request);
        assert_eq!(choose_queue(&queue(&["a"], 2), &analyze, &Request::new()), Err("ruim".to_owned()));
    }

    #[test]
    fn only_audio_takes_part() {
        assert!(is_audio_playback("C:/m/a.mp3"));
        assert!(!is_audio_playback("C:/m/a.mp4"));
        assert!(!is_audio_playback("https://exemplo.com/a.mp3"));
        assert!(is_audio_playback("https://exemplo.com/a.mp3#keytune-podcast=x"));
        assert!(!is_audio_playback("https://exemplo.com/a.mp4#keytune-podcast=x"));
        assert!(is_audio_playback("https://radio.exemplo.com/live#keytune-radio=abc"));
        assert_eq!(origin("https://radio.exemplo.com/live#keytune-radio=abc"), Origin::Live);
        assert_eq!(origin("C:/m/a.mp3"), Origin::Local);
    }
}
