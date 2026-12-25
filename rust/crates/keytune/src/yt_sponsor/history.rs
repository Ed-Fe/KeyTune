//! O que toca do YouTube vai para o histórico da conta, e o YouTube fica sabendo
//! até onde cada vídeo foi assistido, para continuar em outro aparelho.
//!
//! Sem uma conta conectada, ou com "salvar no histórico" desligado, nada é enviado.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use keytune_net::yt_history as history;

use crate::app::App;
use crate::background::Release;

/// De quanto em quanto tempo se confere o que toca.
const TICK_MS: i32 = 500;

/// O que se sabe da mídia do YouTube que toca.
struct Tracking {
    /// O endereço e o número da carga: tocar o mesmo vídeo de novo é outra reprodução.
    identity: (String, u64),
    /// Já se tentou pôr no histórico.
    attempted: bool,
    /// O YouTube aceitou o registro.
    reported: bool,
    /// Só os vídeos comuns têm barra de progresso para continuar depois.
    watch_time: bool,
    position_ms: Option<i64>,
    length_ms: Option<i64>,
    sent_at: Option<Instant>,
    sent_position_ms: Option<i64>,
    /// Um aviso de posição está a caminho: não sai outro por cima.
    sending: bool,
}

impl Tracking {
    fn new(identity: (String, u64), watch_time: bool) -> Self {
        Self {
            identity,
            attempted: false,
            reported: false,
            watch_time,
            position_ms: None,
            length_ms: None,
            sent_at: None,
            sent_position_ms: None,
            sending: false,
        }
    }

    /// Se há uma posição para contar ao YouTube.
    fn tracks_position(&self) -> bool {
        self.watch_time && self.reported
    }
}

thread_local! {
    static TRACKING: RefCell<Option<Tracking>> = const { RefCell::new(None) };
}

fn with_tracking<R>(action: impl FnOnce(&mut Option<Tracking>) -> R) -> R {
    TRACKING.with(|tracking| action(&mut tracking.borrow_mut()))
}

pub fn start(app: &Rc<App>) {
    app.every(TICK_MS, tick);
}

pub fn stop(app: &App) {
    flush(app);
    with_tracking(|tracking| *tracking = None);
}

fn tick(app: &Rc<App>) {
    let player = app.state.borrow().player();
    // Nada carregado: o que estava tocando avisa onde parou.
    let Some(path) = player.path.clone() else { return end(app) };
    // Abrindo: a posição ainda não existe, e a mídia anterior pode ainda estar à espera.
    if player.loading {
        return;
    }
    let identity = (path.clone(), player.load);
    if with_tracking(|tracking| tracking.as_ref().is_none_or(|current| current.identity != identity)) {
        // O vídeo que estava tocando avisa onde parou antes de dar lugar ao próximo.
        flush(app);
        let fresh =
            history::is_youtube_media(&path).then(|| Tracking::new(identity, history::is_regular_youtube_media(&path)));
        with_tracking(|tracking| *tracking = fresh);
    }
    let position = player.position_ms.filter(|ms| *ms >= 0);
    let length = player.duration_ms.filter(|ms| *ms > 0);
    with_tracking(|tracking| {
        if let Some(current) = tracking.as_mut().filter(|current| current.tracks_position())
            && let Some(position) = position
        {
            current.position_ms = Some(position);
            current.length_ms = length.or(current.length_ms);
        }
    });
    report_history(app, &path, player.playing, position, length);
    report_position(app);
}

fn end(app: &App) {
    flush(app);
    with_tracking(|tracking| *tracking = None);
}

/// Põe a mídia no histórico, assim que ela tocou o bastante.
fn report_history(app: &App, path: &str, playing: bool, position: Option<i64>, length: Option<i64>) {
    let wanted = with_tracking(|tracking| tracking.as_ref().is_some_and(|current| !current.attempted));
    if !wanted || !playing || !app.state.borrow().settings.bool("youtube_music_save_history") {
        return;
    }
    let Some(position) = position else { return };
    if position < history::history_threshold_ms(length.unwrap_or(0)) {
        return;
    }
    let identity = with_tracking(|tracking| {
        let current = tracking.as_mut()?;
        current.attempted = true;
        Some(current.identity.clone())
    });
    let (Some(identity), Some(account)) = (identity, app.account()) else { return };
    let media = path.to_owned();
    let work = move || history::add_to_history(&media, Some(&account));
    app.in_background("youtube-history", work, move |_, reported| {
        with_tracking(|tracking| {
            if let Some(current) = tracking.as_mut().filter(|current| current.identity == identity) {
                current.reported = reported;
            }
        });
    });
}

/// De tempos em tempos, conta ao YouTube até onde o vídeo foi.
fn report_position(app: &App) {
    let due = with_tracking(|tracking| {
        let current = tracking.as_ref().filter(|current| current.tracks_position())?;
        let elapsed = current.sent_at.map_or(history::WATCH_TIME_INTERVAL, |at| at.elapsed());
        (elapsed >= history::WATCH_TIME_INTERVAL).then_some(())
    });
    if due.is_some() {
        flush(app);
    }
}

/// Manda a última posição conhecida, sem esperar o intervalo.
fn flush(app: &App) {
    let edge_ms = app.state.borrow().settings.int("smart_library_resume_edge_seconds") * 1000;
    let send = with_tracking(|tracking| {
        let current = tracking.as_mut().filter(|current| current.tracks_position() && !current.sending)?;
        let position = history::watch_time_to_send_ms(current.position_ms, current.length_ms, edge_ms)?;
        if !history::worth_sending(position, current.sent_position_ms) {
            return None;
        }
        current.sending = true;
        current.sent_at = Some(Instant::now());
        current.sent_position_ms = Some(position);
        Some((current.identity.clone(), position))
    });
    let Some(((media, load), position)) = send else { return };
    let Some(account) = app.account() else { return };
    let identity = (media.clone(), load);
    let work = move || history::update_watch_time(&media, position as f64 / 1000.0, Some(&account));
    // Um aviso que falhou, ou que quebrou, não faz falta: o seguinte leva a posição nova.
    let release = Release::new(move || {
        with_tracking(|tracking| {
            if let Some(current) = tracking.as_mut().filter(|current| current.identity == identity) {
                current.sending = false;
            }
        });
    });
    app.in_background("youtube-watch-time", work, move |_, _| release.now());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracking(watch_time: bool, reported: bool) -> Tracking {
        let mut tracking = Tracking::new(("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_owned(), 1), watch_time);
        tracking.reported = reported;
        tracking
    }

    #[test]
    fn only_reported_regular_videos_follow_the_position() {
        assert!(tracking(true, true).tracks_position());
        assert!(!tracking(true, false).tracks_position());
        // Faixas do YouTube Music entram no histórico, mas não têm barra de progresso.
        assert!(!tracking(false, true).tracks_position());
    }

    #[test]
    fn a_new_tracking_starts_with_nothing_sent() {
        let fresh = tracking(true, false);
        assert!(!fresh.attempted && !fresh.sending);
        assert_eq!((fresh.sent_at, fresh.sent_position_ms, fresh.position_ms), (None, None, None));
    }
}
