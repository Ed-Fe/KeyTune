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
use wxdragon::prelude::{Dialog, MessageDialogStyle};

use crate::app::{App, Attempt, Notice, clock, selected_rows};
use crate::background::Worker;
use crate::dialogs;
use crate::finder::{self, Column, Finder, FinderAnswer, Found, Needs, Refresh};
use crate::sounds::Sound;

thread_local! {
    /// A busca da biblioteca (Ctrl+G) foi pedida e ainda não terminou: esperando o resumo ou com a
    /// janela aberta.
    static SEARCH_PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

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

/// O resumo da biblioteca, que abre a busca e vira a fala de "Resumo da biblioteca".
fn statistics_text(found: &keytune_library::Statistics) -> String {
    tr!(
        "{media} mídias indexadas em {folders} pastas, {favorites} favoritas, {history} reproduções no histórico.",
        media = found.media,
        folders = found.folders,
        favorites = found.favorites,
        history = found.history
    )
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

/// O ponto em que a reprodução parou, com a duração quando se sabe; vazio se não há ponto.
fn position_text(position_ms: i64, duration_ms: i64) -> String {
    match (position_ms, duration_ms) {
        (0, _) => String::new(),
        (position, total) if total > 0 => format!("{} / {}", clock(position), clock(total)),
        (position, _) => clock(position),
    }
}

/// As colunas do histórico em cada modo, na ordem da tela.
fn history_columns(view: View) -> Vec<Column> {
    let columns: [(&str, i32); 4] = match view {
        View::Recent => [("Item", 260), ("Quando", 160), ("Tipo", 130), ("Reproduções", 100)],
        View::All => [("Item", 260), ("Quando", 160), ("Parou em", 110), ("Tipo", 130)],
        View::MostPlayed => [("Item", 260), ("Reproduções", 100), ("Última vez", 160), ("Marcadores", 140)],
    };
    columns.into_iter().map(|(title, width)| Column::new(tr(title), width)).collect()
}

/// Os textos de uma linha do histórico, um por coluna, depois do nome do item.
fn history_cells(view: View, entry: &Played) -> Vec<String> {
    let when = when_text(entry.when.as_ref());
    let cells = match view {
        View::Recent => [when, kind_text(&entry.path), times(entry.play_count)],
        View::All => [when, position_text(entry.position_ms, entry.duration_ms), kind_text(&entry.path)],
        View::MostPlayed => [times(entry.play_count), when, marks_text(entry.favorite, entry.rating)],
    };
    std::iter::once(entry.label.clone()).chain(cells).collect()
}

fn history_description(view: View) -> String {
    tr(match view {
        View::All => "Cada reprodução em uma linha, da mais nova para a mais antiga.",
        View::MostPlayed => "Uma linha por item, do mais tocado para o menos tocado.",
        View::Recent => {
            "Uma linha por item, do mais recente para o mais antigo. Ouvir de novo leva o item para o topo."
        }
    })
}

fn history_status(view: View, count: usize) -> String {
    let (one, many) = if view == View::All {
        ("{count} reprodução no histórico.", "{count} reproduções no histórico.")
    } else {
        ("{count} item no histórico.", "{count} itens no histórico.")
    };
    trn(one, many, count as i64).replace("{count}", &count.to_string())
}

/// Os botões do histórico, na ordem: o de remover muda de texto conforme cada linha seja uma mídia ou
/// uma reprodução.
fn history_action_labels(view: View) -> Vec<String> {
    let remove = if view == View::All { "Re&mover entrada" } else { "Re&mover do histórico" };
    ["&Reproduzir", "&Adicionar à fila", remove, "&Limpar histórico"].map(tr).to_vec()
}

/// A coluna "Avaliação" da busca: "favorito, 3 estrelas", ou só as estrelas sem o favorito.
fn rating_cell(favorite: bool, rating: i64) -> String {
    let rating = stars(rating);
    if favorite { format!("{}, {rating}", tr("favorito")) } else { rating }
}

/// Os textos de uma linha da busca, um por coluna.
fn media_cells(media: &Media) -> Vec<String> {
    let folder = if media.folder.is_empty() { tr("mídia remota") } else { media.folder.clone() };
    vec![media.label.clone(), rating_cell(media.favorite, media.rating), folder]
}

/// A janela de busca na biblioteca, com o último texto procurado e o resumo da biblioteca.
pub(crate) fn search_finder(query: String, summary: String) -> Finder {
    let description =
        if summary.is_empty() { tr("Procura em tudo que já foi indexado na biblioteca.") } else { summary };
    Finder {
        title: tr("Buscar na biblioteca"),
        size: (720, 540),
        description,
        query_label: tr("&Procurar por"),
        query,
        choice_label: tr("&Filtrar"),
        choices: ["Tudo na biblioteca", "Somente favoritos", "Somente avaliados", "Somente já reproduzidos"]
            .map(tr)
            .to_vec(),
        choice_first: false,
        list_name: tr("Resultados da busca"),
        columns: [("Item", 260), ("Avaliação", 110), ("Pasta", 240)]
            .map(|(title, width)| Column::new(tr(title), width))
            .to_vec(),
        status: tr("Digite um texto e pressione Enter para procurar."),
        search_button: Some(tr("&Procurar")),
        actions: vec![(tr("&Reproduzir"), Needs::Row), (tr("Adicionar à &fila"), Needs::Row)],
        close: tr("&Fechar"),
        list_first: false,
        search_at_start: false,
    }
}

/// A janela do histórico de reprodução. O Fechar fica com o E: o F já é do Filtrar por texto.
pub(crate) fn history_finder() -> Finder {
    let labels = history_action_labels(View::Recent);
    let needs = [Needs::Row, Needs::Row, Needs::Row, Needs::AnyRow];
    Finder {
        title: tr("Histórico de reprodução"),
        size: (780, 560),
        description: history_description(View::Recent),
        query_label: tr("&Filtrar por texto"),
        query: String::new(),
        choice_label: tr("&Ver"),
        choices: ["Recentes", "Todas as reproduções", "Mais tocadas"].map(tr).to_vec(),
        choice_first: true,
        list_name: tr("Histórico de reprodução"),
        columns: history_columns(View::Recent),
        status: String::new(),
        search_button: None,
        actions: labels.into_iter().zip(needs).collect(),
        close: tr("F&echar"),
        list_first: true,
        search_at_start: true,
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
        // Um segundo pedido, enquanto o primeiro espera o resumo ou a janela está aberta, não empilha outra.
        if SEARCH_PENDING.replace(true) {
            return;
        }
        // O resumo da biblioteca abre a janela, como no Python.
        self.ask_library(
            |library| library.statistics(),
            |app, found| {
                app.show_search(found.map_or_else(unavailable, |found| statistics_text(&found)));
                SEARCH_PENDING.set(false);
            },
        );
    }

    fn show_search(self: &Rc<Self>, summary: String) {
        let results: Rc<RefCell<Vec<Media>>> = Rc::default();
        let shown = results.clone();
        let app = self.clone();
        let scopes = [Scope::All, Scope::Favorites, Scope::Rated, Scope::Played];
        let query = self.library.borrow().last_query.clone();
        let finder = search_finder(query, summary);
        let search = move |query: String, choice: usize, show: Rc<dyn Fn(Found)>| {
            if query.trim().is_empty() && choice == 0 {
                shown.replace(Vec::new());
                show(Found::rows(Vec::new(), tr("Digite um texto para procurar na biblioteca."), false));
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
                    let rows = found.iter().map(media_cells).collect();
                    shown.replace(found);
                    show(Found::rows(rows, status, count > 0));
                },
            );
        };
        let answer = finder::find(&self.ui.frame, finder, search, |_, _, _, _| false);
        let FinderAnswer { action, row, query } = answer;
        // O texto fica para a próxima vez, mesmo sem escolher nada.
        let query = query.trim().to_owned();
        self.library.borrow_mut().last_query.clone_from(&query);
        let results = results.take();
        let (Some(action), Some(media)) = (action, row.and_then(|row| results.get(row)).cloned()) else { return };
        if action == 1 {
            self.enqueue_from_library(&media.path, &media.label);
            return;
        }
        let title =
            if query.is_empty() { tr("Resultados da biblioteca") } else { tr!("Busca: {query}", query = query) };
        let text = tr!("{count} resultados abertos em uma nova lista.", count = results.len());
        let items: Vec<(String, String)> = results.into_iter().map(|media| (media.path, media.label)).collect();
        // Quem começa a tocar é o item escolhido, não o primeiro.
        let start = items.iter().position(|(path, _)| *path == media.path).unwrap_or(0);
        self.open_items(&title, items, start, text);
    }

    fn enqueue_from_library(&self, path: &str, label: &str) {
        let label = if label.is_empty() { path } else { label };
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
        let limit = self.state.borrow().settings.int("smart_library_history_limit").max(1);
        let entries: Rc<RefCell<(usize, Vec<Played>)>> = Rc::default();
        let finder = history_finder();
        let app = self.clone();
        let shown = entries.clone();
        let search = move |query: String, choice: usize, show: Rc<dyn Fn(Found)>| {
            let shown = shown.clone();
            app.ask_library(
                move |library| library.history(views[choice], &query, limit),
                move |_, found| {
                    let (view, found) = (views[choice], found.unwrap_or_default());
                    let count = found.len();
                    let status = if count == 0 { tr("O histórico está vazio.") } else { history_status(view, count) };
                    let rows = found.iter().map(|entry| history_cells(view, entry)).collect();
                    shown.replace((choice, found));
                    show(Found {
                        rows,
                        columns: Some(history_columns(view)),
                        description: Some(history_description(view)),
                        action_labels: Some(history_action_labels(view)),
                        status,
                        focus_list: false,
                    });
                },
            );
        };
        let app = self.clone();
        let listed = entries.clone();
        // Remover e limpar deixam a janela aberta.
        let act = move |dialog: &Dialog, action: usize, row: Option<usize>, refresh: Refresh| match action {
            2 => {
                let (choice, entry) = {
                    let listed = listed.borrow();
                    let Some(entry) = row.and_then(|row| listed.1.get(row)).cloned() else { return true };
                    (listed.0, entry)
                };
                let name = entry.label.clone();
                app.ask_library(
                    // Em Recentes e Mais tocadas, cada linha vale todas as reproduções da mídia.
                    move |library| match views[choice] {
                        View::All => library.remove_history_entry(entry.id),
                        _ => library.remove_history_of(&entry.path),
                    },
                    move |app, done| {
                        if done.is_none() {
                            let text = tr("Não foi possível remover esta entrada do histórico.");
                            app.announce(text, Notice::Answer);
                            return;
                        }
                        app.announce(tr!("{item} removido do histórico.", item = name), Notice::Answer);
                        refresh(row);
                    },
                );
                true
            }
            3 => {
                app.clear_history_in(dialog, refresh);
                true
            }
            _ => false,
        };
        let answer = finder::find(&self.ui.frame, finder, search, act);
        let entries = entries.take().1;
        let (Some(action), Some(entry)) = (answer.action, answer.row.and_then(|row| entries.get(row))) else { return };
        if action == 1 {
            self.enqueue_from_library(&entry.path, &entry.label);
        } else {
            let items = vec![(entry.path.clone(), entry.label.clone())];
            self.open_items(&entry.label, items, 0, entry.label.clone());
        }
    }

    /// "Limpar histórico de reprodução", do menu.
    pub fn clear_history(&self) {
        if !self.has_library() {
            return;
        }
        let question = tr("Deseja apagar todo o histórico de reprodução?");
        if !dialogs::confirm_no(&self.ui.frame, &tr("Limpar histórico"), &question) {
            return;
        }
        self.ask_library(
            |library| library.clear_history(),
            |app, done| {
                let (success, failure) = ("Histórico de reprodução apagado.", "Não foi possível limpar o histórico.");
                app.finish_clearing(done, success, failure);
            },
        );
    }

    /// "Limpar histórico", da janela do histórico: sem o som da pergunta, e as falas não dependem das
    /// categorias de avisos, como no Python.
    fn clear_history_in(&self, dialog: &Dialog, refresh: Refresh) {
        let question = tr("Deseja apagar todo o histórico de reprodução?");
        if !dialogs::confirm_no_quietly(dialog, &tr("Limpar histórico"), &question) {
            return;
        }
        self.ask_library(
            |library| library.clear_history(),
            move |app, done| match done {
                None => app.announce(tr("Não foi possível limpar o histórico."), Notice::Answer),
                Some(()) => {
                    app.announce(tr("Histórico de reprodução apagado."), Notice::Answer);
                    refresh(Some(0));
                }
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
        // Apaga tudo e não tem volta: o Enter vale "Não", com o ícone de aviso, como no Python.
        let icon = MessageDialogStyle::IconWarning;
        if !dialogs::confirm_no_with_icon(&self.ui.frame, &tr("Limpar biblioteca"), &question, icon) {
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
                let text = found.map_or_else(unavailable, |found| statistics_text(&found));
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
                // O ano de agora sempre está na lista, mesmo sem reproduções nele.
                let now =
                    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
                let current = crate::local_time::local_date(now as i64).0;
                let years = crate::retrospective::years(&entries, current);
                let year = if years.len() > 1 {
                    let names: Vec<String> = years.iter().map(i64::to_string).collect();
                    let title = tr("Retrospectiva do ano");
                    let label = tr("Ano da retrospectiva");
                    let start = years.iter().position(|year| *year == current).unwrap_or(0);
                    match dialogs::choose(&app.ui.frame, &title, &label, &names, start) {
                        Some(index) => years[index],
                        None => return,
                    }
                } else {
                    current
                };
                let title = tr!("Retrospectiva de {year}", year = year);
                let text = crate::retrospective::text(&entries, year);
                let label = format!("{}:", tr("Retrospectiva do ano"));
                dialogs::read_text(&app.ui.frame, &title, &label, &text);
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
        let path = path.trim().to_owned();
        if path.is_empty() || !Path::new(&path).is_dir() {
            self.announce(tr("Pasta indisponível para indexar."), Notice::Errors);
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

    /// Uma pasta aberta pelos recentes entra na biblioteca sem avisos, se a preferência permite.
    pub fn index_opened_folder(&self, path: &str) {
        let enabled = self.state.borrow().settings.bool("smart_library_index_opened_folders");
        if !enabled || self.library.borrow().worker.is_none() || !Path::new(path).is_dir() {
            return;
        }
        self.remember_indexed_folder(path);
        self.index(vec![path.to_owned()], |_, _| {});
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

    fn played(label: &str, path: &str) -> Played {
        let when = Moment { year: 2026, month: 3, day: 9, weekday: 0, time: "08:05".into(), days_ago: 40 };
        Played {
            id: 7,
            path: path.into(),
            label: label.into(),
            when: Some(when),
            play_count: 3,
            position_ms: 75_000,
            duration_ms: 3_600_000,
            favorite: true,
            rating: 4,
        }
    }

    fn titles(columns: Vec<Column>) -> Vec<String> {
        columns.into_iter().map(|column| column.title).collect()
    }

    #[test]
    fn each_history_view_has_the_columns_of_the_python_dialog() {
        assert_eq!(titles(history_columns(View::Recent)), ["Item", "Quando", "Tipo", "Reproduções"]);
        assert_eq!(titles(history_columns(View::All)), ["Item", "Quando", "Parou em", "Tipo"]);
        assert_eq!(titles(history_columns(View::MostPlayed)), ["Item", "Reproduções", "Última vez", "Marcadores"]);
        let widths = |view| history_columns(view).iter().map(|column| column.width).collect::<Vec<_>>();
        assert_eq!(widths(View::Recent), [260, 160, 130, 100]);
        assert_eq!(widths(View::All), [260, 160, 110, 130]);
        assert_eq!(widths(View::MostPlayed), [260, 100, 160, 140]);
    }

    #[test]
    fn a_history_row_has_one_cell_per_column() {
        let entry = played("Faixa", "C:\\musicas\\faixa.mp3");
        for view in [View::Recent, View::All, View::MostPlayed] {
            assert_eq!(history_cells(view, &entry).len(), history_columns(view).len(), "{view:?}");
        }
        assert_eq!(history_cells(View::Recent, &entry), ["Faixa", "09/03/2026 08:05", "arquivo local", "3 vezes"]);
        assert_eq!(history_cells(View::All, &entry), ["Faixa", "09/03/2026 08:05", "1:15 / 1:00:00", "arquivo local"]);
        assert_eq!(
            history_cells(View::MostPlayed, &entry),
            ["Faixa", "3 vezes", "09/03/2026 08:05", "favorito, 4 estrelas"]
        );
    }

    #[test]
    fn the_stopping_point_is_empty_without_one_and_has_no_total_without_a_duration() {
        assert_eq!(position_text(0, 3_600_000), "");
        assert_eq!(position_text(75_000, 0), "1:15");
        assert_eq!(position_text(75_000, 150_000), "1:15 / 2:30");
    }

    #[test]
    fn the_history_texts_follow_the_view() {
        assert_eq!(history_status(View::Recent, 1), "1 item no histórico.");
        assert_eq!(history_status(View::MostPlayed, 2), "2 itens no histórico.");
        assert_eq!(history_status(View::All, 1), "1 reprodução no histórico.");
        assert_eq!(history_status(View::All, 5), "5 reproduções no histórico.");
        assert!(history_description(View::Recent).ends_with("leva o item para o topo."));
        assert!(history_description(View::All).starts_with("Cada reprodução"));
        assert!(history_description(View::MostPlayed).contains("mais tocado"));
        // Em "Todas as reproduções" cada linha é uma entrada; nas outras, a mídia toda.
        assert_eq!(history_action_labels(View::All)[2], "Re&mover entrada");
        assert_eq!(history_action_labels(View::Recent)[2], "Re&mover do histórico");
        assert_eq!(history_action_labels(View::MostPlayed)[2], "Re&mover do histórico");
        assert_eq!(history_action_labels(View::Recent)[3], "&Limpar histórico");
    }

    #[test]
    fn the_history_window_asks_for_the_view_before_the_filter_and_starts_on_the_list() {
        let finder = history_finder();
        assert!(finder.choice_first && finder.list_first && finder.search_at_start);
        assert_eq!(finder.choices, ["Recentes", "Todas as reproduções", "Mais tocadas"]);
        assert_eq!(finder.query_label, "&Filtrar por texto");
        assert_eq!(finder.choice_label, "&Ver");
        assert_eq!(finder.close, "F&echar");
        let needs: Vec<Needs> = finder.actions.iter().map(|(_, needs)| *needs).collect();
        assert_eq!(needs, [Needs::Row, Needs::Row, Needs::Row, Needs::AnyRow]);
    }

    #[test]
    fn the_search_window_describes_the_library_and_has_three_columns() {
        let finder = search_finder(
            "rock".into(),
            "3 mídias indexadas em 1 pastas, 0 favoritas, 0 reproduções no histórico.".into(),
        );
        assert!(finder.description.starts_with("3 mídias indexadas"));
        assert_eq!(finder.query, "rock");
        assert_eq!(titles(finder.columns.clone()), ["Item", "Avaliação", "Pasta"]);
        assert_eq!(finder.list_name, "Resultados da busca");
        assert_eq!(finder.status, "Digite um texto e pressione Enter para procurar.");
        assert!(!finder.choice_first && !finder.list_first && !finder.search_at_start);
        let needs: Vec<Needs> = finder.actions.iter().map(|(_, needs)| *needs).collect();
        assert_eq!(needs, [Needs::Row, Needs::Row]);
        // Sem o resumo, a janela diz o que a busca faz.
        let plain = search_finder(String::new(), String::new());
        assert_eq!(plain.description, "Procura em tudo que já foi indexado na biblioteca.");
    }

    #[test]
    fn a_result_row_has_the_item_the_rating_and_the_folder() {
        let media = Media {
            path: "C:\\musicas\\faixa.mp3".into(),
            label: "Faixa".into(),
            folder: "C:\\musicas".into(),
            favorite: true,
            rating: 3,
            ..Media::default()
        };
        assert_eq!(media_cells(&media), ["Faixa", "favorito, 3 estrelas", "C:\\musicas"]);
        let remote = Media { label: "Rádio".into(), rating: 0, ..Media::default() };
        assert_eq!(media_cells(&remote), ["Rádio", "sem avaliação", "mídia remota"]);
        assert_eq!(rating_cell(true, 0), "favorito, sem avaliação");
        assert_eq!(rating_cell(false, 1), "1 estrela");
    }

    #[test]
    fn the_library_summary_is_the_python_sentence() {
        let found = keytune_library::Statistics { media: 12, folders: 2, favorites: 3, history: 40 };
        assert_eq!(
            statistics_text(&found),
            "12 mídias indexadas em 2 pastas, 3 favoritas, 40 reproduções no histórico."
        );
    }
}
