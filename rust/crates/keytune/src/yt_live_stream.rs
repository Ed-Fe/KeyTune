//! Transmissões ao vivo do YouTube: reconectar quando a conexão cai, avisar que acabou ou que ainda
//! não começou, e dizer há quanto tempo a pessoa assiste. Igual ao `frames/playback/live.py`.
//!
//! O que toca é decidido em `playback`; ele só chama as funções daqui nos pontos em que uma
//! transmissão muda o rumo: quando a mídia termina ou falha e quando o endereço é localizado.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::yt_live::{RECONNECT_DELAYS_MS, is_not_started_message};

use crate::app::{App, Attempt, Notice, clock};

type Player = keytune_audio::State;

/// Uma reconexão marcada.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Retry {
    due: Instant,
    path: String,
    /// A carga do player quando a conexão caiu: se mudou, a pessoa já fez outra coisa.
    load: u64,
}

/// O que fazer depois de a conexão cair.
#[derive(Debug, PartialEq, Eq)]
enum Lost {
    /// Tenta de novo. Na primeira vez a pessoa é avisada.
    Retry {
        first: bool,
    },
    GiveUp,
}

#[derive(Debug, Default)]
struct Watch {
    /// Reconexões tentadas desde que a transmissão tocou direito.
    attempts: usize,
    retry: Option<Retry>,
    /// A transmissão que está sendo reaberta.
    reconnecting: Option<String>,
    /// Onde o player entrou na transmissão, por carga: ele entra no meio do que já havia guardado.
    baseline: Option<(u64, i64)>,
}

impl Watch {
    fn lost(&mut self, now: Instant, path: &str, load: u64) -> Lost {
        self.reconnecting = None;
        let Some(delay) = RECONNECT_DELAYS_MS.get(self.attempts) else {
            self.reset();
            return Lost::GiveUp;
        };
        self.retry = Some(Retry { due: now + Duration::from_millis(*delay), path: path.to_owned(), load });
        self.attempts += 1;
        Lost::Retry { first: self.attempts == 1 }
    }

    /// A reconexão marcada, se já é hora. Ela passa a estar em andamento.
    fn due(&mut self, now: Instant) -> Option<Retry> {
        let retry = self.retry.take_if(|retry| now >= retry.due)?;
        self.reconnecting = Some(retry.path.clone());
        Some(retry)
    }

    /// A transmissão voltou a tocar: a conta de tentativas recomeça.
    fn connected(&mut self) {
        self.attempts = 0;
        self.reconnecting = None;
    }

    fn reset(&mut self) {
        self.attempts = 0;
        self.retry = None;
        self.reconnecting = None;
    }

    fn note_position(&mut self, load: u64, position_ms: i64) {
        if self.baseline.is_none_or(|(known, _)| known != load) {
            self.baseline = Some((load, position_ms));
        }
    }

    fn baseline_for(&self, load: u64) -> Option<i64> {
        self.baseline.filter(|(known, _)| *known == load).map(|(_, position)| position)
    }
}

thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

fn with<R>(action: impl FnOnce(&mut Watch) -> R) -> R {
    WATCH.with(|watch| action(&mut watch.borrow_mut()))
}

/// Se o player está com uma transmissão ao vivo do YouTube.
pub fn is_live_video(player: &Player) -> bool {
    player.live && player.path.as_deref().is_some_and(|path| youtube_video_id(path).is_some())
}

/// O que dizer quando a mídia começa: o que a pessoa pediu e, sem pedido, que é uma transmissão ao vivo.
pub fn start_announcement(requested: Option<String>, player: &Player) -> Option<String> {
    requested.or_else(|| is_live_video(player).then(|| tr("Transmissão ao vivo.")))
}

/// A linha da barra de status de quem toca agora: "Ao vivo: nome" numa transmissão, "Tocando: nome" no resto.
pub fn playing_status(player: &Player, name: &str) -> String {
    if is_live_video(player) { tr!("Ao vivo: {name}", name = name) } else { tr!("Tocando: {name}", name = name) }
}

fn player_and_path(app: &App) -> (Player, Option<String>, usize) {
    let state = app.state.borrow();
    (state.player(), state.playing().current_path().map(str::to_owned), state.playing_tab)
}

/// A transmissão parou de chegar. `true` se foi tratada: não vale como fim de faixa.
pub fn stopped(app: &Rc<App>) -> bool {
    let (player, ..) = player_and_path(app);
    if !is_live_video(&player) {
        return false;
    }
    lost(app, player.path.as_deref().unwrap_or_default(), player.load);
    true
}

/// A mídia não abriu ou a transmissão caiu. `true` se era uma transmissão ao vivo e foi tratada.
pub fn failed(app: &Rc<App>) -> bool {
    let (player, current, _) = player_and_path(app);
    let path = match (with(|watch| watch.reconnecting.clone()), is_live_video(&player)) {
        (Some(path), _) => path,
        (None, true) => current.unwrap_or_default(),
        (None, false) => return false,
    };
    lost(app, &path, player.load);
    true
}

/// O endereço da mídia foi localizado. `true` se era uma reconexão e a transmissão já terminou.
pub fn resolved(app: &Rc<App>, path: &str, live: bool) -> bool {
    let reconnecting = with(|watch| watch.reconnecting.as_deref() == Some(path));
    if !reconnecting || live {
        return false;
    }
    finish(app, tr("A transmissão ao vivo terminou."));
    true
}

/// O motivo de a mídia não abrir, em palavras da pessoa: a transmissão marcada ainda não começou.
pub fn explain_failure(detail: &str) -> String {
    if is_not_started_message(detail) {
        tr("Esta transmissão ao vivo ainda não começou.")
    } else {
        detail.to_owned()
    }
}

/// O que diz o tempo de uma transmissão ao vivo. `None` quando ainda não se sabe onde ela começou.
pub fn watching(player: &Player) -> Option<String> {
    let baseline = with(|watch| watch.baseline_for(player.load))?;
    Some(watching_text(player.position_ms?, baseline))
}

fn watching_text(position_ms: i64, baseline_ms: i64) -> String {
    tr!("Transmissão ao vivo. Você está assistindo há {time}.", time = clock((position_ms - baseline_ms).max(0)))
}

fn lost(app: &Rc<App>, path: &str, load: u64) {
    match with(|watch| watch.lost(Instant::now(), path, load)) {
        Lost::Retry { first } => {
            if first {
                app.announce(tr("A conexão com a transmissão ao vivo foi perdida. Reconectando."), Notice::Playback);
            }
            app.status(&tr("Reconectando à transmissão ao vivo..."));
        }
        Lost::GiveUp => finish(app, tr("Não foi possível reconectar à transmissão ao vivo.")),
    }
}

/// A transmissão acabou de vez, ou não deu para reconectar.
fn finish(app: &Rc<App>, message: String) {
    with(Watch::reset);
    let (_, _, tab) = player_and_path(app);
    app.status(&message);
    app.announce(message, Notice::Playback);
    app.refresh_time();
    app.refresh_title();
    app.refresh_list(tab);
}

/// A cada segundo: reabre a transmissão na hora marcada e anota onde a pessoa começou a assistir.
pub fn tick(app: &Rc<App>) {
    let (player, current, tab) = player_and_path(app);
    if let Some(retry) = with(|watch| watch.due(Instant::now())) {
        // Qualquer coisa que a pessoa tenha pedido nesse meio tempo vale mais que a reconexão.
        if current.as_deref() == Some(retry.path.as_str()) && player.load == retry.load {
            let announcement = Some(tr("Conexão com a transmissão ao vivo restabelecida."));
            app.play_current(tab, 0, false, Attempt { announcement, ..Attempt::default() });
        } else {
            with(Watch::reset);
        }
        return;
    }
    if !is_live_video(&player) || player.loading {
        return;
    }
    with(|watch| {
        if watch.reconnecting.as_deref() == player.path.as_deref() {
            watch.connected();
        }
        if let Some(position) = player.position_ms {
            watch.note_position(player.load, position);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn it_reconnects_three_times_and_then_gives_up() {
        let (mut watch, start) = (Watch::default(), Instant::now());
        assert_eq!(watch.lost(start, "a", 1), Lost::Retry { first: true });
        assert_eq!(watch.lost(start, "a", 2), Lost::Retry { first: false });
        assert_eq!(watch.lost(start, "a", 3), Lost::Retry { first: false });
        assert_eq!(watch.lost(start, "a", 4), Lost::GiveUp);
        // Depois de desistir, uma nova queda começa a conta de novo.
        assert_eq!(watch.lost(start, "a", 5), Lost::Retry { first: true });
    }

    #[test]
    fn each_retry_waits_longer() {
        let (mut watch, start) = (Watch::default(), Instant::now());
        for (wait, load) in [(2, 1), (5, 2), (10, 3)] {
            watch.lost(start, "a", load);
            assert_eq!(watch.due(start + seconds(wait) - Duration::from_millis(1)), None);
            let retry = watch.due(start + seconds(wait)).unwrap();
            assert_eq!((retry.path.as_str(), retry.load), ("a", load));
            assert_eq!(watch.reconnecting.as_deref(), Some("a"));
        }
    }

    #[test]
    fn a_reconnection_that_works_clears_the_count() {
        let (mut watch, start) = (Watch::default(), Instant::now());
        watch.lost(start, "a", 1);
        watch.due(start + seconds(2));
        watch.connected();
        assert_eq!((watch.attempts, watch.reconnecting.as_deref()), (0, None));
        assert_eq!(watch.lost(start, "a", 2), Lost::Retry { first: true });
    }

    #[test]
    fn a_failed_reconnection_schedules_the_next_one() {
        let (mut watch, start) = (Watch::default(), Instant::now());
        watch.lost(start, "a", 1);
        watch.due(start + seconds(2));
        assert_eq!(watch.lost(start + seconds(2), "a", 2), Lost::Retry { first: false });
        assert_eq!(watch.reconnecting, None);
        assert!(watch.due(start + seconds(6)).is_none());
        assert!(watch.due(start + seconds(7)).is_some());
    }

    #[test]
    fn the_watching_time_counts_from_where_the_player_joined() {
        let mut watch = Watch::default();
        assert_eq!(watch.baseline_for(7), None);
        watch.note_position(7, 90_000);
        watch.note_position(7, 95_000);
        assert_eq!(watch.baseline_for(7), Some(90_000));
        // Outra conexão mede o próprio tempo.
        watch.note_position(8, 3_000);
        assert_eq!((watch.baseline_for(7), watch.baseline_for(8)), (None, Some(3_000)));
        assert_eq!(watching_text(125_000, 90_000), "Transmissão ao vivo. Você está assistindo há 0:35.");
        assert_eq!(watching_text(10_000, 90_000), "Transmissão ao vivo. Você está assistindo há 0:00.");
    }

    #[test]
    fn a_scheduled_broadcast_has_its_own_message() {
        assert_eq!(
            explain_failure("This live event will begin in 3 hours"),
            "Esta transmissão ao vivo ainda não começou."
        );
        assert_eq!(explain_failure("Premieres in 10 minutes"), "Esta transmissão ao vivo ainda não começou.");
        assert_eq!(explain_failure("Video unavailable"), "Video unavailable");
    }

    fn player(live: bool, path: &str) -> Player {
        Player { live, path: Some(path.to_owned()), ..Player::default() }
    }

    #[test]
    fn only_a_youtube_live_is_followed() {
        assert!(is_live_video(&player(true, "https://www.youtube.com/watch?v=dQw4w9WgXcQ")));
        assert!(!is_live_video(&player(false, "https://www.youtube.com/watch?v=dQw4w9WgXcQ")));
        assert!(!is_live_video(&player(true, "http://radio.example/stream")));
        assert!(!is_live_video(&Player { live: true, ..Player::default() }));
    }

    #[test]
    fn a_live_stream_is_announced_and_shown_as_live_unless_the_person_asked_for_something_else() {
        let live = player(true, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        let recorded = player(false, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(start_announcement(None, &live).as_deref(), Some("Transmissão ao vivo."));
        assert_eq!(start_announcement(Some("Tocando Jornal.".to_owned()), &live).as_deref(), Some("Tocando Jornal."));
        assert_eq!(start_announcement(None, &recorded), None);
        assert_eq!(playing_status(&live, "Jornal"), "Ao vivo: Jornal");
        assert_eq!(playing_status(&recorded, "Aula"), "Tocando: Aula");
    }
}
