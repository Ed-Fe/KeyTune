//! O trabalho de fundo do AutoDJ: preparar a transição da faixa que toca e,
//! numa sessão, escolher as próximas faixas (`frames/autodj.py`).
//!
//! A análise roda numa thread e a resposta volta para a tela. Um pedido novo
//! cancela o antigo, e a resposta de um pedido que já não vale é ignorada.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use keytune_autodj::{Error, Request};
use keytune_core::constants::{REPEAT_ALL, REPEAT_ONE};
use keytune_core::i18n::tr;
use keytune_core::playlist::{Direction, Playlist};
use keytune_core::settings::Settings;
use keytune_core::tr;
use keytune_tasks::ffmpeg::Ffmpeg;

use super::panel;
use super::prepare::{self, Chosen, Youtube};
use super::session;
use super::settings;
use super::state::{self, Fill, JobState, Pair, Ready, Transition};
use crate::app::{App, Attempt};
use crate::background::Release;

/// A dupla de faixas cuja transição o AutoDJ cuida: a atual e a que vem depois.
pub fn pair_for(playlist: &Playlist, preferences: &Settings) -> Option<Pair> {
    if playlist.is_folder_tab()
        || !settings::resolve(preferences, &playlist.autodj).enabled
        || playlist.repeat_mode() == REPEAT_ONE
    {
        return None;
    }
    let outgoing = playlist.current_path()?.to_owned();
    let incoming = playlist.peek(Direction::Next, playlist.repeat_mode() == REPEAT_ALL)?;
    let both_audio = prepare::is_audio_playback(&outgoing) && prepare::is_audio_playback(&incoming);
    (incoming != outgoing && both_audio).then_some((outgoing, incoming))
}

/// A transição já preparada para o que toca agora, se há.
pub fn ready_for(playlist: &Playlist, preferences: &Settings) -> Option<Ready> {
    let pair = pair_for(playlist, preferences)?;
    state::with(|shared| {
        let job = shared.transitions.get(&pair).filter(|job| job.state == JobState::Ready)?;
        Some(Ready { pair: pair.clone(), plan: job.plan.clone()?, outgoing: job.outgoing.clone()? })
    })
}

fn ffmpeg_in(storage: &Path) -> Result<PathBuf, Error> {
    Ffmpeg::find(storage).map(|found| found.ffmpeg()).ok_or_else(|| Error::Failed(tr("O FFmpeg não foi encontrado.")))
}

/// O que o YouTube precisa para abrir uma faixa, lido na tela.
fn youtube_access(app: &App) -> Youtube {
    Youtube { use_youtubejs: app.state.borrow().settings.bool("youtube_music_use_youtubejs"), account: app.account() }
}

/// Prepara o que falta, uma vez por tick: a transição da faixa que toca ou, parado,
/// a fila da sessão.
pub fn maybe_prepare(app: &Rc<App>) {
    if state::service().is_none() {
        return;
    }
    let (tab, playing, key, paused, is_session, pair) = {
        let state = app.state.borrow();
        // Repetindo um trecho (A-B) nada se prepara, como no Python.
        if state.player().ab_loop.is_some() {
            return;
        }
        let tab = state.playing_tab;
        let Some(found) = state.tabs.get(tab) else { return };
        let playlist = &found.playlist;
        (
            tab,
            state.player().playing,
            panel::key(&found.rows),
            session::is_session(playlist) && session::is_paused(playlist),
            session::is_session(playlist),
            pair_for(playlist, &state.settings),
        )
    };
    if !playing {
        maybe_fill(app, tab);
        return;
    }
    if paused {
        return;
    }
    state::discard_transitions(pair.as_ref());
    let Some(pair) = pair else {
        maybe_fill(app, tab);
        return;
    };
    match state::with(|shared| shared.transitions.get(&pair).map(|job| job.state)) {
        Some(JobState::Pending) => return,
        Some(_) => {
            maybe_fill(app, tab);
            return;
        }
        None => {}
    }
    if is_session {
        state::cancel_fill(key);
    }
    start_transition(app, tab, pair);
}

fn start_transition(app: &Rc<App>, tab: usize, pair: Pair) {
    let Some(service) = state::service() else { return };
    let job = {
        let state = app.state.borrow();
        let Some(found) = state.tabs.get(tab) else { return };
        let playlist = &found.playlist;
        let effective = settings::resolve(&state.settings, &playlist.autodj);
        let candidates =
            session::candidate_paths(playlist, session::TRANSITION_CANDIDATES, &prepare::is_audio_playback)
                .into_iter()
                .map(|path| {
                    let artist = session::artist_of(playlist, &path);
                    (path, artist)
                })
                .collect();
        prepare::Transition {
            outgoing: pair.0.clone(),
            candidates,
            recent_artists: session::recent_artists(playlist, 3),
            profile: effective.profile,
            beats: effective.beats,
        }
    };
    let request = Request::with_timeout(Duration::from_secs(prepare::WAIT_SECONDS));
    let id = state::with(|shared| {
        let id = shared.new_id();
        shared.transitions.insert(
            pair.clone(),
            Transition {
                id,
                state: JobState::Pending,
                cancel: request.clone(),
                plan: None,
                outgoing: None,
                incoming: None,
                error: None,
            },
        );
        id
    });
    app.status(&tr("AutoDJ analisando a faixa atual e as próximas opções..."));
    let (storage, youtube) = (app.storage.clone(), youtube_access(app));
    let work = move || -> Result<Option<Chosen>, String> {
        let ffmpeg = ffmpeg_in(&storage).map_err(|error| error.message())?;
        let analyze =
            |media: &str, request: &Request| prepare::analyze_media(&service, &ffmpeg, &youtube, media, request);
        prepare::choose_transition(&job, &analyze, &request)
    };
    // Se a análise quebrar, a transição falha e segue a normal, em vez de ficar "pendente" para sempre.
    let release = Release::new({
        let pair = pair.clone();
        move || {
            state::with(|shared| {
                if let Some(job) = shared.transitions.get_mut(&pair).filter(|job| job.id == id) {
                    job.state = JobState::Failed;
                }
            });
        }
    });
    app.in_background("autodj", work, move |app, result| {
        release.cancel();
        finish_transition(app, id, pair, result);
    });
    super::view::refresh(app, tab);
}

fn finish_transition(app: &Rc<App>, id: u64, pair: Pair, result: Result<Option<Chosen>, String>) {
    let current = state::with(|shared| shared.transitions.get(&pair).map(|job| (job.id, job.cancel.was_stopped())));
    if !matches!(current, Some((found, false)) if found == id) {
        return;
    }
    let (tab, still) = {
        let state = app.state.borrow();
        let tab = state.playing_tab;
        (tab, state.tabs.get(tab).and_then(|found| pair_for(&found.playlist, &state.settings)))
    };
    let forget = |pair: &Pair| {
        state::with(|shared| shared.transitions.remove(pair));
    };
    if still.as_ref() != Some(&pair) {
        forget(&pair);
        super::view::refresh(app, tab);
        return;
    }
    match result {
        Err(error) => {
            state::with(|shared| {
                if let Some(job) = shared.transitions.get_mut(&pair) {
                    job.state = JobState::Failed;
                    job.error = Some(error);
                }
            });
            app.status(&tr("O AutoDJ não conseguiu analisar estas faixas. Será usada a transição normal."));
        }
        // Pediram para parar: não há o que mostrar.
        Ok(None) => forget(&pair),
        Ok(Some(chosen)) => {
            if chosen.path != pair.1 && !app.state.borrow_mut().playing_mut().set_autodj_next(&chosen.path) {
                forget(&pair);
                super::view::refresh(app, tab);
                return;
            }
            let fallback = chosen.plan.fallback_crossfade;
            let beats = chosen.plan.beat_count;
            let key = (pair.0.clone(), chosen.path.clone());
            state::with(|shared| {
                if let Some(mut job) = shared.transitions.remove(&pair) {
                    job.state = JobState::Ready;
                    job.plan = Some(chosen.plan);
                    job.outgoing = Some(chosen.outgoing);
                    job.incoming = Some(chosen.incoming);
                    shared.transitions.insert(key, job);
                }
            });
            app.status(&if fallback {
                tr("O AutoDJ não encontrou batidas compatíveis. Será usada a transição normal.")
            } else {
                tr!("AutoDJ preparado: transição de {count} batidas.", count = beats)
            });
        }
    }
    super::view::refresh(app, tab);
}

/// Escolhe as próximas faixas de uma sessão, se ela precisa e ainda tem de onde tirar.
pub fn maybe_fill(app: &Rc<App>, tab: usize) {
    let Some(service) = state::service() else { return };
    enum Step {
        Nothing,
        /// Com o AutoDJ desligado a fila segue a ordem da origem, sem análise.
        Append(usize),
        Analyze(super::prepare::Fill, usize),
    }
    let step = {
        let state = app.state.borrow();
        let Some(found) = state.tabs.get(tab).filter(|found| found.is_playlist()) else { return };
        let playlist = &found.playlist;
        let key = panel::key(&found.rows);
        let needed = session::needed(playlist);
        let remaining = session::remaining(playlist);
        if !session::is_session(playlist) || session::is_paused(playlist) || needed == 0 || remaining.is_empty() {
            Step::Nothing
        } else {
            let effective = settings::resolve(&state.settings, &playlist.autodj);
            if !effective.enabled {
                Step::Append(needed)
            } else if state::with(|shared| shared.fills.contains_key(&key)) {
                Step::Nothing
            } else {
                let current = playlist.current_path().unwrap_or_default().to_owned();
                let candidates = remaining
                    .iter()
                    .take(session::MAX_CANDIDATES)
                    .enumerate()
                    .map(|(order, path)| (path.clone(), session::source_artist(playlist, path), order as i64))
                    .collect();
                let job = super::prepare::Fill {
                    current,
                    candidates,
                    needed,
                    recent_artists: session::recent_artists(playlist, 3),
                    profile: effective.profile,
                    beats: effective.beats,
                };
                Step::Analyze(job, key)
            }
        }
    };
    match step {
        Step::Nothing => {}
        Step::Append(needed) => {
            let added = {
                let mut state = app.state.borrow_mut();
                !session::append(&mut state.tabs[tab].playlist, None, Some(needed)).is_empty()
            };
            if added {
                app.refresh_list(tab);
                super::view::refresh(app, tab);
            }
        }
        Step::Analyze(job, key) => {
            let request = Request::with_timeout(Duration::from_secs(prepare::WAIT_SECONDS));
            let id = state::with(|shared| {
                let id = shared.new_id();
                shared.fills.insert(key, Fill { id, cancel: request.clone() });
                id
            });
            app.status(&tr("AutoDJ preparando as próximas faixas da sessão..."));
            let (storage, youtube) = (app.storage.clone(), youtube_access(app));
            let (analyzing, current) = (service, job.current.clone());
            let work = move || {
                let ffmpeg = ffmpeg_in(&storage).map_err(|error| error.message())?;
                let analyze = |media: &str, request: &Request| {
                    prepare::analyze_media(&analyzing, &ffmpeg, &youtube, media, request)
                };
                prepare::choose_queue(&job, &analyze, &request)
            };
            // Se a análise quebrar, a sessão pode pedir de novo; presa nas análises em curso, não voltaria a encher.
            let release = Release::new(move || {
                state::with(|shared| {
                    if shared.fills.get(&key).is_some_and(|fill| fill.id == id) {
                        shared.fills.remove(&key);
                    }
                });
            });
            app.in_background("autodj-fill", work, move |app, result| {
                release.cancel();
                finish_fill(app, key, id, current, result);
            });
            super::view::refresh(app, tab);
        }
    }
}

fn finish_fill(
    app: &Rc<App>,
    key: usize,
    id: u64,
    current: String,
    result: Result<Option<Vec<keytune_autodj::QueueSelection>>, String>,
) {
    let live = state::with(|shared| match shared.fills.get(&key) {
        Some(fill) if fill.id == id => {
            let cancelled = fill.cancel.was_stopped();
            shared.fills.remove(&key);
            !cancelled
        }
        _ => false,
    });
    if !live {
        return;
    }
    let Some(tab) = tab_of(app, key) else { return };
    let selections = match result {
        Ok(None) => return,
        Ok(Some(selections)) => Some(selections).filter(|found| !found.is_empty()),
        Err(_) => None,
    };
    let (fell_back, count) = {
        let mut state = app.state.borrow_mut();
        let playlist = &mut state.tabs[tab].playlist;
        // A faixa mudou enquanto a análise rodava: a escolha foi feita para outra.
        if !session::is_session(playlist) || playlist.current_path() != Some(current.as_str()) {
            return;
        }
        match selections {
            Some(selections) => {
                let present: std::collections::HashSet<&str> = playlist.items().iter().map(String::as_str).collect();
                let paths: Vec<String> = selections
                    .into_iter()
                    .map(|selection| selection.path)
                    .filter(|path| !present.contains(path.as_str()))
                    .collect();
                (false, session::append(playlist, Some(&paths), None).len())
            }
            None => (true, session::append(playlist, None, Some(session::needed(playlist))).len()),
        }
    };
    app.refresh_list(tab);
    if fell_back {
        app.status(&tr("O AutoDJ não conseguiu analisar estas faixas. Será usada a transição normal."));
    } else {
        app.status(&tr!("AutoDJ selecionou {count} próximas faixas.", count = count));
    }
    super::view::refresh(app, tab);
}

/// A aba que tem as linhas `key`, se ainda existe.
pub fn tab_of(app: &App, key: usize) -> Option<usize> {
    app.state.borrow().tabs.iter().position(|found| panel::key(&found.rows) == key)
}

/// Quando a sessão não tem mais faixa depois da atual, mas ainda tem de onde tirar: usa a
/// próxima da origem, sem esperar pela análise. `true` se a reprodução seguiu.
pub fn defer_advance(app: &Rc<App>) -> bool {
    use keytune_core::playlist::Direction;
    let (tab, key) = {
        let state = app.state.borrow();
        let tab = state.playing_tab;
        let Some(found) = state.tabs.get(tab) else { return false };
        let playlist = &found.playlist;
        if !session::is_session(playlist) || session::is_paused(playlist) || session::remaining(playlist).is_empty() {
            return false;
        }
        (tab, panel::key(&found.rows))
    };
    // Não há áudio sob o qual uma análise ainda em curso possa terminar.
    state::cancel_fill(key);
    let moved = {
        let mut state = app.state.borrow_mut();
        let playlist = &mut state.tabs[tab].playlist;
        !session::append(playlist, None, Some(1)).is_empty() && playlist.advance(Direction::Next, false).is_some()
    };
    if !moved {
        return false;
    }
    app.status(&tr("O AutoDJ não conseguiu analisar estas faixas. Será usada a transição normal."));
    app.refresh_list(tab);
    let announcement = Some(crate::playback::describe_position(app.state.borrow().playing()));
    app.play_current(tab, 0, false, Attempt { direction: Some(Direction::Next), announcement, ..Attempt::default() });
    maybe_fill(app, tab);
    super::view::refresh(app, tab);
    true
}

#[cfg(test)]
mod tests {
    use keytune_core::playlist::AutoDjOverrides;

    use super::*;

    fn playlist(names: &[&str], current: usize) -> Playlist {
        let mut playlist = Playlist::new("Lista");
        playlist.set_items(names.iter().map(|name| format!("C:/m/{name}.mp3")).collect(), None, Some(current));
        playlist.autodj = AutoDjOverrides { enabled: Some(true), ..AutoDjOverrides::default() };
        playlist
    }

    #[test]
    fn the_pair_is_the_current_track_and_the_next_one() {
        let settings = Settings::default();
        let pair = pair_for(&playlist(&["a", "b", "c"], 0), &settings).unwrap();
        assert_eq!(pair, ("C:/m/a.mp3".to_owned(), "C:/m/b.mp3".to_owned()));
    }

    #[test]
    fn nothing_is_prepared_when_autodj_is_off_or_the_track_repeats() {
        let settings = Settings::default();
        let mut off = playlist(&["a", "b"], 0);
        off.autodj.enabled = Some(false);
        assert_eq!(pair_for(&off, &settings), None);
        let mut repeating = playlist(&["a", "b"], 0);
        repeating.set_repeat_mode("one");
        assert_eq!(pair_for(&repeating, &settings), None);
        // Sem a opção própria, vale a das preferências, que começa desligada.
        let mut plain = playlist(&["a", "b"], 0);
        plain.autodj = AutoDjOverrides::default();
        assert_eq!(pair_for(&plain, &settings), None);
    }

    #[test]
    fn the_last_track_has_no_pair_unless_the_playlist_repeats() {
        let settings = Settings::default();
        let mut last = playlist(&["a", "b"], 1);
        assert_eq!(pair_for(&last, &settings), None);
        last.set_repeat_mode("all");
        assert_eq!(pair_for(&last, &settings).unwrap().1, "C:/m/a.mp3");
    }

    #[test]
    fn video_never_takes_part_in_a_transition() {
        let settings = Settings::default();
        let mut mixed = Playlist::new("Lista");
        mixed.set_items(vec!["C:/m/a.mp3".into(), "C:/m/b.mp4".into()], None, Some(0));
        mixed.autodj.enabled = Some(true);
        assert_eq!(pair_for(&mixed, &settings), None);
    }

    #[test]
    fn a_prepared_transition_is_found_only_when_it_is_ready() {
        let settings = Settings::default();
        let list = playlist(&["a", "b"], 0);
        let pair = pair_for(&list, &settings).unwrap();
        state::with(|shared| {
            shared.transitions.insert(
                pair.clone(),
                Transition {
                    id: 1,
                    state: JobState::Pending,
                    cancel: Request::new(),
                    plan: None,
                    outgoing: None,
                    incoming: None,
                    error: None,
                },
            );
        });
        assert!(ready_for(&list, &settings).is_none());
        state::discard_transitions(None);
    }
}
