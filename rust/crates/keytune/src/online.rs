//! As abas de rádios, podcasts e YouTube.
//!
//! Cada uma é uma busca em cima e uma lista só: o início fica embaixo e cada
//! pasta aberta entra por cima, numa pilha. Nada disso existe até a pessoa
//! abrir a aba, e nenhum pedido à internet é feito pela thread da tela.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::thread;

use keytune_core::i18n::{fill, tr, trn};
use keytune_core::tr;
use keytune_library::Library;
use keytune_net::account::Account;
use keytune_net::browser_login;
use keytune_net::music::{self, Found, List, SearchKind, Target, Token};
use keytune_net::podcasts::{self, Episode, Show};
use keytune_net::radio::{self, Group, Station};
use keytune_net::youtube::{self, Source, Video};
use keytune_net::yt_discover::{self, Entry, Node, SearchKind as YtSearch};
use keytune_net::{PAGE_SIZE, Page, youtubejs};
use wxdragon::prelude::*;

use crate::app::{App, Attempt, Notice, Page as TabPage, Rows, Tab, clock, focused_row, select_row, selected_rows};
use crate::background::Release;
use crate::dialogs;
use crate::keys::Key;
use crate::sounds::Sound;

mod podcast_actions;
mod radio_actions;
mod yt_download_lists;
#[path = "yt_live_tab.rs"]
pub(crate) mod yt_live_tab;
mod yt_play_lists;
pub(crate) use yt_download_lists::{
    Pick as DownloadPick, expand as expand_download_picks, list_count as download_list_count,
};
mod regions;
pub(crate) mod yt_levels;

/// O maior OPML que se lê (o do Python).
const MAX_OPML_BYTES: u64 = 5 * 1024 * 1024;
/// Quantos feeds se leem ao mesmo tempo na lista de novidades (`_PARALLEL_FEEDS` do Python).
const PARALLEL_FEEDS: usize = 4;

thread_local! {
    /// As faixas de uma playlist da lista estão sendo lidas: outro Enter espera, como no Python.
    static LISTS_BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Solta `LISTS_BUSY` quando a leitura acaba, ou quando ela quebra e a resposta nunca chega.
struct ListsBusy;

impl Drop for ListsBusy {
    fn drop(&mut self) {
        LISTS_BUSY.set(false);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Radio,
    Podcasts,
    Youtube,
}

/// O que uma pasta mostra quando aberta.
#[derive(Debug, Clone, PartialEq)]
enum Folder {
    FavoriteStations,
    RecentStations,
    Countries,
    Country {
        code: String,
        name: String,
    },
    States {
        code: String,
        name: String,
    },
    Tags,
    Languages,
    Language(crate::radio_language::Merged),
    Stations(radio::Query),
    Subscriptions,
    NewEpisodes,
    UnfinishedEpisodes,
    RecentEpisodes,
    TopShows(String),
    PodcastCountries,
    Show(Box<Show>),
    SearchShows {
        text: String,
        country: String,
    },
    SearchEpisodes {
        text: String,
        country: String,
    },
    Videos(Source),
    AccountPlaylists,
    Tracks(List),
    SearchMusic {
        text: String,
        kind: SearchKind,
    },
    Artist(String),
    More {
        id: String,
        params: String,
    },
    Found(Vec<Found>),
    /// O chat ao vivo, as notificações, as inscrições e os canais.
    Live(yt_live_tab::Folder),
    /// As listas do YouTube comum e as páginas de canal (`yt_discover`).
    Yt(Node),
    /// Comentários, respostas, posts e capítulos, como listas da própria aba.
    Levels(yt_levels::Folder),
}

/// O que dá para buscar no YouTube Music, na ordem da caixa "Tipo".
const MUSIC_KINDS: [(SearchKind, &str); 5] = [
    (SearchKind::Songs, "Músicas"),
    (SearchKind::Videos, "Vídeos"),
    (SearchKind::Albums, "Álbuns"),
    (SearchKind::Artists, "Artistas"),
    (SearchKind::Playlists, "Playlists"),
];

/// Os tipos de resultado de cada opção de "Onde buscar".
fn result_kinds(youtube: bool) -> Vec<String> {
    if youtube {
        vec![tr("Vídeos"), tr("Canais"), tr("Playlists")]
    } else {
        MUSIC_KINDS.iter().map(|(_, name)| tr(name)).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Folder {
        folder: Folder,
        title: String,
        detail: String,
    },
    Station(Box<Station>),
    Show(Box<Show>),
    Episode(Box<Episode>),
    Video(Box<Video>),
    /// Sem a conta, toma o lugar das pastas dela.
    Connect,
    /// Uma linha do chat ao vivo, das notificações ou dos canais.
    Live(yt_live_tab::Entry),
    /// Um comentário, um post ou um capítulo, e a linha de escrever um comentário.
    Levels(yt_levels::Entry),
}

impl Item {
    fn folder(folder: Folder, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::Folder { folder, title: title.into(), detail: detail.into() }
    }

    /// Uma linha do KeyTube: vídeo, pasta, playlist ou item do YouTube Music.
    fn yt(entry: Entry) -> Self {
        match entry {
            Entry::Video(video, note) => {
                yt_live_tab::remember_note(&video.id, &note);
                Self::Video(Box::new(video))
            }
            Entry::Folder { node, title, detail } => Self::folder(Folder::Yt(node), title, detail),
            Entry::Playlist { id, title, owner } => {
                Self::folder(Folder::Videos(Source::List(yt_discover::playlist_url(&id))), title, owner)
            }
            Entry::Music(found) => Self::found(found),
        }
    }

    fn found(found: Found) -> Self {
        match found {
            Found::Track(video) => Self::Video(Box::new(video)),
            Found::Page { target, title, detail } => {
                let folder = match target {
                    Target::List(list) => Folder::Tracks(list),
                    Target::Artist(id) => Folder::Artist(id),
                    Target::More { id, params } => Folder::More { id, params },
                    Target::Items(items) => Folder::Found(items),
                };
                Self::Folder { folder, title, detail }
            }
        }
    }

    fn id(&self) -> String {
        match self {
            Self::Folder { folder, title, .. } => format!("{folder:?}{title}"),
            Self::Station(station) => station.key(),
            Self::Show(show) => show.key(),
            Self::Episode(episode) => episode.key(),
            Self::Video(video) => video.id.clone(),
            Self::Connect => "connect".to_owned(),
            Self::Live(entry) => entry.id(),
            Self::Levels(entry) => entry.id(),
        }
    }

    /// Uma linha que faz algo em vez de mostrar um item: a de conectar, a de escrever e as ações do canal.
    fn is_action(&self) -> bool {
        match self {
            Self::Connect => true,
            Self::Live(entry) => entry.is_action(),
            Self::Levels(entry) => entry.is_action(),
            _ => false,
        }
    }

    /// O caminho e o nome numa playlist. `None` para o que não toca.
    fn media(&self) -> Option<(String, String)> {
        match self {
            Self::Folder { .. } | Self::Show(_) | Self::Connect => None,
            Self::Station(station) => Some((station.media_path(), station.name.clone())),
            Self::Episode(episode) => Some((episode.media_path(), episode.playlist_label())),
            Self::Video(video) => Some((video.url(), video.title.clone())),
            Self::Live(entry) => entry.media(),
            Self::Levels(entry) => entry.media(),
        }
    }

    /// O que abre por cima, e o título da lista nova.
    fn opens(&self) -> Option<(Folder, String)> {
        match self {
            Self::Folder { folder, title, .. } => {
                let title = match folder {
                    Folder::Country { name, .. } => tr!("Rádios de {country}", country = name),
                    Folder::States { name, .. } => tr!("Estados e regiões de {country}", country = name),
                    Folder::Stations(radio::Query::State { state, .. }) => tr!("Rádios de {place}", place = state),
                    Folder::Stations(radio::Query::Tag(tag)) => tr!("Gênero {name}", name = tag),
                    Folder::Stations(radio::Query::Language(name)) => tr!("Idioma {name}", name = name),
                    Folder::Language(language) => tr!("Idioma {name}", name = language.title()),
                    Folder::TopShows(code) if !code.is_empty() && !title.contains(' ') => {
                        tr!("Mais populares em {country}", country = title)
                    }
                    Folder::Yt(node) => yt_discover::level_title(node, title),
                    Folder::Levels(levels) => levels.level_title(),
                    _ => title.clone(),
                };
                Some((folder.clone(), title))
            }
            Self::Show(show) => Some((Folder::Show(show.clone()), show.title.clone())),
            Self::Live(entry) => entry.opens(),
            _ => None,
        }
    }

    /// O texto da linha, com o que a biblioteca sabe do item.
    fn label(&self, local: &Local, inside_show: bool) -> String {
        match self {
            Self::Folder { title, detail, .. } if detail.is_empty() => title.clone(),
            Self::Folder { title, detail, .. } => format!("{title} — {detail}"),
            Self::Station(station) if local.favorite_keys.contains(&station.key()) => {
                format!("{} — {}", station.label(), tr("favorita"))
            }
            Self::Station(station) => station.label(),
            Self::Show(show) if local.subscribed_keys.contains(&show.key()) => {
                tr!("{item} — assinado", item = show.label())
            }
            Self::Show(show) => show.label(),
            Self::Episode(episode) => {
                let mut parts = vec![episode.title.clone()];
                // Dentro do podcast o nome dele se repetiria em cada linha.
                if !inside_show && !episode.podcast_title.is_empty() {
                    parts.push(episode.podcast_title.clone());
                }
                if episode.published_epoch > 0 {
                    parts.push(date_text(episode.published_epoch));
                }
                if episode.duration_ms > 0 {
                    parts.push(clock(episode.duration_ms));
                }
                if episode.is_video() {
                    parts.push(tr("vídeo"));
                }
                let label = parts.join(" — ");
                match local.episodes.get(&episode.key()) {
                    Some(0) => tr!("{item} — já ouvido", item = label),
                    Some(position) => tr!("{item} — parou em {position}", item = label, position = clock(*position)),
                    None => label,
                }
            }
            Self::Video(video) => yt_live_tab::video_label(video).unwrap_or_else(|| video.label()),
            Self::Connect => tr("Conectar conta do YouTube..."),
            Self::Live(entry) => entry.label(),
            Self::Levels(entry) => entry.label(),
        }
    }
}

/// dia/mês/ano no fuso do computador: o feed traz a hora em UTC.
fn date_text(epoch: i64) -> String {
    let (year, month, day) = crate::local_time::local_date(epoch);
    format!("{day:02}/{month:02}/{year}")
}

/// O que a biblioteca guarda de rádios e podcasts.
#[derive(Debug, Clone, Default)]
struct Local {
    favorites: Vec<Station>,
    recent_stations: Vec<Station>,
    subscriptions: Vec<Show>,
    unfinished: Vec<Episode>,
    recent_episodes: Vec<Episode>,
    favorite_keys: HashSet<String>,
    subscribed_keys: HashSet<String>,
    /// Onde cada episódio parou; 0 para o que já foi ouvido.
    episodes: HashMap<String, i64>,
    account: Option<Arc<Account>>,
    /// O idioma e a região do conteúdo do YouTube.
    locale: yt_discover::Locale,
    /// O YouTube.js está ligado, e o idioma do conteúdo como os pedidos a ele o querem (comentários e posts).
    youtubejs: bool,
    request_locale: keytune_net::yt_request::Locale,
    /// Quanto pedir ao YouTube para a lista "Suas playlists e mixes" (as preferências da aba).
    library: crate::yt_library_lists::Limits,
}

impl Local {
    fn read(library: &Library) -> keytune_library::Result<Self> {
        fn parse<T: serde::de::DeserializeOwned>(texts: Vec<String>) -> Vec<T> {
            texts.iter().filter_map(|text| serde_json::from_str(text).ok()).collect()
        }
        let favorites: Vec<Station> = parse(library.favorite_stations()?);
        let subscriptions: Vec<Show> = parse(library.subscriptions()?);
        let recent_episodes: Vec<Episode> = parse(library.recent_episodes()?);
        let unfinished = library.unfinished_episodes()?;
        let unfinished: Vec<(Episode, i64)> = unfinished
            .into_iter()
            .filter_map(|(details, position)| Some((serde_json::from_str(&details).ok()?, position)))
            .collect();
        let mut episodes: HashMap<String, i64> = recent_episodes.iter().map(|episode| (episode.key(), 0)).collect();
        episodes.extend(unfinished.iter().map(|(episode, position)| (episode.key(), *position)));
        Ok(Self {
            favorite_keys: favorites.iter().map(Station::key).collect(),
            subscribed_keys: subscriptions.iter().map(Show::key).collect(),
            recent_stations: parse(library.recent_stations()?),
            unfinished: unfinished.into_iter().map(|(episode, _)| episode).collect(),
            favorites,
            subscriptions,
            recent_episodes,
            episodes,
            account: None,
            locale: yt_discover::Locale::default(),
            youtubejs: false,
            request_locale: keytune_net::yt_request::Locale::default(),
            library: crate::yt_library_lists::Limits::default(),
        })
    }
}

fn station_count(count: i64) -> String {
    if count <= 0 {
        return String::new();
    }
    trn("{count} rádio", "{count} rádios", count).replace("{count}", &count.to_string())
}

fn group_items(groups: Vec<Group>, folder: impl Fn(&Group) -> Folder) -> Vec<Item> {
    groups.iter().map(|group| Item::folder(folder(group), group.name.clone(), station_count(group.stations))).collect()
}

/// Os países da lista de podcasts, com o código de cada um.
fn regions() -> Vec<(String, String)> {
    serde_json::from_str(include_str!("../data/regions.json")).unwrap_or_default()
}

/// Uma leitura de "Episódios novos" de cada vez (`_new_episodes_lock`): abrir a pasta de novo não
/// empilha outra leitura de todos os feeds por cima da que ainda corre.
static NEW_EPISODES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Os episódios mais novos de todas as assinaturas.
fn new_episodes(shows: Vec<Show>) -> Result<Vec<Item>, String> {
    let _only_one = NEW_EPISODES_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let next = std::sync::atomic::AtomicUsize::new(0);
    // Cada feed guarda o que leu na própria vaga: a ordem das assinaturas decide entre datas iguais,
    // e não qual feed respondeu primeiro.
    let found: Vec<std::sync::Mutex<Option<Vec<Episode>>>> =
        shows.iter().map(|_| std::sync::Mutex::new(None)).collect();
    thread::scope(|scope| {
        for _ in 0..PARALLEL_FEEDS.min(shows.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(show) = shows.get(index) else { break };
                    let feed = podcasts::read_feed(show).ok().map(|(_, episodes)| episodes);
                    *found[index].lock().unwrap_or_else(std::sync::PoisonError::into_inner) = feed;
                }
            });
        }
    });
    let read: Vec<Option<Vec<Episode>>> =
        found.into_iter().map(|slot| slot.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner)).collect();
    // Sem resposta nenhuma, uma lista vazia daria a entender que não há novidades.
    if !shows.is_empty() && read.iter().all(Option::is_none) {
        return Err(tr("Nenhuma das suas assinaturas respondeu. Confira a conexão com a internet."));
    }
    let episodes = podcasts::newest_episodes(read.into_iter().flatten().collect(), podcasts::NEW_EPISODES_LIMIT);
    Ok(episodes.into_iter().map(|episode| Item::Episode(Box::new(episode))).collect())
}

/// Busca o conteúdo de uma pasta. Roda fora da tela.
fn load(folder: &Folder, start: usize, token: Option<&Token>, local: &Local) -> Result<Page<Item>, String> {
    let failed = |error: keytune_net::http::Error| error.to_string();
    let station = |station: Station| Item::Station(Box::new(station));
    let show = |show: Show| Item::Show(Box::new(show));
    let episode = |episode: Episode| Item::Episode(Box::new(episode));
    fn map<T>(page: Page<T>, item: impl Fn(T) -> Item) -> Page<Item> {
        Page { has_more: page.has_more, items: page.items.into_iter().map(item).collect(), next: page.next }
    }
    let account = || local.account.as_deref().ok_or_else(|| tr("Conecte a conta do YouTube para fazer isto."));
    Ok(match folder {
        Folder::FavoriteStations => Page::whole(local.favorites.iter().cloned().map(station).collect()),
        Folder::RecentStations => Page::whole(local.recent_stations.iter().cloned().map(station).collect()),
        Folder::Subscriptions => Page::whole(local.subscriptions.iter().cloned().map(show).collect()),
        Folder::UnfinishedEpisodes => Page::whole(local.unfinished.iter().cloned().map(episode).collect()),
        Folder::RecentEpisodes => Page::whole(local.recent_episodes.iter().cloned().map(episode).collect()),
        Folder::Country { code, name } => {
            let top = Folder::Stations(radio::Query::Top { country_code: code.clone() });
            let states = Folder::States { code: code.clone(), name: name.clone() };
            Page::whole(vec![
                Item::folder(top, tr("Mais ouvidas"), ""),
                Item::folder(states, tr("Por estado ou região"), ""),
                Item::folder(
                    Folder::Stations(radio::Query::Country(code.clone())),
                    tr("Todas, em ordem alfabética"),
                    "",
                ),
            ])
        }
        Folder::PodcastCountries => Page::whole(
            regions().into_iter().map(|(code, name)| Item::folder(Folder::TopShows(code), tr(&name), "")).collect(),
        ),
        Folder::Countries => {
            let country = |group: &Group| Folder::Country { code: group.code.clone(), name: group.name.clone() };
            Page::whole(group_items(radio::countries().map_err(failed)?, country))
        }
        Folder::States { code, .. } => {
            let state = |group: &Group| {
                Folder::Stations(radio::Query::State { country_code: code.clone(), state: group.name.clone() })
            };
            Page::whole(group_items(radio::states(code).map_err(failed)?, state))
        }
        Folder::Tags => {
            let page = radio::tags(start).map_err(failed)?;
            let tag = |group: &Group| Folder::Stations(radio::Query::Tag(group.name.clone()));
            Page { has_more: page.has_more, items: group_items(page.items, tag), next: None }
        }
        Folder::Languages => {
            // A lista vem inteira: cada idioma aparece uma vez só, com todas as suas grafias.
            let groups = radio::language_groups().map_err(failed)?;
            let language = |group| {
                let merged = crate::radio_language::Merged::new(group);
                let (title, count) = (merged.title().to_owned(), merged.count_text());
                Item::folder(Folder::Language(merged), title, count)
            };
            Page::whole(groups.into_iter().map(language).collect())
        }
        Folder::Language(language) => map(language.page(start).map_err(failed)?, station),
        Folder::Stations(query) => map(radio::stations(query, start).map_err(failed)?, station),
        Folder::NewEpisodes => Page::whole(new_episodes(local.subscriptions.clone())?),
        Folder::TopShows(code) => {
            Page::whole(podcasts::top_shows(code).map_err(failed)?.into_iter().map(show).collect())
        }
        Folder::Show(known) => {
            Page::whole(podcasts::read_feed(known).map_err(failed)?.1.into_iter().map(episode).collect())
        }
        Folder::SearchShows { text, country } => {
            map(podcasts::search_shows(text, country, start).map_err(failed)?, show)
        }
        Folder::SearchEpisodes { text, country } => {
            map(podcasts::search_episodes(text, country, start).map_err(failed)?, episode)
        }
        Folder::Videos(source) => {
            map(youtube::list(source, start).map_err(failed)?, |video| Item::Video(Box::new(video)))
        }
        Folder::AccountPlaylists => map(crate::yt_library_lists::page(token, account()?, local.library)?, |playlist| {
            Item::folder(Folder::Tracks(List::Playlist(playlist.id)), playlist.title, playlist.detail)
        }),
        // Uma mix é montada pelo YouTube e vem como a lista "Watch Next", não como uma playlist comum.
        Folder::Tracks(List::Playlist(id)) if keytune_net::yt_mixes::is_mix_id(id) => {
            map(keytune_net::yt_mixes::watch_page(id, local.account.as_deref())?, |video| Item::Video(Box::new(video)))
        }
        Folder::Tracks(list) => {
            let account = match list {
                List::Liked | List::History => Some(account()?),
                List::Playlist(_) | List::Album(_) => local.account.as_deref(),
            };
            map(music::list(list, token, account).map_err(failed)?, |video| Item::Video(Box::new(video)))
        }
        Folder::SearchMusic { text, kind } => {
            map(music::search(text, *kind, token, local.account.as_deref()).map_err(failed)?, Item::found)
        }
        Folder::Artist(id) => {
            let sections = music::artist(id, local.account.as_deref()).map_err(failed)?;
            Page::whole(sections.into_iter().map(Item::found).collect())
        }
        Folder::More { id, params } => {
            map(music::more(id, params, token, local.account.as_deref()).map_err(failed)?, Item::found)
        }
        Folder::Found(items) => Page::whole(items.iter().cloned().map(Item::found).collect()),
        Folder::Live(folder) => yt_live_tab::load(folder, start, local.account.as_deref())?,
        Folder::Levels(folder) => yt_levels::load(folder, start, local)?,
        Folder::Yt(Node::Channel { id, title }) => Page::whole(yt_live_tab::channel_rows(id, title)),
        Folder::Yt(Node::GroupYoutube) => Page::whole(youtube_group(local.account.is_some())),
        Folder::Yt(Node::GroupMusic) => Page::whole(music_group(local.account.is_some())),
        Folder::Yt(node) => {
            let page = yt_discover::load(node, start, local.account.as_deref(), &local.locale)?;
            map(page, Item::yt)
        }
    })
}

/// O que a pasta "YouTube" reúne. Sem a conta, só a linha de conectar toma o lugar das pastas.
fn youtube_group(connected: bool) -> Vec<Item> {
    if !connected {
        return vec![Item::Connect];
    }
    let folder = |node, title: &str| Item::yt(Entry::folder(node, tr(title)));
    let mut items = vec![
        folder(Node::HomeFeed, "Recomendados do YouTube"),
        folder(Node::WatchLater, "Assistir mais tarde"),
        folder(Node::LikedVideos, "Vídeos curtidos do YouTube"),
        folder(Node::WatchHistory, "Histórico do YouTube"),
    ];
    // Vídeos das inscrições e Canais inscritos, depois Shorts e só então Notificações.
    let mut live = yt_live_tab::home_items().into_iter();
    items.extend(live.by_ref().take(2));
    items.push(folder(Node::Shorts, "Shorts"));
    items.extend(live);
    items
}

/// O que a pasta "YouTube Music" reúne. A primeira não pede conta; sem ela, as da conta dão lugar à
/// linha de conectar.
fn music_group(connected: bool) -> Vec<Item> {
    let mut items = vec![Item::yt(yt_discover::music_home_folder())];
    if !connected {
        items.push(Item::Connect);
        return items;
    }
    let folder = |folder, title: &str| Item::folder(folder, tr(title), "");
    items.extend([
        folder(Folder::AccountPlaylists, "Suas playlists e mixes"),
        folder(Folder::Tracks(List::Liked), "Curtidas"),
        folder(Folder::Tracks(List::History), "Histórico do YouTube Music"),
    ]);
    items
}

/// Se a lista é uma das pastas "YouTube" ou "YouTube Music" do início.
fn is_group(folder: Option<&Folder>) -> bool {
    matches!(folder, Some(Folder::Yt(Node::GroupYoutube | Node::GroupMusic)))
}

/// Onde o foco vai quando a conta entra ou sai e as linhas de uma pasta mudam: a primeira linha
/// que entrou, ou a primeira.
fn first_added(before: &[String], after: &[String]) -> usize {
    after.iter().position(|id| !before.contains(id)).unwrap_or(0)
}

/// Uma lista da pilha. A primeira é o início, sem pasta.
#[derive(Default)]
struct Level {
    title: String,
    folder: Option<Folder>,
    items: Vec<Item>,
    has_more: bool,
    next_start: usize,
    next: Option<Token>,
    selected: usize,
}

pub struct Screen {
    pub kind: Kind,
    search: TextCtrl,
    scope: Option<Choice>,
    /// O tipo de resultado; só no KeyTube.
    result_kind: Option<Choice>,
    /// Os botões que vêm logo depois dos campos de busca: os das rádios e os dos podcasts.
    buttons: Vec<Button>,
    header: StaticText,
    list: ListCtrl,
    actions: Button,
    rows: Rc<RefCell<Rows>>,
    levels: RefCell<Vec<Level>>,
    local: RefCell<Local>,
    /// Só a resposta do último pedido vale.
    ticket: Cell<u64>,
    loading: Cell<bool>,
}

impl Screen {
    /// Há um pedido à central em andamento.
    pub(crate) fn is_loading(&self) -> bool {
        self.loading.get()
    }

    /// Volta o "carregando" ao que era, se a resposta do pedido `ticket` nunca chegar.
    pub(crate) fn release_loading(self: &Rc<Self>, ticket: u64) -> Release {
        let screen = self.clone();
        Release::new(move || {
            if screen.ticket.get() == ticket {
                screen.loading.set(false);
            }
        })
    }
}

impl Kind {
    pub fn title(self) -> String {
        match self {
            Self::Radio => tr("Rádios online"),
            Self::Podcasts => tr("Podcasts"),
            Self::Youtube => "KeyTube".to_owned(),
        }
    }

    fn welcome(self) -> String {
        tr(match self {
            Self::Radio => "Rádios online. Navegue pela lista, busque uma rádio ou cole o endereço de um stream.",
            Self::Podcasts => "Podcasts. Navegue pela lista, busque um podcast ou cole o endereço de um feed.",
            Self::Youtube => "Central do KeyTube. Navegue pela lista, faça uma busca ou cole um link.",
        })
    }

    fn error(self) -> String {
        tr(match self {
            Self::Radio => "Não foi possível abrir esta lista de rádios agora.",
            Self::Podcasts => "Não foi possível abrir esta lista de podcasts agora.",
            Self::Youtube => "Não foi possível abrir este resultado agora.",
        })
    }
}

/// O país do computador: o código e o nome. Vazios quando não dá para saber.
#[cfg(windows)]
fn system_region() -> (String, String) {
    unsafe extern "system" {
        fn GetUserDefaultGeoName(name: *mut u16, count: i32) -> i32;
        fn GetGeoInfoEx(location: *const u16, kind: u32, data: *mut u16, count: i32) -> i32;
    }
    const FRIENDLY_NAME: u32 = 8;
    let text = |buffer: &[u16], length: i32| {
        let length = usize::try_from(length - 1).unwrap_or(0).min(buffer.len());
        String::from_utf16_lossy(&buffer[..length])
    };
    let mut code = [0u16; 16];
    let mut name = [0u16; 128];
    // SAFETY: os tamanhos passados são os dos vetores, e `code` termina em zero.
    let (code_length, name_length) = unsafe {
        let code_length = GetUserDefaultGeoName(code.as_mut_ptr(), code.len() as i32);
        (code_length, GetGeoInfoEx(code.as_ptr(), FRIENDLY_NAME, name.as_mut_ptr(), name.len() as i32))
    };
    let code = text(&code, code_length);
    let valid = code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic());
    if valid { (code, text(&name, name_length)) } else { Default::default() }
}

#[cfg(not(windows))]
fn system_region() -> (String, String) {
    let locale = std::env::var("LANG").unwrap_or_default();
    let code = locale.split_once('_').and_then(|(_, rest)| rest.get(..2)).unwrap_or_default().to_uppercase();
    (code.clone(), code)
}

impl App {
    fn screen(&self, tab: usize) -> Option<Rc<Screen>> {
        self.state.borrow().tabs.get(tab)?.screen.clone()
    }

    /// O que está selecionado numa aba destas e toca. `None` numa playlist.
    pub fn screen_media(&self, tab: usize) -> Option<Vec<(String, String)>> {
        let screen = self.screen(tab)?;
        Some(self.selected_items(&screen).iter().filter_map(Item::media).collect())
    }

    /// O que está selecionado numa aba destas e pode ser baixado: o caminho, o
    /// nome e a subpasta (os episódios vão para a pasta do podcast).
    pub fn screen_downloads(&self, tab: usize) -> Option<(Kind, Vec<(String, String, String)>)> {
        let screen = self.screen(tab)?;
        let folder = |item: &Item| match item {
            Item::Episode(episode) => keytune_tasks::download::podcast_folder(&episode.podcast_title),
            _ => String::new(),
        };
        let media = |item: Item| item.media().map(|(path, label)| (path, label, folder(&item)));
        Some((screen.kind, self.selected_items(&screen).into_iter().filter_map(media).collect()))
    }

    /// O que a seleção de uma aba KeyTube leva a baixar, se ela tem playlists ou álbuns: cada um vai
    /// inteiro para uma subpasta. Vazio quando não tem, e então a seleção se baixa como mídias soltas.
    pub fn screen_download_lists(&self, tab: usize) -> Vec<DownloadPick> {
        let Some(screen) = self.screen(tab).filter(|screen| screen.kind == Kind::Youtube) else { return Vec::new() };
        let picks = yt_download_lists::picks(&self.selected_items(&screen));
        if yt_download_lists::has_lists(&picks) { picks } else { Vec::new() }
    }

    fn region(&self) -> (String, String) {
        let state = self.state.borrow();
        let code = state.settings.text("radio_country_code").to_owned();
        if code.is_empty() {
            return system_region();
        }
        let name = state.settings.text("radio_country_name");
        (code.clone(), if name.is_empty() { code } else { name.to_owned() })
    }

    fn podcast_region(&self) -> (String, String) {
        let code = self.state.borrow().settings.text("podcast_country_code").to_owned();
        match regions().into_iter().find(|(known, _)| *known == code) {
            Some((code, name)) => (code, tr(&name)),
            None => self.region(),
        }
    }

    fn home(&self, kind: Kind, local: &Local) -> Vec<Item> {
        let item = |folder, title: &str| Item::folder(folder, tr(title), "");
        match kind {
            Kind::Radio => {
                let mut items = vec![
                    Item::folder(
                        Folder::FavoriteStations,
                        tr("Rádios favoritas"),
                        station_count(local.favorites.len() as i64),
                    ),
                    item(Folder::RecentStations, "Ouvidas recentemente"),
                ];
                let (code, name) = self.region();
                if !code.is_empty() {
                    let folder = Folder::Country { code, name: name.clone() };
                    items.push(Item::folder(folder, tr("Rádios do seu país"), name));
                }
                let everywhere = radio::Query::Top { country_code: String::new() };
                items.extend([
                    item(Folder::Stations(everywhere), "Mais ouvidas no mundo"),
                    item(Folder::Countries, "Países"),
                    item(Folder::Tags, "Gêneros"),
                    item(Folder::Languages, "Idiomas"),
                ]);
                items
            }
            Kind::Podcasts => {
                let count = |one: &str, many: &str, count: usize| match count {
                    0 => String::new(),
                    _ => trn(one, many, count as i64).replace("{count}", &count.to_string()),
                };
                let (code, name) = self.podcast_region();
                let top = if name.is_empty() {
                    tr("Mais populares")
                } else {
                    tr!("Mais populares em {country}", country = name)
                };
                let shows = count("{count} podcast", "{count} podcasts", local.subscriptions.len());
                let episodes = count("{count} episódio", "{count} episódios", local.unfinished.len());
                vec![
                    Item::folder(Folder::Subscriptions, tr("Minhas assinaturas"), shows),
                    item(Folder::NewEpisodes, "Episódios novos das assinaturas"),
                    Item::folder(Folder::UnfinishedEpisodes, tr("Continuar ouvindo"), episodes),
                    item(Folder::RecentEpisodes, "Ouvidos recentemente"),
                    Item::folder(Folder::TopShows(code), top, ""),
                    item(Folder::PodcastCountries, "Países"),
                ]
            }
            // As duas pastas dos serviços, o "Em alta" e os moods, como na versão em Python: o que
            // depende da conta fica dentro das pastas dos serviços.
            Kind::Youtube => yt_discover::home_folders().into_iter().map(Item::yt).collect(),
        }
    }

    /// Abre a aba ou volta para ela.
    pub fn open_screen(self: &Rc<Self>, kind: Kind) {
        let open = {
            let state = self.state.borrow();
            state.tabs.iter().position(|tab| tab.screen.as_ref().is_some_and(|screen| screen.kind == kind))
        };
        if let Some(tab) = open {
            self.show_tab(tab, false);
            self.announce(kind.title(), Notice::Navigation);
            return;
        }
        let (screen, tab) = self.build_screen(kind);
        let index = {
            let mut state = self.state.borrow_mut();
            state.tabs.push(tab);
            state.tabs.len() - 1
        };
        screen.levels.borrow_mut().push(Level {
            title: tr("Início"),
            items: self.home(kind, &Local::default()),
            ..Level::default()
        });
        self.show_level(&screen);
        self.show_tab(index, false);
        screen.search.set_focus();
        self.play_sound(Sound::TabOpened);
        self.announce(kind.welcome(), Notice::Navigation);
        self.refresh_local(&screen);
        if kind == Kind::Youtube {
            let check = || {
                browser_login::clean_leftovers();
                youtubejs::warm_up();
                youtube::is_available()
            };
            self.in_background("youtube", check, |app, found| {
                if !found {
                    app.announce(tr("O executável yt-dlp não está disponível."), Notice::Errors);
                }
            });
        }
    }

    fn build_screen(self: &Rc<Self>, kind: Kind) -> (Rc<Screen>, Tab) {
        let panel = Panel::builder(&self.ui.notebook).build();
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let side = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand;
        let label = |text: &str| StaticText::builder(&panel).with_label(&tr(text)).build();
        let (search_label, scope_label, scopes, list_name) = match kind {
            Kind::Radio => {
                let mut scopes = vec![tr("Todo o mundo")];
                let (code, name) = self.region();
                if !code.is_empty() {
                    scopes.push(name);
                }
                ("B&uscar rádio ou colar endereço:", "&Onde buscar:", scopes, tr("Rádios online"))
            }
            Kind::Podcasts => {
                let scopes = vec![tr("Podcasts"), tr("Episódios")];
                ("B&uscar podcast ou colar endereço do feed:", "Buscar &por:", scopes, tr("Podcasts"))
            }
            Kind::Youtube => {
                let scopes = vec!["YouTube Music".to_owned(), "YouTube".to_owned()];
                ("B&uscar ou colar link:", "&Onde buscar:", scopes, "KeyTube".to_owned())
            }
        };
        let caption = label(search_label);
        let search = TextCtrl::builder(&panel).with_style(TextCtrlStyle::ProcessEnter).build();
        sizer.add(&caption, 0, side, 10);
        sizer.add(&search, 0, side, 10);
        let scope = (!scopes.is_empty()).then(|| {
            let caption = label(scope_label);
            let choice = Choice::builder(&panel).with_choices(scopes).build();
            choice.set_selection(0);
            sizer.add(&caption, 0, side, 10);
            sizer.add(&choice, 0, side, 10);
            choice
        });
        let result_kind = scope.filter(|_| kind == Kind::Youtube).map(|scope| {
            let caption = label("&Tipo:");
            let choice = Choice::builder(&panel).with_choices(result_kinds(false)).build();
            choice.set_selection(0);
            sizer.add(&caption, 0, side, 10);
            sizer.add(&choice, 0, side, 10);
            scope.on_selection_changed(move |_| {
                // O tipo escolhido continua, quando o outro lugar também o tem.
                let before = choice.get_string_selection();
                let kinds = result_kinds(scope.get_selection() == Some(1));
                let selected = kinds.iter().position(|name| Some(name) == before.as_ref()).unwrap_or(0);
                choice.clear();
                kinds.iter().for_each(|name| choice.append(name));
                choice.set_selection(selected as u32);
            });
            choice
        });
        let radio_buttons = (kind == Kind::Radio).then(|| radio_actions::add_buttons(&panel, &sizer));
        let podcast_buttons = (kind == Kind::Podcasts).then(|| podcast_actions::add_buttons(&panel, &sizer));
        let header = StaticText::builder(&panel).build();
        let list = ListCtrl::builder(&panel)
            .with_style(ListCtrlStyle::Report | ListCtrlStyle::Virtual | ListCtrlStyle::NoHeader)
            .build();
        list.set_accessibility_label(&list_name);
        list.insert_column(0, "", ListColumnFormat::Left, 700);
        let rows = Rc::new(RefCell::new(Rows::default()));
        let shown = rows.clone();
        list.set_virtual_text_callback(move |row, _| shown.borrow().text(row));
        panel.on_size(move |event| {
            list.set_column_width(0, (panel.get_client_size().width - 40).max(40));
            event.skip(true);
        });
        sizer.add(&header, 0, side, 10);
        sizer.add(&list, 1, SizerFlag::All | SizerFlag::Expand, 10);
        let actions = Button::builder(&panel).with_label(&tr("&Ações...")).build();
        sizer.add(&actions, 0, SizerFlag::Left | SizerFlag::Bottom, 10);
        if kind == Kind::Radio {
            radio_actions::add_help(&panel, &sizer);
        }
        if kind == Kind::Podcasts {
            podcast_actions::add_help(&panel, &sizer);
        }
        panel.set_sizer(sizer, true);

        let buttons: Vec<Button> =
            radio_buttons.iter().chain(&podcast_buttons).flat_map(|(first, second)| [*first, *second]).collect();
        let screen = Rc::new(Screen {
            kind,
            search,
            scope,
            result_kind,
            buttons,
            header,
            list,
            actions,
            rows: rows.clone(),
            levels: RefCell::default(),
            local: RefCell::default(),
            ticket: Cell::new(0),
            loading: Cell::new(false),
        });
        let (app, this) = (self.clone(), screen.clone());
        actions.on_click(move |_| app.show_screen_menu(&this));
        if let Some(buttons) = radio_buttons {
            radio_actions::wire_buttons(self, &screen, buttons);
        }
        if let Some(buttons) = podcast_buttons {
            podcast_actions::wire_buttons(self, &screen, buttons);
        }
        let (app, this) = (self.clone(), screen.clone());
        list.on_item_activated(move |_| app.activate(&this, true));
        self.ui.notebook.add_page(&panel, &kind.title(), false, None);
        let page = TabPage { panel, header, list, surface: panel, side: None };
        let playlist = keytune_core::playlist::Playlist::new(kind.title());
        let tab = Tab { screen: Some(screen.clone()), ..Tab::new(playlist, page, rows) };
        (screen, tab)
    }

    /// Lê de novo o que a biblioteca sabe e atualiza as linhas.
    fn refresh_local(self: &Rc<Self>, screen: &Rc<Screen>) {
        let screen = screen.clone();
        self.read_local(move |app, local| {
            let mut moved = false;
            {
                let mut levels = screen.levels.borrow_mut();
                for level in levels.iter_mut() {
                    match &level.folder {
                        None => level.items = app.home(screen.kind, &local),
                        Some(
                            folder @ (Folder::FavoriteStations
                            | Folder::RecentStations
                            | Folder::Subscriptions
                            | Folder::UnfinishedEpisodes
                            | Folder::RecentEpisodes),
                        ) => {
                            if let Ok(page) = load(folder, 0, None, &local) {
                                level.items = page.items;
                            }
                        }
                        Some(Folder::Yt(group @ (Node::GroupYoutube | Node::GroupMusic))) => {
                            let connected = local.account.is_some();
                            let items = match group {
                                Node::GroupYoutube => youtube_group(connected),
                                _ => music_group(connected),
                            };
                            let (before, after): (Vec<String>, Vec<String>) =
                                (level.items.iter().map(Item::id).collect(), items.iter().map(Item::id).collect());
                            if before != after {
                                level.selected = first_added(&before, &after);
                                moved = true;
                            }
                            level.items = items;
                        }
                        Some(_) => {}
                    }
                }
            }
            screen.local.replace(local);
            // A conta entrou ou saiu com a pasta à vista: o foco vai para a linha nova.
            let moved_to = moved.then(|| screen.levels.borrow().last().map(|level| level.selected)).flatten();
            app.keep_selection(&screen);
            if let (Some(row), Some(level)) = (moved_to, screen.levels.borrow_mut().last_mut())
                && is_group(level.folder.as_ref())
            {
                level.selected = row;
            }
            app.show_level(&screen);
        });
    }

    /// A conta mudou: a aba do YouTube volta ao início, com as pastas certas.
    pub fn refresh_youtube(self: &Rc<Self>) {
        let screens: Vec<Rc<Screen>> = self.state.borrow().tabs.iter().filter_map(|tab| tab.screen.clone()).collect();
        for screen in screens.into_iter().filter(|screen| screen.kind == Kind::Youtube) {
            // O pedido em curso era da conta anterior.
            screen.ticket.set(screen.ticket.get() + 1);
            screen.loading.set(false);
            // Uma pasta "YouTube" ou "YouTube Music" à vista fica, com as linhas da conta nova.
            let keep =
                if screen.levels.borrow().get(1).is_some_and(|level| is_group(level.folder.as_ref())) { 2 } else { 1 };
            screen.levels.borrow_mut().truncate(keep);
            self.refresh_local(&screen);
        }
    }

    /// Uma faixa mudou de avaliação: se "Curtidas" está à vista, a lista é lida de novo, sem falar.
    pub fn refresh_liked(self: &Rc<Self>) {
        let screens: Vec<Rc<Screen>> = self.state.borrow().tabs.iter().filter_map(|tab| tab.screen.clone()).collect();
        for screen in screens.into_iter().filter(|screen| !screen.loading.get()) {
            self.keep_selection(&screen);
            let level =
                screen.levels.borrow().last().filter(|level| level.folder == Some(Folder::Tracks(List::Liked))).map(
                    |level| Level {
                        title: level.title.clone(),
                        folder: level.folder.clone(),
                        selected: level.selected,
                        ..Level::default()
                    },
                );
            let Some(level) = level else { continue };
            self.fetch(&screen, level, |app, screen, level| {
                if let Some(top) = screen.levels.borrow_mut().last_mut() {
                    *top = level;
                }
                app.show_level(screen);
            });
        }
    }

    /// O idioma e a região do conteúdo do YouTube, como as Preferências os guardam.
    pub fn youtube_locale(&self) -> yt_discover::Locale {
        let state = self.state.borrow();
        let settings = &state.settings;
        let (language, region) = (settings.text("youtube_content_language"), settings.text("youtube_content_region"));
        yt_discover::Locale::resolve(language, region, keytune_core::i18n::language())
    }

    /// Abre uma lista do KeyTube por cima da que está à vista.
    pub fn open_youtube_node(self: &Rc<Self>, screen: &Rc<Screen>, node: Node, title: String) {
        self.open_level(screen, Folder::Yt(node), title, false);
    }

    /// "Ir para o canal" e "Ir para o artista": abre a aba do KeyTube na página dele, por cima do que
    /// ela já mostrava, com o foco na lista.
    pub fn open_owner_page(self: &Rc<Self>, id: &str, name: &str, artist: bool) {
        if !self.open_youtube_tab() {
            return;
        }
        let Some(screen) = yt_live_tab::youtube_screen(self) else { return };
        let (folder, title) = if artist {
            (Folder::Artist(id.to_owned()), tr!("Artista {name}", name = name))
        } else {
            let node = Node::Channel { id: id.to_owned(), title: name.to_owned() };
            let title = yt_discover::level_title(&node, name);
            (Folder::Yt(node), title)
        };
        self.announce(tr!("Abrindo {title}.", title = title), Notice::Navigation);
        screen.list.set_focus();
        self.open_level(&screen, folder, title, false);
    }

    /// Uma playlist da conta mudou: a lista do KeyTube que está à vista é lida de novo, sem falar.
    pub fn reload_youtube_list(self: &Rc<Self>) {
        let screens: Vec<Rc<Screen>> = self.state.borrow().tabs.iter().filter_map(|tab| tab.screen.clone()).collect();
        for screen in screens.into_iter().filter(|screen| screen.kind == Kind::Youtube && !screen.loading.get()) {
            self.keep_selection(&screen);
            let level = screen.levels.borrow().last().map(|level| Level {
                title: level.title.clone(),
                folder: level.folder.clone(),
                selected: level.selected,
                ..Level::default()
            });
            match level {
                Some(level) if level.folder.is_some() => self.fetch(&screen, level, |app, screen, level| {
                    if let Some(top) = screen.levels.borrow_mut().last_mut() {
                        *top = level;
                    }
                    app.show_level(screen);
                    // Uma lista que ficou vazia (o último vídeo saiu dela) não tem item para o leitor
                    // falar; sem o resumo a pessoa ficaria no silêncio.
                    let empty = screen
                        .levels
                        .borrow()
                        .last()
                        .filter(|level| level.items.is_empty())
                        .map(|level| summary(level, false));
                    if let Some(text) = empty.filter(|_| screen.list.has_focus()) {
                        app.announce(text, Notice::Navigation);
                    }
                }),
                _ => self.refresh_local(&screen),
            }
        }
    }

    /// O que o menu Ações do KeyTube precisa saber para mexer nas playlists da conta.
    fn youtube_selection(
        &self,
        screen: &Screen,
        items: &[Item],
        connected: bool,
    ) -> crate::yt_sponsor::playlists::Selection {
        let levels = screen.levels.borrow();
        let top = levels.last();
        let below = levels.len().checked_sub(2).and_then(|index| levels.get(index));
        let in_library = top.is_some_and(|level| level.folder == Some(Folder::AccountPlaylists));
        let library_playlist = match items {
            [Item::Folder { folder: Folder::Tracks(List::Playlist(id)), title, .. }] if in_library => {
                Some((id.clone(), title.clone()))
            }
            _ => None,
        };
        // Só a playlist aberta a partir da biblioteca é da conta; as de uma busca podem ser de outra pessoa.
        let open_playlist = match (top, below.and_then(|level| level.folder.as_ref())) {
            (
                Some(Level { folder: Some(Folder::Tracks(List::Playlist(id))), title, .. }),
                Some(Folder::AccountPlaylists),
            ) => Some((id.clone(), title.clone())),
            _ => None,
        };
        let video = |item: &Item| if let Item::Video(video) = item { Some((**video).clone()) } else { None };
        let selected_channel = match items {
            [Item::Folder { folder: Folder::Yt(Node::Channel { id, title }), .. }] => Some((id.clone(), title.clone())),
            _ => None,
        };
        let open_node = top.and_then(|level| match &level.folder {
            Some(Folder::Yt(node)) => Some(node),
            _ => None,
        });
        let owner = match items {
            [Item::Video(video)] if !video.channel.is_empty() => {
                yt_discover::owner_of(&video.id).map(|id| (id, video.channel.clone()))
            }
            _ => None,
        };
        let channel = selected_channel
            .or_else(|| open_node.and_then(Node::channel).map(|(id, title)| (id.to_owned(), title.to_owned())));
        crate::yt_sponsor::playlists::Selection {
            connected,
            videos: items.iter().filter_map(video).collect(),
            library_playlist,
            open_playlist,
            watch_later_open: open_node == Some(&Node::WatchLater),
            channel,
            owner,
        }
    }

    fn read_local(&self, done: impl FnOnce(&Rc<Self>, Local) + 'static) {
        self.ask_library_or(
            |library| Local::read(library),
            Local::default,
            |app, mut local| {
                local.account = app.account();
                local.locale = app.youtube_locale();
                local.youtubejs = yt_live_tab::youtubejs_enabled(app);
                local.request_locale = crate::yt_details::locale(&app.state.borrow().settings);
                local.library = crate::yt_library_lists::Limits::from_settings(&app.state.borrow().settings);
                done(app, local);
            },
        );
    }

    fn keep_selection(&self, screen: &Screen) {
        if let Some(level) = screen.levels.borrow_mut().last_mut() {
            level.selected = focused_row(&screen.list).unwrap_or(level.selected);
        }
    }

    /// Mostra a lista do topo da pilha.
    fn show_level(&self, screen: &Screen) {
        let (labels, selected, summary) = {
            let levels = screen.levels.borrow();
            let Some(level) = levels.last() else { return };
            let local = screen.local.borrow();
            let inside_show = matches!(level.folder, Some(Folder::Show(_)));
            let labels: Vec<String> = level.items.iter().map(|item| item.label(&local, inside_show)).collect();
            let summary = if screen.loading.get() { tr("Carregando…") } else { summary(level, true) };
            (labels, level.selected, summary)
        };
        let count = labels.len();
        screen.rows.borrow_mut().labels = labels;
        screen.list.set_item_count(count as i64);
        screen.list.refresh(true, None);
        if count > 0 {
            select_row(&screen.list, selected.min(count - 1));
        }
        screen.header.set_label(&summary);
    }

    /// Abre uma pasta por cima da lista atual ou, na busca, por cima do início.
    fn open_level(self: &Rc<Self>, screen: &Rc<Screen>, folder: Folder, title: String, from_home: bool) {
        self.keep_selection(screen);
        let level = Level { title, folder: Some(folder), ..Level::default() };
        self.fetch(screen, level, move |app, screen, level| {
            {
                let mut levels = screen.levels.borrow_mut();
                if from_home {
                    levels.truncate(1);
                }
                levels.push(level);
            }
            app.play_sound(Sound::Open);
            app.show_level(screen);
            let (text, has_items) = {
                let levels = screen.levels.borrow();
                let level = &levels[levels.len() - 1];
                (summary(level, false), !level.items.is_empty())
            };
            if from_home && has_items {
                screen.list.set_focus();
            }
            app.announce(text, Notice::Navigation);
        });
    }

    /// Pede a página seguinte de `level` e entrega a lista completada a `done`.
    fn fetch(
        self: &Rc<Self>,
        screen: &Rc<Screen>,
        level: Level,
        done: impl FnOnce(&Rc<Self>, &Rc<Screen>, Level) + 'static,
    ) {
        let ticket = screen.ticket.get() + 1;
        screen.ticket.set(ticket);
        screen.loading.set(true);
        screen.header.set_label(&tr("Carregando…"));
        let screen = screen.clone();
        // Se a leitura quebrar, ou não houver o que ler, a lista não fica "carregando" para sempre.
        let release = screen.release_loading(ticket);
        self.read_local(move |app, local| {
            screen.local.replace(local.clone());
            let Some(folder) = level.folder.clone() else { return };
            let start = level.next_start;
            let token = level.next.clone();
            let work = move || load(&folder, start, token.as_ref(), &local);
            app.in_background("online", work, move |app, found| {
                if screen.ticket.get() != ticket {
                    return;
                }
                release.now();
                match found {
                    Ok(page) => {
                        let mut level = level;
                        let known: HashSet<String> = level.items.iter().map(Item::id).collect();
                        let new: Vec<Item> =
                            page.items.into_iter().filter(|item| !known.contains(&item.id())).collect();
                        // Uma página sem nada de novo encerra a lista.
                        level.has_more = page.has_more && !new.is_empty();
                        level.next_start = start + PAGE_SIZE;
                        level.next = page.next;
                        level.items.extend(new);
                        if level.folder == Some(Folder::AccountPlaylists) {
                            sort_library(&mut level.items);
                        }
                        // Um feed colado só ganha nome depois de lido.
                        if let (Some(Folder::Show(_)), Some(Item::Episode(episode))) =
                            (&level.folder, level.items.first())
                        {
                            level.title.clone_from(&episode.podcast_title);
                        }
                        done(app, &screen, level);
                    }
                    Err(detail) => {
                        app.show_level(&screen);
                        let mut text = match &level.folder {
                            Some(Folder::Levels(levels)) => levels.error_message(),
                            _ => screen.kind.error(),
                        };
                        if detail == keytune_net::podcasts::not_a_podcast_text() {
                            // No Python é um parágrafo à parte; "Detalhes:" fica para o texto do erro.
                            text = format!("{text}\n\n{detail}");
                        } else if !detail.is_empty() {
                            text = format!("{text}\n\n{}", tr!("Detalhes: {detail}", detail = detail));
                        }
                        dialogs::warn(&app.ui.frame, &screen.kind.title(), &text);
                    }
                }
            });
        });
    }

    fn load_more(self: &Rc<Self>, screen: &Rc<Screen>) -> bool {
        let level = {
            let mut levels = screen.levels.borrow_mut();
            let Some(level) = levels.last_mut() else { return false };
            if !level.has_more || screen.loading.get() || focused_row(&screen.list) != level.items.len().checked_sub(1)
            {
                return false;
            }
            level.selected = level.items.len();
            // Uma cópia: se a página falhar ou a pessoa voltar, a lista fica como está.
            Level {
                title: level.title.clone(),
                folder: level.folder.clone(),
                items: level.items.clone(),
                has_more: true,
                next_start: level.next_start,
                next: level.next.clone(),
                selected: level.items.len(),
            }
        };
        // A biblioteca da conta tem as próprias palavras e fica em ordem alfabética inteira, como na versão
        // em Python: o foco continua no item em que estava, e o que veio de novo entra entre os outros.
        let library = level.folder == Some(Folder::AccountPlaylists);
        let focused = if library { level.items.last().map(Item::id) } else { None };
        if library {
            self.announce(tr("Carregando mais playlists do YouTube Music."), Notice::Progress);
        } else {
            self.play_sound(Sound::Loading);
            self.announce(tr("Carregando mais itens."), Notice::Progress);
        }
        let before = level.items.len();
        self.fetch(screen, level, move |app, screen, mut level| {
            let total = level.items.len();
            let (playlists, _) = library_counts(&level);
            if let Some(row) = focused.and_then(|id| level.items.iter().position(|item| item.id() == id)) {
                level.selected = row;
            }
            if let Some(top) = screen.levels.borrow_mut().last_mut() {
                *top = level;
            }
            app.show_level(screen);
            if library {
                let text = crate::yt_library_lists::more_text(playlists);
                return app.announce(text, Notice::Confirmations);
            }
            let text = match total - before {
                0 => tr("Fim da lista: não há mais itens."),
                new => {
                    let text =
                        trn("Mais {count} item. Total: {total}.", "Mais {count} itens. Total: {total}.", new as i64);
                    fill(&text, &[("count", &new.to_string()), ("total", &total.to_string())])
                }
            };
            app.announce(text, Notice::Navigation);
        });
        true
    }

    fn go_back(&self, screen: &Screen) {
        if screen.levels.borrow().len() < 2 {
            self.announce(tr("Não há lista anterior para voltar."), Notice::Errors);
            return;
        }
        // O pedido em curso era da lista que saiu.
        screen.ticket.set(screen.ticket.get() + 1);
        screen.loading.set(false);
        screen.levels.borrow_mut().pop();
        self.play_sound(Sound::Back);
        self.show_level(screen);
        let text = screen.levels.borrow().last().map(|level| summary(level, false));
        self.announce(text.unwrap_or_default(), Notice::Navigation);
    }

    /// F5: lê de novo a lista atual.
    fn reload(self: &Rc<Self>, screen: &Rc<Screen>) {
        if screen.loading.get() {
            return;
        }
        self.keep_selection(screen);
        let level = screen.levels.borrow().last().map(|level| Level {
            title: level.title.clone(),
            folder: level.folder.clone(),
            selected: level.selected,
            ..Level::default()
        });
        let Some(level) = level else { return };
        if level.folder.is_none() {
            self.refresh_local(screen);
            return;
        }
        // Um feed lido há menos de 15 minutos não seria baixado de novo.
        match &level.folder {
            Some(Folder::Show(show)) => podcasts::forget_cached_feeds(Some(show)),
            Some(Folder::NewEpisodes) => podcasts::forget_cached_feeds(None),
            _ => {}
        }
        let progress = if level.folder == Some(Folder::AccountPlaylists) {
            tr("Atualizando playlists e mixes do YouTube Music.")
        } else {
            tr!("Atualizando {title}.", title = level.title)
        };
        self.announce(progress, Notice::Progress);
        self.fetch(screen, level, |app, screen, level| {
            let text = reloaded_summary(&level);
            if let Some(top) = screen.levels.borrow_mut().last_mut() {
                *top = level;
            }
            app.show_level(screen);
            app.announce(text, Notice::Navigation);
        });
    }

    fn run_search(self: &Rc<Self>, screen: &Rc<Screen>) {
        let text = screen.search.get_value().trim().to_owned();
        let scope = screen.scope.and_then(|scope| scope.get_selection()).unwrap_or(0);
        if text.is_empty() {
            let message = match screen.kind {
                Kind::Radio => "Digite o nome de uma rádio para pesquisar.",
                Kind::Podcasts => "Digite o nome de um podcast para pesquisar.",
                Kind::Youtube => "Digite algo para pesquisar no YouTube Music ou no YouTube.",
            };
            self.announce(tr(message), Notice::Errors);
            return;
        }
        let folder = match screen.kind {
            Kind::Radio => {
                if let Some(station) = Station::custom("", &text) {
                    self.play_items(screen, vec![Item::Station(Box::new(station))], true);
                    return;
                }
                let country_code = if scope == 1 { self.region().0 } else { String::new() };
                Folder::Stations(radio::Query::Name { text: text.clone(), country_code })
            }
            Kind::Podcasts => {
                if let Some(show) = Show::custom(&text) {
                    self.announce(tr("Abrindo o feed."), Notice::Progress);
                    let title = show.title.clone();
                    self.open_level(screen, Folder::Show(Box::new(show)), title, true);
                    return;
                }
                let country = self.podcast_region().0;
                if scope == 1 {
                    let title = tr!("Episódios com {query}", query = text);
                    self.announce(tr!("Pesquisando {query}.", query = text), Notice::Progress);
                    self.open_level(screen, Folder::SearchEpisodes { text, country }, title, true);
                    return;
                }
                Folder::SearchShows { text: text.clone(), country }
            }
            Kind::Youtube if text.contains("://") => {
                if let Some(id) = keytune_core::bookmarks::youtube_video_id(&text)
                    && !text.contains("list=")
                {
                    let video = Video {
                        id: id.to_owned(),
                        title: text.clone(),
                        channel: String::new(),
                        duration_ms: 0,
                        music: text.contains("music.youtube.com"),
                    };
                    self.play_items(screen, vec![Item::Video(Box::new(video))], true);
                    return;
                }
                // O link de uma playlist abre as faixas dela numa aba, como na versão em Python.
                if let Some(id) = crate::yt_playlist_link::playlist_id_in(&text) {
                    self.open_youtube_playlist(id);
                    return;
                }
                Folder::Videos(Source::List(text.clone()))
            }
            Kind::Youtube if scope == 1 => {
                let selected = screen.result_kind.and_then(|choice| choice.get_selection()).unwrap_or(0);
                match selected {
                    1 => Folder::Yt(Node::Search { kind: YtSearch::Channels, text: text.clone() }),
                    2 => Folder::Yt(Node::Search { kind: YtSearch::Playlists, text: text.clone() }),
                    _ => Folder::Yt(Node::Search { kind: YtSearch::Videos, text: text.clone() }),
                }
            }
            Kind::Youtube => {
                let selected = screen.result_kind.and_then(|choice| choice.get_selection()).unwrap_or(0);
                let (kind, _) = MUSIC_KINDS.get(selected as usize).unwrap_or(&MUSIC_KINDS[0]);
                Folder::SearchMusic { text: text.clone(), kind: *kind }
            }
        };
        self.announce(tr!("Pesquisando {query}.", query = text), Notice::Progress);
        self.open_level(screen, folder, tr!("Busca por {query}", query = text), true);
    }

    fn selected_items(&self, screen: &Screen) -> Vec<Item> {
        let rows = selected_rows(&screen.list);
        let levels = screen.levels.borrow();
        let Some(level) = levels.last() else { return Vec::new() };
        rows.iter().filter_map(|row| level.items.get(*row).cloned()).collect()
    }

    /// Enter: entra na pasta ou toca. `play` falso só adiciona.
    fn activate(self: &Rc<Self>, screen: &Rc<Screen>, play: bool) {
        let items = self.selected_items(screen);
        if items == [Item::Connect] {
            if play {
                self.connect_account();
            }
            return;
        }
        if yt_live_tab::activate(self, screen, &items, play) || yt_levels::activate(self, screen, &items, play) {
            return;
        }
        // Os Shorts não são uma lista: abrem uma aba que toca um de cada vez.
        if let [Item::Folder { folder: Folder::Yt(Node::Shorts), .. }] = items.as_slice() {
            if play && !screen.loading.get() {
                crate::yt_shorts::start(self);
            }
            return;
        }
        // Uma playlist ou um álbum toca: as faixas entram na playlist. A seta para a direita é que entra nele.
        if screen.kind == Kind::Youtube && yt_play_lists::has_lists(&items) {
            self.play_lists(screen, items, play);
            return;
        }
        if let [item] = items.as_slice()
            && let Some((folder, title)) = item.opens()
        {
            if play {
                self.enter(screen, folder, title);
            }
            return;
        }
        self.play_items(screen, items, play);
    }

    /// Tocar ou só adicionar o que está selecionado, expandindo as playlists e os álbuns.
    fn play_selected(self: &Rc<Self>, screen: &Rc<Screen>, play: bool) {
        let items = self.selected_items(screen);
        if screen.kind == Kind::Youtube && yt_play_lists::has_lists(&items) {
            self.play_lists(screen, items, play);
        } else {
            self.play_items(screen, items, play);
        }
    }

    /// Seta para a direita: entra no que a linha abre, sem tocar nada.
    fn browse(self: &Rc<Self>, screen: &Rc<Screen>) {
        if let [item] = self.selected_items(screen).as_slice()
            && let Some((folder, title)) = item.opens()
        {
            self.enter(screen, folder, title);
        }
    }

    fn enter(self: &Rc<Self>, screen: &Rc<Screen>, folder: Folder, title: String) {
        if screen.loading.get() {
            return;
        }
        self.announce(tr!("Abrindo {title}.", title = title), Notice::Navigation);
        self.open_level(screen, folder, title, false);
    }

    /// Enter numa playlist ou num álbum: a da sua conta abre na aba dela, e as outras entram na playlist
    /// atual (`_add_youtube_music_search_results_to_current_playlist` do Python).
    fn play_lists(self: &Rc<Self>, screen: &Rc<Screen>, items: Vec<Item>, play: bool) {
        let in_library =
            screen.levels.borrow().last().is_some_and(|level| level.folder == Some(Folder::AccountPlaylists));
        if play
            && in_library
            && let [Item::Folder { folder: Folder::Tracks(List::Playlist(id)), title, .. }] = items.as_slice()
        {
            self.open_youtube_playlist_named(id.clone(), title.clone());
            return;
        }
        if LISTS_BUSY.get() {
            self.announce(
                tr("O YouTube Music já está processando uma solicitação. Aguarde um momento."),
                Notice::Errors,
            );
            return;
        }
        LISTS_BUSY.set(true);
        let busy = ListsBusy;
        let (account, wanted, screen) = (self.account(), items, screen.clone());
        let work = {
            let wanted = wanted.clone();
            move || yt_play_lists::expand(&wanted, account.as_deref())
        };
        self.in_background("youtube-lists", work, move |app, found| {
            let _busy = busy;
            match found {
                Ok(expanded) => {
                    let counts = Some((expanded.lists, expanded.skipped));
                    app.play_media(&screen, &expanded.items, expanded.media, play, counts);
                }
                Err(detail) => {
                    let text = format!(
                        "{}\n\n{}",
                        tr("Não foi possível adicionar a seleção à playlist atual."),
                        tr!("Detalhes: {detail}", detail = detail)
                    );
                    dialogs::error(&app.ui.frame, "KeyTube", &text);
                }
            }
        });
    }

    fn play_items(self: &Rc<Self>, screen: &Rc<Screen>, items: Vec<Item>, play: bool) {
        let media: Vec<(String, String)> = items.iter().filter_map(Item::media).collect();
        self.play_media(screen, &items, media, play, None);
    }

    /// Põe `media` na playlist e toca a primeira, se `play`. `items` são as linhas de onde ela veio.
    /// `expanded` diz quantas playlists foram abertas e quantos itens ficaram de fora, se a seleção
    /// tinha playlists.
    fn play_media(
        self: &Rc<Self>,
        screen: &Rc<Screen>,
        items: &[Item],
        media: Vec<(String, String)>,
        play: bool,
        expanded: Option<(usize, usize)>,
    ) {
        let Some((first, name)) = media.first().cloned() else {
            let text = match screen.kind {
                Kind::Radio => "Selecione ao menos uma rádio.",
                Kind::Podcasts => "Selecione ao menos um episódio.",
                Kind::Youtube => "Nenhum item selecionado.",
            };
            self.announce(tr(text), Notice::Errors);
            return;
        };
        self.remember_items(items);
        let tab = self.playlist_tab();
        let (added, index, title) = {
            let mut state = self.state.borrow_mut();
            let playlist = &mut state.tabs[tab].playlist;
            let was_empty = playlist.is_empty();
            let added = playlist.append(media.into_iter().map(|(path, label)| (path, Some(label)))).len();
            if was_empty {
                playlist.title = keytune_core::playlist::build_title(playlist.labels());
            }
            (added, playlist.index_of(&first), playlist.title.clone())
        };
        self.refresh_tab_title(tab);
        self.refresh_list(tab);
        // No KeyTube o aviso é o do Python: quantos itens entraram, e então onde a playlist está.
        let youtube = screen.kind == Kind::Youtube;
        if youtube && added > 0 {
            let (lists, skipped) = expanded.unwrap_or_default();
            self.announce(yt_play_lists::added_text(added, &title, lists, skipped), Notice::Confirmations);
        }
        if let (true, Some(index)) = (play, index) {
            self.state.borrow_mut().tabs[tab].playlist.select(index);
            let start_ms = self.resume_position(tab);
            let announcement = if youtube {
                crate::playback::describe_position(&self.state.borrow().tabs[tab].playlist)
            } else {
                tr!("Tocando {name}.", name = name)
            };
            self.play_current(tab, start_ms, false, Attempt { announcement: Some(announcement), ..Attempt::default() });
            return;
        }
        if youtube {
            if added == 0 {
                self.announce(tr("Os itens selecionados já estavam presentes na playlist atual."), Notice::Errors);
            }
            return;
        }
        let count = added as i64;
        let text = match (screen.kind, added) {
            (Kind::Radio, 0) => tr!("As rádios selecionadas já estavam em {title}.", title = title),
            (Kind::Podcasts, 0) => tr!("Os episódios selecionados já estavam em {title}.", title = title),
            (_, 0) => tr!("Os itens já estavam em {title}.", title = title),
            (kind, _) => {
                let text = match kind {
                    Kind::Radio => trn(
                        "{count} rádio adicionada a {title}, sem tocar.",
                        "{count} rádios adicionadas a {title}, sem tocar.",
                        count,
                    ),
                    Kind::Podcasts => trn(
                        "{count} episódio adicionado a {title}, sem tocar.",
                        "{count} episódios adicionados a {title}, sem tocar.",
                        count,
                    ),
                    Kind::Youtube => trn(
                        "{count} item adicionado a {title}, sem tocar.",
                        "{count} itens adicionados a {title}, sem tocar.",
                        count,
                    ),
                };
                fill(&text, &[("count", &count.to_string()), ("title", &title)])
            }
        };
        self.announce(text, Notice::Confirmations);
    }

    /// Espaço no KeyTube: o que está selecionado toca numa aba só dele, e o foco fica nos resultados.
    fn open_in_new_tab(self: &Rc<Self>, screen: &Rc<Screen>) {
        let media: Vec<(String, String)> = self.selected_items(screen).iter().filter_map(Item::media).collect();
        let Some((_, name)) = media.first().cloned() else {
            // Uma pasta, um álbum ou um artista não tocam direto: Espaço entra neles.
            return self.activate(screen, true);
        };
        for item in self.selected_items(screen) {
            match &item {
                Item::Video(video) => crate::yt_resume::remember(self, video, yt_live_tab::resume_seconds(video)),
                Item::Levels(entry) => entry.remember(),
                _ => {}
            }
        }
        let tab = self.add_tab();
        {
            let playlist = &mut self.state.borrow_mut().tabs[tab].playlist;
            playlist.append(media.into_iter().map(|(path, label)| (path, Some(label))));
            playlist.title = keytune_core::playlist::build_title(playlist.labels());
            playlist.select(0);
        }
        self.refresh_tab_title(tab);
        self.refresh_list(tab);
        self.announce(tr("Aberto em nova aba."), Notice::Confirmations);
        let start_ms = self.resume_position(tab);
        let announcement = Some(tr!("Tocando {name}.", name = name));
        self.play_current(tab, start_ms, false, Attempt { announcement, ..Attempt::default() });
    }

    /// Com os dados na biblioteca, a rádio e o episódio são reconhecidos depois.
    fn remember_items(&self, items: &[Item]) {
        let mut saved = Vec::new();
        for item in items {
            let Some((path, label)) = item.media() else { continue };
            match item {
                Item::Station(station) => saved.push((path, label, None, serde_json::to_string(station))),
                Item::Episode(episode) => {
                    let key = podcasts::feed_key(&episode.feed_url);
                    saved.push((path, label, Some(key), serde_json::to_string(episode)));
                }
                Item::Video(video) => crate::yt_resume::remember(self, video, yt_live_tab::resume_seconds(video)),
                Item::Levels(entry) => entry.remember(),
                _ => {}
            }
        }
        self.tell_library(move |library| {
            for (path, label, feed, details) in saved {
                let Ok(details) = details else { continue };
                match feed {
                    Some(feed) => library.save_episode(&path, &label, &feed, &details)?,
                    None => library.save_station(&path, &label, &details)?,
                }
            }
            Ok(())
        });
    }

    /// Ctrl+D: favorita a rádio ou assina o podcast.
    fn toggle_saved(self: &Rc<Self>, screen: &Rc<Screen>) {
        if screen.kind == Kind::Podcasts && podcast_actions::toggle_subscription(self, screen) {
            return;
        }
        let items = self.selected_items(screen);
        let local = screen.local.borrow().clone();
        match items.as_slice() {
            [Item::Station(station)] => {
                let favorite = !local.favorite_keys.contains(&station.key());
                self.set_station_favorite(screen, station, favorite);
            }
            _ => {
                let text = match screen.kind {
                    Kind::Radio => "Selecione uma rádio para favoritar.",
                    Kind::Podcasts => "Selecione um podcast ou um episódio para assinar.",
                    Kind::Youtube => "Nenhum item selecionado para favoritar.",
                };
                self.announce(tr(text), Notice::Errors);
            }
        }
    }

    fn set_station_favorite(self: &Rc<Self>, screen: &Rc<Screen>, station: &Station, favorite: bool) {
        let (path, name) = (station.media_path(), station.name.clone());
        let details = serde_json::to_string(station).unwrap_or_default();
        let (screen, label) = (screen.clone(), name.clone());
        let work = move |library: &mut Library| {
            library.save_station(&path, &label, &details)?;
            library.set_favorite(&path, favorite, &label)
        };
        self.change_saved(screen, work, move || {
            if favorite {
                tr!("{name} adicionada às rádios favoritas.", name = name)
            } else {
                tr!("{name} removida das rádios favoritas.", name = name)
            }
        });
    }

    fn set_subscribed(self: &Rc<Self>, screen: &Rc<Screen>, show: &Show, subscribed: bool) {
        let show = show.clone();
        let name = show.title.clone();
        let work = move |library: &mut Library| {
            if !subscribed {
                return library.unsubscribe(&show.key());
            }
            let details = serde_json::to_string(&show).unwrap_or_default();
            library.subscribe(&show.key(), &show.feed_url, &show.title, &details)
        };
        self.change_saved(screen.clone(), work, move || {
            if subscribed {
                tr!("Assinatura de {name} feita.", name = name)
            } else {
                tr!("Assinatura de {name} cancelada.", name = name)
            }
        });
    }

    fn change_saved(
        self: &Rc<Self>,
        screen: Rc<Screen>,
        work: impl FnOnce(&mut Library) -> keytune_library::Result<()> + Send + 'static,
        text: impl FnOnce() -> String + 'static,
    ) {
        if !self.has_library() {
            return;
        }
        self.ask_library(work, move |app, done| {
            if done.is_none() {
                app.announce(tr("A biblioteca inteligente não está disponível agora."), Notice::Errors);
                return;
            }
            app.announce(text(), Notice::Confirmations);
            app.refresh_local(&screen);
        });
    }

    fn copy_address(&self, screen: &Screen) {
        let (address, text) = match self.selected_items(screen).as_slice() {
            [Item::Station(station)] => (station.stream_url.clone(), "Endereço do stream copiado."),
            [Item::Show(show)] => (show.feed_url.clone(), "Endereço do feed copiado."),
            [Item::Episode(episode)] => (episode.enclosure_url.clone(), "Endereço do episódio copiado."),
            [Item::Video(video)] => (video.url(), "Item copiado."),
            _ => {
                let text = match screen.kind {
                    Kind::Radio => "Selecione uma rádio para copiar o endereço do stream.",
                    Kind::Podcasts => "Selecione um podcast ou um episódio para copiar o endereço.",
                    Kind::Youtube => "Nenhum item selecionado para copiar.",
                };
                return self.announce(tr(text), Notice::Errors);
            }
        };
        self.copy_text(&address, tr(text));
    }

    fn vote(&self, station: &Station) {
        let (id, name) = (station.station_uuid.clone(), station.name.clone());
        self.in_background(
            "voto",
            move || radio::vote(&id),
            move |app, answer| match answer {
                Ok(None) => app.announce(tr!("Voto registrado para {name}.", name = name), Notice::Confirmations),
                Ok(Some(detail)) if !detail.is_empty() => {
                    app.announce(tr!("O diretório não aceitou o voto: {detail}", detail = detail), Notice::Errors);
                }
                _ => app.announce(tr("Não foi possível votar nesta rádio agora."), Notice::Errors),
            },
        );
    }

    fn show_screen_menu(self: &Rc<Self>, screen: &Rc<Screen>) {
        type Command = Box<dyn Fn(&Rc<App>, &Rc<Screen>)>;
        let items = self.selected_items(screen);
        let single = (items.len() == 1).then(|| items[0].clone());
        let local = screen.local.borrow();
        let playable = items.iter().any(|item| item.media().is_some())
            || screen.kind == Kind::Youtube && yt_play_lists::has_lists(&items);
        let mut commands: Vec<(String, bool, Command)> = vec![
            (tr("Tocar (Enter)"), playable, Box::new(|app, screen| app.play_selected(screen, true))),
            (
                tr("Adicionar sem tocar (Shift+Enter)"),
                playable,
                Box::new(|app, screen| app.play_selected(screen, false)),
            ),
            (
                tr("Ver conteúdo (Seta para a direita)"),
                single.as_ref().is_some_and(|item| item.opens().is_some()),
                Box::new(|app, screen| app.browse(screen)),
            ),
            (
                tr("Voltar à lista anterior (Backspace)"),
                screen.levels.borrow().len() > 1,
                Box::new(|app, screen| app.go_back(screen)),
            ),
            (tr("Atualizar a lista (F5)"), true, Box::new(|app, screen| app.reload(screen))),
        ];
        if screen.kind == Kind::Podcasts {
            commands.push(podcast_actions::subscription_entry(&items, screen));
        }
        let saved: Command = Box::new(|app, screen| app.toggle_saved(screen));
        match &single {
            Some(Item::Station(station)) => {
                let favorite = local.favorite_keys.contains(&station.key());
                let text = if favorite { "Remover das favoritas (Ctrl+D)" } else { "Adicionar às favoritas (Ctrl+D)" };
                commands.push((tr(text), true, saved));
                let shown = station.clone();
                commands.push((
                    tr("Ver detalhes da rádio"),
                    true,
                    Box::new(move |app, _| app.show_station_details(&shown)),
                ));
                let site = station.clone();
                let text = tr("Abrir o site da rádio no navegador");
                let open: Command = Box::new(move |app, _| app.open_station_homepage(&site));
                commands.push((text, !station.homepage.is_empty(), open));
                let voted = station.clone();
                let text = tr("Votar nesta rádio no diretório");
                commands.push((text, !station.station_uuid.is_empty(), Box::new(move |app, _| app.vote(&voted))));
            }
            Some(Item::Folder { folder: Folder::Country { code, name }, .. }) => {
                let text = tr!("Definir {country} como o meu país", country = name).replace('&', "&&");
                let enabled = regions::can_set_country(code, &self.region().0);
                let (code, name) = (code.clone(), name.clone());
                let set: Command = Box::new(move |app, _| app.set_radio_country(&code, &name));
                commands.push((text, enabled, set));
            }
            _ => {}
        }
        if let Some(Item::Video(video)) = &single {
            for (text, open) in crate::yt_details::video_actions(&video.url(), &video.title) {
                commands.push((text, true, Box::new(move |app, _| open(app))));
            }
        }
        yt_live_tab::menu(&items, screen, &mut commands);
        yt_levels::menu(self, &items, screen, &mut commands);
        if screen.kind == Kind::Podcasts {
            commands.push(podcast_actions::details_entry(&items, screen));
        }
        let copy = if screen.kind == Kind::Radio {
            "Copiar o endereço do stream (Ctrl+C)"
        } else {
            "Copiar o endereço (Ctrl+C)"
        };
        commands.push((tr(copy), items.len() == 1, Box::new(|app, screen| app.copy_address(screen))));
        match screen.kind {
            Kind::Radio => radio_actions::extend_menu(self, &mut commands, &local),
            Kind::Podcasts => podcast_actions::extend_menu(self, &mut commands, &items),
            Kind::Youtube => {
                let paths: Vec<String> = items.iter().filter_map(Item::media).map(|(path, _)| path).collect();
                let add: Command = {
                    let paths = paths.clone();
                    Box::new(move |app, _| app.add_to_youtube_playlist(&paths))
                };
                commands.push((tr("Adicionar à playlist do YouTube Music..."), !paths.is_empty(), add));
                let connected = local.account.is_some();
                let text =
                    if connected { "Conectar ou atualizar acesso do YouTube" } else { "Conectar conta do YouTube..." };
                commands.push((tr(text), true, Box::new(|app, _| app.connect_account())));
                let leave: Command = Box::new(|app, _| app.disconnect_account());
                commands.push((tr("Desconectar conta do YouTube"), connected, leave));
                let selection = self.youtube_selection(screen, &items, connected);
                for (text, enabled, run) in crate::yt_sponsor::playlists::menu_entries(&selection) {
                    commands.push((text, enabled, Box::new(move |app, _| run(app))));
                }
                commands.extend(crate::yt_sponsor::channel::menu_entries(&selection));
            }
        }
        drop(local);

        const FIRST: i32 = 7600;
        let mut menu = Menu::builder().build();
        for (index, (text, enabled, _)) in commands.iter().enumerate() {
            menu.append(FIRST + index as i32, text, "", ItemKind::Normal);
            menu.enable_item(FIRST + index as i32, *enabled);
        }
        let (app, this) = (self.clone(), screen.clone());
        menu.on_selected(move |event| {
            if let Some((.., run)) = usize::try_from(event.get_id() - FIRST).ok().and_then(|index| commands.get(index))
            {
                run(&app, &this);
            }
        });
        screen.list.popup_menu(&mut menu, None);
    }

    fn import_opml(self: &Rc<Self>, screen: &Rc<Screen>) {
        let title = tr("Importar assinaturas de podcasts");
        let Some(path) = dialogs::open_file(&self.ui.frame, &title, &opml_wildcard()) else { return };
        let read = move || {
            // Como no Python: um OPML não passa de 5 MB, e é lido em bytes (pode ser UTF-16 ou Latin-1).
            let too_big = std::fs::metadata(&path).is_ok_and(|file| file.len() > MAX_OPML_BYTES);
            if too_big {
                return Err("file too large".to_owned());
            }
            let content = std::fs::read(path).map_err(|error| error.to_string())?;
            podcasts::parse_opml_bytes(&content).map_err(|error| error.to_string())
        };
        let screen = screen.clone();
        self.in_background("opml", read, move |app, shows| {
            let shows = match shows {
                Ok(shows) => shows,
                Err(detail) => {
                    let text = tr(
                        "Não foi possível importar as assinaturas deste arquivo. Ele precisa ser um OPML de podcasts.",
                    );
                    let text = format!("{text}\n\n{}", tr!("Detalhes: {detail}", detail = detail));
                    return dialogs::warn(&app.ui.frame, &tr("Podcasts"), &text);
                }
            };
            if shows.is_empty() {
                return app.announce(tr("O arquivo não tem nenhum podcast para assinar."), Notice::Errors);
            }
            let total = shows.len();
            let known = screen.local.borrow().subscribed_keys.clone();
            let new: Vec<Show> = shows.into_iter().filter(|show| !known.contains(&show.key())).collect();
            let (count, already) = (new.len() as i64, (total - new.len()) as i64);
            // Cada assinatura grava sozinha: uma que falha não leva as outras junto.
            let work = move |library: &mut Library| {
                let failed = new.iter().filter(|show| {
                    let details = serde_json::to_string(show).unwrap_or_default();
                    library.subscribe(&show.key(), &show.feed_url, &show.title, &details).is_err()
                });
                Ok(failed.count() as i64)
            };
            if !app.has_library() {
                return app.announce(tr("A biblioteca inteligente não está disponível agora."), Notice::Errors);
            }
            app.ask_library(work, move |app, failed| {
                let unavailable = || tr("A biblioteca inteligente não está disponível agora.");
                let Some(failed) = failed else { return app.announce(unavailable(), Notice::Errors) };
                let added = count - failed;
                if failed > 0 && added == 0 && already == 0 {
                    return app.announce(unavailable(), Notice::Errors);
                }
                app.announce(podcast_actions::import_message(added, already, failed), Notice::Confirmations);
                app.refresh_local(&screen);
            });
        });
    }

    fn export_opml(&self, screen: &Screen) {
        let title = tr("Exportar assinaturas de podcasts");
        let shows = screen.local.borrow().subscriptions.clone();
        if shows.is_empty() {
            self.announce(tr("Nenhuma assinatura para exportar."), Notice::Errors);
            return;
        }
        let Some(path) = dialogs::save_file(&self.ui.frame, &title, "keytune-podcasts.opml", &opml_wildcard()) else {
            return;
        };
        let mut path = path;
        // Um nome sem extensão ganha ".opml"; a caixa de salvar só confirmou o nome sem ela.
        if std::path::Path::new(&path).extension().is_none() {
            path.push_str(".opml");
            let text = tr!("{name} já existe. Substituir?", name = keytune_core::paths::basename(&path));
            if std::path::Path::new(&path).exists() && !dialogs::confirm_no(&self.ui.frame, &tr("Podcasts"), &text) {
                return;
            }
        }
        let count = shows.len() as i64;
        let name = keytune_core::paths::basename(&path).to_owned();
        let write = move || std::fs::write(path, podcasts::build_opml(&shows));
        self.in_background("opml", write, move |app, done| match done {
            Ok(()) => {
                let text = trn(
                    "{count} assinatura exportada para {name}.",
                    "{count} assinaturas exportadas para {name}.",
                    count,
                );
                app.announce(fill(&text, &[("count", &count.to_string()), ("name", &name)]), Notice::Confirmations);
            }
            Err(error) => {
                let text = tr("Não foi possível gravar o arquivo de assinaturas.");
                let text = format!("{text}\n\n{}", tr!("Detalhes: {detail}", detail = error));
                dialogs::warn(&app.ui.frame, &tr("Podcasts"), &text);
            }
        });
    }

    /// Tab e Shift+Tab: a busca, as caixas, a lista e as ações, e depois o nome da aba.
    fn move_focus(&self, screen: &Screen, backward: bool) {
        let mut controls: Vec<&dyn WxWidget> = vec![&screen.search];
        controls.extend(screen.scope.iter().map(|choice| choice as &dyn WxWidget));
        controls.extend(screen.result_kind.iter().map(|choice| choice as &dyn WxWidget));
        controls.extend(screen.buttons.iter().map(|button| button as &dyn WxWidget));
        controls.extend([&screen.list as &dyn WxWidget, &screen.actions]);
        let focused = controls.iter().position(|control| control.has_focus());
        match next_stop(focused, controls.len(), backward) {
            Some(index) => controls[index].set_focus(),
            None => self.ui.notebook.set_focus(),
        }
    }

    /// As teclas de uma aba destas. `false` deixa o controle em foco ficar com ela.
    pub fn on_screen_key(self: &Rc<Self>, tab: usize, key: Key) -> Option<bool> {
        let screen = self.screen(tab)?;
        let shortcut = key.shortcut()?;
        if shortcut == "Escape" {
            self.run("close_tab");
            return Some(true);
        }
        if shortcut == "Tab" || shortcut == "Shift+Tab" {
            self.move_focus(&screen, shortcut != "Tab");
            return Some(true);
        }
        if screen.search.has_focus() {
            return match shortcut.as_str() {
                "Enter" => {
                    self.run_search(&screen);
                    Some(true)
                }
                // Copiar e colar são do campo de texto.
                "Ctrl+C" | "Ctrl+V" | "Ctrl+X" | "Ctrl+A" | "Ctrl+Z" => Some(false),
                _ => None,
            };
        }
        if !screen.list.has_focus() {
            return None;
        }
        match shortcut.as_str() {
            "Enter" => self.activate(&screen, true),
            "Shift+Enter" => self.activate(&screen, false),
            "Space" if screen.kind == Kind::Youtube => self.open_in_new_tab(&screen),
            "Right" if yt_live_tab::open_conversation(self, &self.selected_items(&screen)) => {}
            "Right" if yt_levels::open_children(self, &screen, &self.selected_items(&screen)) => {}
            "Right" if matches!(self.selected_items(&screen).as_slice(), [item] if item.opens().is_some()) => {
                self.browse(&screen);
            }
            "Back" | "Alt+Left" => self.go_back(&screen),
            "Left" if screen.levels.borrow().len() > 1 => self.go_back(&screen),
            "Up" => {
                self.play_edge_sound(&screen.list, false);
                return Some(false);
            }
            "Down" | "PageDown" if self.load_more(&screen) => {}
            "Down" | "PageDown" => {
                if shortcut == "Down" {
                    self.play_edge_sound(&screen.list, true);
                }
                return Some(false);
            }
            "Ctrl+D" => self.toggle_saved(&screen),
            "Ctrl+C" => self.copy_address(&screen),
            "F5" => self.reload(&screen),
            "Shift+F10" | "Menu" => self.show_screen_menu(&screen),
            _ => return None,
        }
        Some(true)
    }
}

/// O próximo controle, entre `count`. `None` é o nome da aba, que fecha a volta.
fn next_stop(focused: Option<usize>, count: usize, backward: bool) -> Option<usize> {
    match (focused, backward) {
        (None, false) => Some(0),
        (None, true) => count.checked_sub(1),
        (Some(index), false) => Some(index + 1).filter(|next| *next < count),
        (Some(index), true) => index.checked_sub(1),
    }
}

fn opml_wildcard() -> String {
    format!("{}|*.opml;*.xml", tr("Arquivos OPML (*.opml;*.xml)"))
}

/// "Países: 200 itens."
fn summary(level: &Level, with_hint: bool) -> String {
    // A linha de conectar não conta: o resumo diz o que falta.
    if level.items.contains(&Item::Connect) {
        match level.folder {
            Some(Folder::Yt(Node::GroupYoutube)) => {
                return tr!("{title}: conecte a conta do YouTube para ver as pastas dela.", title = level.title);
            }
            Some(Folder::Yt(Node::GroupMusic)) => {
                return tr!(
                    "{title}: conecte a conta do YouTube para ver as suas playlists, as curtidas e o histórico.",
                    title = level.title
                );
            }
            _ => {}
        }
    }
    // As linhas de ação (escrever um comentário, enviar uma mensagem, as do canal) não são itens.
    let count = level.items.iter().filter(|item| !item.is_action()).count();
    if count == 0 {
        return tr!("{title}: nenhum item.", title = level.title);
    }
    let text = trn("{title}: {count} item.", "{title}: {count} itens.", count as i64);
    let text = fill(&text, &[("title", &level.title), ("count", &count.to_string())]);
    if with_hint && level.has_more {
        return format!("{text} {}", tr("Desça até o fim da lista para carregar mais."));
    }
    text
}

/// Quantas playlists e quantas mixes tem uma lista "Suas playlists e mixes".
fn library_counts(level: &Level) -> (usize, usize) {
    crate::yt_library_lists::counts(level.items.iter().filter_map(|item| match item {
        Item::Folder { folder: Folder::Tracks(List::Playlist(id)), .. } => Some(id.as_str()),
        _ => None,
    }))
}

/// O que se fala depois de F5: na biblioteca da conta, o texto de "atualizada" da versão em Python
/// (que conta as playlists e as mixes à parte); nas outras listas, o resumo de sempre. Ao entrar na
/// lista ou voltar a ela a versão em Python fala o resumo de sempre, "{título}: {n} itens.".
fn reloaded_summary(level: &Level) -> String {
    if level.folder == Some(Folder::AccountPlaylists) && !level.items.is_empty() {
        let (playlists, mixes) = library_counts(level);
        return crate::yt_library_lists::refreshed_text(playlists, mixes);
    }
    summary(level, false)
}

/// A biblioteca fica em ordem alfabética inteira, também depois de carregar mais páginas (como na
/// versão em Python, que ordena tudo o que juntou).
fn sort_library(items: &mut [Item]) {
    items.sort_by_cached_key(|item| match item {
        Item::Folder { title, .. } => title.to_lowercase(),
        _ => String::new(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_around_every_control() {
        let around = |backward| {
            let mut stop = None;
            let stops: Vec<_> = (0..4)
                .map(|_| {
                    stop = next_stop(stop, 3, backward);
                    stop
                })
                .collect();
            stops
        };
        assert_eq!(around(false), [Some(0), Some(1), Some(2), None]);
        assert_eq!(around(true), [Some(2), Some(1), Some(0), None]);
    }

    #[test]
    fn dates_and_labels() {
        // O dia depende do fuso do computador; ao meio-dia em UTC ele é o mesmo em quase todos.
        assert_eq!(date_text(1_709_208_000), "29/02/2024");
        assert_eq!(date_text(43_200), "01/01/1970");
        let episode = Episode {
            title: "Ep".into(),
            podcast_title: "Pod".into(),
            enclosure_url: "https://x/e.mp3".into(),
            duration_ms: 65_000,
            ..Episode::default()
        };
        let mut local = Local::default();
        let item = Item::Episode(Box::new(episode.clone()));
        assert_eq!(item.label(&local, false), "Ep — Pod — 1:05");
        local.episodes.insert(episode.key(), 0);
        assert_eq!(item.label(&local, true), "Ep — 1:05 — já ouvido");
        local.episodes.insert(episode.key(), 30_000);
        assert_eq!(item.label(&local, true), "Ep — 1:05 — parou em 0:30");
        assert!(regions().len() > 50);
    }

    fn labels(items: &[Item]) -> Vec<String> {
        items.iter().map(|item| item.label(&Local::default(), false)).collect()
    }

    #[test]
    fn the_home_of_the_keytube_has_the_four_python_rows() {
        let home: Vec<Item> = yt_discover::home_folders().into_iter().map(Item::yt).collect();
        assert_eq!(labels(&home), ["YouTube", "YouTube Music", "Em alta", "Moods e gêneros"]);
    }

    #[test]
    fn the_youtube_group_follows_the_python_order() {
        assert_eq!(
            labels(&youtube_group(true)),
            [
                "Recomendados do YouTube",
                "Assistir mais tarde",
                "Vídeos curtidos do YouTube",
                "Histórico do YouTube",
                "Vídeos das inscrições",
                "Canais inscritos",
                "Shorts",
                "Notificações",
            ]
        );
        assert_eq!(youtube_group(false), [Item::Connect]);
    }

    #[test]
    fn the_music_group_keeps_its_public_row_and_swaps_the_account_ones() {
        assert_eq!(
            labels(&music_group(true)),
            ["Para você no YouTube Music", "Suas playlists e mixes", "Curtidas", "Histórico do YouTube Music"]
        );
        assert_eq!(labels(&music_group(false)), ["Para você no YouTube Music", "Conectar conta do YouTube..."]);
    }

    #[test]
    fn a_group_without_the_account_says_what_is_missing() {
        let level = |node, items| Level {
            title: "YouTube".to_owned(),
            folder: Some(Folder::Yt(node)),
            items,
            ..Level::default()
        };
        assert_eq!(
            summary(&level(Node::GroupYoutube, youtube_group(false)), false),
            "YouTube: conecte a conta do YouTube para ver as pastas dela."
        );
        assert_eq!(
            summary(&level(Node::GroupMusic, music_group(false)), false),
            "YouTube: conecte a conta do YouTube para ver as suas playlists, as curtidas e o histórico."
        );
        assert_eq!(summary(&level(Node::GroupYoutube, youtube_group(true)), false), "YouTube: 8 itens.");
    }

    fn playlist_row(id: &str, title: &str) -> Item {
        Item::folder(Folder::Tracks(List::Playlist(id.to_owned())), title, "")
    }

    fn library(items: Vec<Item>, has_more: bool) -> Level {
        Level {
            title: "Suas playlists e mixes".to_owned(),
            folder: Some(Folder::AccountPlaylists),
            items,
            has_more,
            ..Level::default()
        }
    }

    #[test]
    fn the_library_counts_playlists_and_mixes_apart_only_after_a_refresh() {
        let items = vec![playlist_row("PLa", "Rock"), playlist_row("RDx", "Meu Mix"), playlist_row("PLb", "Jazz")];
        // Ao entrar na lista ou voltar a ela, o resumo é o de sempre, como no Python.
        assert_eq!(summary(&library(items.clone(), false), false), "Suas playlists e mixes: 3 itens.");
        // O aviso de descer só vai para o texto da tela, e só havendo mais páginas.
        assert_eq!(summary(&library(items.clone(), true), false), "Suas playlists e mixes: 3 itens.");
        assert_eq!(
            summary(&library(items.clone(), true), true),
            "Suas playlists e mixes: 3 itens. Desça até o fim da lista para carregar mais."
        );
        assert_eq!(
            reloaded_summary(&library(items, false)),
            "Biblioteca do YouTube Music atualizada: 2 playlists. 1 mix."
        );
        assert_eq!(library_counts(&library(vec![playlist_row("PLa", "Rock")], false)), (1, 0));
    }

    #[test]
    fn an_empty_library_still_says_there_are_no_items() {
        assert_eq!(summary(&library(Vec::new(), false), false), "Suas playlists e mixes: nenhum item.");
        assert_eq!(reloaded_summary(&library(Vec::new(), true)), "Suas playlists e mixes: nenhum item.");
    }

    #[test]
    fn the_other_lists_keep_the_generic_summary_and_reload_text() {
        let level = Level {
            title: "Curtidas".to_owned(),
            folder: Some(Folder::Tracks(List::Liked)),
            items: vec![playlist_row("RDx", "Meu Mix")],
            ..Level::default()
        };
        assert_eq!(summary(&level, false), "Curtidas: 1 item.");
        assert_eq!(reloaded_summary(&level), "Curtidas: 1 item.");
    }

    #[test]
    fn the_library_is_alphabetical_as_a_whole() {
        let mut items =
            vec![playlist_row("PLb", "bossa"), playlist_row("RDa", "Alegria Mix"), playlist_row("PLc", "Zen")];
        // Uma página que chega depois entra entre as que já estavam.
        items.push(playlist_row("PLd", "Axé"));
        items.push(playlist_row("PLe", "choro"));
        sort_library(&mut items);
        let titles: Vec<String> = items.iter().map(|item| item.label(&Local::default(), false)).collect();
        assert_eq!(titles, ["Alegria Mix", "Axé", "bossa", "choro", "Zen"]);
    }

    #[test]
    fn a_channel_page_counts_its_lists_and_not_its_action_rows() {
        let rows = yt_live_tab::channel_rows("UCaaaaaaaaaaaaaaaaaaaaaa", "Ana");
        // Vídeos, Shorts, Ao vivo, Playlists e Posts; depois buscar, inscrição e sobre, que não contam.
        assert_eq!(rows.len(), 8);
        let node = Node::Channel { id: "UCaaaaaaaaaaaaaaaaaaaaaa".to_owned(), title: "Ana".to_owned() };
        let level =
            Level { title: "Canal Ana".to_owned(), folder: Some(Folder::Yt(node)), items: rows, ..Level::default() };
        assert_eq!(summary(&level, false), "Canal Ana: 5 itens.");
    }

    #[test]
    fn the_focus_goes_to_the_first_row_that_came_in() {
        let ids = |items: Vec<Item>| items.iter().map(Item::id).collect::<Vec<_>>();
        let (out, connected) = (ids(music_group(false)), ids(music_group(true)));
        assert_eq!(first_added(&out, &connected), 1);
        assert_eq!(first_added(&connected, &out), 1);
        assert_eq!(first_added(&out, &out), 0);
        assert!(is_group(Some(&Folder::Yt(Node::GroupMusic))));
        assert!(!is_group(Some(&Folder::Yt(Node::Charts))));
        assert!(!is_group(None));
    }
}
