//! SponsorBlock durante a reprodução: pula, silencia ou avisa os trechos marcados
//! num vídeo do YouTube e, se a pessoa quiser, contribui com trechos e votos.
//!
//! A decisão de cada instante está em `machine`; aqui ficam o som, os avisos e a rede.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::yt_sponsorblock::{self as sponsorblock, Segment};

use super::machine::{self, MINIMUM_SUBMITTED_SECONDS, Step, Tracker};
use crate::app::{App, Notice};
use crate::dialogs;
use crate::sounds::Sound;

/// De quanto em quanto tempo se confere a posição. Um trecho que começa é
/// pulado em até este tempo, então quanto menor, menos dele se ouve.
const TICK_MS: i32 = 250;

#[derive(Default)]
struct Session {
    tracker: Option<Tracker>,
    next_generation: u64,
    /// O trecho que está silenciando o som.
    muted: Option<Segment>,
    /// O último trecho que entrou em ação, e em que vídeo: é dele o voto e o desfazer.
    last: Option<(String, Segment)>,
    /// O início que a pessoa marcou, e em que vídeo.
    marked_start: Option<(String, f64)>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::default();
}

/// Mexe no estado. A conta é curta: nada de falar nem de tocar aqui dentro.
fn with_session<R>(action: impl FnOnce(&mut Session) -> R) -> R {
    SESSION.with(|session| action(&mut session.borrow_mut()))
}

/// As preferências do SponsorBlock. `None` quando ele está desligado.
struct Config {
    categories: Vec<String>,
    notify: bool,
    contribute: bool,
}

impl Config {
    fn read(app: &App) -> Option<Self> {
        let state = app.state.borrow();
        let settings = &state.settings;
        settings.bool("sponsorblock_enabled").then(|| Self {
            categories: sponsorblock::normalize_categories(&settings.list("sponsorblock_categories")),
            notify: settings.text("sponsorblock_mode") == sponsorblock::MODE_NOTIFY,
            contribute: settings.bool("sponsorblock_contribute"),
        })
    }
}

fn contribution_enabled(app: &App) -> bool {
    app.state.borrow().settings.bool("sponsorblock_contribute")
}

/// O que está tocando agora, no que interessa ao SponsorBlock.
struct Playing {
    /// Vazio quando a mídia não é um vídeo do YouTube.
    video_id: String,
    seconds: Option<f64>,
    duration: f64,
}

impl Playing {
    fn read(app: &App) -> Self {
        let player = app.state.borrow().player();
        Self {
            video_id: player.path.as_deref().and_then(youtube_video_id).unwrap_or_default().to_owned(),
            seconds: player.position_ms.filter(|ms| *ms >= 0).map(|ms| ms as f64 / 1000.0),
            duration: player.duration_ms.filter(|ms| *ms > 0).map_or(0.0, |ms| ms as f64 / 1000.0),
        }
    }
}

fn to_ms(seconds: f64) -> i64 {
    (seconds * 1000.0) as i64
}

pub fn start(app: &Rc<App>) {
    app.every(TICK_MS, tick);
}

pub fn stop(app: &App) {
    end_mute(app);
    with_session(|session| *session = Session::default());
}

/// Trata um comando do SponsorBlock. `false` se não é um deles.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    match command {
        "sponsorblock_skip" => skip_pending(app),
        "sponsorblock_undo" => undo(app),
        "sponsorblock_mark_start" => mark_start(app),
        "sponsorblock_submit" => submit(app),
        "sponsorblock_vote_up" => vote(app, true),
        "sponsorblock_vote_down" => vote(app, false),
        _ => return false,
    }
    true
}

// A reprodução

fn tick(app: &Rc<App>) {
    let Some(config) = Config::read(app) else {
        // Desligado: o som volta e o que se sabia do vídeo é esquecido.
        end_mute(app);
        with_session(|session| session.tracker = None);
        return;
    };
    let playing = Playing::read(app);
    // Outro vídeo, ou outras categorias: recomeça do zero.
    let fresh = with_session(|session| {
        if session.tracker.as_ref().is_some_and(|tracker| tracker.is_for(&playing.video_id, &config.categories)) {
            return false;
        }
        session.next_generation += 1;
        session.tracker = Some(Tracker::new(session.next_generation, &playing.video_id, &config.categories));
        true
    });
    if fresh {
        end_mute(app);
    }
    let retry =
        with_session(|session| session.tracker.as_ref().is_some_and(|tracker| tracker.retry_due(Instant::now())));
    if (fresh && !playing.video_id.is_empty()) || retry {
        fetch(app);
    }
    update_mute(app, playing.seconds);
    let Some(position) = playing.seconds else { return };
    let step =
        with_session(|session| session.tracker.as_mut().and_then(|tracker| tracker.step(position, config.notify)));
    if let Some(step) = step {
        run_step(app, step, &playing.video_id, config.contribute);
    }
}

/// Busca os trechos do vídeo atual fora da tela.
fn fetch(app: &Rc<App>) {
    let request = with_session(|session| {
        let tracker = session.tracker.as_mut()?;
        tracker.start_fetch();
        Some((tracker.generation, tracker.video_id().to_owned(), tracker.categories().to_vec()))
    });
    let Some((generation, video_id, categories)) = request else { return };
    let work = move || sponsorblock::fetch_segments(&video_id, &categories);
    app.in_background("sponsorblock", work, move |_, found| {
        with_session(|session| {
            // Uma resposta de outro vídeo, ou de antes de mudarem as categorias, não vale.
            if let Some(tracker) = session.tracker.as_mut().filter(|tracker| tracker.generation == generation) {
                tracker.fetched(found, Instant::now());
            }
        });
    });
}

fn run_step(app: &Rc<App>, step: Step, video_id: &str, contribute: bool) {
    let (Step::Skip(segment) | Step::Mute(segment) | Step::Notify(segment)) = &step;
    let segment = segment.clone();
    with_session(|session| session.last = Some((video_id.to_owned(), segment.clone())));
    let category = sponsorblock::category_label(&segment.category);
    match step {
        Step::Notify(_) => {
            let end = sponsorblock::format_time(segment.end);
            app.announce(
                tr!("Trecho de {category} aqui, até {end}.", category = category, end = end),
                Notice::TrackChange,
            );
        }
        Step::Mute(_) => start_mute(app, segment, &category, contribute),
        Step::Skip(_) => skip_segment(app, &segment, contribute),
    }
}

fn skip_segment(app: &Rc<App>, segment: &Segment, contribute: bool) {
    app.seek_to(to_ms(segment.end));
    app.play_sound(Sound::SegmentSkipped);
    let category = sponsorblock::category_label(&segment.category);
    app.announce(tr!("Trecho pulado: {category}.", category = category), Notice::TrackChange);
    report(app, segment, contribute);
}

/// Conta o pulo ao SponsorBlock, para os autores verem que o trecho ajudou.
fn report(app: &App, segment: &Segment, contribute: bool) {
    if contribute && !segment.uuid.is_empty() {
        let uuid = segment.uuid.clone();
        app.in_background("sponsorblock-skip", move || sponsorblock::report_skip(&uuid), |_, ()| {});
    }
}

// Trechos de silenciar: o som volta ao sair do trecho, ao trocar de mídia ou ao desligar.

fn set_gain(app: &App, gain: f64) {
    if let Some(deck) = &mut app.state.borrow_mut().deck {
        deck.set_gain(gain);
    }
}

fn start_mute(app: &Rc<App>, segment: Segment, category: &str, contribute: bool) {
    end_mute(app);
    set_gain(app, 0.0);
    app.announce(tr!("Trecho silenciado: {category}.", category = category), Notice::TrackChange);
    report(app, &segment, contribute);
    with_session(|session| session.muted = Some(segment));
}

fn update_mute(app: &App, position: Option<f64>) {
    match with_session(|session| session.muted.clone()) {
        // Repetido a cada conferida: se o locutor mexeu no volume, o silêncio volta.
        Some(segment) if machine::still_inside(&segment, position) => set_gain(app, 0.0),
        Some(_) => end_mute(app),
        None => {}
    }
}

fn end_mute(app: &App) {
    if with_session(|session| session.muted.take()).is_some() {
        set_gain(app, 1.0);
    }
}

// Comandos de uso: pular quando só avisado e desfazer um pulo.

fn skip_pending(app: &Rc<App>) {
    let position = Playing::read(app).seconds;
    let segment =
        position.and_then(|position| with_session(|session| session.tracker.as_mut()?.take_pending(position)));
    match segment {
        Some(segment) => skip_segment(app, &segment, contribution_enabled(app)),
        None => app.announce(tr("Não há trecho do SponsorBlock para pular agora."), Notice::Errors),
    }
}

/// O último trecho que entrou em ação, se foi neste vídeo.
fn last_here(video_id: &str) -> Option<Segment> {
    with_session(|session| session.last.clone())
        .filter(|(id, _)| !video_id.is_empty() && id == video_id)
        .map(|(_, segment)| segment)
}

fn undo(app: &Rc<App>) {
    let Some(segment) = last_here(&Playing::read(app).video_id) else {
        return app.announce(tr("Nenhum trecho do SponsorBlock foi pulado nesta mídia."), Notice::Errors);
    };
    // O trecho continua tratado: voltar a ele não o pula nem silencia de novo.
    end_mute(app);
    app.seek_to(to_ms(segment.start));
    let category = sponsorblock::category_label(&segment.category);
    app.announce(tr!("De volta ao início do trecho de {category}.", category = category), Notice::TrackChange);
}

// Contribuição: marcar e enviar trechos novos, votar nos existentes.

/// O id do vídeo atual, ou `None` depois de explicar por que não dá para contribuir.
fn contribution_target(app: &App) -> Option<String> {
    if !contribution_enabled(app) {
        let text = tr("Para ajudar o SponsorBlock, ative a opção em Preferências, guia KeyTube, grupo SponsorBlock.");
        app.announce(text, Notice::Errors);
        return None;
    }
    let video_id = Playing::read(app).video_id;
    if video_id.is_empty() {
        app.announce(tr("A mídia atual não é um vídeo do YouTube."), Notice::Errors);
        return None;
    }
    Some(video_id)
}

/// O id privado da pessoa no SponsorBlock. Nasce no primeiro uso e fica nas preferências.
fn user_id(app: &App) -> String {
    let saved = app.state.borrow().settings.text("sponsorblock_user_id").to_owned();
    if !saved.is_empty() {
        return saved;
    }
    let id = sponsorblock::generate_user_id();
    app.set_setting("sponsorblock_user_id", id.clone());
    id
}

fn mark_start(app: &Rc<App>) {
    let Some(video_id) = contribution_target(app) else { return };
    let Some(position) = Playing::read(app).seconds else {
        return app.announce(tr("Aguarde o carregamento da mídia."), Notice::Errors);
    };
    with_session(|session| session.marked_start = Some((video_id, position)));
    let time = sponsorblock::format_time(position);
    app.announce(tr!("Início do trecho marcado em {time}.", time = time), Notice::TrackChange);
}

fn submit(app: &Rc<App>) {
    let Some(video_id) = contribution_target(app) else { return };
    // A duração é lida já: com a janela aberta a mídia pode avançar para a próxima.
    let playing = Playing::read(app);
    let Some(end) = playing.seconds else {
        return app.announce(tr("Aguarde o carregamento da mídia."), Notice::Errors);
    };
    let marked = with_session(|session| session.marked_start.clone());
    let Some((_, start)) = marked.filter(|(id, _)| *id == video_id) else {
        return app.announce(tr("Marque primeiro o início do trecho neste vídeo."), Notice::Errors);
    };
    if end - start < MINIMUM_SUBMITTED_SECONDS {
        return app.announce(tr("O fim do trecho precisa vir depois do início marcado."), Notice::Errors);
    }
    let labels: Vec<String> =
        sponsorblock::CATEGORIES.iter().map(|category| sponsorblock::category_label(category)).collect();
    let label = tr!(
        "Trecho de {start} a {end}. Categoria:",
        start = sponsorblock::format_time(start),
        end = sponsorblock::format_time(end)
    );
    let Some(row) = dialogs::choose(&app.ui.frame, &tr("Enviar trecho ao SponsorBlock"), &label, &labels, 0) else {
        return;
    };
    let category = sponsorblock::CATEGORIES[row];
    let user = user_id(app);
    with_session(|session| session.marked_start = None);
    app.announce(tr("Enviando o trecho..."), Notice::Progress);
    let duration = playing.duration;
    let work = move || sponsorblock::submit_segment(&video_id, &user, start, end, category, duration);
    app.in_background("sponsorblock-submit", work, |app, result| {
        let message = match result {
            Ok(()) => tr("Trecho enviado ao SponsorBlock. Obrigado por ajudar!"),
            Err(message) => message,
        };
        app.announce(message, Notice::Answer);
    });
}

fn vote(app: &Rc<App>, upvote: bool) {
    let Some(video_id) = contribution_target(app) else { return };
    let Some(segment) = last_here(&video_id).filter(|segment| !segment.uuid.is_empty()) else {
        return app.announce(tr("Nenhum trecho do SponsorBlock passou nesta mídia para votar."), Notice::Errors);
    };
    let user = user_id(app);
    let work = move || sponsorblock::vote_segment(&segment.uuid, &user, upvote);
    app.in_background("sponsorblock-vote", work, |app, result| {
        let message = match result {
            Ok(()) => tr("Voto registrado. Obrigado por ajudar!"),
            Err(message) => message,
        };
        app.announce(message, Notice::Answer);
    });
}
