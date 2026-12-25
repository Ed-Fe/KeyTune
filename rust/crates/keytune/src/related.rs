//! O que tocar depois da última faixa do YouTube, e a rádio de uma faixa.

use std::collections::HashSet;
use std::rc::Rc;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::constants::REPEAT_OFF;
use keytune_core::i18n::tr;
use keytune_core::playlist::{Direction, Playlist};
use keytune_core::session::Session;
use keytune_core::tr;
use keytune_net::music::Rating;
use keytune_net::related::{self, Related};
use keytune_net::youtube::Video;

use crate::app::{App, Attempt, Notice, SleepTimer, State};
use crate::background::Release;
use crate::playback::{describe_position, label};

/// Quanto antes do fim da última faixa a busca começa.
const LEAD_MS: i64 = 30_000;
/// De quantas faixas da playlist, no máximo, uma rádio parte até vir algo novo.
const MAX_SEEDS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    Searching,
    Added,
    Failed,
}

/// A busca feita para a última faixa de uma playlist.
pub struct Request {
    seed: String,
    progress: Progress,
    /// A faixa já acabou, ou a pessoa pediu a próxima: toca assim que chegar.
    waiting: bool,
}

/// A última faixa da playlist que toca, se depois dela vem conteúdo relacionado.
fn seed(state: &State) -> Option<String> {
    let playlist = state.playing();
    let wanted = state.settings.bool("youtube_music_autoplay_related") && state.settings.bool("autoplay_next");
    let ends =
        playlist.repeat_mode() == REPEAT_OFF && !playlist.is_folder_tab() && !crate::autodj::is_session(playlist);
    if !wanted || !ends || playlist.peek(Direction::Next, false).is_some() {
        return None;
    }
    playlist.current_path().filter(|path| youtube_video_id(path).is_some()).map(str::to_owned)
}

/// De onde as rádios podem partir: a faixa atual e, se ela não trouxer nada novo,
/// as últimas da playlist.
fn seeds(playlist: &Playlist, current: &str) -> Vec<String> {
    let others = playlist.items().iter().rev().filter(|path| *path != current && youtube_video_id(path).is_some());
    std::iter::once(current.to_owned()).chain(others.cloned()).take(MAX_SEEDS).collect()
}

/// Lembra a faixa que começou a tocar para que as rádios não a repitam
/// (`_remember_youtube_music_radio_playback`): só entram os links do YouTube e do YouTube Music.
/// Devolve se entrou.
fn remember_playback(session: &mut Session, path: &str) -> bool {
    let Some(id) = youtube_video_id(path) else { return false };
    session.remember_radio_video(id);
    true
}

impl App {
    /// A faixa que acabou de passar a tocar, pelo início ou pela passagem, entra nas rádios recentes:
    /// não só aquela de onde uma rádio partiu.
    pub(crate) fn remember_radio_playback(&self) {
        let mut state = self.state.borrow_mut();
        let path = state.player().path.unwrap_or_default();
        remember_playback(&mut state.session, &path);
    }
}

fn ids<'a>(paths: impl IntoIterator<Item = &'a String>) -> HashSet<String> {
    paths.into_iter().filter_map(|path| youtube_video_id(path)).map(str::to_owned).collect()
}

fn entries(items: &[Video]) -> Vec<(String, Option<String>)> {
    items.iter().map(|video| (video.url(), Some(video.label()))).collect()
}

impl App {
    pub fn toggle_related(&self) {
        let enabled = !self.state.borrow().settings.bool("youtube_music_autoplay_related");
        self.set_setting("youtube_music_autoplay_related", enabled);
        if !enabled {
            self.stop_waiting_for_related();
        }
        let status = tr(if enabled { "ativado" } else { "desativado" });
        self.announce(tr!("Conteúdo relacionado do YouTube Music {status}.", status = status), Notice::State);
        self.status(&tr!("Conteúdo relacionado: {status}.", status = status));
    }

    /// Chamado duas vezes por segundo: perto do fim da última faixa, já busca as próximas.
    pub fn prepare_related(self: &Rc<Self>) {
        let path = {
            let state = self.state.borrow();
            let player = state.player();
            let (Some(position), Some(total)) = (player.position_ms, player.duration_ms) else { return };
            let stops_here = state.sleep_timer == Some(SleepTimer::EndOfTrack) || state.next_track_is_opening();
            if !player.playing || player.live || stops_here || total - position > LEAD_MS {
                return;
            }
            let Some(path) = seed(&state).filter(|path| player.path.as_ref() == Some(path)) else { return };
            path
        };
        let is_known = self.related.borrow().as_ref().is_some_and(|request| request.seed == path);
        if !is_known {
            self.search_related(path, false);
        }
    }

    /// A playlist acabou: segue com o conteúdo relacionado. `false` se não há como.
    pub fn continue_with_related(self: &Rc<Self>) -> bool {
        let Some(path) = seed(&self.state.borrow()) else { return false };
        let progress = {
            let mut request = self.related.borrow_mut();
            let request = request.as_mut().filter(|request| request.seed == path);
            request.map(|request| {
                request.waiting = true;
                request.progress
            })
        };
        if progress != Some(Progress::Searching) {
            self.search_related(path, true);
        }
        self.announce(tr("Buscando conteúdo relacionado no YouTube Music."), Notice::Progress);
        true
    }

    /// A pessoa parou ou tocou outra coisa: o que chegar entra na playlist, mas não toca.
    pub fn stop_waiting_for_related(&self) {
        if let Some(request) = self.related.borrow_mut().as_mut() {
            request.waiting = false;
        }
    }

    /// O que uma rádio não deve trazer: o que a pessoa não gostou nesta sessão.
    fn disliked(&self) -> impl Iterator<Item = String> {
        let ratings = self.ratings.borrow();
        let ids = ratings.iter().filter(|(_, (rating, _))| *rating == Rating::Dislike).map(|(id, _)| id.clone());
        ids.collect::<Vec<_>>().into_iter()
    }

    fn search_related(self: &Rc<Self>, path: String, waiting: bool) {
        let (seeds, mut known, next) = {
            let state = self.state.borrow();
            let tab = &state.tabs[state.playing_tab];
            (seeds(&tab.playlist, &path), ids(tab.playlist.items()), tab.radio.clone())
        };
        known.extend(self.disliked());
        self.related.replace(Some(Request { seed: path.clone(), progress: Progress::Searching, waiting }));
        let account = self.account();
        let work = move || related::find(&seeds, next, known, account.as_deref());
        // Se a busca quebrar, ela conta como falha: sem isto a playlist esperaria por ela para sempre.
        let release = Release::new({
            let path = path.clone();
            move || {
                if let Some(app) = crate::app::current()
                    && let Some(request) = app.related.borrow_mut().as_mut().filter(|request| request.seed == path)
                {
                    request.progress = Progress::Failed;
                }
            }
        });
        self.in_background("related", work, move |app, found| {
            release.cancel();
            app.add_related(&path, found);
        });
    }

    fn add_related(self: &Rc<Self>, path: &str, found: keytune_net::http::Result<Related>) {
        let waiting = {
            let mut request = self.related.borrow_mut();
            // Uma busca mais nova tomou o lugar desta.
            let Some(current) = request.as_mut().filter(|request| request.seed == path) else { return };
            if self.state.borrow().playing().current_path() != Some(path) {
                *request = None;
                return;
            }
            let is_empty = found.as_ref().map_or(true, |found| found.items.is_empty());
            current.progress = if is_empty { Progress::Failed } else { Progress::Added };
            std::mem::take(&mut current.waiting)
        };
        let (tab, title) = {
            let state = self.state.borrow();
            (state.playing_tab, state.playing().title.clone())
        };
        let found = match found {
            Ok(found) if !found.items.is_empty() => found,
            failed => {
                let text = match failed {
                    Ok(_) => tr!("Playlist {title} finalizada. Nenhum conteúdo relacionado encontrado.", title = title),
                    Err(error) => tr!(
                        "Playlist {title} finalizada. Não foi possível buscar conteúdo relacionado: {error}.",
                        title = title,
                        error = error.to_string().trim_end_matches('.')
                    ),
                };
                if waiting {
                    self.announce(text, Notice::Playback);
                }
                return;
            }
        };
        {
            let mut state = self.state.borrow_mut();
            let tab = &mut state.tabs[tab];
            tab.radio = found.next;
            tab.playlist.append(entries(&found.items));
        }
        self.refresh_list(tab);
        if !waiting {
            self.status(&tr("Conteúdo relacionado adicionado à playlist."));
            return;
        }
        let attempt = {
            let mut state = self.state.borrow_mut();
            let before = state.playing().snapshot();
            if state.playing_mut().advance(Direction::Next, false).is_none() {
                return;
            }
            let position = describe_position(state.playing());
            Attempt {
                direction: Some(Direction::Next),
                before: Some(before),
                announcement: Some(tr!("Conteúdo relacionado. {position}", position = position)),
                ..Attempt::default()
            }
        };
        let start_ms = self.resume_position(tab);
        self.play_current(tab, start_ms, false, attempt);
    }

    /// Abre uma aba nova com a faixa que toca, sem interrompê-la, e a completa com
    /// músicas parecidas.
    pub fn start_radio(self: &Rc<Self>) {
        let path = self.state.borrow().playing().current_path().map(str::to_owned);
        let Some(path) = path else {
            self.announce(tr("Nenhuma mídia está tocando para iniciar uma rádio."), Notice::Errors);
            return;
        };
        if youtube_video_id(&path).is_none() {
            self.announce(tr("A mídia atual não é uma faixa compatível do YouTube Music."), Notice::Errors);
            return;
        }
        self.related.replace(None);
        let (name, position, was_playing, mut known) = {
            let mut state = self.state.borrow_mut();
            state.drop_next_track();
            state.keep_position();
            // As faixas das rádios anteriores não voltam, e esta passa a contar como ouvida.
            let recent = state.session.radio_recent();
            if let Some(id) = youtube_video_id(&path) {
                state.session.remember_radio_video(id);
            }
            let playlist = state.playing();
            // O que ainda não tocou na playlist de origem pode vir na rádio.
            let heard = playlist.current_index().map_or(0, |index| index + 1);
            let mut known = ids(&playlist.items()[..heard]);
            known.extend(recent);
            (label(playlist), playlist.position_ms(), playlist.was_playing(), known)
        };
        known.extend(self.disliked());

        let tab = self.add_tab();
        let rows = {
            let mut state = self.state.borrow_mut();
            let entry = &mut state.tabs[tab];
            entry.playlist.title = tr!("Rádio: {name}", name = name);
            entry.playlist.set_shuffle(false);
            entry.playlist.set_repeat_mode(REPEAT_OFF);
            entry.playlist.set_items(vec![path.clone()], Some(vec![name.clone()]), Some(0));
            entry.playlist.remember_position(position, was_playing);
            entry.rows.clone()
        };
        // A rádio passa a ser a dona do som, que segue com a mesma mídia.
        let source = {
            let mut state = self.state.borrow_mut();
            let source = std::mem::replace(&mut state.playing_tab, tab);
            // Uma falha agora não pode mexer na rádio com o que era da outra playlist.
            (state.attempt.direction, state.attempt.before) = (None, None);
            let window = self.page_window(&state);
            if let Some(deck) = &mut state.deck {
                deck.set_window(window);
            }
            source
        };
        self.apply_filters();
        self.refresh_list(source);
        self.refresh_tab_title(tab);
        self.show_tab(tab, false);
        self.refresh_title();
        self.announce(tr!("Nova rádio iniciada com {name} como primeira faixa.", name = name), Notice::Confirmations);
        self.status(&tr("Buscando músicas inéditas para a nova rádio."));

        let (seeds, account) = (vec![path.clone()], self.account());
        let work = move || related::find(&seeds, None, known, account.as_deref());
        self.in_background("radio", work, move |app, found| {
            // A aba pode ter mudado de lugar, sido fechada ou recebido outra coisa.
            let tab = app.state.borrow().tabs.iter().position(|tab| Rc::ptr_eq(&tab.rows, &rows));
            let same = |tab: &usize| app.state.borrow().tabs[*tab].playlist.items().first() == Some(&path);
            if let Some(tab) = tab.filter(same) {
                app.fill_radio(tab, found);
            }
        });
    }

    fn fill_radio(&self, tab: usize, found: keytune_net::http::Result<Related>) {
        let (text, notice) = match found {
            Ok(found) if !found.items.is_empty() => {
                let count = {
                    let mut state = self.state.borrow_mut();
                    let tab = &mut state.tabs[tab];
                    tab.radio = found.next;
                    tab.playlist.append(entries(&found.items));
                    tab.playlist.len()
                };
                self.refresh_list(tab);
                let text = tr!("Nova rádio pronta com {count} músicas sem repetição recente.", count = count);
                (text, Notice::Confirmations)
            }
            Ok(_) => {
                (tr("A rádio foi criada, mas o YouTube Music não retornou músicas inéditas agora."), Notice::Errors)
            }
            Err(error) => {
                let error = error.to_string();
                let text = tr!(
                    "A rádio foi criada, mas não foi possível buscar músicas relacionadas: {error}.",
                    error = error.trim_end_matches('.')
                );
                (text, Notice::Errors)
            }
        };
        self.status(&text);
        self.announce(text, notice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radios_start_from_the_current_track_then_from_the_last_ones() {
        let link = |id: &str| format!("https://music.youtube.com/watch?v={id}");
        let items: Vec<_> = ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc", "ddddddddddd"].map(link).to_vec();
        let mut playlist = Playlist::new("Teste");
        playlist.set_items([&["a.mp3".to_owned()], &items[..]].concat(), None, Some(4));
        assert_eq!(seeds(&playlist, &items[3]), [items[3].clone(), items[2].clone(), items[1].clone()]);
        assert_eq!(ids(playlist.items()).len(), 4);
    }

    #[test]
    fn every_youtube_track_that_plays_becomes_the_newest_of_the_recents() {
        let mut session = Session::default();
        let link = |id: &str| format!("https://music.youtube.com/watch?v={id}&list=RDAMVM{id}");
        for id in ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"] {
            assert!(remember_playback(&mut session, &link(id)));
        }
        assert_eq!(session.radio_recent(), ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"]);
        // Tocar de novo uma já lembrada só a põe de volta como a mais nova, sem repetir.
        assert!(remember_playback(&mut session, "https://youtu.be/aaaaaaaaaaa"));
        assert_eq!(session.radio_recent(), ["bbbbbbbbbbb", "ccccccccccc", "aaaaaaaaaaa"]);
        // O que não é link do YouTube não conta.
        for path in [
            "C:\\Música\\a.mp3",
            "https://exemplo.com/a.mp3#keytune-podcast=abc",
            "https://example.com/watch?v=ddddddddddd",
            "",
        ] {
            assert!(!remember_playback(&mut session, path), "{path}");
        }
        assert_eq!(session.radio_recent().len(), 3);
    }

    #[test]
    fn the_recents_keep_only_the_last_two_hundred_tracks() {
        let mut session = Session::default();
        for number in 0..250 {
            assert!(remember_playback(&mut session, &format!("https://music.youtube.com/watch?v=track{number:06}")));
        }
        let recent = session.radio_recent();
        assert_eq!((recent.len(), recent[0].as_str(), recent[199].as_str()), (200, "track000050", "track000249"));
    }
}
