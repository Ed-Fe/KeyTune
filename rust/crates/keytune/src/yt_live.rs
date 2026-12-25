//! KeyTube: chat ao vivo, notificações, inscrições e transmissões ao vivo.
//!
//! As listas e os diálogos moram em `online::yt_live_tab`. Aqui ficam os comandos de menu e o que
//! roda sozinho: o acompanhamento do chat aberto e a consulta das notificações da conta.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use keytune_net::yt_notifications::{self as notifications, Notification};
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::background::Release;
use crate::online::yt_live_tab;
use crate::sounds::Sound;
use crate::yt_live_toast;

/// A primeira consulta vem logo, sem esperar o intervalo inteiro.
const FIRST_CHECK: Duration = Duration::from_secs(45);
/// Uma consulta que não responde em tanto tempo é dada como perdida, e outra pode começar.
const STUCK_AFTER: Duration = Duration::from_secs(180);

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    match command {
        "media_live_chat" => yt_live_tab::open_current_media_chat(app),
        "open_youtube_notifications" => yt_live_tab::open_notifications(app),
        _ => return false,
    }
    true
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(app: &Rc<App>) {
    app.every(1000, tick);
}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {
    yt_live_toast::close();
}

/// A cada segundo: o chat aberto pede o que é novo, a caixa de notificações é consultada na hora e a
/// transmissão ao vivo que tocava é reaberta se caiu.
fn tick(app: &Rc<App>) {
    yt_live_tab::follow_chat(app);
    check_notifications(app);
    crate::yt_live_stream::tick(app);
}

// ---- Quando consultar a caixa -----------------------------------------------

/// O que fazer num instante do relógio.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Check,
}

/// O calendário das consultas: uma por vez, com o intervalo que as preferências pedem.
#[derive(Debug, Default)]
struct Schedule {
    next: Option<Instant>,
    /// O intervalo com que a próxima foi marcada; `None` enquanto o aviso está desligado.
    interval: Option<Duration>,
    /// Desde quando uma consulta está em andamento.
    running_since: Option<Instant>,
}

impl Schedule {
    fn step(&mut self, now: Instant, interval: Option<Duration>) -> Step {
        let Some(interval) = interval else {
            // Desligado: nada marcado, e ao ligar de novo a primeira consulta vem logo.
            self.next = None;
            self.interval = None;
            return Step::Wait;
        };
        if let Some(since) = self.running_since {
            if now.saturating_duration_since(since) < STUCK_AFTER {
                return Step::Wait;
            }
            // A consulta nunca respondeu: dá-se por perdida e a próxima vem depois de um intervalo.
            self.running_since = None;
            self.next = Some(now + interval);
            return Step::Wait;
        }
        if self.interval != Some(interval) {
            let first = self.interval.is_none();
            self.interval = Some(interval);
            self.next = Some(now + if first { interval.min(FIRST_CHECK) } else { interval });
            return Step::Wait;
        }
        match self.next {
            Some(next) if now >= next => {
                self.running_since = Some(now);
                self.next = None;
                Step::Check
            }
            _ => Step::Wait,
        }
    }

    /// A consulta terminou, bem ou mal: a próxima vem depois de um intervalo.
    fn finished(&mut self, now: Instant, interval: Option<Duration>) {
        self.running_since = None;
        self.next = interval.map(|interval| now + interval);
        self.interval = interval;
    }
}

/// De quanto em quanto tempo a caixa é consultada; `None` com o aviso desligado.
fn interval_of(minutes: i64, youtubejs: bool) -> Option<Duration> {
    let minutes = u64::try_from(minutes).ok().filter(|minutes| *minutes > 0)?;
    youtubejs.then(|| Duration::from_secs(minutes * 60))
}

fn current_interval(app: &App) -> Option<Duration> {
    let state = app.state.borrow();
    let settings = &state.settings;
    interval_of(settings.int("youtube_notification_check_minutes"), settings.bool("youtube_music_use_youtubejs"))
}

thread_local! {
    static SCHEDULE: RefCell<Schedule> = RefCell::default();
}

fn check_notifications(app: &Rc<App>) {
    let interval = current_interval(app);
    let step = SCHEDULE.with(|schedule| schedule.borrow_mut().step(Instant::now(), interval));
    if step == Step::Wait {
        return;
    }
    let Some(account) = app.account() else {
        SCHEDULE.with(|schedule| schedule.borrow_mut().finished(Instant::now(), interval));
        return;
    };
    yt_live_tab::sync_locale(app);
    let locale = yt_live_tab::locale();
    let scope = notifications::scope_of(Some(&account));
    // A caixa é lida e comparada com o que já foi avisado fora da tela: o arquivo é lido e gravado ali.
    let work = move || {
        let found = notifications::page(0, notifications::CHECK_COUNT, &account, &locale)?.items;
        let store = yt_live_tab::store();
        let message = alert_text(store.has_baseline(&scope), &store.seen_ids(&scope), &found);
        let ids: Vec<String> = found.iter().map(|notification| notification.id.clone()).collect();
        store.remember(&scope, &ids);
        Ok::<_, String>(message)
    };
    // Se a consulta quebrar, a próxima ainda precisa acontecer: o agendamento não pode ficar "em curso".
    let release = Release::app(|app| {
        let interval = current_interval(app);
        SCHEDULE.with(|schedule| schedule.borrow_mut().finished(Instant::now(), interval));
    });
    app.in_background("notificacoes", work, move |app, found| {
        release.now();
        // Uma consulta que falhou fica para a próxima vez.
        if let Ok(Some(message)) = found {
            alert(app, message);
        }
    });
}

// ---- O que avisar -----------------------------------------------------------

/// O texto do aviso, se há notificação que ainda não foi avisada. Na primeira consulta de todas só se
/// toma nota do que já estava na caixa.
fn alert_text(has_baseline: bool, seen: &HashSet<String>, found: &[Notification]) -> Option<String> {
    let new = if has_baseline { notifications::unseen(found, seen) } else { Vec::new() };
    let message = notifications::new_message(&new);
    (!message.is_empty()).then_some(message)
}

/// Diz que chegou notificação nova: o som do KeyTune e o texto, na voz ou na central do Windows.
fn alert(app: &Rc<App>, message: String) {
    app.status(&message);
    // O som do KeyTune toca sempre, dentro ou fora da janela.
    app.play_sound(Sound::Notification);
    // Com o KeyTune em segundo plano o texto vai em silêncio para o Windows: fica na central de
    // notificações e o leitor de tela o lê de lá, sem falar duas vezes.
    if goes_to_windows(app) && yt_live_toast::show(&tr("Notificações do YouTube"), &message, on_toast_click) {
        return;
    }
    app.announce(message, Notice::Notifications);
}

fn goes_to_windows(app: &App) -> bool {
    let wanted = app.state.borrow().settings.bool("youtube_notification_windows_toast");
    wanted && hidden_or_inactive(app.ui.frame.is_shown(), app.ui.frame.is_iconized(), app.active.get())
}

/// O aviso vai para o Windows quando a janela não está à vista: escondida, minimizada ou sem o foco.
fn hidden_or_inactive(shown: bool, iconized: bool, active: bool) -> bool {
    !shown || iconized || !active
}

/// Clicar na notificação do Windows traz o KeyTune para a frente e abre a caixa.
fn on_toast_click(app: &Rc<App>) {
    app.bring_to_front();
    yt_live_tab::open_notifications(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(id: &str, title: &str) -> Notification {
        Notification {
            id: id.to_owned(),
            title: title.to_owned(),
            published: String::new(),
            read: false,
            video_id: String::new(),
            comment_id: String::new(),
        }
    }

    fn seen(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn the_first_check_comes_before_the_whole_interval() {
        let (mut schedule, start) = (Schedule::default(), Instant::now());
        let hour = Some(Duration::from_secs(3600));
        assert_eq!(schedule.step(start, hour), Step::Wait);
        assert_eq!(schedule.step(start + Duration::from_secs(44), hour), Step::Wait);
        assert_eq!(schedule.step(start + Duration::from_secs(45), hour), Step::Check);
        // Com uma consulta em andamento, nenhuma outra começa.
        assert_eq!(schedule.step(start + Duration::from_secs(46), hour), Step::Wait);
    }

    #[test]
    fn a_check_that_never_answers_does_not_stop_the_next_ones() {
        let (mut schedule, start) = (Schedule::default(), Instant::now());
        let interval = Some(Duration::from_secs(300));
        schedule.step(start, interval);
        let now = start + Duration::from_secs(45);
        assert_eq!(schedule.step(now, interval), Step::Check);
        assert_eq!(schedule.step(now + Duration::from_secs(179), interval), Step::Wait);
        // Nada voltou: depois de um tempo a consulta é dada como perdida e se marca outra.
        let lost = now + Duration::from_secs(180);
        assert_eq!(schedule.step(lost, interval), Step::Wait);
        assert_eq!(schedule.step(lost + Duration::from_secs(300), interval), Step::Check);
    }

    #[test]
    fn a_short_interval_is_not_stretched_to_the_first_delay() {
        let (mut schedule, start) = (Schedule::default(), Instant::now());
        let short = Some(Duration::from_secs(10));
        assert_eq!(schedule.step(start, short), Step::Wait);
        assert_eq!(schedule.step(start + Duration::from_secs(10), short), Step::Check);
    }

    #[test]
    fn the_next_check_waits_one_interval_after_the_last() {
        let (mut schedule, start) = (Schedule::default(), Instant::now());
        let interval = Some(Duration::from_secs(900));
        schedule.step(start, interval);
        let now = start + Duration::from_secs(45);
        assert_eq!(schedule.step(now, interval), Step::Check);
        schedule.finished(now, interval);
        assert_eq!(schedule.step(now + Duration::from_secs(899), interval), Step::Wait);
        assert_eq!(schedule.step(now + Duration::from_secs(900), interval), Step::Check);
    }

    #[test]
    fn turning_it_off_cancels_and_turning_it_on_starts_again() {
        let (mut schedule, start) = (Schedule::default(), Instant::now());
        let interval = Some(Duration::from_secs(900));
        schedule.step(start, interval);
        assert_eq!(schedule.step(start + Duration::from_secs(3600), None), Step::Wait);
        let later = start + Duration::from_secs(4000);
        assert_eq!(schedule.step(later, interval), Step::Wait);
        assert_eq!(schedule.step(later + Duration::from_secs(45), interval), Step::Check);
    }

    #[test]
    fn a_new_interval_replaces_the_one_waiting() {
        let (mut schedule, start) = (Schedule::default(), Instant::now());
        schedule.step(start, Some(Duration::from_secs(900)));
        let later = start + Duration::from_secs(10);
        let longer = Some(Duration::from_secs(3600));
        assert_eq!(schedule.step(later, longer), Step::Wait);
        assert_eq!(schedule.step(later + Duration::from_secs(60), longer), Step::Wait);
        assert_eq!(schedule.step(later + Duration::from_secs(3600), longer), Step::Check);
    }

    #[test]
    fn the_interval_comes_from_minutes_and_needs_youtubejs() {
        assert_eq!(interval_of(15, true), Some(Duration::from_secs(900)));
        assert_eq!(interval_of(0, true), None);
        assert_eq!(interval_of(-5, true), None);
        assert_eq!(interval_of(15, false), None);
    }

    #[test]
    fn the_first_check_only_takes_note() {
        let found = [notification("a", "Vídeo novo")];
        assert_eq!(alert_text(false, &seen(&[]), &found), None);
    }

    #[test]
    fn only_what_was_not_seen_is_announced() {
        let found = [notification("c", "Terceiro"), notification("b", "Segundo"), notification("a", "Primeiro")];
        assert_eq!(alert_text(true, &seen(&["a", "b", "c"]), &found), None);
        assert_eq!(
            alert_text(true, &seen(&["a", "b"]), &found).as_deref(),
            Some("Nova notificação do YouTube: Terceiro")
        );
        assert_eq!(
            alert_text(true, &seen(&["a"]), &found).as_deref(),
            Some("2 novas notificações do YouTube. A mais recente: Terceiro")
        );
    }

    #[test]
    fn the_windows_notice_is_for_a_window_out_of_sight() {
        assert!(!hidden_or_inactive(true, false, true));
        assert!(hidden_or_inactive(false, false, true));
        assert!(hidden_or_inactive(true, true, true));
        assert!(hidden_or_inactive(true, false, false));
    }
}
