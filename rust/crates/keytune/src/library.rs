//! A biblioteca na janela: favoritos, avaliações, busca, histórico e retomada.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use keytune_core::i18n::{fill, tr, trn};
use keytune_core::media::is_remote;
use keytune_core::playlist::Playlist;
use keytune_core::tr;
use keytune_library::{Library, Media, Moment, Played, Scope, View, path_key, should_remember};

use crate::app::{App, Attempt, Notice, clock, selected_rows};
use crate::background::Worker;
use crate::dialogs::{self, Finder, FinderAnswer, Found};
use crate::sounds::Sound;

const HISTORY_MINIMUM_MS: i64 = 20_000;
const RESUME_SAVE_INTERVAL_MS: i64 = 5_000;

/// O que a janela guarda da biblioteca. O banco fica na thread dele.
#[derive(Default)]
pub struct LibraryState {
    worker: Option<Worker<Option<Library>>>,
    /// Onde cada mídia longa parou, para a retomada não esperar o banco.
    positions: HashMap<String, i64>,
    tracking: Tracking,
    last_query: String,
}

#[derive(Default)]
struct Tracking {
    /// A carga do player: ouvir de novo é outra carga.
    load: (u64, String),
    recorded: bool,
    saved: bool,
    next_save_ms: i64,
}

/// O nome da mídia sem o "parou em 12:34" que algumas listas mostram junto. Ele não
/// pode ir para o banco: viraria o nome dela.
fn without_position(label: &str) -> &str {
    let shown = tr("{item} — parou em {position}");
    let mark = shown.split("{item}").nth(1).and_then(|rest| rest.split("{position}").next()).unwrap_or_default();
    let is_time = |rest: &str| rest.starts_with(|character: char| character.is_ascii_digit());
    match label.split_once(mark) {
        Some((name, rest)) if !mark.trim().is_empty() && !name.is_empty() && is_time(rest) => name,
        _ => label,
    }
}

fn unavailable() -> String {
    tr("A biblioteca inteligente não está disponível agora.")
}

/// Rádio e transmissões não têm um ponto para voltar; podcast e YouTube têm.
fn can_resume(path: &str) -> bool {
    !is_remote(path) || path.contains("#keytune-podcast=") || keytune_core::bookmarks::youtube_video_id(path).is_some()
}

/// Um vídeo tem vários endereços e uma linha do tempo só.
fn resume_path(path: &str) -> String {
    match keytune_core::bookmarks::youtube_video_id(path) {
        Some(id) if !path.contains("#keytune-podcast=") => format!("https://www.youtube.com/watch?v={id}"),
        _ => path.to_owned(),
    }
}

fn stars(rating: i64) -> String {
    if rating <= 0 {
        return tr("sem avaliação");
    }
    trn("{count} estrela", "{count} estrelas", rating).replace("{count}", &rating.to_string())
}

fn marks_text(favorite: bool, rating: i64) -> String {
    let mut parts = Vec::new();
    if favorite {
        parts.push(tr("favorito"));
    }
    if rating > 0 {
        parts.push(stars(rating));
    }
    parts.join(", ")
}

fn when_text(when: Option<&Moment>) -> String {
    let Some(when) = when else { return tr("data desconhecida") };
    match when.days_ago {
        0 => tr!("hoje, {time}", time = when.time),
        1 => tr!("ontem, {time}", time = when.time),
        2..=6 => {
            let days =
                ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"];
            tr!("{weekday}, {time}", weekday = tr(days[when.weekday as usize]), time = when.time)
        }
        _ => tr!(
            "{day}/{month}/{year} {time}",
            day = format!("{:02}", when.day),
            month = format!("{:02}", when.month),
            year = when.year,
            time = when.time
        ),
    }
}

fn kind_text(path: &str) -> String {
    let lower = path.to_lowercase();
    tr(if lower.contains("#keytune-podcast=") {
        "podcast"
    } else if lower.contains("#keytune-radio=") {
        "rádio"
    } else if !is_remote(path) || lower.starts_with("file://") {
        "arquivo local"
    } else if lower.contains("music.youtube.com") || lower.starts_with("ytmusic://") {
        "YouTube Music"
    } else if keytune_core::bookmarks::youtube_video_id(path).is_some() {
        "vídeo do YouTube"
    } else {
        "link"
    })
}

fn times(count: i64) -> String {
    trn("{count} vez", "{count} vezes", count).replace("{count}", &count.to_string())
}

fn history_row(view: View, entry: &Played) -> String {
    let when = when_text(entry.when.as_ref());
    let cells = match view {
        View::Recent => [when, kind_text(&entry.path), times(entry.play_count)],
        View::All => {
            let position = match (entry.position_ms, entry.duration_ms) {
                (0, _) => String::new(),
                (position, 0) => clock(position),
                (position, total) => format!("{} / {}", clock(position), clock(total)),
            };
            let position = if position.is_empty() { position } else { format!("{} {position}", tr("Parou em")) };
            [when, position, kind_text(&entry.path)]
        }
        View::MostPlayed => [times(entry.play_count), when, marks_text(entry.favorite, entry.rating)],
    };
    std::iter::once(entry.label.clone())
        .chain(cells.into_iter().filter(|cell| !cell.is_empty()))
        .collect::<Vec<_>>()
        .join("; ")
}

fn media_row(media: &Media) -> String {
    let rating = stars(media.rating);
    let rating = if media.favorite { format!("{}, {rating}", tr("favorito")) } else { rating };
    let folder = if media.folder.is_empty() { tr("mídia remota") } else { media.folder.clone() };
    format!("{}; {rating}; {folder}", media.label)
}

/// A janela de busca na biblioteca, com o último texto procurado.
pub(crate) fn search_finder(query: String) -> Finder {
    Finder {
        title: tr("Buscar na biblioteca"),
        query_label: tr("&Procurar por"),
        query,
        choice_label: tr("&Filtrar"),
        choices: ["Tudo na biblioteca", "Somente favoritos", "Somente avaliados", "Somente já reproduzidos"]
            .map(tr)
            .to_vec(),
        list_label: tr("Resultados da busca"),
        status: tr("Digite um texto e pressione Enter para procurar."),
        search_button: Some(tr("&Procurar")),
        actions: vec![tr("&Reproduzir"), tr("Adicionar à &fila")],
        close: tr("&Fechar"),
    }
}

/// A janela do histórico de reprodução. O Fechar fica com o E: o F já é do Filtrar por texto.
pub(crate) fn history_finder() -> Finder {
    Finder {
        title: tr("Histórico de reprodução"),
        query_label: tr("&Filtrar por texto"),
        query: String::new(),
        choice_label: tr("&Ver"),
        choices: ["Recentes", "Todas as reproduções", "Mais tocadas"].map(tr).to_vec(),
        list_label: tr("Histórico de reprodução"),
        status: String::new(),
        search_button: None,
        actions: ["&Reproduzir", "&Adicionar à fila", "Re&mover do histórico", "&Limpar histórico"].map(tr).to_vec(),
        close: tr("F&echar"),
    }
}

impl App {
    /// Prepara a biblioteca. O banco só é aberto na thread dele.
    pub fn start_library(self: &Rc<Self>) {
        if !self.state.borrow().settings.bool("smart_library_enabled") {
            return;
        }
        let folder = self.storage.clone();
        self.library.borrow_mut().worker = Worker::start("biblioteca", move || Library::open(&folder).ok());
        self.ask_library(
            |library| library.unfinished(),
            |app, found| {
                let Some(found) = found else { return };
                let mut library = app.library.borrow_mut();
                for media in found {
                    library.positions.entry(path_key(&media.path)).or_insert(media.resume_ms);
                }
            },
        );
        self.refresh_marks(self.playlist_tab());
    }

    /// Pede algo ao banco. `None` quer dizer que a biblioteca falhou.
    pub fn ask_library<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Library) -> keytune_library::Result<R> + Send + 'static,
        done: impl FnOnce(&Rc<Self>, Option<R>) + 'static,
    ) {
        let library = self.library.borrow();
        let Some(worker) = &library.worker else { return };
        let answer = self.expect(done);
        worker.run(move |library| answer(library.as_mut().and_then(|library| work(library).ok())));
    }

    /// Como [`Self::ask_library`], mas responde `otherwise` sem a biblioteca.
    pub fn ask_library_or<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Library) -> keytune_library::Result<R> + Send + 'static,
        otherwise: impl FnOnce() -> R + 'static,
        done: impl FnOnce(&Rc<Self>, R) + 'static,
    ) {
        if self.library.borrow().worker.is_some() {
            self.ask_library(work, move |app, found| done(app, found.unwrap_or_else(otherwise)));
        } else {
            let answer = self.expect(done);
            answer(otherwise());
        }
    }

    /// Grava no banco sem esperar resposta.
    pub fn tell_library(&self, work: impl FnOnce(&mut Library) -> keytune_library::Result<()> + Send + 'static) {
        if let Some(worker) = &self.library.borrow().worker {
            worker.run(move |library| {
                if let Some(library) = library {
                    let _ = work(library);
                }
            });
        }
    }

    /// Avisa e devolve `false` quando a biblioteca está desligada.
    /// Se a biblioteca está aberta, sem avisar nada.
    pub fn library_ready(&self) -> bool {
        self.library.borrow().worker.is_some()
    }

    pub fn has_library(&self) -> bool {
        if self.library.borrow().worker.is_some() {
            return true;
        }
        let enabled = self.state.borrow().settings.bool("smart_library_enabled");
        let text = if enabled {
            unavailable()
        } else {
            tr("A biblioteca inteligente está desligada. Ative em Preferências, aba Biblioteca.")
        };
        self.announce(text, Notice::Errors);
        false
    }

    /// Fecha o banco depois de gravar o que falta.
    pub fn close_library(&self) {
        self.save_resume_position(true);
        let worker = self.library.borrow_mut().worker.take();
        if let Some(worker) = worker {
            // Um pedido preso no banco não pode prender a saída: o que falta fica para o SQLite desfazer.
            worker.finish_within(crate::app::CLOSE_LIMIT);
        }
    }

    /// Os itens de uma aba entram na biblioteca, para a busca achar.
    pub fn register_in_library(&self, items: Vec<(String, String)>) {
        self.tell_library(move |library| {
            library.register(items.iter().map(|(path, label)| (path.as_str(), label.as_str()))).map(drop)
        });
    }

    /// Mostra na lista o favorito e as estrelas de cada item.
    pub fn refresh_marks(&self, tab: usize) {
        let (paths, revision, rows) = {
            let state = self.state.borrow();
            let Some(tab) = state.tabs.get(tab) else { return };
            (tab.playlist.items().to_vec(), tab.playlist.revision(), tab.rows.clone())
        };
        if paths.is_empty() {
            return;
        }
        self.ask_library(
            move |library| {
                let marks = library.marks(paths.iter().map(String::as_str))?;
                Ok(paths
                    .iter()
                    .enumerate()
                    .filter_map(|(row, path)| marks.get(path).map(|(favorite, stars)| (row, (*favorite, *stars))))
                    .collect::<Vec<_>>())
            },
            move |app, marks| {
                let state = app.state.borrow();
                // A aba pode ter fechado, e as outras mudam de lugar: ela é achada pelas linhas dela.
                let Some(tab) = crate::files::position_of(state.tabs.iter().map(|tab| &tab.rows), &rows) else {
                    return;
                };
                // A lista mudou nesse meio tempo: outra consulta vem a caminho.
                let Some(tab) = state.tabs.get(tab).filter(|tab| tab.playlist.revision() == revision) else { return };
                let marks: HashMap<usize, String> = marks
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(row, (favorite, rating))| (row, marks_text(favorite, rating)))
                    .collect();
                let old = std::mem::replace(&mut tab.rows.borrow_mut().marks, marks.clone());
                let list = tab.page.list;
                drop(state);
                for row in old.keys().chain(marks.keys()) {
                    if old.get(row) != marks.get(row) {
                        wxdragon::prelude::ListCtrl::refresh_item(&list, *row as i64);
                    }
                }
            },
        );
    }

    /// A seleção da lista ou, sem ela, a mídia atual.
    pub(crate) fn library_targets(&self) -> Vec<(String, String)> {
        let tab = self.playlist_tab();
        let Some(page) = self.page(tab) else { return Vec::new() };
        let rows = selected_rows(&page.list);
        let state = self.state.borrow();
        let pick = |playlist: &Playlist, row: usize| {
            Some((playlist.items().get(row)?.clone(), playlist.labels().get(row)?.clone()))
        };
        let selected: Vec<_> = rows.iter().filter_map(|row| pick(&state.tabs[tab].playlist, *row)).collect();
        if !selected.is_empty() {
            return selected;
        }
        state.playing().current_index().and_then(|row| pick(state.playing(), row)).into_iter().collect()
    }

    pub fn toggle_favorite(&self) {
        if !self.has_library() {
            return;
        }
        let targets = self.library_targets();
        let tab = self.playlist_tab();
        match targets.as_slice() {
            [] => self.announce(tr("Nenhum item selecionado para favoritar."), Notice::Errors),
            [(path, label)] => {
                let (path, label) = (path.clone(), label.clone());
                let name = label.clone();
                self.ask_library(
                    move |library| library.toggle_favorite(&path, &label),
                    move |app, favorite| {
                        let text = match favorite {
                            None => tr("Não foi possível alterar o favorito deste item."),
                            Some(true) => tr!("{item} marcado como favorito.", item = name),
                            Some(false) => tr!("{item} não é mais favorito.", item = name),
                        };
                        app.announce(text, if favorite.is_some() { Notice::Confirmations } else { Notice::Errors });
                        app.refresh_marks(tab);
                    },
                );
            }
            _ => {
                let count = targets.len() as i64;
                self.ask_library(
                    move |library| targets.iter().try_for_each(|(path, label)| library.set_favorite(path, true, label)),
                    move |app, done| {
                        if done.is_none() {
                            app.announce(tr("Não foi possível favoritar os itens selecionados."), Notice::Errors);
                            return;
                        }
                        let text =
                            trn("{count} item marcado como favorito.", "{count} itens marcados como favoritos.", count);
                        app.announce(text.replace("{count}", &count.to_string()), Notice::Confirmations);
                        app.refresh_marks(tab);
                    },
                );
            }
        }
    }

    pub fn rate(&self, rating: i64) {
        if !self.has_library() {
            return;
        }
        let targets = self.library_targets();
        if targets.is_empty() {
            self.announce(tr("Nenhum item selecionado para avaliar."), Notice::Errors);
            return;
        }
        let (tab, count, name) = (self.playlist_tab(), targets.len(), targets[0].1.clone());
        self.ask_library(
            move |library| targets.iter().try_for_each(|(path, label)| library.set_rating(path, rating, label)),
            move |app, done| {
                if done.is_none() {
                    app.announce(tr("Não foi possível avaliar os itens selecionados."), Notice::Errors);
                    return;
                }
                let text = if count == 1 {
                    tr!("{item}: {rating}.", item = name, rating = stars(rating))
                } else {
                    let text =
                        trn("{count} item avaliado: {rating}.", "{count} itens avaliados: {rating}.", count as i64);
                    fill(&text, &[("count", &count.to_string()), ("rating", &stars(rating))])
                };
                app.announce(text, Notice::Confirmations);
                app.status(&tr!("Avaliação: {rating}.", rating = stars(rating)));
                app.refresh_marks(tab);
            },
        );
    }

    pub fn announce_marks(&self) {
        if !self.has_library() {
            return;
        }
        let Some((path, label)) = self.library_targets().into_iter().next() else {
            self.announce(tr("Nenhum item selecionado."), Notice::Errors);
            return;
        };
        self.ask_library(
            move |library| library.get(&path),
            move |app, media| match media {
                None => app.announce(unavailable(), Notice::Errors),
                Some(None) => {
                    app.announce(tr!("{item}: ainda não está na biblioteca.", item = label), Notice::Errors);
                }
                Some(Some(media)) => {
                    let count = media.play_count;
                    let played = trn("reproduzido {count} vez", "reproduzido {count} vezes", count);
                    let text = tr!(
                        "{item}: {favorite}, {rating}, {played}.",
                        item = label,
                        favorite = tr(if media.favorite { "favorito" } else { "não é favorito" }),
                        rating = stars(media.rating),
                        played = played.replace("{count}", &count.to_string())
                    );
                    app.announce(text, Notice::Confirmations);
                }
            },
        );
    }

    // Listas abertas a partir da biblioteca

    /// Abre itens prontos numa aba e toca a partir de `start`.
    pub fn open_items(self: &Rc<Self>, title: &str, items: Vec<(String, String)>, start: usize, announcement: String) {
        let tab = self.empty_tab();
        {
            let mut state = self.state.borrow_mut();
            let playlist = &mut state.tabs[tab].playlist;
            let (paths, labels) = items.into_iter().unzip();
            playlist.title = title.to_owned();
            playlist.set_items(paths, Some(labels), Some(start));
        }
        self.refresh_tab_title(tab);
        self.show_tab(tab, false);
        let start_ms = self.resume_position(tab);
        self.play_current(tab, start_ms, false, Attempt { announcement: Some(announcement), ..Attempt::default() });
    }

    pub fn open_favorites(&self) {
        if !self.has_library() {
            return;
        }
        self.ask_library(
            |library| library.favorites(),
            |app, found| match found {
                None => app.announce(unavailable(), Notice::Errors),
                Some(found) if found.is_empty() => {
                    app.announce(tr("Nenhum favorito ainda. Use Ctrl+D para marcar o item atual."), Notice::Errors);
                }
                Some(found) => {
                    let count = found.len();
                    let text = trn("{count} favorito aberto.", "{count} favoritos abertos.", count as i64);
                    let items = found.into_iter().map(|media| (media.path, media.label)).collect();
                    app.open_items(&tr("Favoritos"), items, 0, text.replace("{count}", &count.to_string()));
                }
            },
        );
    }

    pub fn continue_listening(&self) {
        if !self.has_library() {
            return;
        }
        self.ask_library(
            |library| library.unfinished(),
            |app, found| match found {
                None => app.announce(unavailable(), Notice::Errors),
                Some(found) if found.is_empty() => {
                    let text = tr("Nada para continuar ouvindo. Nenhuma mídia longa está pela metade.");
                    app.announce(text, Notice::Errors);
                }
                Some(found) => {
                    let count = found.len();
                    let text = trn(
                        "{count} mídia para continuar ouvindo.",
                        "{count} mídias para continuar ouvindo.",
                        count as i64,
                    );
                    let label = |media: &Media| {
                        let position = clock(media.resume_ms);
                        let position = if media.duration_ms > 0 {
                            tr!("{position} de {total}", position = position, total = clock(media.duration_ms))
                        } else {
                            position
                        };
                        let name = without_position(&media.label);
                        tr!("{item} — parou em {position}", item = name, position = position)
                    };
                    let items = found.iter().map(|media| (media.path.clone(), label(media))).collect();
                    app.open_items(&tr("Continuar ouvindo"), items, 0, text.replace("{count}", &count.to_string()));
                }
            },
        );
    }

    pub fn search_library(self: &Rc<Self>) {
        if !self.has_library() {
            return;
        }
        let results: Rc<RefCell<Vec<Media>>> = Rc::default();
        let shown = results.clone();
        let app = self.clone();
        let scopes = [Scope::All, Scope::Favorites, Scope::Rated, Scope::Played];
        let query = self.library.borrow().last_query.clone();
        let finder = search_finder(query);
        let search = move |query: String, choice: usize, show: Rc<dyn Fn(Found)>| {
            app.library.borrow_mut().last_query = query.clone();
            if query.trim().is_empty() && choice == 0 {
                let status = tr("Digite um texto para procurar na biblioteca.");
                show(Found { rows: Vec::new(), status, focus_list: false });
                return;
            }
            let shown = shown.clone();
            app.ask_library(
                move |library| library.search(&query, scopes[choice]),
                move |app, found| {
                    let found = found.unwrap_or_default();
                    let count = found.len();
                    let status = if count == 0 {
                        // O foco fica no texto: sem a fala, a busca pareceria não ter respondido.
                        app.announce(tr("Nenhum item encontrado na biblioteca."), Notice::Answer);
                        tr("Nenhum item encontrado na biblioteca.")
                    } else {
                        trn(
                            "{count} item encontrado. Use as setas na lista de resultados.",
                            "{count} itens encontrados. Use as setas na lista de resultados.",
                            count as i64,
                        )
                        .replace("{count}", &count.to_string())
                    };
                    let rows = found.iter().map(media_row).collect();
                    shown.replace(found);
                    show(Found { rows, status, focus_list: count > 0 });
                },
            );
        };
        let answer = dialogs::find(&self.ui.frame, finder, search, |_, _, _| false);
        let FinderAnswer { action, row, query } = answer;
        let results = results.take();
        let (Some(action), Some(media)) = (action, row.and_then(|row| results.get(row)).cloned()) else { return };
        if action == 1 {
            self.enqueue_from_library(&media.path, &media.label);
            return;
        }
        let query = query.trim();
        let title =
            if query.is_empty() { tr("Resultados da biblioteca") } else { tr!("Busca: {query}", query = query) };
        let text = tr!("{count} resultados abertos em uma nova lista.", count = results.len());
        let items = results.into_iter().map(|media| (media.path, media.label)).collect();
        self.open_items(&title, items, row.unwrap_or(0), text);
    }

    fn enqueue_from_library(&self, path: &str, label: &str) {
        let added = self.state.borrow_mut().playing_mut().enqueue(path, Some(label.to_owned()));
        if added {
            let tab = self.state.borrow().playing_tab;
            self.refresh_list(tab);
            self.play_sound(Sound::QueueAdded);
            self.announce(tr!("{item} adicionado à fila de reprodução.", item = label), Notice::Confirmations);
        } else {
            self.announce(tr("Este item já está na fila de reprodução."), Notice::Errors);
        }
    }

    pub fn show_history(self: &Rc<Self>) {
        if !self.has_library() {
            return;
        }
        let views = [View::Recent, View::All, View::MostPlayed];
        let limit = self.state.borrow().settings.int("smart_library_history_limit");
        let entries: Rc<RefCell<(usize, Vec<Played>)>> = Rc::default();
        let finder = history_finder();
        let app = self.clone();
        let shown = entries.clone();
        let search = move |query: String, choice: usize, show: Rc<dyn Fn(Found)>| {
            let shown = shown.clone();
            app.ask_library(
                move |library| library.history(views[choice], &query, limit),
                move |_, found| {
                    let found = found.unwrap_or_default();
                    let count = found.len();
                    let (one, many) = if views[choice] == View::All {
                        ("{count} reprodução no histórico.", "{count} reproduções no histórico.")
                    } else {
                        ("{count} item no histórico.", "{count} itens no histórico.")
                    };
                    let status = if count == 0 {
                        tr("O histórico está vazio.")
                    } else {
                        trn(one, many, count as i64).replace("{count}", &count.to_string())
                    };
                    let rows = found.iter().map(|entry| history_row(views[choice], entry)).collect();
                    shown.replace((choice, found));
                    show(Found { rows, status, focus_list: false });
                },
            );
        };
        let app = self.clone();
        let listed = entries.clone();
        // Remover e limpar deixam a janela aberta.
        let act = move |action: usize, row: Option<usize>, refresh: Rc<dyn Fn()>| match action {
            2 => {
                let (choice, entry) = {
                    let listed = listed.borrow();
                    let Some(entry) = row.and_then(|row| listed.1.get(row)).cloned() else { return true };
                    (listed.0, entry)
                };
                let name = entry.label.clone();
                app.ask_library(
                    move |library| match views[choice] {
                        View::All => library.remove_history_entry(entry.id),
                        _ => library.remove_history_of(&entry.path),
                    },
                    move |app, done| {
                        if done.is_none() {
                            let text = tr("Não foi possível remover esta entrada do histórico.");
                            app.announce(text, Notice::Errors);
                            return;
                        }
                        refresh();
                        app.announce(tr!("{item} removido do histórico.", item = name), Notice::Confirmations);
                    },
                );
                true
            }
            3 => {
                app.clear_history(move || refresh());
                true
            }
            _ => false,
        };
        let answer = dialogs::find(&self.ui.frame, finder, search, act);
        let entries = entries.take().1;
        let (Some(action), Some(entry)) = (answer.action, answer.row.and_then(|row| entries.get(row))) else { return };
        if action == 1 {
            self.enqueue_from_library(&entry.path, &entry.label);
        } else {
            let items = vec![(entry.path.clone(), entry.label.clone())];
            self.open_items(&entry.label, items, 0, entry.label.clone());
        }
    }

    pub fn clear_history(&self, after: impl FnOnce() + 'static) {
        if !self.has_library() {
            return;
        }
        let question = tr("Deseja apagar todo o histórico de reprodução?");
        if !dialogs::confirm(&self.ui.frame, &tr("Limpar histórico"), &question) {
            return;
        }
        self.ask_library(
            |library| library.clear_history(),
            |app, done| {
                after();
                app.finish_clearing(done, "Histórico de reprodução apagado.", "Não foi possível limpar o histórico.");
            },
        );
    }

    fn finish_clearing(&self, done: Option<()>, success: &str, failure: &str) {
        match done {
            Some(()) => self.announce(tr(success), Notice::Confirmations),
            None => self.announce(tr(failure), Notice::Errors),
        }
    }

    /// Esquece, na memória, onde estas mídias pararam; o banco é de quem chama.
    pub fn forget_cached_positions(&self, paths: &[String]) {
        let mut library = self.library.borrow_mut();
        for path in paths {
            library.positions.remove(&path_key(path));
        }
    }

    pub fn clear_positions(&self) {
        if !self.has_library() {
            return;
        }
        self.library.borrow_mut().positions.clear();
        self.ask_library(
            |library| library.clear_positions(),
            |app, done| {
                let failure = "Não foi possível apagar as posições de retomada.";
                app.finish_clearing(done, "Posições de retomada apagadas.", failure);
            },
        );
    }

    pub fn clear_library(&self) {
        if !self.has_library() {
            return;
        }
        let question =
            tr("Isso apaga o índice, os favoritos, as avaliações, o histórico e as posições de retomada. Continuar?");
        if !dialogs::confirm(&self.ui.frame, &tr("Limpar biblioteca"), &question) {
            return;
        }
        self.ask_library(
            |library| library.clear(),
            |app, done| {
                if done.is_some() {
                    app.library.borrow_mut().positions.clear();
                    app.set_setting("smart_library_indexed_folders", Vec::<String>::new());
                    app.refresh_marks(app.playlist_tab());
                }
                app.finish_clearing(done, "Biblioteca limpa.", "Não foi possível limpar a biblioteca.");
            },
        );
    }

    pub fn library_statistics(&self) {
        if !self.has_library() {
            return;
        }
        self.ask_library(
            |library| library.statistics(),
            |app, found| {
                let text = found.map_or_else(unavailable, |found| {
                    tr!(
                        "{media} mídias indexadas em {folders} pastas, {favorites} favoritas, {history} reproduções no histórico.",
                        media = found.media,
                        folders = found.folders,
                        favorites = found.favorites,
                        history = found.history
                    )
                });
                app.status(&text);
                app.announce(text, Notice::Confirmations);
            },
        );
    }

    pub fn show_retrospective(&self) {
        if !self.has_library() {
            return;
        }
        self.ask_library(
            |library| library.history(View::All, "", -1),
            |app, found| {
                let Some(entries) = found else { return app.announce(unavailable(), Notice::Errors) };
                let mut years: Vec<i64> = entries.iter().filter_map(|entry| Some(entry.when.as_ref()?.year)).collect();
                years.sort_unstable_by(|a, b| b.cmp(a));
                years.dedup();
                let year = if years.len() > 1 {
                    let names: Vec<String> = years.iter().map(i64::to_string).collect();
                    let title = tr("Retrospectiva do ano");
                    let label = tr("Ano da retrospectiva");
                    match dialogs::choose(&app.ui.frame, &title, &label, &names, 0) {
                        Some(index) => years[index],
                        None => return,
                    }
                } else {
                    match years.first() {
                        Some(year) => *year,
                        None => return app.announce(tr("O histórico está vazio."), Notice::Errors),
                    }
                };
                let title = tr!("Retrospectiva de {year}", year = year);
                let text = crate::retrospective::text(&entries, year);
                dialogs::read_text(&app.ui.frame, &title, &tr("Retrospectiva do ano"), &text);
            },
        );
    }

    // Pastas indexadas

    pub fn index_folder(&self) {
        if !self.has_library() {
            return;
        }
        let folder = self.state.borrow().settings.text("last_open_dir").to_owned();
        let title = tr("Escolha uma pasta para indexar na biblioteca");
        if let Some(path) = dialogs::choose_folder(&self.ui.frame, &title, &folder) {
            self.index_folder_at(path);
        }
    }

    pub fn index_folder_at(&self, path: String) {
        if !self.has_library() {
            return;
        }
        let name = keytune_core::paths::display_name(&path);
        let text = tr!("Indexando {name} na biblioteca. Isso continua em segundo plano.", name = name);
        self.announce(text, Notice::Progress);
        self.remember_indexed_folder(&path);
        self.index(vec![path], |app, count| {
            let text = match count {
                None => return app.announce(tr("A indexação não pôde ser concluída."), Notice::Errors),
                Some(count) => trn(
                    "Indexação concluída: {count} mídia adicionada à biblioteca.",
                    "Indexação concluída: {count} mídias adicionadas à biblioteca.",
                    count as i64,
                )
                .replace("{count}", &count.to_string()),
            };
            app.status(&text);
            app.announce(text, Notice::Confirmations);
        });
    }

    pub fn remember_indexed_folder(&self, path: &str) {
        let key = path_key(path);
        let mut folders = self.state.borrow().settings.list("smart_library_indexed_folders");
        folders.retain(|folder| path_key(folder) != key);
        folders.insert(0, keytune_core::paths::absolute(path).to_string_lossy().into_owned());
        self.set_setting("smart_library_indexed_folders", folders);
    }

    /// A varredura do disco é em outra thread; só a gravação ocupa o banco.
    fn index(&self, folders: Vec<String>, done: impl FnOnce(&Rc<Self>, Option<usize>) + 'static) {
        let scan = move || -> Option<Vec<String>> {
            let mut found = Vec::new();
            for folder in &folders {
                found.extend(keytune_core::media::collect_media(Path::new(folder)).ok()?);
            }
            Some(found)
        };
        self.in_background("indexar", scan, move |app, found| {
            let Some(found) = found else { return done(app, None) };
            app.ask_library(move |library| library.register(found.iter().map(|path| (path.as_str(), ""))), done);
        });
    }

    pub fn refresh_index(&self) {
        if !self.has_library() {
            return;
        }
        let folders = self.state.borrow().settings.list("smart_library_indexed_folders");
        let folders: Vec<String> = folders.into_iter().filter(|folder| Path::new(folder).is_dir()).collect();
        if folders.is_empty() {
            self.announce(tr("Nenhuma pasta indexada ainda. Use Biblioteca, Indexar pasta."), Notice::Errors);
            return;
        }
        let count = folders.len();
        self.tell_library(|library| library.forget_missing().map(drop));
        self.index(folders, |app, _| app.refresh_marks(app.playlist_tab()));
        let text = trn(
            "Atualizando {count} pasta indexada em segundo plano.",
            "Atualizando {count} pastas indexadas em segundo plano.",
            count as i64,
        );
        self.announce(text.replace("{count}", &count.to_string()), Notice::Progress);
    }

    // Acompanhamento do que toca

    /// Onde a mídia atual de uma aba parou da última vez, ou 0.
    pub fn resume_position(&self, tab: usize) -> i64 {
        // Um capítulo escolhido numa lista do YouTube manda sobre qualquer posição guardada.
        let current = self.state.borrow().tabs.get(tab).and_then(|tab| tab.playlist.current_path().map(str::to_owned));
        if let Some(start) = current.and_then(|path| crate::yt_resume::take_chapter(&path)) {
            return start;
        }
        let (path, name) = {
            let state = self.state.borrow();
            if !state.settings.bool("smart_library_resume_enabled") {
                return 0;
            }
            let Some(playlist) = state.tabs.get(tab).map(|tab| &tab.playlist) else { return 0 };
            let Some(path) = playlist.current_path().filter(|path| can_resume(path)) else { return 0 };
            (path.to_owned(), playlist.current_label().unwrap_or_default().to_owned())
        };
        let position = self.library.borrow().positions.get(&path_key(&resume_path(&path))).copied().unwrap_or(0);
        // Um vídeo do YouTube que a conta assistiu em parte retoma de onde ela parou, se a biblioteca não
        // sabe de uma posição mais nova. A dica é gasta de todo jeito.
        let hint = crate::yt_resume::take(&path);
        let position = if position > 0 { position } else { hint };
        if position > 0 {
            self.status(&tr!("Retomando {item} em {position}.", item = name, position = clock(position)));
        }
        position
    }

    /// Meio em meio segundo: registra no histórico e guarda a posição.
    pub fn track_playback(&self) {
        let (player, history, limit) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            let history = settings.bool("smart_library_history_enabled");
            (state.player(), history, settings.int("smart_library_history_limit"))
        };
        let (Some(path), Some(position)) = (&player.path, player.position_ms) else { return };
        if self.library.borrow().worker.is_none() || player.loading || !player.playing {
            return;
        }
        let duration = player.duration_ms.unwrap_or(0);
        let quarter = if duration > 0 { (duration / 4).max(1) } else { HISTORY_MINIMUM_MS };
        let (record, save) = {
            let mut library = self.library.borrow_mut();
            let tracking = &mut library.tracking;
            // Os dois players da passagem contam as cargas cada um por si.
            if tracking.load.0 != player.load || tracking.load.1 != *path {
                *tracking = Tracking { load: (player.load, path.clone()), ..Tracking::default() };
            }
            let record = history && !tracking.recorded && position >= quarter.min(HISTORY_MINIMUM_MS);
            tracking.recorded |= record;
            // Voltar para trás também muda o ponto a guardar.
            let save = (position - tracking.next_save_ms + RESUME_SAVE_INTERVAL_MS).abs() >= RESUME_SAVE_INTERVAL_MS;
            if save {
                tracking.next_save_ms = position + RESUME_SAVE_INTERVAL_MS;
            }
            (record, save)
        };
        if record {
            let (path, label) = (path.clone(), self.playing_label());
            self.tell_library(move |library| library.record_playback(&path, &label, position, duration, limit));
        }
        if save {
            self.save_resume_position(false);
        }
    }

    fn playing_label(&self) -> String {
        without_position(self.state.borrow().playing().current_label().unwrap_or_default()).to_owned()
    }

    /// Guarda onde a mídia atual está. `leaving`: antes de trocar ou fechar.
    pub fn save_resume_position(&self, leaving: bool) {
        let (player, enabled, minimum, edge, matches) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            let player = state.player();
            let matches = player.path.is_some() && player.path.as_deref() == state.playing().current_path();
            (
                player,
                settings.bool("smart_library_resume_enabled"),
                settings.int("smart_library_resume_minimum_minutes") * 60_000,
                settings.int("smart_library_resume_edge_seconds") * 1000,
                matches,
            )
        };
        let (Some(path), Some(position)) = (player.path, player.position_ms) else { return };
        if !enabled || !matches || player.loading || !can_resume(&path) || self.library.borrow().worker.is_none() {
            return;
        }
        let path = resume_path(&path);
        let duration = player.duration_ms.unwrap_or(0);
        let key = path_key(&path);
        if should_remember(position, duration, minimum, edge) && !player.ended {
            let label = self.playing_label();
            {
                let mut library = self.library.borrow_mut();
                library.positions.insert(key, position);
                library.tracking.saved = true;
            }
            self.tell_library(move |library| library.remember_position(&path, &label, position, duration));
        } else {
            let forget = {
                let mut library = self.library.borrow_mut();
                let near_end = duration > 0 && position > duration - edge;
                let forget = std::mem::take(&mut library.tracking.saved) || (leaving && near_end);
                forget && library.positions.remove(&key).is_some()
            };
            if forget {
                self.tell_library(move |library| library.forget_position(&path));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stopping_point_is_not_part_of_the_name() {
        let twice = "Livro — parou em 12:34 de 1:00:00 — parou em 20:10 de 1:00:00";
        assert_eq!([without_position("Livro — parou em 12:34"), without_position(twice)], ["Livro", "Livro"]);
        assert_eq!(without_position("Ela — parou em casa"), "Ela — parou em casa");
    }
}
