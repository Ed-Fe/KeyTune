//! A decisão do SponsorBlock a cada instante: o que fazer com a posição atual.
//!
//! Aqui não há janela nem som, só a lógica, para ser testada sem o player.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use keytune_net::yt_sponsorblock::Segment;

/// Folga para não pular um trecho que já está terminando, nem voltar a pulá-lo logo após o fim.
const END_MARGIN_SECONDS: f64 = 0.5;
/// Voltar para antes do início de um trecho já pulado faz ele valer de novo.
const REARM_MARGIN_SECONDS: f64 = 1.0;
/// Um trecho enviado menor que isto o SponsorBlock não aceita.
pub const MINIMUM_SUBMITTED_SECONDS: f64 = 1.0;
/// Quando a busca falha (rede ou servidor), tenta de novo neste intervalo.
const RETRY_AFTER: Duration = Duration::from_secs(30);
const MAX_ATTEMPTS: u32 = 3;

/// O que fazer ao entrar num trecho.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Skip(Segment),
    Mute(Segment),
    /// Só avisar: a pessoa decide pelo comando de pular.
    Notify(Segment),
}

/// O que se sabe dos trechos do vídeo que toca.
pub struct Tracker {
    /// Quem pediu a busca: uma resposta de um rastreador antigo é descartada.
    pub generation: u64,
    video_id: String,
    categories: Vec<String>,
    segments: Vec<Segment>,
    handled: HashSet<String>,
    pending: Option<Segment>,
    attempts: u32,
    retry_at: Option<Instant>,
}

/// O que identifica um trecho. Sem UUID, o próprio intervalo.
fn key(segment: &Segment) -> String {
    if segment.uuid.is_empty() { format!("{}-{}", segment.start, segment.end) } else { segment.uuid.clone() }
}

impl Tracker {
    pub fn new(generation: u64, video_id: &str, categories: &[String]) -> Self {
        Self {
            generation,
            video_id: video_id.to_owned(),
            categories: categories.to_vec(),
            segments: Vec::new(),
            handled: HashSet::new(),
            pending: None,
            attempts: 0,
            retry_at: None,
        }
    }

    pub fn video_id(&self) -> &str {
        &self.video_id
    }

    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    /// Se ainda vale para esta mídia e estas categorias. Mudar as categorias
    /// nas preferências também refaz a busca.
    pub fn is_for(&self, video_id: &str, categories: &[String]) -> bool {
        self.video_id == video_id && self.categories == categories
    }

    /// Uma busca vai começar.
    pub fn start_fetch(&mut self) {
        self.attempts += 1;
        self.retry_at = None;
    }

    /// A busca terminou. `None` é falha da rede ou do servidor: sem trechos por
    /// ora, e outra tentativa mais tarde.
    pub fn fetched(&mut self, found: Option<Vec<Segment>>, now: Instant) {
        match found {
            Some(segments) => self.segments = segments,
            None if self.attempts < MAX_ATTEMPTS => self.retry_at = Some(now + RETRY_AFTER),
            None => {}
        }
    }

    pub fn retry_due(&self, now: Instant) -> bool {
        !self.video_id.is_empty() && self.retry_at.is_some_and(|at| now >= at)
    }

    /// O que fazer na posição atual (em segundos), se ela entrou num trecho novo.
    /// `notify` é o modo que só avisa.
    pub fn step(&mut self, position: f64, notify: bool) -> Option<Step> {
        for segment in &self.segments {
            let key = key(segment);
            if position < segment.start - REARM_MARGIN_SECONDS {
                self.handled.remove(&key);
                continue;
            }
            if self.handled.contains(&key) {
                continue;
            }
            if segment.start <= position && position < segment.end - END_MARGIN_SECONDS {
                self.handled.insert(key);
                let segment = segment.clone();
                if notify {
                    self.pending = Some(segment.clone());
                    return Some(Step::Notify(segment));
                }
                return Some(match segment.action {
                    keytune_net::yt_sponsorblock::Action::Mute => Step::Mute(segment),
                    keytune_net::yt_sponsorblock::Action::Skip => Step::Skip(segment),
                });
            }
        }
        None
    }

    /// O trecho avisado que ainda dá para pular a partir de `position`.
    pub fn take_pending(&mut self, position: f64) -> Option<Segment> {
        let ready = self
            .pending
            .as_ref()
            .is_some_and(|segment| segment.start - REARM_MARGIN_SECONDS <= position && position < segment.end);
        if ready { self.pending.take() } else { None }
    }
}

/// Se `position` ainda está dentro do trecho silenciado.
pub fn still_inside(segment: &Segment, position: Option<f64>) -> bool {
    position.is_some_and(|position| segment.start <= position && position < segment.end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keytune_net::yt_sponsorblock::Action;

    fn segment(start: f64, end: f64, uuid: &str, action: Action) -> Segment {
        Segment { uuid: uuid.to_owned(), category: "sponsor".to_owned(), action, start, end }
    }

    fn tracker_with(segments: Vec<Segment>) -> Tracker {
        let mut tracker = Tracker::new(1, "dQw4w9WgXcQ", &["sponsor".to_owned()]);
        tracker.segments = segments;
        tracker
    }

    #[test]
    fn skips_once_and_rearms_after_seeking_back() {
        let mut tracker = tracker_with(vec![segment(10.0, 20.0, "u1", Action::Skip)]);

        assert_eq!(tracker.step(12.0, false), Some(Step::Skip(segment(10.0, 20.0, "u1", Action::Skip))));
        assert_eq!(tracker.step(12.0, false), None);

        // Voltar para antes do trecho faz ele valer de novo.
        assert_eq!(tracker.step(2.0, false), None);
        assert!(matches!(tracker.step(12.0, false), Some(Step::Skip(_))));
    }

    #[test]
    fn a_segment_about_to_end_is_left_alone() {
        let mut tracker = tracker_with(vec![segment(10.0, 20.0, "u1", Action::Skip)]);
        assert_eq!(tracker.step(19.6, false), None);
        assert_eq!(tracker.step(20.0, false), None);
        assert_eq!(tracker.step(9.9, false), None);
    }

    #[test]
    fn undo_keeps_the_segment_handled() {
        let mut tracker = tracker_with(vec![segment(10.0, 20.0, "u1", Action::Skip)]);
        assert!(tracker.step(12.0, false).is_some());
        // A pessoa voltou ao início do trecho: ele não pula nem silencia de novo.
        assert_eq!(tracker.step(10.0, false), None);
    }

    #[test]
    fn notify_mode_waits_for_the_command() {
        let mut tracker = tracker_with(vec![segment(10.0, 20.0, "u1", Action::Skip)]);

        assert!(matches!(tracker.step(12.0, true), Some(Step::Notify(_))));
        assert_eq!(tracker.take_pending(12.5).map(|segment| segment.end), Some(20.0));
        // O aviso vale uma vez só.
        assert_eq!(tracker.take_pending(12.5), None);
    }

    #[test]
    fn a_pending_notice_expires_after_the_segment() {
        let mut tracker = tracker_with(vec![segment(10.0, 20.0, "u1", Action::Skip)]);
        tracker.step(12.0, true);
        assert_eq!(tracker.take_pending(25.0), None);
        let mut tracker = tracker_with(vec![segment(10.0, 20.0, "u1", Action::Skip)]);
        tracker.step(12.0, true);
        assert_eq!(tracker.take_pending(2.0), None);
    }

    #[test]
    fn mute_segments_mute_in_skip_mode_and_only_notify_in_notify_mode() {
        let mut quiet = tracker_with(vec![segment(10.0, 20.0, "m", Action::Mute)]);
        assert!(matches!(quiet.step(12.0, false), Some(Step::Mute(_))));
        let mut warned = tracker_with(vec![segment(10.0, 20.0, "m", Action::Mute)]);
        assert!(matches!(warned.step(12.0, true), Some(Step::Notify(_))));
    }

    #[test]
    fn mute_ends_when_the_position_leaves_the_segment() {
        let muted = segment(10.0, 20.0, "m", Action::Mute);
        assert!(still_inside(&muted, Some(15.0)));
        assert!(!still_inside(&muted, Some(20.0)));
        assert!(!still_inside(&muted, Some(9.0)));
        assert!(!still_inside(&muted, None));
    }

    #[test]
    fn segments_without_uuid_are_told_apart_by_their_range() {
        let mut tracker =
            tracker_with(vec![segment(10.0, 20.0, "", Action::Skip), segment(30.0, 40.0, "", Action::Skip)]);
        assert!(tracker.step(12.0, false).is_some());
        assert!(tracker.step(32.0, false).is_some());
        assert_eq!(tracker.step(32.0, false), None);
    }

    #[test]
    fn a_failed_fetch_is_retried_later_and_only_a_few_times() {
        let now = Instant::now();
        let mut tracker = Tracker::new(1, "dQw4w9WgXcQ", &["sponsor".to_owned()]);

        tracker.start_fetch();
        tracker.fetched(None, now);
        assert!(tracker.segments.is_empty());
        assert!(!tracker.retry_due(now));
        assert!(tracker.retry_due(now + RETRY_AFTER));

        // A nova tentativa limpa o relógio; só três falhas valem retentativa.
        tracker.start_fetch();
        assert!(!tracker.retry_due(now + RETRY_AFTER));
        tracker.fetched(None, now);
        tracker.start_fetch();
        tracker.fetched(None, now);
        assert!(!tracker.retry_due(now + RETRY_AFTER * 2));
    }

    /// O que `_start_sponsorblock_fetch` e `_maybe_retry_sponsorblock_fetch` do Python fazem, passo a passo:
    /// a primeira busca e duas novas, cada uma meio minuto depois da falha anterior, e mais nenhuma.
    #[test]
    fn the_retry_loop_asks_three_times_thirty_seconds_apart_like_python() {
        let start = Instant::now();
        let mut tracker = Tracker::new(1, "dQw4w9WgXcQ", &["sponsor".to_owned()]);
        let mut asked = Vec::new();
        // Um minuto e meio de relógio, de segundo em segundo; o servidor está fora do ar o tempo todo.
        for second in 0..=90 {
            let now = start + Duration::from_secs(second);
            if asked.is_empty() || tracker.retry_due(now) {
                tracker.start_fetch();
                asked.push(second);
                tracker.fetched(None, now);
            }
        }
        assert_eq!(asked, [0, 30, 60]);
    }

    #[test]
    fn a_failed_retry_keeps_what_an_earlier_answer_found() {
        let now = Instant::now();
        let mut tracker = tracker_with(vec![segment(1.0, 5.0, "u", Action::Skip)]);
        tracker.start_fetch();
        tracker.fetched(None, now);
        // Como no Python: `state["segments"] = state["segments"] or []`.
        assert!(matches!(tracker.step(2.0, false), Some(Step::Skip(_))));
        assert!(tracker.retry_due(now + RETRY_AFTER));
    }

    #[test]
    fn a_good_answer_replaces_the_segments_and_stops_the_retries() {
        let now = Instant::now();
        let mut tracker = tracker_with(Vec::new());
        tracker.start_fetch();
        tracker.fetched(None, now);
        tracker.start_fetch();
        tracker.fetched(Some(vec![segment(1.0, 5.0, "u", Action::Skip)]), now);
        assert!(!tracker.retry_due(now + RETRY_AFTER));
        assert!(matches!(tracker.step(2.0, false), Some(Step::Skip(_))));
    }

    #[test]
    fn nothing_is_retried_without_a_video() {
        let now = Instant::now();
        let mut tracker = Tracker::new(1, "", &["sponsor".to_owned()]);
        tracker.retry_at = Some(now);
        assert!(!tracker.retry_due(now));
    }

    #[test]
    fn the_tracker_follows_the_video_and_the_categories() {
        let tracker = tracker_with(Vec::new());
        assert!(tracker.is_for("dQw4w9WgXcQ", &["sponsor".to_owned()]));
        assert!(!tracker.is_for("other", &["sponsor".to_owned()]));
        assert!(!tracker.is_for("dQw4w9WgXcQ", &["sponsor".to_owned(), "intro".to_owned()]));
    }
}
