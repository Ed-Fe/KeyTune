//! O que tocar depois da última faixa do YouTube, e a rádio de uma faixa.

use std::cell::RefCell;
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

use crate::app::{App, Attempt, Notice, Rows, SleepTimer, State};
use crate::background::Release;
use crate::playback::{describe_position, label};

/// Quanto antes do fim da última faixa a busca começa.
const LEAD_MS: i64 = 30_000;
/// De quantas faixas da playlist, no máximo, uma rádio parte até vir algo novo.
const MAX_SEEDS: usize = 3;
/// Quantas músicas a rádio nova pede ao YouTube Music, contando a de partida.
const RADIO_FETCH_LIMIT: usize = 50;
/// Quantas vezes a rádio nova busca de novo até juntar as músicas que quer.
const RADIO_ATTEMPTS: usize = 3;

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

/// Se o endereço é de um vídeo do YouTube, comum ou do YouTube Music (`is_youtube_music_media`).
fn is_youtube_media(path: &str) -> bool {
    let rest = path.trim().split_once("://").map_or("", |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default().to_lowercase();
    matches!(host.as_str(), "music.youtube.com" | "www.youtube.com" | "youtube.com" | "m.youtube.com" | "youtu.be")
}

/// O que a rádio nova já juntou, entre uma busca e a seguinte.
struct Station {
    /// Acha a aba da rádio, mesmo que ela mude de lugar.
    rows: Rc<RefCell<Rows>>,
    seed: String,
    known: HashSet<String>,
    next: Option<String>,
    /// As buscas já feitas.
    attempts: usize,
    /// As músicas novas já postas na playlist, sem contar a de partida.
    collected: usize,
    delivered: bool,
    error: String,
}

impl Station {
    /// A rádio tem o que queria, ou não tem mais buscas a fazer.
    fn is_last(&self) -> bool {
        self.collected >= RADIO_FETCH_LIMIT - 1 || self.attempts >= RADIO_ATTEMPTS
    }

    /// Quantas músicas ainda cabem.
    fn room(&self) -> usize {
        (RADIO_FETCH_LIMIT - 1).saturating_sub(self.collected).max(1)
    }
}

/// O que dizer depois de uma busca que pôs músicas na rádio nova: o aviso falado, se há, e a
/// barra de status. `first` é a primeira entrega e `last` a que fecha a rádio.
fn station_report(first: bool, last: bool, total: usize) -> (Option<String>, Option<String>) {
    if first {
        let ready = tr!("Nova rádio pronta com {count} músicas sem repetição recente.", count = total);
        let status = if last {
            ready.clone()
        } else {
            tr!("Nova rádio com {count} músicas; completando em segundo plano...", count = total)
        };
        return (Some(ready), Some(status));
    }
    (None, last.then(|| tr!("Rádio atualizada com {count} músicas.", count = total)))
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

    /// Cada faixa do YouTube que começa a tocar passa a contar como ouvida: as rádios novas não a repetem
    /// (`_remember_youtube_music_radio_playback`).
    pub fn remember_radio_playback(&self) {
        let mut state = self.state.borrow_mut();
        let Some(path) = state.player().path.filter(|path| is_youtube_media(path)) else { return };
        if let Some(id) = youtube_video_id(&path) {
            state.session.remember_radio_video(id);
        }
    }

    /// Abre uma aba nova com a faixa que toca, sem interrompê-la, e a completa com
    /// músicas parecidas.
    pub fn start_radio(self: &Rc<Self>) {
        let path = self.state.borrow().playing().current_path().map(str::to_owned);
        let Some(path) = path else {
            self.announce(tr("Nenhuma mídia está tocando para iniciar uma rádio."), Notice::Errors);
            return;
        };
        if !is_youtube_media(&path) {
            self.announce(tr("A mídia atual não é uma faixa compatível do YouTube Music."), Notice::Errors);
            return;
        }
        // Um endereço do YouTube sem vídeo (um canal, por exemplo) não tem de onde partir.
        if youtube_video_id(&path).is_none() {
            self.announce(tr("O serviço do YouTube Music não está disponível para iniciar a rádio."), Notice::Errors);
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

        let station = Station {
            rows,
            seed: path,
            known,
            next: None,
            attempts: 0,
            collected: 0,
            delivered: false,
            error: String::new(),
        };
        self.search_station(station);
    }

    /// Uma busca da rádio nova. O Python faz até três, entregando cada parte assim que chega.
    fn search_station(self: &Rc<Self>, station: Station) {
        let (seeds, next, known) = (vec![station.seed.clone()], station.next.clone(), station.known.clone());
        let account = self.account();
        let work = move || related::find(&seeds, next, known, account.as_deref());
        self.in_background("radio", work, move |app, found| app.station_found(station, found));
    }

    fn station_found(self: &Rc<Self>, mut station: Station, found: keytune_net::http::Result<Related>) {
        // A aba pode ter mudado de lugar, sido fechada ou recebido outra coisa.
        let tab = self.state.borrow().tabs.iter().position(|tab| Rc::ptr_eq(&tab.rows, &station.rows));
        let seed = station.seed.clone();
        let same = |tab: &usize| self.state.borrow().tabs[*tab].playlist.items().first() == Some(&seed);
        let Some(tab) = tab.filter(same) else { return };
        station.attempts += 1;
        let batch = match found {
            Ok(found) => {
                let items: Vec<Video> = found.items.into_iter().take(station.room()).collect();
                if !items.is_empty() {
                    station.next = found.next.or(station.next.take());
                }
                items
            }
            Err(error) => {
                station.error = error.to_string();
                log::warn!("Fresh YouTube Music radio fetch failed: {error}");
                Vec::new()
            }
        };
        station.known.extend(batch.iter().map(|video| video.id.clone()));
        if batch.is_empty() {
            if station.attempts < RADIO_ATTEMPTS {
                return self.search_station(station);
            }
            return self.end_station(tab, &station);
        }
        let (added, total) = {
            let mut state = self.state.borrow_mut();
            let entry = &mut state.tabs[tab];
            entry.radio.clone_from(&station.next);
            let added = entry.playlist.append(entries(&batch)).len();
            (added, entry.playlist.len())
        };
        let first = !station.delivered;
        station.delivered = true;
        station.collected += batch.len();
        let last = station.is_last();
        if added == 0 {
            if first {
                let text = tr("A rádio foi criada, mas o YouTube Music só retornou músicas já presentes na playlist.");
                self.status(&text);
                self.announce(text, Notice::Errors);
                station.delivered = false;
            } else if last && total > 1 {
                self.status(&tr!("Rádio atualizada com {count} músicas.", count = total));
            }
        } else {
            self.refresh_list(tab);
            let (spoken, status) = station_report(first, last, total);
            if let Some(status) = status {
                self.status(&status);
            }
            if let Some(spoken) = spoken {
                self.announce(spoken, Notice::Confirmations);
            }
        }
        if !last {
            self.search_station(station);
        }
    }

    /// As buscas acabaram sem músicas novas na última: diz o que deu.
    fn end_station(&self, tab: usize, station: &Station) {
        let total = self.state.borrow().tabs[tab].playlist.len();
        if station.delivered {
            if total > 1 {
                self.status(&tr!("Rádio atualizada com {count} músicas.", count = total));
            }
            return;
        }
        let text = if station.error.is_empty() {
            tr("A rádio foi criada, mas o YouTube Music não retornou músicas inéditas agora.")
        } else {
            let error = station.error.trim_end_matches('.');
            tr!("A rádio foi criada, mas não foi possível buscar músicas relacionadas: {error}.", error = error)
        };
        self.status(&text);
        self.announce(text, Notice::Errors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_radio_of_any_youtube_address_can_be_started() {
        for link in [
            "https://music.youtube.com/watch?v=aaaaaaaaaaa",
            "https://www.youtube.com/watch?v=aaaaaaaaaaa",
            "http://m.youtube.com/watch?v=aaaaaaaaaaa",
            "https://youtu.be/aaaaaaaaaaa",
            "https://YouTube.com/channel/abc",
        ] {
            assert!(is_youtube_media(link), "{link}");
        }
        for link in ["C:\\musicas\\a.mp3", "https://example.com/youtube.com", "", "https://vimeo.com/1"] {
            assert!(!is_youtube_media(link), "{link}");
        }
    }

    fn station(attempts: usize, collected: usize) -> Station {
        Station {
            rows: Rc::default(),
            seed: String::new(),
            known: HashSet::new(),
            next: None,
            attempts,
            collected,
            delivered: false,
            error: String::new(),
        }
    }

    #[test]
    fn a_new_radio_stops_after_three_searches_or_when_it_has_enough() {
        assert!(!station(1, 10).is_last());
        assert!(station(3, 10).is_last());
        assert!(station(1, 49).is_last());
        assert_eq!(station(1, 40).room(), 9);
        // Nunca pede zero: o que sobra da conta ainda traz uma.
        assert_eq!(station(1, 49).room(), 1);
    }

    #[test]
    fn a_new_radio_tells_when_it_is_ready_and_when_it_grows() {
        let (spoken, status) = station_report(true, true, 30);
        assert_eq!(spoken.as_deref(), Some("Nova rádio pronta com 30 músicas sem repetição recente."));
        assert_eq!(status, spoken);
        let (spoken, status) = station_report(true, false, 12);
        assert_eq!(spoken.as_deref(), Some("Nova rádio pronta com 12 músicas sem repetição recente."));
        assert_eq!(status.as_deref(), Some("Nova rádio com 12 músicas; completando em segundo plano..."));
        assert_eq!(station_report(false, false, 30), (None, None));
        assert_eq!(station_report(false, true, 40), (None, Some("Rádio atualizada com 40 músicas.".to_owned())));
    }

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
