//! A parte do KeyTube que mora dentro da aba: o chat ao vivo, as notificações,
//! as inscrições e os canais.
//!
//! É filha de `online`: usa a pilha de listas dela, mas guarda aqui o que é só
//! destas funções. Os pedidos ao YouTube.js rodam sempre fora da thread da tela.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::account::Account;
use keytune_net::youtube::Video;
use keytune_net::yt_chat::{self, ChatMessage, ChatSound, ChatUpdate};
use keytune_net::yt_discover::{self, Node};
use keytune_net::yt_live::Locale;
use keytune_net::yt_notifications::{self as notifications, Notification, Store};
use keytune_net::yt_subscriptions::{self as subscriptions, Bell, Change, ChannelEntry, Entry as Listed};
use keytune_net::{PAGE_SIZE, Page};
use wxdragon::prelude::*;

use super::{Folder as Browse, Item, Kind, Level, Screen, yt_levels};
use crate::app::{App, Notice, focused_row};
use crate::background::Release;
use crate::dialogs;
use crate::sounds::Sound;
use crate::{yt_details, yt_sponsor};

/// O que cada lista destas mostra quando aberta.
#[derive(Debug, Clone, PartialEq)]
pub enum Folder {
    SubscriptionVideos,
    SubscribedChannels,
    Notifications,
    /// O chat de uma transmissão ao vivo: o endereço dela e o nome.
    Chat {
        url: String,
        title: String,
    },
}

/// As linhas de ação de dentro de um canal, depois das listas dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelRow {
    Search,
    Subscription,
    About,
}

/// Uma linha destas listas que não é uma mídia comum.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Channel(ChannelEntry),
    Notification(Notification),
    Chat(ChatMessage),
    /// A linha de escrever, no fim do chat. Com `restriction`, diz por que a conta não pode.
    SendChat {
        restriction: String,
    },
    ChannelAction {
        row: ChannelRow,
        id: String,
        title: String,
    },
}

impl Entry {
    pub fn id(&self) -> String {
        match self {
            Self::Channel(channel) => format!("channel:{}", channel.channel_id),
            Self::Notification(notification) => format!("notification:{}", notification.id),
            Self::Chat(message) => format!("chat:{}", message.id),
            Self::SendChat { .. } => "action:send_chat_message".to_owned(),
            Self::ChannelAction { row, id, .. } => format!("action:{row:?}:{id}"),
        }
    }

    /// Uma linha que faz algo em vez de mostrar um item: a de escrever no chat e as ações do canal.
    pub fn is_action(&self) -> bool {
        matches!(self, Self::SendChat { .. } | Self::ChannelAction { .. })
    }

    /// O que toca ao dar Enter: o vídeo de que a notificação fala.
    pub fn media(&self) -> Option<(String, String)> {
        match self {
            Self::Notification(notification) if notification.can_open() => {
                Some((notification.url(), notification.title.clone()))
            }
            _ => None,
        }
    }

    /// O que abre por cima, e o título da lista nova: a página do canal, a mesma de qualquer outra lista.
    pub(super) fn opens(&self) -> Option<(Browse, String)> {
        match self {
            Self::Channel(channel) => {
                let node = Node::Channel { id: channel.channel_id.clone(), title: channel.title.clone() };
                let title = yt_discover::level_title(&node, &channel.title);
                Some((Browse::Yt(node), title))
            }
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Channel(channel) => channel.label(),
            Self::Notification(notification) => notification.label(),
            Self::Chat(message) => message.label(),
            Self::SendChat { restriction } if restriction.is_empty() => tr("Enviar uma mensagem..."),
            Self::SendChat { restriction } => tr!("Você não pode escrever neste chat: {reason}", reason = restriction),
            Self::ChannelAction { row: ChannelRow::Search, .. } => tr("Buscar neste canal..."),
            Self::ChannelAction { row: ChannelRow::Subscription, .. } => tr("Inscrição e notificações do canal..."),
            Self::ChannelAction { row: ChannelRow::About, .. } => tr("Sobre o canal"),
        }
    }
}

// ---- O que as threads de fundo compartilham --------------------------------

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// O idioma do conteúdo, como as preferências o pedem. Quem roda fora da tela lê daqui.
static LOCALE: Mutex<Option<Locale>> = Mutex::new(None);
/// O que as listas de vídeos das inscrições sabem de cada vídeo: a linha e se está no ar.
static VIDEOS: Mutex<Option<HashMap<String, Note>>> = Mutex::new(None);
/// Como a conta aparece no chat aberto, para saber quando alguém a cita.
static VIEWER: Mutex<String> = Mutex::new(String::new());

/// Mais que isto e a tabela recomeça: ela só serve para as linhas que estão à vista.
const MAX_NOTES: usize = 2000;

struct Note {
    label: String,
    live: bool,
    /// Onde a conta parou o vídeo, em segundos.
    resume_seconds: u64,
}

pub(crate) fn locale() -> Locale {
    lock(&LOCALE).clone().unwrap_or_default()
}

/// Lê das preferências o idioma e a região do conteúdo.
pub(crate) fn sync_locale(app: &App) {
    let wanted = {
        let state = app.state.borrow();
        let settings = &state.settings;
        Locale::new(
            settings.text("youtube_content_language"),
            settings.text("youtube_content_region"),
            keytune_core::i18n::language(),
        )
    };
    let mut current = lock(&LOCALE);
    if current.as_ref() != Some(&wanted) {
        *current = Some(wanted);
    }
}

/// Os ids já avisados, de todas as contas. Um só para o programa inteiro: cada leitor do arquivo
/// que gravasse por conta própria apagaria o que o outro anotou.
pub(crate) fn store() -> &'static Store {
    static STORE: OnceLock<Store> = OnceLock::new();
    STORE.get_or_init(Store::open_default)
}

/// O que uma lista do KeyTube sabe de um vídeo: a linha com detalhes, se está no ar e onde a conta parou.
pub(super) fn remember_note(id: &str, note: &yt_discover::Note) {
    if note.is_empty() {
        return;
    }
    let mut table = lock(&VIDEOS);
    let table = table.get_or_insert_with(HashMap::new);
    if table.len() > MAX_NOTES {
        table.clear();
    }
    let note = Note { label: note.label.clone(), live: note.live, resume_seconds: note.resume_seconds };
    table.insert(id.to_owned(), note);
}

/// Onde a conta parou o vídeo, segundo a lista de onde ele veio: 0 quando não há o que retomar.
pub(crate) fn resume_seconds(video: &Video) -> u64 {
    lock(&VIDEOS).as_ref().and_then(|table| table.get(&video.id)).map_or(0, |note| note.resume_seconds)
}

/// A linha de um vídeo que veio das inscrições, com data, visualizações e se está no ar.
pub(super) fn video_label(video: &Video) -> Option<String> {
    lock(&VIDEOS).as_ref()?.get(&video.id).map(|note| note.label.clone())
}

/// Se o vídeo pode ser uma transmissão no ar. Nas listas das inscrições a lista sabe; nas outras só
/// resta a duração: uma transmissão no ar não tem.
fn may_be_live(video: &Video) -> bool {
    match lock(&VIDEOS).as_ref().and_then(|table| table.get(&video.id)) {
        Some(note) => note.live,
        None => !video.music && video.duration_ms <= 0,
    }
}

pub(crate) fn youtubejs_enabled(app: &App) -> bool {
    app.state.borrow().settings.bool("youtube_music_use_youtubejs")
}

/// Os vídeos e canais de uma página das inscrições, como itens da lista.
fn listed_items(page: Page<Listed>) -> Page<Item> {
    let mut seen = Vec::new();
    let items = page
        .items
        .into_iter()
        .filter_map(|entry| match entry {
            // Só o que o player abre: o identificador de um vídeo tem 11 letras.
            Listed::Video(video) if video.id.len() == 11 => {
                let note =
                    yt_discover::Note { label: video.label(), live: video.live, resume_seconds: video.resume_seconds };
                seen.push((video.id.clone(), note));
                // Uma transmissão no ar não tem duração.
                let duration_ms =
                    if video.live { 0 } else { i64::try_from(video.duration_seconds * 1000).unwrap_or(0) };
                Some(Item::Video(Box::new(Video {
                    id: video.id,
                    title: video.title,
                    channel: video.channel,
                    duration_ms,
                    music: false,
                })))
            }
            Listed::Video(_) => None,
            Listed::Channel(channel) => Some(Item::Live(Entry::Channel(channel))),
        })
        .collect();
    for (id, note) in &seen {
        remember_note(id, note);
    }
    Page { items, has_more: page.has_more, next: page.next }
}

/// O que as pastas destas funções mostram, no início da aba.
pub(super) fn home_items() -> Vec<Item> {
    let folder = |folder, title: &str| Item::folder(Browse::Live(folder), tr(title), "");
    vec![
        folder(Folder::SubscriptionVideos, "Vídeos das inscrições"),
        folder(Folder::SubscribedChannels, "Canais inscritos"),
        folder(Folder::Notifications, "Notificações"),
    ]
}

/// A página de um canal, a mesma de onde quer que se chegue a ela: as listas dele e, depois, o que
/// a conta faz com ele, na ordem da versão em Python.
pub(super) fn channel_rows(id: &str, title: &str) -> Vec<Item> {
    let lists = yt_discover::channel_folders(id, title).into_iter().map(Item::yt);
    // "Posts" é uma lista, como as outras dele: abre os posts por cima da página do canal.
    let posts = Item::folder(
        Browse::Levels(yt_levels::Folder::Posts { channel_id: id.to_owned(), channel: title.to_owned() }),
        tr("Posts"),
        "",
    );
    let row = |row| Item::Live(Entry::ChannelAction { row, id: id.to_owned(), title: title.to_owned() });
    let actions = [ChannelRow::Search, ChannelRow::Subscription, ChannelRow::About].map(row);
    lists.chain([posts]).chain(actions).collect()
}

/// O chat de uma transmissão: as mensagens e, no fim, a linha de escrever.
fn chat_page(url: &str, account: Option<&Account>, locale: &Locale) -> Result<Page<Item>, String> {
    let update = yt_chat::update(url, true, account, locale)?;
    *lock(&VIEWER) = update.viewer.clone();
    let mut items: Vec<Item> = update.messages.into_iter().map(|message| Item::Live(Entry::Chat(message))).collect();
    if update.can_send || !update.restriction.is_empty() {
        // A linha de escrever fica depois das mensagens mais novas, e a lista abre nela.
        items.push(Item::Live(Entry::SendChat { restriction: update.restriction }));
    }
    Ok(Page::whole(items))
}

/// Busca o que uma destas listas mostra. Roda fora da tela.
pub(super) fn load(folder: &Folder, start: usize, account: Option<&Account>) -> Result<Page<Item>, String> {
    let locale = locale();
    let signed_in = |text: &str| account.ok_or_else(|| tr(text));
    match folder {
        Folder::SubscriptionVideos => {
            let account = signed_in("Conecte a conta do YouTube para ver as inscrições.")?;
            subscriptions::videos_page(start, PAGE_SIZE, account, &locale).map(listed_items)
        }
        Folder::SubscribedChannels => {
            let account = signed_in("Conecte a conta do YouTube para ver as inscrições.")?;
            subscriptions::channels_page(start, PAGE_SIZE, account, &locale).map(listed_items)
        }
        Folder::Notifications => {
            let account = signed_in("Conecte a conta do YouTube para fazer isto.")?;
            let page = notifications::page(start, PAGE_SIZE, account, &locale)?;
            // O que foi mostrado na lista não precisa ser avisado depois.
            let ids: Vec<String> = page.items.iter().map(|notification| notification.id.clone()).collect();
            store().remember(&notifications::scope_of(Some(account)), &ids);
            Ok(Page {
                items: page
                    .items
                    .into_iter()
                    .map(|notification| Item::Live(Entry::Notification(notification)))
                    .collect(),
                has_more: page.has_more,
                next: None,
            })
        }
        Folder::Chat { url, .. } => chat_page(url, account, &locale),
    }
}

// ---- A pilha de listas ------------------------------------------------------

/// A aba do KeyTube, se está aberta.
pub(crate) fn youtube_screen(app: &App) -> Option<Rc<Screen>> {
    app.state.borrow().tabs.iter().filter_map(|tab| tab.screen.clone()).find(|screen| screen.kind == Kind::Youtube)
}

/// O endereço do chat que está na tela da aba, se é um chat.
fn top_chat(screen: &Screen) -> Option<String> {
    match screen.levels.borrow().last()?.folder.as_ref()? {
        Browse::Live(Folder::Chat { url, .. }) => Some(url.clone()),
        _ => None,
    }
}

/// Abre uma destas listas por cima da aba, com o foco nela. `error` é o que se diz se não abrir.
fn push(app: &Rc<App>, screen: &Rc<Screen>, folder: Folder, title: String, error: String) {
    if screen.loading.get() {
        return;
    }
    sync_locale(app);
    app.keep_selection(screen);
    let ticket = screen.ticket.get() + 1;
    screen.ticket.set(ticket);
    screen.loading.set(true);
    screen.header.set_label(&tr("Carregando…"));
    let (account, shown, screen) = (app.account(), folder.clone(), screen.clone());
    let work = move || load(&shown, 0, account.as_deref());
    let release = screen.release_loading(ticket);
    app.in_background("youtube-live", work, move |app, found| {
        // A pessoa já foi para outra lista.
        if screen.ticket.get() != ticket {
            return;
        }
        release.now();
        match found {
            Ok(page) => {
                let chat = match &folder {
                    Folder::Chat { url, .. } => Some(url.clone()),
                    _ => None,
                };
                let selected = first_selected(&page.items);
                let level = Level {
                    title,
                    folder: Some(Browse::Live(folder)),
                    items: page.items,
                    has_more: page.has_more,
                    next_start: PAGE_SIZE,
                    selected,
                    ..Level::default()
                };
                let text = super::summary(&level, false);
                screen.levels.borrow_mut().push(level);
                app.play_sound(Sound::Open);
                app.show_level(&screen);
                screen.list.set_focus();
                app.announce(text, Notice::Navigation);
                if let Some(url) = chat {
                    start_following(&url);
                }
            }
            Err(detail) => {
                app.show_level(&screen);
                let text = format!("{error}\n\n{}", tr!("Detalhes: {detail}", detail = detail));
                dialogs::warn(&app.ui.frame, &screen.kind.title(), &text);
            }
        }
    });
}

/// A linha em que a lista abre. O chat abre na linha de escrever, que é a última: a seta para cima lê as
/// mais novas, sem descer até o fim. Sem essa linha, como nas outras listas, abre na primeira.
fn first_selected(items: &[Item]) -> usize {
    match items.last() {
        Some(Item::Live(Entry::SendChat { .. })) => items.len() - 1,
        _ => 0,
    }
}

/// Enter, o Espaço e a seta para a direita numa linha destas listas. `true` se tratou.
pub(super) fn activate(app: &Rc<App>, screen: &Rc<Screen>, items: &[Item], play: bool) -> bool {
    // O que abre uma pasta destas precisa do YouTube.js.
    if let [Item::Folder { folder: Browse::Live(folder), .. }] = items
        && matches!(folder, Folder::SubscriptionVideos | Folder::SubscribedChannels | Folder::Notifications)
        && !youtubejs_enabled(app)
    {
        if play {
            let text = match folder {
                Folder::Notifications => {
                    tr("Isto precisa do YouTube.js, ativado em Preferências > Recursos adicionais.")
                }
                _ => tr("As inscrições precisam do YouTube.js, ativado em Preferências > Recursos adicionais."),
            };
            app.announce(text, Notice::Errors);
        }
        return true;
    }
    if play {
        // Tocar uma notificação é lê-la: ela passa a constar como lida.
        let unread: Vec<Notification> = items
            .iter()
            .filter_map(|item| match item {
                Item::Live(Entry::Notification(notification)) if !notification.read => Some(notification.clone()),
                _ => None,
            })
            .collect();
        if !unread.is_empty() {
            mark_read(app, screen, unread, false);
        }
    }
    let [Item::Live(entry)] = items else { return false };
    match entry {
        Entry::Chat(message) => {
            if play {
                read_message(app, message);
            }
            true
        }
        Entry::SendChat { restriction } => {
            if play {
                send_message(app, screen, restriction);
            }
            true
        }
        Entry::ChannelAction { row, id, title } => {
            if play {
                match row {
                    ChannelRow::Search => yt_sponsor::channel::search(app, screen, id, title),
                    ChannelRow::Subscription => manage_subscription(app, id.clone(), title.clone()),
                    ChannelRow::About => show_about(app, id.clone(), title.clone()),
                }
            }
            true
        }
        // Uma notificação sem vídeo só pode ser lida.
        Entry::Notification(notification) if !notification.can_open() => {
            if play {
                app.announce(notification.label(), Notice::Navigation);
            }
            true
        }
        // O canal entra pela regra de sempre, e a notificação com vídeo toca.
        Entry::Channel(_) | Entry::Notification(_) => false,
    }
}

/// A notificação de um comentário ou de uma resposta que a linha selecionada mostra, se é só ela.
fn conversation_of(items: &[Item]) -> Option<&Notification> {
    match items {
        [Item::Live(Entry::Notification(notification))] if notification.can_browse() => Some(notification),
        _ => None,
    }
}

/// Os comentários do vídeo da notificação, com a conversa de que ela fala na frente.
fn open_conversation_of(app: &Rc<App>, notification: &Notification) {
    yt_levels::open_comments_linked(app, &notification.url(), &notification.title, &notification.comment_id);
}

/// A seta para a direita numa notificação de comentário ou de resposta abre a conversa. `true` se tratou.
pub(super) fn open_conversation(app: &Rc<App>, items: &[Item]) -> bool {
    let Some(notification) = conversation_of(items) else { return false };
    open_conversation_of(app, notification);
    true
}

type Command = Box<dyn Fn(&Rc<App>, &Rc<Screen>)>;

/// As ações destas linhas no menu Ações.
pub(super) fn menu(items: &[Item], screen: &Rc<Screen>, commands: &mut Vec<(String, bool, Command)>) {
    if screen.kind != Kind::Youtube {
        return;
    }
    let single = if let [item] = items { Some(item) } else { None };
    match single {
        Some(Item::Video(video)) if may_be_live(video) => {
            let (url, title) = (video.url(), video.title.clone());
            let open: Command = Box::new(move |app, screen| open_chat(app, screen, url.clone(), title.clone()));
            commands.push((tr("Ver o chat ao vivo"), true, open));
        }
        Some(Item::Live(entry)) => entry_commands(entry, commands),
        // Um canal achado numa busca ou numa lista tem o mesmo menu que um canal inscrito.
        Some(Item::Folder { folder: Browse::Yt(Node::Channel { id, title }), .. }) => {
            channel_commands(id, title, commands);
        }
        _ => {}
    }
    if top_chat(screen).is_some() {
        let text = if speaks() { tr("Parar de falar as mensagens do chat") } else { tr("Falar as mensagens do chat") };
        commands.push((text, true, Box::new(|app, _| toggle_speech(app))));
        let send = screen.levels.borrow().last().and_then(|level| {
            level.items.iter().find_map(|item| match item {
                Item::Live(entry @ Entry::SendChat { .. }) if single != Some(item) => Some(entry.clone()),
                _ => None,
            })
        });
        if let Some(Entry::SendChat { restriction }) = send {
            let label = Entry::SendChat { restriction: restriction.clone() }.label();
            commands.push((label, true, Box::new(move |app, screen| send_message(app, screen, &restriction))));
        }
    }
}

fn entry_commands(entry: &Entry, commands: &mut Vec<(String, bool, Command)>) {
    match entry {
        Entry::Chat(message) => {
            let message = message.clone();
            let read: Command = Box::new(move |app, _| read_message(app, &message));
            commands.push((tr("Ler a mensagem inteira (Enter)"), true, read));
        }
        Entry::SendChat { restriction } => {
            let restriction = restriction.clone();
            let label = entry.label();
            commands.push((label, true, Box::new(move |app, screen| send_message(app, screen, &restriction))));
        }
        Entry::Notification(notification) => {
            if notification.can_browse() {
                let browse = notification.clone();
                let text = tr("Ver a conversa (Seta para a direita)");
                commands.push((text, true, Box::new(move |app, _| open_conversation_of(app, &browse))));
            }
            if notification.can_open() {
                for (text, open) in
                    yt_details::video_actions(&notification.url(), &notification.title).into_iter().take(2)
                {
                    commands.push((text, true, Box::new(move |app, _| open(app))));
                }
            }
            if !notification.read {
                let unread = notification.clone();
                let read: Command = Box::new(move |app, screen| mark_read(app, screen, vec![unread.clone()], true));
                commands.push((tr("Marcar como lida"), true, read));
            }
            let hidden = notification.clone();
            let hide: Command = Box::new(move |app, screen| hide_notification(app, screen, hidden.clone()));
            commands.push((tr("Ocultar esta notificação"), true, hide));
        }
        Entry::Channel(channel) => channel_commands(&channel.channel_id, &channel.title, commands),
        Entry::ChannelAction { .. } => {}
    }
}

/// "Inscrição e notificações do canal..." e "Sobre o canal".
fn channel_commands(id: &str, title: &str, commands: &mut Vec<(String, bool, Command)>) {
    let (channel, name) = (id.to_owned(), title.to_owned());
    let manage: Command = Box::new(move |app, _| manage_subscription(app, channel.clone(), name.clone()));
    commands.push((tr("Inscrição e notificações do canal..."), true, manage));
    let (channel, name) = (id.to_owned(), title.to_owned());
    let about: Command = Box::new(move |app, _| show_about(app, channel.clone(), name.clone()));
    commands.push((tr("Sobre o canal"), true, about));
}

// ---- O chat ao vivo ---------------------------------------------------------

thread_local! {
    static FOLLOW: RefCell<Option<Follow>> = const { RefCell::new(None) };
    static SPEAK: Cell<bool> = const { Cell::new(true) };
}

/// O chat que está sendo acompanhado: de quando em quando pede as mensagens novas.
struct Follow {
    url: String,
    next: Instant,
    /// Um pedido ainda não voltou.
    busy: bool,
    /// O YouTube disse que acabou.
    ended: bool,
}

impl Follow {
    fn new(url: &str) -> Self {
        let wait = Duration::from_secs_f64(yt_chat::POLL_SECONDS);
        Self { url: url.to_owned(), next: Instant::now() + wait, busy: false, ended: false }
    }
}

fn start_following(url: &str) {
    FOLLOW.with(|follow| *follow.borrow_mut() = Some(Follow::new(url)));
}

fn speaks() -> bool {
    SPEAK.with(Cell::get)
}

fn toggle_speech(app: &App) {
    let speak = !speaks();
    SPEAK.with(|flag| flag.set(speak));
    let text = if speak {
        tr("As mensagens do chat serão faladas.")
    } else {
        tr("As mensagens do chat não serão mais faladas.")
    };
    app.announce(text, Notice::State);
}

/// Abre o chat de uma transmissão por cima da aba.
pub(super) fn open_chat(app: &Rc<App>, screen: &Rc<Screen>, url: String, media_title: String) {
    if youtube_video_id(&url).is_none() {
        app.announce(tr("Este item não tem chat ao vivo."), Notice::Errors);
        return;
    }
    if !youtubejs_enabled(app) {
        app.announce(
            tr("O chat ao vivo precisa do YouTube.js, ativado em Preferências > Recursos adicionais."),
            Notice::Errors,
        );
        return;
    }
    let title = yt_chat::view_title(&media_title);
    app.announce(tr!("Abrindo {title}.", title = title), Notice::Navigation);
    let folder = Folder::Chat { url, title: media_title };
    push(app, screen, folder, title, tr("Não foi possível abrir o chat ao vivo."));
}

/// O comando "Ver chat ao vivo da mídia atual".
pub(crate) fn open_current_media_chat(app: &Rc<App>) {
    let current = {
        let state = app.state.borrow();
        let playing = state.playing();
        playing.current_path().map(|path| (path.to_owned(), playing.current_label().unwrap_or_default().to_owned()))
    };
    let Some((path, label)) = current.filter(|(path, _)| youtube_video_id(path).is_some()) else {
        app.announce(tr("A mídia atual não é do YouTube: não há chat ao vivo."), Notice::Errors);
        return;
    };
    if !app.open_youtube_tab() {
        return;
    }
    if let Some(screen) = youtube_screen(app) {
        open_chat(app, &screen, path, label);
    }
}

/// O comando "Notificações do YouTube".
pub(crate) fn open_notifications(app: &Rc<App>) {
    if !app.open_youtube_tab() {
        return;
    }
    let Some(screen) = youtube_screen(app) else { return };
    if app.account().is_none() {
        app.connect_account();
        return;
    }
    if !youtubejs_enabled(app) {
        app.announce(tr("Isto precisa do YouTube.js, ativado em Preferências > Recursos adicionais."), Notice::Errors);
        return;
    }
    let title = tr("Notificações");
    app.announce(tr!("Abrindo {title}.", title = title), Notice::Navigation);
    push(app, &screen, Folder::Notifications, title, tr("Não foi possível carregar as notificações agora."));
}

/// A cada segundo: se o chat da tela está na hora de pedir as mensagens novas, pede.
pub(crate) fn follow_chat(app: &Rc<App>) {
    let Some(screen) = youtube_screen(app) else { return };
    let Some(url) = top_chat(&screen) else {
        FOLLOW.with(|follow| *follow.borrow_mut() = None);
        return;
    };
    if screen.loading.get() {
        return;
    }
    let due = FOLLOW.with(|follow| {
        let mut follow = follow.borrow_mut();
        let current = follow.get_or_insert_with(|| Follow::new(&url));
        if current.url != url {
            *current = Follow::new(&url);
            return false;
        }
        let due = !current.busy && !current.ended && Instant::now() >= current.next;
        current.busy |= due;
        due
    });
    if !due {
        return;
    }
    let (account, locale, asked) = (app.account(), locale(), url.clone());
    let work = move || yt_chat::update(&asked, false, account.as_deref(), &locale);
    // Se o pedido quebrar, o acompanhamento não pode ficar esperando por ele para sempre.
    let release = Release::new({
        let url = url.clone();
        move || {
            FOLLOW.with(|follow| {
                if let Some(current) = follow.borrow_mut().as_mut().filter(|current| current.url == url) {
                    current.busy = false;
                }
            })
        }
    });
    app.in_background("chat", work, move |app, found| {
        let _release = release;
        finish_poll(app, &screen, &url, found);
    });
}

fn finish_poll(app: &Rc<App>, screen: &Rc<Screen>, url: &str, found: Result<ChatUpdate, String>) {
    // Se a pessoa saiu do chat, ou abriu outro, o acompanhamento já não é este.
    if top_chat(screen).as_deref() != Some(url) {
        return;
    }
    let (wait, ended) = match found {
        Ok(update) => {
            let wait = update.poll_seconds;
            (wait, apply_update(app, screen, update))
        }
        // Uma falha de rede não encerra o chat: tenta de novo daqui a pouco.
        Err(_) => (yt_chat::POLL_SECONDS, false),
    };
    FOLLOW.with(|follow| {
        if let Some(current) = follow.borrow_mut().as_mut().filter(|current| current.url == url) {
            current.busy = false;
            current.ended |= ended;
            current.next = Instant::now() + Duration::from_secs_f64(wait);
        }
    });
}

/// As mensagens que a lista mostra.
fn chat_messages(items: &[Item]) -> Vec<ChatMessage> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Live(Entry::Chat(message)) => Some(message.clone()),
            _ => None,
        })
        .collect()
}

/// A lista com as mensagens `all` e, depois delas, as linhas de ação que já havia.
fn rebuilt(items: &[Item], all: Vec<ChatMessage>) -> Vec<Item> {
    let rows = items.iter().filter(|item| !matches!(item, Item::Live(Entry::Chat(_)))).cloned();
    all.into_iter().map(|message| Item::Live(Entry::Chat(message))).chain(rows).collect()
}

/// Põe na lista o que o pedido trouxe. Devolve se o chat acabou.
fn apply_update(app: &Rc<App>, screen: &Rc<Screen>, update: ChatUpdate) -> bool {
    if update.ended {
        app.play_sound(Sound::ChatEnded);
        app.announce(tr("O chat ao vivo terminou."), Notice::ChatStatus);
        return true;
    }
    if !update.viewer.is_empty() {
        *lock(&VIEWER) = update.viewer.clone();
    }
    let new = {
        let mut levels = screen.levels.borrow_mut();
        let Some(level) = levels.last_mut() else { return false };
        let (all, new) = yt_chat::merged(&chat_messages(&level.items), &update.messages, yt_chat::MAX_MESSAGES);
        if new.is_empty() {
            return false;
        }
        // A seleção fica na mesma mensagem, mesmo que a lista cresça antes dela.
        let focused = focused_row(&screen.list).and_then(|row| level.items.get(row)).map(Item::id);
        level.items = rebuilt(&level.items, all);
        level.selected = match focused {
            Some(id) => level.items.iter().position(|item| item.id() == id).unwrap_or(0),
            None => level.selected,
        };
        new
    };
    app.show_level(screen);
    let viewer = lock(&VIEWER).clone();
    app.play_sound(match yt_chat::messages_sound(&new, &viewer) {
        ChatSound::Mention => Sound::ChatMention,
        ChatSound::Paid => Sound::ChatPaid,
        ChatSound::Message => Sound::ChatMessage,
    });
    if speaks() {
        for text in yt_chat::spoken_messages(&new) {
            app.announce(text, Notice::ChatMessages);
        }
    }
    false
}

fn read_message(app: &App, message: &ChatMessage) {
    let title = tr!("Mensagem de {author}", author = message.author);
    dialogs::read_text(&app.ui.frame, &title, &tr("Mensagem"), &message.reading_text());
}

/// Pede o texto e o envia ao chat que está na tela.
fn send_message(app: &Rc<App>, screen: &Rc<Screen>, restriction: &str) {
    if !restriction.is_empty() {
        app.play_sound(Sound::Failure);
        app.announce(tr!("Você não pode escrever neste chat: {reason}", reason = restriction), Notice::Errors);
        return;
    }
    let Some(url) = top_chat(screen) else { return };
    let Some(account) = app.account() else { return app.connect_account() };
    let (title, label) = (tr("Enviar uma mensagem"), tr("Mensagem, enviada ao chat com a sua conta do YouTube:"));
    let Some(text) = dialogs::ask_text(&app.ui.frame, &title, &label, "") else { return };
    if text.trim().is_empty() {
        app.announce(tr("Nada foi escrito: a mensagem não foi enviada."), Notice::Errors);
        return;
    }
    let locale = locale();
    let work = move || yt_chat::send(&url, &text, Some(&account), &locale);
    app.in_background("chat-enviar", work, |app, done| match done {
        Ok(()) => {
            app.play_sound(Sound::ChatSent);
            app.announce(tr("Mensagem enviada."), Notice::ChatStatus);
        }
        Err(detail) => failed(app, tr("Não foi possível enviar a mensagem."), &detail),
    });
}

/// O som de falha e a caixa com o motivo.
fn failed(app: &App, text: String, detail: &str) {
    app.play_sound(Sound::Failure);
    let text = format!("{text}\n\n{}", tr!("Detalhes: {detail}", detail = detail));
    dialogs::warn(&app.ui.frame, "KeyTube", &text);
}

// ---- As notificações --------------------------------------------------------

/// Troca ou tira linhas de notificação de todas as listas da aba, mantendo a seleção.
pub(super) fn change_rows(app: &App, screen: &Screen, apply: impl Fn(&mut Vec<Item>)) {
    app.keep_selection(screen);
    for level in screen.levels.borrow_mut().iter_mut() {
        apply(&mut level.items);
        level.selected = level.selected.min(level.items.len().saturating_sub(1));
    }
    app.show_level(screen);
}

/// Marca notificações como lidas, sem travar a janela. `speak` diz o resultado em voz alta.
fn mark_read(app: &Rc<App>, screen: &Rc<Screen>, unread: Vec<Notification>, speak: bool) {
    let Some(account) = app.account() else { return };
    let (locale, screen) = (locale(), screen.clone());
    let work = move || {
        let done: Vec<String> = unread
            .iter()
            .filter(|notification| notifications::mark_read(notification, &account, &locale).is_ok())
            .map(|notification| notification.id.clone())
            .collect();
        done
    };
    app.in_background("notificacao", work, move |app, done| {
        if !done.is_empty() {
            change_rows(app, &screen, |items| {
                for item in items.iter_mut() {
                    if let Item::Live(Entry::Notification(notification)) = item
                        && done.contains(&notification.id)
                    {
                        *notification = notification.as_read();
                    }
                }
            });
        }
        if !speak {
            return;
        }
        if done.is_empty() {
            app.play_sound(Sound::Failure);
            app.announce(tr("Não foi possível marcar a notificação como lida."), Notice::Errors);
        } else {
            app.play_sound(Sound::Success);
            app.announce(tr("Notificação marcada como lida."), Notice::Confirmations);
        }
    });
}

/// Tira a notificação da caixa da conta: o YouTube não a mostra mais.
fn hide_notification(app: &Rc<App>, screen: &Rc<Screen>, notification: Notification) {
    let Some(account) = app.account() else { return };
    let (locale, screen) = (locale(), screen.clone());
    let id = notification.id.clone();
    let work = move || notifications::hide(&notification, &account, &locale);
    app.in_background("notificacao", work, move |app, done| match done {
        Ok(()) => {
            change_rows(app, &screen, |items| {
                items.retain(
                    |item| !matches!(item, Item::Live(Entry::Notification(notification)) if notification.id == id),
                );
            });
            app.play_sound(Sound::Success);
            app.announce(tr("Notificação ocultada."), Notice::Confirmations);
        }
        Err(detail) => failed(app, tr("Não foi possível ocultar a notificação."), &detail),
    });
}

// ---- Inscrição e "Sobre" de um canal -----------------------------------------

/// Mostra a inscrição da conta num canal e deixa mudá-la.
pub(crate) fn manage_subscription(app: &Rc<App>, channel_id: String, title: String) {
    if !youtubejs_enabled(app) {
        let text = tr("As inscrições precisam do YouTube.js, ativado em Preferências > Recursos adicionais.");
        app.announce(text, Notice::Errors);
        return;
    }
    let Some(account) = app.account() else { return app.connect_account() };
    sync_locale(app);
    app.announce(tr!("Consultando a inscrição em {channel}.", channel = title), Notice::Progress);
    let (locale, id) = (locale(), channel_id.clone());
    let asked = account.clone();
    let work = move || subscriptions::channel_subscription(&id, &asked, &locale);
    app.in_background("inscricao", work, move |app, found| match found {
        Ok(subscription) => choose_subscription(app, &account, &channel_id, &title, subscription),
        Err(detail) => failed(app, tr("Não foi possível consultar a inscrição neste canal."), &detail),
    });
}

fn choose_subscription(
    app: &Rc<App>,
    account: &Arc<Account>,
    channel_id: &str,
    title: &str,
    subscription: subscriptions::Subscription,
) {
    let dialog_title = tr("Inscrição no canal");
    if !subscription.subscribed {
        let text = tr!("Você não está inscrito em {channel}. Inscrever-se?", channel = title);
        if dialogs::confirm(&app.ui.frame, &dialog_title, &text) {
            let done = tr!("Inscrição feita em {channel}.", channel = title);
            apply_change(app, account, channel_id, title, Change::Subscribe, done);
        }
        return;
    }
    let mut choices: Vec<String> = [
        tr("Receber todas as notificações"),
        tr("Receber notificações personalizadas"),
        tr("Não receber notificações"),
    ]
    .into();
    choices.push(tr("Cancelar a inscrição"));
    let current = subscription.bell.and_then(|bell| Bell::ALL.iter().position(|known| *known == bell)).unwrap_or(0);
    let label = tr!("Você está inscrito em {channel}. O que este canal avisa:", channel = title);
    let Some(selection) = dialogs::choose(&app.ui.frame, &dialog_title, &label, &choices, current) else { return };
    match Bell::ALL.get(selection) {
        // A última escolha não é um nível do sino.
        None => {
            let done = tr!("Inscrição cancelada em {channel}.", channel = title);
            apply_change(app, account, channel_id, title, Change::Unsubscribe, done);
        }
        Some(bell) if Some(*bell) == subscription.bell => {}
        Some(bell) => {
            let done = tr!("{channel}: {level}.", channel = title, level = bell.label());
            apply_change(app, account, channel_id, title, Change::Bell(*bell), done);
        }
    }
}

fn apply_change(app: &Rc<App>, account: &Arc<Account>, channel_id: &str, title: &str, change: Change, done: String) {
    let (account, locale, id, name) = (account.clone(), locale(), channel_id.to_owned(), title.to_owned());
    let work = move || subscriptions::change_channel(&id, change, &account, &locale);
    app.in_background("inscricao", work, move |app, result| match result {
        Ok(()) => {
            app.play_sound(Sound::Success);
            app.announce(done, Notice::Confirmations);
        }
        Err(detail) => failed(app, tr!("O YouTube não aceitou a mudança em {channel}.", channel = name), &detail),
    });
}

/// A página "Sobre" do canal, numa caixa de leitura: a mesma de onde quer que se chegue a ela.
pub(crate) fn show_about(app: &Rc<App>, channel_id: String, title: String) {
    yt_details::open_channel_about(app, &channel_id, &title);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(index: usize) -> ChatMessage {
        ChatMessage {
            id: format!("m{index}"),
            author: format!("@pessoa{index}"),
            text: format!("Mensagem {index}"),
            amount: String::new(),
        }
    }

    fn notification(index: usize, read: bool) -> Notification {
        Notification {
            id: format!("n{index}"),
            title: format!("Canal enviou o vídeo {index}"),
            published: "há 1 hora".into(),
            read,
            video_id: "dQw4w9WgXcQ".into(),
            comment_id: String::new(),
        }
    }

    fn commented(index: usize) -> Notification {
        Notification { comment_id: "Ugx1".into(), ..notification(index, false) }
    }

    #[test]
    fn only_a_comment_notification_opens_its_conversation() {
        let plain = vec![Item::Live(Entry::Notification(notification(1, false)))];
        assert!(conversation_of(&plain).is_none());
        let comment = vec![Item::Live(Entry::Notification(commented(2)))];
        assert_eq!(conversation_of(&comment).map(|found| found.comment_id.as_str()), Some("Ugx1"));
        let two = vec![comment[0].clone(), comment[0].clone()];
        assert!(conversation_of(&two).is_none());
        assert!(conversation_of(&[]).is_none());
    }

    #[test]
    fn a_notification_menu_offers_the_conversation_the_comments_and_the_details() {
        let labels = |notification: Notification| {
            let mut commands: Vec<(String, bool, Command)> = Vec::new();
            entry_commands(&Entry::Notification(notification), &mut commands);
            commands.into_iter().map(|(text, _, _)| text).collect::<Vec<_>>()
        };
        assert_eq!(
            labels(commented(1)),
            [
                "Ver a conversa (Seta para a direita)",
                "Ver comentários",
                "Ver detalhes",
                "Marcar como lida",
                "Ocultar esta notificação",
            ]
        );
        assert_eq!(labels(notification(2, true)), ["Ver comentários", "Ver detalhes", "Ocultar esta notificação"]);
        let without_video = Notification { video_id: String::new(), ..notification(3, true) };
        assert_eq!(labels(without_video), ["Ocultar esta notificação"]);
    }

    fn chat_items(count: usize) -> Vec<Item> {
        let mut items: Vec<Item> = (1..=count).map(|index| Item::Live(Entry::Chat(message(index)))).collect();
        items.push(Item::Live(Entry::SendChat { restriction: String::new() }));
        items
    }

    #[test]
    fn the_chat_lines_say_who_wrote() {
        assert_eq!(Entry::Chat(message(1)).label(), "@pessoa1: Mensagem 1");
        assert_eq!(Entry::SendChat { restriction: String::new() }.label(), "Enviar uma mensagem...");
        let restricted = Entry::SendChat { restriction: "Modo exclusivo para inscritos".into() };
        assert_eq!(restricted.label(), "Você não pode escrever neste chat: Modo exclusivo para inscritos");
        assert_eq!(restricted.id(), "action:send_chat_message");
    }

    #[test]
    fn new_messages_go_before_the_send_row() {
        let items = chat_items(2);
        let (all, new) = yt_chat::merged(&chat_messages(&items), &[message(2), message(3)], yt_chat::MAX_MESSAGES);
        assert_eq!(new.len(), 1);
        let rebuilt = rebuilt(&items, all);
        let ids: Vec<String> = rebuilt.iter().map(Item::id).collect();
        assert_eq!(ids, ["chat:m1", "chat:m2", "chat:m3", "action:send_chat_message"]);
    }

    #[test]
    fn a_notification_with_a_video_plays_it() {
        let entry = Entry::Notification(notification(1, false));
        assert_eq!(
            entry.media(),
            Some(("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_owned(), "Canal enviou o vídeo 1".to_owned()))
        );
        let without = Entry::Notification(Notification { video_id: String::new(), ..notification(2, true) });
        assert_eq!(without.media(), None);
        assert_eq!(entry.label(), "Canal enviou o vídeo 1 — há 1 hora · não lida");
    }

    #[test]
    fn a_subscribed_channel_opens_the_one_channel_page() {
        let channel =
            ChannelEntry { channel_id: "UCabc".into(), title: "Mundo".into(), detail: "433 mil inscritos".into() };
        let entry = Entry::Channel(channel);
        let (folder, title) = entry.opens().unwrap();
        assert_eq!(title, "Canal Mundo");
        assert_eq!(folder, Browse::Yt(Node::Channel { id: "UCabc".into(), title: "Mundo".into() }));
        let rows = channel_rows("UCabc", "Mundo");
        let labels: Vec<String> = rows
            .iter()
            .map(|item| match item {
                Item::Folder { title, .. } => title.clone(),
                Item::Live(entry) => entry.label(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(
            labels,
            [
                "Vídeos",
                "Shorts",
                "Ao vivo",
                "Playlists",
                "Posts",
                "Buscar neste canal...",
                "Inscrição e notificações do canal...",
                "Sobre o canal",
            ]
        );
        let Item::Folder { folder: Browse::Yt(Node::Section { channel, section, .. }), .. } = &rows[2] else {
            panic!("a terceira linha é a das transmissões")
        };
        assert_eq!((channel.as_str(), *section), ("UCabc", yt_discover::Section::Streams));
        // Os posts são uma lista como as outras: abrem por cima da página do canal.
        let Item::Folder { folder: Browse::Levels(yt_levels::Folder::Posts { channel_id, .. }), .. } = &rows[4] else {
            panic!("a quinta linha é a dos posts")
        };
        assert_eq!(channel_id, "UCabc");
        assert!(rows[4].opens().is_some());
        // As linhas de ação não têm mídia nem abrem uma lista: o Enter delas faz a ação.
        assert!(rows[5..].iter().all(|item| item.media().is_none() && item.opens().is_none()));
    }

    #[test]
    fn the_subscription_videos_keep_their_labels_and_the_live_mark() {
        let response = Page {
            items: vec![
                Listed::Video(subscriptions::VideoEntry {
                    id: "abcdefghijk".into(),
                    title: "Jornal".into(),
                    channel: "Canal".into(),
                    channel_id: "UCabc".into(),
                    detail: "ao vivo · 10:00".into(),
                    live: true,
                    duration_seconds: 600,
                    resume_seconds: 0,
                }),
                Listed::Video(subscriptions::VideoEntry {
                    id: "curto".into(),
                    title: "Id inválido".into(),
                    channel: String::new(),
                    channel_id: String::new(),
                    detail: String::new(),
                    live: false,
                    duration_seconds: 0,
                    resume_seconds: 0,
                }),
            ],
            has_more: true,
            next: None,
        };
        let page = listed_items(response);
        assert!(page.has_more);
        assert_eq!(page.items.len(), 1);
        let Item::Video(video) = &page.items[0] else { panic!() };
        assert_eq!(video.duration_ms, 0);
        assert!(may_be_live(video));
        assert_eq!(video_label(video).as_deref(), Some("Jornal — YouTube · vídeo · Canal · ao vivo · 10:00"));
    }

    #[test]
    fn a_video_without_duration_may_be_live_unless_the_list_says_otherwise() {
        let video = |id: &str, duration_ms, music| Video {
            id: id.to_owned(),
            title: "Vídeo".into(),
            channel: String::new(),
            duration_ms,
            music,
        };
        assert!(may_be_live(&video("zzzzzzzzzz1", 0, false)));
        assert!(!may_be_live(&video("zzzzzzzzzz2", 61_000, false)));
        assert!(!may_be_live(&video("zzzzzzzzzz3", 0, true)));
        let note =
            |label: &str, live, resume_seconds| yt_discover::Note { label: label.to_owned(), live, resume_seconds };
        remember_note("zzzzzzzzzz4", &note("Gravado", false, 0));
        assert!(!may_be_live(&video("zzzzzzzzzz4", 0, false)));
        remember_note("zzzzzzzzzz5", &note("No ar", true, 0));
        assert!(may_be_live(&video("zzzzzzzzzz5", 90_000, false)));
        // O ponto em que a conta parou vem junto da linha; sem anotação, não há o que retomar.
        remember_note("zzzzzzzzzz6", &note("Palestra", false, 754));
        assert_eq!(resume_seconds(&video("zzzzzzzzzz6", 3_600_000, false)), 754);
        assert_eq!(resume_seconds(&video("zzzzzzzzzz7", 3_600_000, false)), 0);
        // Uma anotação vazia (a do yt-dlp) não apaga o que a lista já disse.
        remember_note("zzzzzzzzzz6", &yt_discover::Note::default());
        assert_eq!(resume_seconds(&video("zzzzzzzzzz6", 3_600_000, false)), 754);
    }

    #[test]
    fn the_chat_opens_on_the_send_row() {
        assert_eq!(first_selected(&chat_items(3)), 3);
        let only_messages: Vec<Item> = chat_items(3).into_iter().take(3).collect();
        assert_eq!(first_selected(&only_messages), 0);
        assert_eq!(first_selected(&[]), 0);
    }

    #[test]
    fn the_folders_ask_for_the_account() {
        assert_eq!(
            load(&Folder::SubscriptionVideos, 0, None).unwrap_err(),
            "Conecte a conta do YouTube para ver as inscrições."
        );
        assert_eq!(load(&Folder::Notifications, 0, None).unwrap_err(), "Conecte a conta do YouTube para fazer isto.");
        let home: Vec<String> = home_items().iter().map(|item| item.label(&Default::default(), false)).collect();
        assert_eq!(home, ["Vídeos das inscrições", "Canais inscritos", "Notificações"]);
    }
}
