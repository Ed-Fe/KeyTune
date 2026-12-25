//! A janela de listas do KeyTube: comentários, respostas e posts.
//!
//! É uma janela só, com uma pilha de listas: os posts de um canal levam aos comentários
//! de um post, e estes às respostas de um comentário. Backspace volta uma lista.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use keytune_core::i18n::{fill, tr, trn};
use keytune_core::tr;
use keytune_net::yt_comments::{self, Comment, Order, Source};
use keytune_net::yt_posts::{self, Post};
use keytune_net::yt_request::Access;
use wxdragon::event::WindowEventData;
use wxdragon::prelude::*;

use super::{access, actions, fail, is_latest, more_text, new_request};
use crate::app::{App, Notice};
use crate::background::Release;
use crate::dialogs::new_dialog;
use crate::keys::{self, Key};
use crate::sounds::Sound;

const MARGIN: i32 = 12;
/// Quantos itens vêm de uma vez quando se pede "a lista inteira", e até onde ela vai.
const WHOLE_PAGE: usize = 100;
const WHOLE_LIMIT: usize = 1000;

/// Uma linha da lista.
#[derive(Debug, Clone)]
pub(super) enum Item {
    Comment(Comment),
    Post(Post),
}

impl Item {
    pub fn label(&self) -> String {
        match self {
            Self::Comment(comment) => comment.label(),
            Self::Post(post) => post.label(),
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Comment(comment) => &comment.id,
            Self::Post(post) => &post.id,
        }
    }
}

/// O que pedir ao YouTube para encher uma lista.
#[derive(Debug, Clone)]
pub(super) enum Request {
    /// Os comentários de um vídeo ou de um post.
    Comments { source: Source, newest: bool, linked: String },
    /// As respostas a um comentário.
    Replies(Comment),
    /// Os posts de um canal.
    Posts { channel_id: String },
}

impl Request {
    fn error_message(&self) -> String {
        match self {
            Self::Comments { .. } | Self::Replies(_) => tr("Não foi possível carregar os comentários agora."),
            Self::Posts { .. } => tr("Não foi possível carregar esta lista agora."),
        }
    }
}

/// Uma página que chegou.
#[derive(Debug, Default)]
pub(super) struct Page {
    pub items: Vec<Item>,
    pub has_more: bool,
    pub can_comment: bool,
}

fn comments_page(page: yt_comments::CommentPage) -> Page {
    Page {
        items: page.comments.into_iter().map(Item::Comment).collect(),
        has_more: page.has_more,
        can_comment: page.can_comment,
    }
}

/// Lê a página de `request` que começa em `start`.
fn load(request: &Request, start: usize, count: usize, access: &Access) -> Result<Page, String> {
    match request {
        Request::Comments { source, newest, linked } => {
            let order = Order { newest: *newest, linked };
            yt_comments::page(source, start, count, order, access).map(comments_page)
        }
        Request::Replies(comment) => yt_comments::replies(comment, start, count, access).map(comments_page),
        Request::Posts { channel_id } => yt_posts::channel_posts(channel_id, start, count, access).map(|page| Page {
            items: page.posts.into_iter().map(Item::Post).collect(),
            has_more: page.has_more,
            can_comment: false,
        }),
    }
}

/// Junta páginas, de `WHOLE_PAGE` em `WHOLE_LIMIT`, até a lista acabar. Se uma página falha
/// depois de outras terem chegado, fica o que veio e a lista segue aberta para mais.
fn gather(
    start: usize,
    limit: usize,
    mut next: impl FnMut(usize, usize) -> Result<Page, String>,
) -> Result<Page, String> {
    let mut whole = Page { has_more: true, ..Page::default() };
    while whole.has_more && whole.items.len() < limit {
        let count = WHOLE_PAGE.min(limit - whole.items.len());
        match next(start + whole.items.len(), count) {
            Ok(page) => {
                let before = whole.items.len();
                whole.items.extend(page.items);
                whole.can_comment |= page.can_comment;
                // Uma página vazia encerra a lista, mesmo que ela diga que há mais.
                whole.has_more = page.has_more && whole.items.len() > before;
            }
            Err(error) if whole.items.is_empty() => return Err(error),
            Err(_) => break,
        }
    }
    Ok(whole)
}

/// Uma lista da pilha.
pub(super) struct Level {
    pub title: String,
    pub request: Request,
    pub items: Vec<Item>,
    pub has_more: bool,
    pub can_comment: bool,
    pub selected: usize,
}

impl Level {
    pub fn new(title: String, request: Request) -> Self {
        Self { title, request, items: Vec::new(), has_more: false, can_comment: false, selected: 0 }
    }

    /// O título como a lista o diz: com a ordem, se não for a principal.
    pub fn shown_title(&self) -> String {
        match &self.request {
            Request::Comments { newest: true, .. } => yt_comments::newest_title(&self.title),
            _ => self.title.clone(),
        }
    }

    /// A primeira linha escreve um comentário novo; só a lista de comentários tem uma.
    pub fn has_write_row(&self) -> bool {
        self.can_comment && matches!(self.request, Request::Comments { .. })
    }

    pub fn offset(&self) -> usize {
        usize::from(self.has_write_row())
    }

    /// Quantas linhas a lista tem (a linha de "nenhum item" também conta).
    pub fn row_count(&self) -> usize {
        (self.items.len() + self.offset()).max(1)
    }

    /// O que a lista mostra. Vazia, ela diz isso numa linha, para o leitor de tela não falar "desconhecido".
    pub fn rows(&self) -> Vec<String> {
        let mut rows: Vec<String> = Vec::with_capacity(self.items.len() + 1);
        if self.has_write_row() {
            rows.push(tr("Escrever um comentário..."));
        }
        rows.extend(self.items.iter().map(Item::label));
        if rows.is_empty() {
            rows.push(tr!("{title}: nenhum item.", title = self.shown_title()));
        }
        rows
    }

    /// O item de uma linha, com o lugar dele em `items`. A linha de escrever não é um item.
    pub fn item_at(&self, row: usize) -> Option<(usize, &Item)> {
        let index = row.checked_sub(self.offset())?;
        self.items.get(index).map(|item| (index, item))
    }

    pub fn is_write_row(&self, row: usize) -> bool {
        self.has_write_row() && row == 0
    }

    /// A última linha que é de verdade um item.
    pub fn last_row(&self) -> Option<usize> {
        (!self.items.is_empty()).then(|| self.offset() + self.items.len() - 1)
    }

    /// "Título: 25 itens." e, se há mais, como pedir.
    pub fn summary(&self, with_hint: bool) -> String {
        let (title, count) = (self.shown_title(), self.items.len());
        if count == 0 {
            return tr!("{title}: nenhum item.", title = title);
        }
        let text = trn("{title}: {count} item.", "{title}: {count} itens.", count as i64);
        let mut text = fill(&text, &[("title", &title), ("count", &count.to_string())]);
        if with_hint && self.has_more {
            text.push(' ');
            text.push_str(&tr("Desça até o fim da lista para carregar mais."));
        }
        text
    }

    /// Junta uma página à lista, sem repetir o que já está. Devolve quantos itens são novos.
    pub fn extend(&mut self, page: Page, first: bool) -> usize {
        let known: HashSet<String> = self.items.iter().map(|item| item.id().to_owned()).collect();
        let before = self.items.len();
        self.items.extend(page.items.into_iter().filter(|item| !known.contains(item.id())));
        let new = self.items.len() - before;
        // Uma página sem nada de novo encerra a lista.
        self.has_more = page.has_more && new > 0;
        if first {
            self.can_comment = page.can_comment;
        }
        new
    }
}

/// Quantos itens vêm de uma vez, das preferências.
fn page_size(app: &App) -> usize {
    usize::try_from(app.state.borrow().settings.int("youtube_music_library_page_size")).unwrap_or(25).clamp(5, 200)
}

/// A janela aberta.
pub(super) struct Window {
    pub app: Rc<App>,
    pub dialog: Dialog,
    label: StaticText,
    pub list: ListBox,
    pub levels: RefCell<Vec<Level>>,
    /// Só a resposta do último pedido de lista vale.
    ticket: Cell<u64>,
    loading: Cell<bool>,
    pub closed: Cell<bool>,
}

/// Ctrl+Shift+M: os comentários da mídia que toca.
pub fn show_current_comments(app: &Rc<App>) {
    match super::current_media(app) {
        Some(media) => open_comments(app, &media.url, &media.title),
        None => app.announce(tr("A mídia atual não é do YouTube: não há comentários para mostrar."), Notice::Errors),
    }
}

/// Os comentários do vídeo em `url`.
pub fn open_comments(app: &Rc<App>, url: &str, title: &str) {
    open_comments_linked(app, url, title, "");
}

/// Os comentários de um vídeo, com a conversa de `linked` na frente (a de uma notificação).
pub fn open_comments_linked(app: &Rc<App>, url: &str, title: &str, linked: &str) {
    let view = yt_comments::view_title(title);
    let request = Request::Comments { source: Source::Video(url.to_owned()), newest: false, linked: linked.to_owned() };
    open(app, view.clone(), view, request);
}

/// Os posts do canal `channel_id`.
pub fn open_posts(app: &Rc<App>, channel_id: &str, channel: &str) {
    let view = yt_posts::view_title(channel);
    open(app, view.clone(), view, Request::Posts { channel_id: channel_id.to_owned() });
}

/// Lê a primeira página e, se ela vem, abre a janela. Se falha, a pessoa fica onde estava.
fn open(app: &Rc<App>, window_title: String, level_title: String, request: Request) {
    let number = new_request();
    app.announce(tr!("Abrindo {title}.", title = level_title), Notice::Navigation);
    let (size, access, asked) = (page_size(app), access(app), request.clone());
    app.in_background(
        "yt-list",
        move || load(&asked, 0, size, &access),
        move |app, found| {
            if !is_latest(number) {
                return;
            }
            match found {
                Ok(page) => {
                    let mut level = Level::new(level_title, request);
                    level.extend(page, true);
                    Window::run(app, &window_title, level);
                }
                Err(detail) => fail(app, &app.ui.frame, &request.error_message(), &detail),
            }
        },
    );
}

impl Window {
    /// Monta a janela, mostra a primeira lista e só volta quando ela fecha.
    fn run(app: &Rc<App>, title: &str, first: Level) {
        let dialog = new_dialog(&app.ui.frame, title, 720, 540);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        // O rótulo vem logo antes da lista: é dele que o leitor de tela tira o nome.
        let label = StaticText::builder(&dialog).with_label(&first.summary(true)).build();
        let list = ListBox::builder(&dialog).with_choices(first.rows()).build();
        sizer.add(&label, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
        sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
        let actions_button = Button::builder(&dialog).with_label(&tr("&Ações...")).build();
        let back_button = Button::builder(&dialog).with_label(&tr("&Voltar")).build();
        let close_button = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Fechar")).build();
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        row.add_stretch_spacer(1);
        for button in [&actions_button, &back_button, &close_button] {
            row.add(button, 0, SizerFlag::Left, 8);
        }
        sizer.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::All, MARGIN / 2);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);

        let win = Rc::new(Self {
            app: app.clone(),
            dialog,
            label,
            list,
            levels: RefCell::new(vec![first]),
            ticket: Cell::new(0),
            loading: Cell::new(false),
            closed: Cell::new(false),
        });
        win.select_row(0);
        {
            let win = win.clone();
            actions_button.on_click(move |_| actions::show_menu(&win));
        }
        {
            let win = win.clone();
            back_button.on_click(move |_| win.go_back());
        }
        close_button.on_click(move |_| dialog.end_modal(ID_CANCEL));
        {
            let win = win.clone();
            list.on_item_double_clicked(move |_| win.activate());
        }
        {
            let win = win.clone();
            dialog.on_char_hook(move |event| {
                if !win.on_key(&event) {
                    event.skip(true);
                }
            });
        }
        list.set_focus();
        dialog.centre();
        dialog.show_modal();
        // Uma resposta que chegue agora não tem mais para onde ir.
        win.closed.set(true);
        win.ticket.set(win.ticket.get() + 1);
        dialog.destroy();
    }

    pub fn selected_row(&self) -> Option<usize> {
        self.list.get_selection().and_then(|row| usize::try_from(row).ok())
    }

    fn select_row(&self, row: usize) {
        let count = usize::try_from(self.list.get_count()).unwrap_or_default();
        if count > 0 {
            self.list.set_selection(u32::try_from(row.min(count - 1)).unwrap_or_default(), true);
        }
    }

    /// O item em foco, com o lugar dele na lista do topo.
    pub fn focused(&self) -> Option<(usize, Item)> {
        let row = self.selected_row()?;
        let levels = self.levels.borrow();
        levels.last()?.item_at(row).map(|(index, item)| (index, item.clone()))
    }

    /// Lembra a linha em foco, para voltar a ela.
    fn keep_selection(&self) {
        if let (Some(row), Some(level)) = (self.selected_row(), self.levels.borrow_mut().last_mut()) {
            level.selected = row;
        }
    }

    /// Mostra a lista do topo da pilha, com o foco na linha lembrada.
    pub fn show_level(&self) {
        let (rows, selected, summary) = {
            let levels = self.levels.borrow();
            let Some(level) = levels.last() else { return };
            (level.rows(), level.selected, level.summary(true))
        };
        let shown: Vec<&str> = rows.iter().map(String::as_str).collect();
        self.list.set_items(&shown);
        self.select_row(selected);
        self.label.set_label(&summary);
    }

    /// Lê no fundo e entrega a `done`, na tela, se a janela e o pedido ainda valem.
    pub fn background<R: Send + 'static>(
        self: &Rc<Self>,
        work: impl FnOnce(&Access) -> R + Send + 'static,
        done: impl FnOnce(&Rc<Self>, R) + 'static,
    ) {
        let access = access(&self.app);
        let win = self.clone();
        self.app.in_background(
            "yt-list",
            move || work(&access),
            move |_, answer| {
                if !win.closed.get() {
                    done(&win, answer);
                }
            },
        );
    }

    /// Pede uma lista e entrega a página a `done`. Um pedido novo cancela o anterior.
    fn fetch(
        self: &Rc<Self>,
        message: String,
        work: impl FnOnce(&Access) -> Result<Page, String> + Send + 'static,
        done: impl FnOnce(&Rc<Self>, Page) + 'static,
    ) {
        let ticket = self.ticket.get() + 1;
        self.ticket.set(ticket);
        self.loading.set(true);
        // Se a leitura quebrar, a lista não pode ficar "carregando" para sempre.
        let release = Release::new({
            let win = self.clone();
            move || {
                if win.ticket.get() == ticket {
                    win.loading.set(false);
                }
            }
        });
        self.background(work, move |win, found| {
            if win.ticket.get() != ticket {
                return;
            }
            release.now();
            match found {
                Ok(page) => done(win, page),
                Err(detail) => fail(&win.app, &win.dialog, &message, &detail),
            }
        });
    }

    /// Teclas da lista. `true` se a tecla foi tratada aqui.
    fn on_key(self: &Rc<Self>, event: &WindowEventData) -> bool {
        let Some(key) = Key::from_event(event) else { return false };
        if !self.list.has_focus() {
            return false;
        }
        let Some(shortcut) = key.shortcut() else { return false };
        let depth = self.levels.borrow().len();
        match shortcut.as_str() {
            "Enter" => self.activate(),
            "Right" => return self.open_children(),
            "Back" | "Alt+Left" => self.go_back(),
            "Left" if depth > 1 => self.go_back(),
            "Down" | "PageDown" => {
                if self.load_more() {
                    return true;
                }
                if shortcut == "Down" {
                    self.play_edge_sound(true, keys::is_held(event));
                }
                return false;
            }
            "Up" => {
                self.play_edge_sound(false, keys::is_held(event));
                return false;
            }
            "Shift+F10" | "Menu" => actions::show_menu(self),
            "F5" => self.reload(),
            _ => return false,
        }
        true
    }

    /// O som de quando a lista não anda mais, uma vez só se a tecla fica apertada.
    fn play_edge_sound(&self, down: bool, held: bool) {
        let at_edge = {
            let levels = self.levels.borrow();
            let count = levels.last().map_or(0, Level::row_count);
            let edge = if down { count.saturating_sub(1) } else { 0 };
            count <= 1 || self.selected_row() == Some(edge)
        };
        if at_edge && !held {
            self.app.play_sound(Sound::ListEdge);
        }
    }

    /// Enter: escreve, se a linha é a de escrever; senão, lê o item inteiro.
    pub fn activate(self: &Rc<Self>) {
        let Some(row) = self.selected_row() else { return };
        if self.levels.borrow().last().is_some_and(|level| level.is_write_row(row)) {
            return actions::write(self);
        }
        if let Some((_, item)) = self.focused() {
            actions::read(self, &item);
        }
    }

    /// Seta para a direita: as respostas de um comentário ou os comentários de um post.
    pub fn open_children(self: &Rc<Self>) -> bool {
        match self.focused() {
            Some((_, Item::Comment(comment))) if comment.has_replies => {
                let title = yt_comments::replies_title(&comment);
                self.push(title, Request::Replies(comment));
                true
            }
            Some((_, Item::Post(post))) => self.open_post_comments(&post),
            _ => false,
        }
    }

    /// Os comentários de um post, por cima da lista.
    pub fn open_post_comments(self: &Rc<Self>, post: &Post) -> bool {
        let source = Source::Post { post_id: post.id.clone(), channel_id: post.channel_id.clone() };
        self.push(yt_posts::comments_title(post), Request::Comments { source, newest: false, linked: String::new() });
        true
    }

    /// Abre uma lista nova por cima da atual. Se ela não vem, a atual fica como está.
    fn push(self: &Rc<Self>, title: String, request: Request) {
        if self.loading.get() {
            return;
        }
        self.keep_selection();
        self.app.announce(tr!("Abrindo {title}.", title = title), Notice::Navigation);
        let (size, asked) = (page_size(&self.app), request.clone());
        self.fetch(
            request.error_message(),
            move |access| load(&asked, 0, size, access),
            move |win, page| {
                let mut level = Level::new(title, request);
                level.extend(page, true);
                let summary = level.summary(false);
                win.levels.borrow_mut().push(level);
                win.app.play_sound(Sound::Open);
                win.show_level();
                win.app.announce(summary, Notice::Navigation);
            },
        );
    }

    /// Backspace: volta à lista anterior.
    pub fn go_back(&self) {
        if self.levels.borrow().len() < 2 {
            self.app.announce(tr("Não há lista anterior para voltar."), Notice::Errors);
            return;
        }
        // O pedido em curso era da lista que saiu.
        self.ticket.set(self.ticket.get() + 1);
        self.loading.set(false);
        self.levels.borrow_mut().pop();
        self.app.play_sound(Sound::Back);
        self.show_level();
        let summary = self.levels.borrow().last().map(|level| level.summary(false)).unwrap_or_default();
        self.app.announce(summary, Notice::Navigation);
    }

    /// Descer na última linha traz a página seguinte. `true` se a tecla foi usada para isso.
    fn load_more(self: &Rc<Self>) -> bool {
        let (request, start) = {
            let levels = self.levels.borrow();
            let Some(level) = levels.last() else { return false };
            if !level.has_more || self.loading.get() || self.selected_row() != level.last_row() {
                return false;
            }
            (level.request.clone(), level.items.len())
        };
        self.app.play_sound(Sound::Loading);
        self.app.announce(tr("Carregando mais itens."), Notice::Progress);
        let size = page_size(&self.app);
        let message = request.error_message();
        self.fetch(message, move |access| load(&request, start, size, access), |win, page| win.append(page));
        true
    }

    /// Põe no fim da lista a página que chegou, com o foco no primeiro item novo.
    fn append(&self, page: Page) {
        let (first_new, labels, total) = {
            let mut levels = self.levels.borrow_mut();
            let Some(level) = levels.last_mut() else { return };
            let before = level.items.len();
            let first_new = level.offset() + before;
            level.extend(page, false);
            let labels: Vec<String> = level.items[before..].iter().map(Item::label).collect();
            (first_new, labels, level.items.len())
        };
        let new = labels.len();
        if new > 0 {
            let shown: Vec<&str> = labels.iter().map(String::as_str).collect();
            self.list.append_items(&shown);
            self.select_row(first_new);
        }
        if let Some(level) = self.levels.borrow().last() {
            self.label.set_label(&level.summary(true));
        }
        self.app.announce(more_text(new, total), Notice::Navigation);
    }

    /// "Carregar a lista inteira": páginas de 100 até a lista acabar ou chegar a mil.
    pub fn load_all(self: &Rc<Self>) {
        let (request, start) = {
            let levels = self.levels.borrow();
            let Some(level) = levels.last() else { return };
            if !level.has_more {
                drop(levels);
                self.app.announce(tr("Esta lista já está inteira."), Notice::Errors);
                return;
            }
            (level.request.clone(), level.items.len())
        };
        if self.loading.get() {
            return;
        }
        self.app.play_sound(Sound::Loading);
        self.app.announce(tr("Carregando a lista inteira."), Notice::Progress);
        let message = request.error_message();
        let work = move |access: &Access| {
            let limit = WHOLE_LIMIT.saturating_sub(start).max(WHOLE_PAGE);
            gather(start, limit, |from, count| load(&request, from, count, access))
        };
        self.fetch(message, work, |win, page| win.append(page));
    }

    /// F5: lê de novo a lista do topo, com o foco onde estava.
    pub fn reload(self: &Rc<Self>) {
        let (request, size) = {
            let levels = self.levels.borrow();
            let Some(level) = levels.last() else { return };
            (level.request.clone(), page_size(&self.app).max(level.items.len().min(WHOLE_PAGE)))
        };
        if self.loading.get() {
            return;
        }
        self.keep_selection();
        self.replace_top(request, size);
    }

    /// Troca a lista do topo por uma lida do zero com `request`.
    fn replace_top(self: &Rc<Self>, request: Request, size: usize) {
        let message = request.error_message();
        let asked = request.clone();
        self.fetch(
            message,
            move |access| load(&asked, 0, size, access),
            move |win, page| {
                let summary = {
                    let mut levels = win.levels.borrow_mut();
                    let Some(level) = levels.last_mut() else { return };
                    level.request = request;
                    level.items.clear();
                    level.extend(page, true);
                    level.summary(false)
                };
                win.show_level();
                win.app.announce(summary, Notice::Navigation);
            },
        );
    }

    /// Alterna entre os comentários principais e os mais recentes.
    pub fn toggle_order(self: &Rc<Self>) {
        let request = {
            let levels = self.levels.borrow();
            let Some(Level { request: Request::Comments { source, newest, linked }, .. }) = levels.last() else {
                return;
            };
            Request::Comments { source: source.clone(), newest: !newest, linked: linked.clone() }
        };
        if self.loading.get() {
            return;
        }
        if let Some(level) = self.levels.borrow_mut().last_mut() {
            level.selected = 0;
        }
        self.replace_top(request, page_size(&self.app));
    }

    /// Troca o comentário que o YouTube devolveu mudado em todas as listas e na linha à vista.
    pub fn update_comment(&self, updated: &Comment) {
        let mut row = None;
        {
            let mut levels = self.levels.borrow_mut();
            let last = levels.len().saturating_sub(1);
            for (depth, level) in levels.iter_mut().enumerate() {
                let offset = level.offset();
                for (index, item) in level.items.iter_mut().enumerate() {
                    if matches!(item, Item::Comment(comment) if comment.id == updated.id) {
                        *item = Item::Comment(updated.clone());
                        if depth == last {
                            row = Some((offset + index, item.label()));
                        }
                    }
                }
            }
        }
        if let Some((row, label)) = row {
            self.list.set_string(u32::try_from(row).unwrap_or_default(), &label);
        }
    }

    /// Tira um comentário apagado de todas as listas; o foco fica perto de onde ele estava.
    pub fn remove_comment(&self, id: &str) {
        let row = self.selected_row();
        for level in self.levels.borrow_mut().iter_mut() {
            level.items.retain(|item| item.id() != id);
        }
        if let (Some(row), Some(level)) = (row, self.levels.borrow_mut().last_mut()) {
            level.selected = row;
        }
        self.show_level();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comment(id: &str) -> Comment {
        Comment::from_entry(&json!({ "id": id, "author": "@ana", "text": format!("texto {id}") }), "").unwrap()
    }

    fn page(ids: &[&str], has_more: bool) -> Page {
        Page { items: ids.iter().map(|id| Item::Comment(comment(id))).collect(), has_more, can_comment: true }
    }

    fn level() -> Level {
        let source = Source::Video("https://www.youtube.com/watch?v=abc".into());
        Level::new("Comentários de X".into(), Request::Comments { source, newest: false, linked: String::new() })
    }

    #[test]
    fn the_first_row_writes_a_comment() {
        let mut level = level();
        level.extend(page(&["a", "b"], true), true);
        assert!(level.has_write_row());
        let rows = level.rows();
        assert_eq!(rows.len(), 3);
        assert_eq!(level.row_count(), 3);
        assert_eq!(rows[0], "Escrever um comentário...");
        assert!(level.is_write_row(0));
        assert!(level.item_at(0).is_none());
        assert_eq!(level.item_at(2).map(|(index, _)| index), Some(1));
        assert_eq!(level.last_row(), Some(2));
    }

    #[test]
    fn replies_and_posts_have_no_write_row() {
        let mut replies = Level::new("Respostas".into(), Request::Replies(comment("p")));
        replies.extend(page(&["a"], false), true);
        assert!(!replies.has_write_row());
        assert_eq!(replies.item_at(0).map(|(index, _)| index), Some(0));
        let mut posts = Level::new("Posts".into(), Request::Posts { channel_id: "UC1".into() });
        posts.extend(Page { can_comment: true, ..Page::default() }, true);
        assert!(!posts.has_write_row());
    }

    #[test]
    fn an_empty_list_says_so() {
        let mut level = level();
        level.extend(Page::default(), true);
        assert_eq!(level.rows(), ["Comentários de X: nenhum item."]);
        assert!(level.item_at(0).is_none());
        assert_eq!(level.last_row(), None);
        assert_eq!(level.row_count(), 1);
        assert_eq!(level.summary(true), "Comentários de X: nenhum item.");
    }

    #[test]
    fn more_pages_do_not_repeat_items() {
        let mut level = level();
        assert_eq!(level.extend(page(&["a", "b"], true), true), 2);
        assert_eq!(level.extend(page(&["b", "c"], true), false), 1);
        assert_eq!(level.items.len(), 3);
        assert!(level.has_more);
        // Uma página sem nada de novo encerra a lista.
        assert_eq!(level.extend(page(&["a", "c"], true), false), 0);
        assert!(!level.has_more);
    }

    #[test]
    fn the_summary_counts_items_and_hints_at_more() {
        let mut level = level();
        level.extend(page(&["a"], true), true);
        assert_eq!(level.summary(false), "Comentários de X: 1 item.");
        assert_eq!(level.summary(true), "Comentários de X: 1 item. Desça até o fim da lista para carregar mais.");
        level.extend(page(&["b"], false), false);
        assert_eq!(level.summary(true), "Comentários de X: 2 itens.");
    }

    #[test]
    fn the_newest_order_shows_in_the_title() {
        let mut level = level();
        assert_eq!(level.shown_title(), "Comentários de X");
        if let Request::Comments { newest, .. } = &mut level.request {
            *newest = true;
        }
        assert_eq!(level.shown_title(), "Comentários de X, mais recentes primeiro");
    }

    #[test]
    fn the_whole_list_stops_at_the_limit_or_at_the_end() {
        let mut calls = Vec::new();
        let whole = gather(0, 250, |start, count| {
            calls.push((start, count));
            let ids: Vec<String> = (start..start + count).map(|n| n.to_string()).collect();
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            Ok(page(&ids, true))
        })
        .unwrap();
        assert_eq!(calls, [(0, 100), (100, 100), (200, 50)]);
        assert_eq!(whole.items.len(), 250);

        let whole = gather(0, 1000, |start, _| if start == 0 { Ok(page(&["a", "b"], false)) } else { Err("x".into()) });
        assert_eq!(whole.unwrap().items.len(), 2);
    }

    #[test]
    fn a_failure_after_some_pages_keeps_what_came() {
        let mut first = true;
        let whole =
            gather(
                0,
                1000,
                |_, _| {
                    if std::mem::take(&mut first) { Ok(page(&["a"], true)) } else { Err("sem rede".into()) }
                },
            )
            .unwrap();
        assert_eq!(whole.items.len(), 1);
        assert!(whole.has_more);
        assert_eq!(gather(0, 100, |_, _| Err::<Page, _>("sem rede".into())).unwrap_err(), "sem rede");
    }
}
