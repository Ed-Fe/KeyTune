//! Os comandos do AutoDJ: ligar e desligar, iniciar e encerrar a sessão, as
//! ações do painel e a janela da playlist (`frames/autodj.py`).

use std::rc::Rc;

use keytune_core::i18n::{fill, tr};
use keytune_core::tr;
use keytune_net::youtube::Stop;
use keytune_tasks::ffmpeg::{self, Ffmpeg};

use super::panel::{self, Action};
use super::prepare;
use super::session;
use super::settings;
use super::state;
use super::view;
use crate::app::{App, Attempt, Notice};
use crate::dialogs;

fn no_session(app: &App) {
    app.announce(tr("Nenhuma sessão AutoDJ está ativa nesta aba."), Notice::Errors);
}

/// A aba à vista, se é uma sessão AutoDJ. Senão avisa.
fn session_tab(app: &App) -> Option<usize> {
    let tab = app.visible_tab();
    let is_session = {
        let state = app.state.borrow();
        state.tabs.get(tab).is_some_and(|found| found.is_playlist() && session::is_session(&found.playlist))
    };
    if !is_session {
        no_session(app);
        return None;
    }
    Some(tab)
}

pub fn press(app: &Rc<App>, action: Action) {
    match action {
        Action::ReplaceNext => replace_next(app),
        Action::Recalculate => recalculate(app),
        Action::TogglePreparation => toggle_preparation(app),
        Action::Stop => stop_session(app),
    }
}

// FFmpeg: a análise decodifica o áudio com ele.

// Frases que só existem na versão em Rust: o Python pedia bibliotecas, não o FFmpeg.
const MISSING_FFMPEG: &str =
    "O AutoDJ precisa do FFmpeg para analisar as músicas, e ele não foi encontrado. Instale-o e tente de novo.";
const INSTALL_QUESTION: &str = "Para analisar as músicas, o AutoDJ precisa do FFmpeg, que não foi encontrado. Ele será baixado das versões oficiais (cerca de {size} MB) e guardado na pasta de recursos do KeyTune.\n\nDeseja instalar o FFmpeg e usar o AutoDJ agora?";

/// Garante o FFmpeg e só então roda `then`. Se faltar, oferece instalar.
fn ensure_ffmpeg(app: &Rc<App>, then: impl FnOnce(&Rc<App>) + 'static) {
    let storage = app.storage.clone();
    app.in_background(
        "autodj-ffmpeg",
        move || Ffmpeg::find(&storage).is_some(),
        move |app, found| {
            if found {
                then(app);
                return;
            }
            if !ffmpeg::can_install() {
                app.announce(tr(MISSING_FFMPEG), Notice::Errors);
                return;
            }
            let question = fill(&tr(INSTALL_QUESTION), &[("size", &ffmpeg::DOWNLOAD_MB.to_string())]);
            if !dialogs::confirm(&app.ui.frame, &tr("FFmpeg necessário"), &question) {
                app.announce(tr(MISSING_FFMPEG), Notice::Errors);
                return;
            }
            install_ffmpeg(app, then);
        },
    );
}

fn install_ffmpeg(app: &Rc<App>, then: impl FnOnce(&Rc<App>) + 'static) {
    if state::with(|shared| shared.installing.is_some()) {
        return;
    }
    let stop = Stop::default();
    state::with(|shared| shared.installing = Some(stop.clone()));
    app.announce(tr("Instalando o FFmpeg..."), Notice::Progress);
    let storage = app.storage.clone();
    app.in_background(
        "autodj-install",
        move || crate::tasks::prepare_ffmpeg(&storage, true, &stop),
        move |app, result| {
            state::with(|shared| shared.installing = None);
            match result {
                Ok(Some(_)) => then(app),
                Ok(None) => app.announce(tr(MISSING_FFMPEG), Notice::Errors),
                Err(error) => app.announce(error, Notice::Errors),
            }
        },
    );
}

// Ligar e desligar

pub fn toggle(app: &Rc<App>) {
    let enabled = app.state.borrow().settings.bool("autodj_enabled");
    // O menu já virou a marca sozinho: só vale a que a preferência confirmar.
    app.check_menu("toggle_autodj", enabled);
    if enabled {
        set_enabled(app, false);
    } else {
        ensure_ffmpeg(app, |app| set_enabled(app, true));
    }
}

fn set_enabled(app: &Rc<App>, enabled: bool) {
    if enabled {
        // Sem isto a preferência volta a desligada: o FFmpeg já está à mão.
        app.set_setting("autodj_optional_resources_confirmed", true);
    }
    app.set_setting("autodj_enabled", enabled);
    state::discard_transitions(None);
    app.check_menu("toggle_autodj", enabled);
    app.apply_filters();
    let status = tr(if enabled { "ativado" } else { "desativado" });
    let mut message = tr!("AutoDJ {status}.", status = status);
    let own = {
        let state = app.state.borrow();
        state
            .tabs
            .get(app.visible_tab())
            .filter(|found| found.is_playlist())
            .and_then(|found| found.playlist.autodj.enabled.map(|own| (own, found.playlist.title.clone())))
    };
    if let Some((own, title)) = own.filter(|(own, _)| *own != enabled) {
        // O menu muda o padrão; a playlist à vista continua com o dela.
        let own_status = tr(if own { "ligado" } else { "desligado" });
        message.push(' ');
        message.push_str(&tr!(
            "A playlist {title} continua com o AutoDJ {status}.",
            title = title,
            status = own_status
        ));
    }
    app.announce(message, Notice::State);
    app.status(&tr!("AutoDJ: {status}.", status = status));
    view::refresh_all(app);
}

// Sessão

fn start_error(app: &App) -> Option<String> {
    let busy = session::Busy {
        installing: state::with(|shared| shared.installing.is_some()),
        loading: crate::files::adding_to_playlist(),
    };
    let state = app.state.borrow();
    let found = state.tabs.get(app.visible_tab()).filter(|found| found.is_playlist());
    match found {
        Some(found) => {
            let effective = settings::resolve(&state.settings, &found.playlist.autodj);
            session::start_error(effective.enabled, found.playlist.autodj.enabled, Some(&found.playlist), busy)
        }
        None => session::start_error(state.settings.bool("autodj_enabled"), None, None, busy),
    }
}

pub fn start_session(app: &Rc<App>) {
    if let Some(error) = start_error(app) {
        app.status(&error);
        app.announce(error, Notice::Errors);
        return;
    }
    ensure_ffmpeg(app, begin_session);
}

fn begin_session(app: &Rc<App>) {
    // Enquanto o FFmpeg era instalado, a aba pode ter mudado.
    if let Some(error) = start_error(app) {
        app.status(&error);
        app.announce(error, Notice::Errors);
        return;
    }
    let source = app.state.borrow().tabs[app.visible_tab()].playlist.clone();
    let tab = app.add_silent_tab();
    session::begin(&mut app.state.borrow_mut().tabs[tab].playlist, &source);
    app.refresh_tab_title(tab);
    app.show_tab(tab, false);
    let announcement = tr("Sessão AutoDJ iniciada. A sequência será preparada em segundo plano.");
    // Com a faixa da sessão já tocando, a música segue de onde estava, só que agora na sessão. Senão ela
    // passa pelo caminho normal de tocar: uma mídia longa volta de onde parou.
    if !app.continue_in(tab, announcement.clone()) {
        let start_ms = app.resume_position(tab);
        app.play_current(tab, start_ms, false, Attempt { announcement: Some(announcement), ..Attempt::default() });
    }
    super::jobs::maybe_fill(app, tab);
    view::refresh(app, tab);
    super::update_menu(app);
}

pub fn stop_session(app: &Rc<App>) {
    let Some(tab) = session_tab(app) else { return };
    let key = panel::key(&app.state.borrow().tabs[tab].rows);
    state::cancel_fill(key);
    session::end(&mut app.state.borrow_mut().tabs[tab].playlist);
    app.refresh_tab_title(tab);
    app.refresh_list(tab);
    view::refresh(app, tab);
    super::update_menu(app);
    app.announce(tr("Sessão AutoDJ encerrada. A sequência preparada foi preservada como playlist."), Notice::State);
}

pub fn replace_next(app: &Rc<App>) {
    use keytune_core::playlist::Direction;
    let Some(tab) = session_tab(app) else { return };
    let key = panel::key(&app.state.borrow().tabs[tab].rows);
    let (next, alternatives) = {
        let state = app.state.borrow();
        let playlist = &state.tabs[tab].playlist;
        let next = playlist.peek(Direction::Next, false);
        let alternatives: Vec<String> =
            session::remaining(playlist).into_iter().filter(|path| Some(path) != next.as_ref()).collect();
        (next, alternatives)
    };
    let Some(next) = next.filter(|_| !alternatives.is_empty()) else {
        app.announce(tr("Não há outra faixa disponível para substituir a próxima."), Notice::Errors);
        return;
    };
    state::cancel_fill(key);
    {
        let mut state = app.state.borrow_mut();
        let playlist = &mut state.tabs[tab].playlist;
        if !session::remove_prepared(playlist, std::slice::from_ref(&next)) {
            return;
        }
        let mut remaining = alternatives;
        remaining.push(next);
        session::set_remaining(playlist, &remaining);
    }
    state::discard_transitions(None);
    app.refresh_list(tab);
    app.announce(tr("Escolhendo outra próxima faixa."), Notice::Progress);
    super::jobs::maybe_fill(app, tab);
    view::refresh(app, tab);
}

pub fn recalculate(app: &Rc<App>) {
    let Some(tab) = session_tab(app) else { return };
    let key = panel::key(&app.state.borrow().tabs[tab].rows);
    let (prepared, remaining) = {
        let state = app.state.borrow();
        let playlist = &state.tabs[tab].playlist;
        (session::prepared(playlist), session::remaining(playlist))
    };
    if prepared.is_empty() && remaining.is_empty() {
        app.announce(tr("Não há faixas restantes para recalcular a sequência."), Notice::Errors);
        return;
    }
    state::cancel_fill(key);
    {
        let mut state = app.state.borrow_mut();
        let playlist = &mut state.tabs[tab].playlist;
        session::remove_prepared(playlist, &prepared);
        let mut combined = remaining;
        combined.extend(prepared);
        let mut seen = std::collections::HashSet::new();
        combined.retain(|path| seen.insert(path.clone()));
        session::set_remaining(playlist, &combined);
    }
    state::discard_transitions(None);
    app.refresh_list(tab);
    app.announce(tr("Recalculando a sequência AutoDJ."), Notice::Progress);
    super::jobs::maybe_fill(app, tab);
    view::refresh(app, tab);
}

pub fn add_media(app: &Rc<App>) {
    let Some(tab) = session_tab(app) else { return };
    let folder = app.state.borrow().settings.text("last_open_dir").to_owned();
    let chosen = super::dialog::choose_music(&app.ui.frame, &folder);
    if !chosen.is_empty() {
        add_paths(app, tab, &chosen);
    }
}

/// Põe músicas na fila de candidatas da sessão: não troca a atual nem as já preparadas.
pub fn add_paths(app: &Rc<App>, tab: usize, chosen: &[String]) {
    let added = {
        let mut state = app.state.borrow_mut();
        session::add_media(&mut state.tabs[tab].playlist, chosen, &prepare::is_audio_playback)
    };
    if added.is_empty() {
        app.announce(tr("Nenhuma música nova foi adicionada à sessão AutoDJ."), Notice::Errors);
        return;
    }
    app.announce(tr!("{count} músicas adicionadas à sessão AutoDJ.", count = added.len()), Notice::Confirmations);
    super::jobs::maybe_fill(app, tab);
    view::refresh(app, tab);
}

pub fn toggle_preparation(app: &Rc<App>) {
    let Some(tab) = session_tab(app) else { return };
    let key = panel::key(&app.state.borrow().tabs[tab].rows);
    let paused = {
        let mut state = app.state.borrow_mut();
        let playlist = &mut state.tabs[tab].playlist;
        let paused = !session::is_paused(playlist);
        session::set_paused(playlist, paused);
        paused
    };
    let message = if paused {
        state::cancel_fill(key);
        let is_playing_tab = app.state.borrow().playing_tab == tab;
        if is_playing_tab {
            let ready = {
                let state = app.state.borrow();
                super::jobs::ready_for(&state.tabs[tab].playlist, &state.settings).map(|ready| ready.pair)
            };
            state::discard_transitions(ready.as_ref());
        }
        tr("Preparação da sessão AutoDJ pausada.")
    } else {
        state::with(|shared| shared.transitions.retain(|_, job| job.state != state::JobState::Failed));
        tr("Preparação da sessão AutoDJ retomada.")
    };
    app.refresh_list(tab);
    app.announce(message, Notice::Confirmations);
    if !paused {
        super::jobs::maybe_fill(app, tab);
    }
    view::refresh(app, tab);
}

// A playlist

pub fn open_dialog(app: &Rc<App>) {
    let tab = app.visible_tab();
    let found = {
        let state = app.state.borrow();
        state
            .tabs
            .get(tab)
            .filter(|found| found.is_playlist() && !found.playlist.is_folder_tab())
            .map(|found| (found.playlist.title.clone(), found.playlist.autodj.clone(), state.settings.clone()))
    };
    let Some((title, current, preferences)) = found else {
        app.announce(tr("Abra uma playlist para configurar o AutoDJ dela."), Notice::Errors);
        return;
    };
    let Some(chosen) = super::dialog::ask(&app.ui.frame, &title, &preferences, &current) else { return };
    // Salvar sem mudar nada também fala como a playlist está, como no Python.
    let changed = chosen != current;
    let turned_on = changed && chosen.enabled == Some(true);
    let message = {
        let mut state = app.state.borrow_mut();
        state.tabs[tab].playlist.autodj = chosen;
        let settings = state.settings.clone();
        let playlist = &state.tabs[tab].playlist;
        let effective = settings::resolve(&settings, &playlist.autodj);
        if effective.own {
            settings::describe(&effective)
        } else {
            tr!("A playlist {title} segue o AutoDJ das preferências.", title = playlist.title)
        }
    };
    if changed {
        state::discard_transitions(None);
        app.apply_filters();
    }
    app.announce(message.clone(), Notice::State);
    app.status(&message);
    view::refresh_all(app);
    super::update_menu(app);
    // Ligar o AutoDJ da playlist sem o FFmpeg: oferece instalar, em vez de falhar na análise.
    if turned_on {
        ensure_ffmpeg(app, |_| {});
    }
}
