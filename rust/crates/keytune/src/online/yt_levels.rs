//! Comentários, respostas, posts e capítulos como listas da própria aba KeyTube.
//!
//! Como na versão em Python, abrir os comentários de um vídeo, as respostas de um comentário, os posts de
//! um canal ou os capítulos de um vídeo põe uma lista nova por cima da aba: Seta para a direita entra,
//! Backspace volta, F5 lê de novo, e as ações de cada linha ficam no menu Ações. As caixas de ler e de
//! escrever continuam sendo janelas, porque o texto é longo.

mod actions;

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::yt_chapters::{self, Chapter};
use keytune_net::yt_comments::{self, Comment, Order, Source};
use keytune_net::yt_posts::{self, Post};
use keytune_net::yt_request::{Access, clock};
use keytune_net::{PAGE_SIZE, Page};
use wxdragon::prelude::WxWidget;

use super::{Folder as Browse, Item, Kind, Level, Local, Screen, yt_live_tab};
use crate::app::{App, Notice};

type Command = Box<dyn Fn(&Rc<App>, &Rc<Screen>)>;

/// O que cada lista destas mostra quando aberta.
#[derive(Debug, Clone, PartialEq)]
pub enum Folder {
    /// Os comentários de um vídeo ou de um post. `title` é o título da lista na ordem principal; `linked`
    /// é a conversa de uma notificação, que vem na frente.
    Comments { source: Source, title: String, newest: bool, linked: String },
    /// As respostas a um comentário.
    Replies(Comment),
    /// Os posts de um canal.
    Posts { channel_id: String, channel: String },
    /// Os capítulos de um vídeo.
    Chapters { url: String, title: String },
}

impl Folder {
    /// O título da lista, como ela o diz: com a ordem, se não for a principal.
    pub fn level_title(&self) -> String {
        match self {
            Self::Comments { title, newest: true, .. } => yt_comments::newest_title(title),
            Self::Comments { title, .. } => title.clone(),
            Self::Replies(comment) => yt_comments::replies_title(comment),
            Self::Posts { channel, .. } => yt_posts::view_title(channel),
            Self::Chapters { title, .. } => chapters_title(title),
        }
    }

    /// O que se diz quando a lista não abre.
    pub fn error_message(&self) -> String {
        match self {
            Self::Comments { .. } | Self::Replies(_) => tr("Não foi possível carregar os comentários agora."),
            Self::Posts { .. } => tr("Não foi possível carregar esta lista agora."),
            Self::Chapters { .. } => tr("Não foi possível carregar os capítulos agora."),
        }
    }
}

fn chapters_title(title: &str) -> String {
    match title.trim() {
        "" => tr("Capítulos"),
        title => tr!("Capítulos de {title}", title = title),
    }
}

/// Uma linha destas listas.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Comment(Comment),
    Post(Post),
    /// A primeira linha da lista de comentários, quando a conta pode comentar: escreve um novo.
    WriteComment,
    /// Um capítulo: tocar o vídeo começa nele.
    Chapter {
        url: String,
        video_id: String,
        chapter: Chapter,
    },
}

impl Entry {
    pub fn id(&self) -> String {
        match self {
            Self::Comment(comment) => format!("comment:{}", comment.id),
            Self::Post(post) => format!("post:{}", post.id),
            Self::WriteComment => "action:write_comment".to_owned(),
            Self::Chapter { video_id, chapter, .. } => format!("chapter:{video_id}:{}", chapter.start_seconds),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Comment(comment) => comment.label(),
            Self::Post(post) => post.label(),
            Self::WriteComment => tr("Escrever um comentário..."),
            Self::Chapter { chapter, .. } => format!("{} — {}", chapter.title, clock(chapter.start_seconds)),
        }
    }

    /// O que toca ao dar Enter: só o capítulo, que é o vídeo.
    pub fn media(&self) -> Option<(String, String)> {
        match self {
            Self::Chapter { url, chapter, .. } => Some((url.clone(), chapter.title.clone())),
            _ => None,
        }
    }

    /// Uma linha que faz algo em vez de mostrar um item: não entra na contagem da lista.
    pub fn is_action(&self) -> bool {
        matches!(self, Self::WriteComment)
    }

    /// Guarda o que tocar este item pede ao player: o vídeo começa no capítulo escolhido.
    pub fn remember(&self) {
        if let Self::Chapter { video_id, chapter, .. } = self {
            crate::yt_resume::remember_chapter(video_id, chapter.start_seconds);
        }
    }
}

/// Como falar com o YouTube, com o que a biblioteca já leu para esta lista.
fn access_of(local: &Local) -> Access {
    Access { youtubejs: local.youtubejs, locale: local.request_locale.clone(), account: local.account.clone() }
}

fn comment_items(page: yt_comments::CommentPage, start: usize) -> Page<Item> {
    let mut items = Vec::with_capacity(page.comments.len() + 1);
    // A linha de escrever só abre a lista: quem desceu até as páginas seguintes já passou por ela.
    if start == 0 && page.can_comment {
        items.push(Item::Levels(Entry::WriteComment));
    }
    items.extend(page.comments.into_iter().map(|comment| Item::Levels(Entry::Comment(comment))));
    Page { items, has_more: page.has_more, next: None }
}

/// Lê a página de `folder` que começa em `start`, com `count` itens. Roda fora da tela.
fn load_page(folder: &Folder, start: usize, count: usize, access: &Access) -> Result<Page<Item>, String> {
    match folder {
        Folder::Comments { source, newest, linked, .. } => {
            let order = Order { newest: *newest, linked };
            yt_comments::page(source, start, count, order, access).map(|page| comment_items(page, start))
        }
        Folder::Replies(comment) => {
            yt_comments::replies(comment, start, count, access).map(|page| comment_items(page, start))
        }
        Folder::Posts { channel_id, .. } => {
            let page = yt_posts::channel_posts(channel_id, start, count, access)?;
            let items = page.posts.into_iter().map(|post| Item::Levels(Entry::Post(post))).collect();
            Ok(Page { items, has_more: page.has_more, next: None })
        }
        Folder::Chapters { url, .. } => {
            let chapters = yt_chapters::fetch(url, access)?;
            if chapters.is_empty() {
                return Err(tr("Este vídeo não tem capítulos."));
            }
            let video_id = keytune_core::bookmarks::youtube_video_id(url).unwrap_or_default().to_owned();
            let entry =
                |chapter| Item::Levels(Entry::Chapter { url: url.clone(), video_id: video_id.clone(), chapter });
            Ok(Page::whole(chapters.into_iter().map(entry).collect()))
        }
    }
}

/// A página de `folder` que começa em `start`.
pub(super) fn load(folder: &Folder, start: usize, local: &Local) -> Result<Page<Item>, String> {
    load_page(folder, start, PAGE_SIZE, &access_of(local))
}

// ---- Abrir ------------------------------------------------------------------

/// Abre `folder` por cima da lista da aba KeyTube que está à vista.
fn open(app: &Rc<App>, screen: &Rc<Screen>, folder: Folder) {
    if screen.loading.get() {
        return;
    }
    let title = folder.level_title();
    app.announce(tr!("Abrindo {title}.", title = title), Notice::Navigation);
    app.open_level(screen, Browse::Levels(folder), title, false);
}

/// Abre a aba do KeyTube, ou volta para ela, com `folder` por cima do que ela já mostrava e o foco na lista.
fn open_in_tab(app: &Rc<App>, folder: Folder) {
    if !app.open_youtube_tab() {
        return;
    }
    let Some(screen) = yt_live_tab::youtube_screen(app) else { return };
    screen.list.set_focus();
    open(app, &screen, folder);
}

/// "Ver comentários" de um vídeo: os comentários dele, na aba KeyTube.
pub(crate) fn open_comments(app: &Rc<App>, url: &str, title: &str) {
    open_comments_linked(app, url, title, "");
}

/// Os comentários de um vídeo, com a conversa de `linked` na frente (a de uma notificação).
pub(crate) fn open_comments_linked(app: &Rc<App>, url: &str, title: &str, linked: &str) {
    let source = Source::Video(url.trim().to_owned());
    let title = yt_comments::view_title(title);
    open_in_tab(app, Folder::Comments { source, title, newest: false, linked: linked.to_owned() });
}

/// "Ver capítulos" de um vídeo: os capítulos dele, na aba KeyTube.
pub(crate) fn open_chapters(app: &Rc<App>, url: &str, title: &str) {
    open_in_tab(app, Folder::Chapters { url: url.trim().to_owned(), title: title.to_owned() });
}

/// Os posts do canal `channel_id`, na aba KeyTube (o botão "Posts" de "Sobre o canal").
pub(crate) fn open_posts(app: &Rc<App>, channel_id: &str, channel: &str) {
    open_in_tab(app, Folder::Posts { channel_id: channel_id.to_owned(), channel: channel.to_owned() });
}

/// A seta para a direita num comentário ou num post: as respostas ou os comentários. `true` se tratou.
pub(super) fn open_children(app: &Rc<App>, screen: &Rc<Screen>, items: &[Item]) -> bool {
    match items {
        [Item::Levels(Entry::Comment(comment))] if comment.has_replies => {
            open(app, screen, Folder::Replies(comment.clone()));
            true
        }
        [Item::Levels(Entry::Post(post))] => {
            actions::open_post_comments(app, screen, post);
            true
        }
        _ => false,
    }
}

/// Enter, Espaço e Shift+Enter numa linha destas listas. `true` se tratou; o capítulo toca pela regra de sempre.
pub(super) fn activate(app: &Rc<App>, screen: &Rc<Screen>, items: &[Item], play: bool) -> bool {
    let [Item::Levels(entry)] = items else { return false };
    match entry {
        Entry::Comment(comment) => {
            if play {
                actions::read_comment(app, comment);
            }
            true
        }
        Entry::Post(post) => {
            if play {
                actions::read_post(app, screen, post);
            }
            true
        }
        Entry::WriteComment => {
            if play {
                actions::write(app, screen);
            }
            true
        }
        Entry::Chapter { .. } => false,
    }
}

// ---- O menu Ações -----------------------------------------------------------

/// A lista de comentários que está no topo da aba, se é uma.
fn top_comments(screen: &Screen) -> Option<(Source, bool, bool)> {
    let levels = screen.levels.borrow();
    let level = levels.last()?;
    match level.folder.as_ref()? {
        Browse::Levels(Folder::Comments { source, linked, .. }) => {
            Some((source.clone(), linked.is_empty(), level.items.contains(&Item::Levels(Entry::WriteComment))))
        }
        _ => None,
    }
}

/// As ações destas linhas no menu Ações, e as da lista de comentários inteira.
pub(super) fn menu(app: &Rc<App>, items: &[Item], screen: &Rc<Screen>, commands: &mut Vec<(String, bool, Command)>) {
    if screen.kind != Kind::Youtube {
        return;
    }
    let single = if let [item] = items { Some(item) } else { None };
    if let Some(Item::Levels(entry)) = single {
        actions::entry_commands(entry, commands);
    }
    if let Some((_, own_order, has_write_row)) = top_comments(screen) {
        if has_write_row && single != Some(&Item::Levels(Entry::WriteComment)) {
            let label = Entry::WriteComment.label();
            commands.push((label, true, Box::new(|app, screen| actions::write(app, screen))));
        }
        // Só o YouTube.js muda a ordem, e a conversa de uma notificação já vem na ordem dela.
        if yt_live_tab::youtubejs_enabled(app) && own_order {
            let newest = matches!(
                screen.levels.borrow().last().and_then(|level| level.folder.as_ref()),
                Some(Browse::Levels(Folder::Comments { newest: true, .. }))
            );
            let text = if newest { "Ordenar pelos principais" } else { "Ordenar pelos mais recentes" };
            commands.push((tr(text), true, Box::new(|app, screen| actions::toggle_order(app, screen))));
        }
    }
    whole_list_entry(screen, commands);
}

/// "Carregar a lista inteira", para as listas destas que têm mais páginas.
fn whole_list_entry(screen: &Screen, commands: &mut Vec<(String, bool, Command)>) {
    let levels = screen.levels.borrow();
    let Some(level) = levels.last() else { return };
    if matches!(level.folder, Some(Browse::Levels(_))) && level.has_more {
        commands.push((tr("Carregar a lista inteira"), true, Box::new(|app, screen| actions::load_whole(app, screen))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const URL: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

    fn comment(id: &str, extra: serde_json::Value) -> Comment {
        let mut entry = json!({ "id": id, "author": "@ana", "text": "oi" });
        entry.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        Comment::from_entry(&entry, URL).unwrap()
    }

    fn page(count: usize, can_comment: bool) -> yt_comments::CommentPage {
        let comments = (0..count).map(|index| comment(&format!("c{index}"), json!({}))).collect();
        yt_comments::CommentPage { comments, has_more: true, can_comment }
    }

    #[test]
    fn the_write_row_comes_first_and_only_on_the_first_page() {
        let first = comment_items(page(2, true), 0);
        assert_eq!(first.items.len(), 3);
        assert_eq!(first.items[0], Item::Levels(Entry::WriteComment));
        assert!(first.has_more);
        let later = comment_items(page(2, true), 50);
        assert_eq!(later.items.len(), 2);
        // Sem a conta, ou sem permissão, não há o que escrever.
        assert!(!comment_items(page(2, false), 0).items.contains(&Item::Levels(Entry::WriteComment)));
    }

    #[test]
    fn the_titles_follow_the_order_and_the_kind_of_list() {
        let source = Source::Video(URL.into());
        let title = yt_comments::view_title("Clipe");
        let main =
            Folder::Comments { source: source.clone(), title: title.clone(), newest: false, linked: String::new() };
        assert_eq!(main.level_title(), "Comentários de Clipe");
        let newest = Folder::Comments { source, title, newest: true, linked: String::new() };
        assert_eq!(newest.level_title(), "Comentários de Clipe, mais recentes primeiro");
        let author = Comment { author: "Ana".into(), ..Comment::default() };
        assert_eq!(Folder::Replies(author).level_title(), "Respostas a Ana");
        assert_eq!(Folder::Posts { channel_id: "UC".into(), channel: "Mundo".into() }.level_title(), "Posts de Mundo");
        assert_eq!(Folder::Chapters { url: URL.into(), title: "Aula 1".into() }.level_title(), "Capítulos de Aula 1");
        assert_eq!(Folder::Chapters { url: URL.into(), title: " ".into() }.level_title(), "Capítulos");
    }

    #[test]
    fn each_kind_of_list_has_its_own_failure_message() {
        let replies = Folder::Replies(Comment::default());
        assert_eq!(replies.error_message(), "Não foi possível carregar os comentários agora.");
        let chapters = Folder::Chapters { url: URL.into(), title: String::new() };
        assert_eq!(chapters.error_message(), "Não foi possível carregar os capítulos agora.");
        let posts = Folder::Posts { channel_id: String::new(), channel: String::new() };
        assert_eq!(posts.error_message(), "Não foi possível carregar esta lista agora.");
    }

    #[test]
    fn only_the_chapter_plays_and_only_the_write_row_is_an_action() {
        let chapter = Chapter { title: "Abertura".into(), start_seconds: 65 };
        let entry = Entry::Chapter { url: URL.into(), video_id: "dQw4w9WgXcQ".into(), chapter };
        assert_eq!(entry.media(), Some((URL.to_owned(), "Abertura".to_owned())));
        assert_eq!(entry.label(), "Abertura — 1:05");
        assert!(!entry.is_action());
        assert!(Entry::WriteComment.is_action());
        assert!(Entry::WriteComment.media().is_none());
        assert!(Entry::Comment(comment("c1", json!({}))).media().is_none());
        assert!(!Entry::Comment(comment("c1", json!({}))).is_action());
    }

    #[test]
    fn the_summary_does_not_count_the_write_row() {
        let first = Item::Levels(Entry::Comment(comment("c1", json!({}))));
        let level = |items| Level { title: "Comentários de Clipe".into(), items, ..Level::default() };
        let with_row = level(vec![Item::Levels(Entry::WriteComment), first]);
        assert_eq!(crate::online::summary(&with_row, false), "Comentários de Clipe: 1 item.");
        let only_row = level(vec![Item::Levels(Entry::WriteComment)]);
        assert_eq!(crate::online::summary(&only_row, false), "Comentários de Clipe: nenhum item.");
    }

    #[test]
    fn rows_have_their_own_ids() {
        let post = Post { id: "p1".into(), ..Post::default() };
        let ids = [
            Entry::Comment(comment("c1", json!({}))).id(),
            Entry::Post(post).id(),
            Entry::WriteComment.id(),
            Entry::Chapter {
                url: URL.into(),
                video_id: "dQw4w9WgXcQ".into(),
                chapter: Chapter { title: "A".into(), start_seconds: 0 },
            }
            .id(),
        ];
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len());
    }
}
