//! O que se faz com um comentário ou um post: ler, escrever, responder, avaliar, editar,
//! apagar e votar. O menu "Ações..." mostra só o que vale para a linha em foco.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::yt_comments::{self, Comment, Rating, Source};
use keytune_net::yt_posts::{self, Post};
use wxdragon::prelude::*;

use super::window::{Item, Level, Request, Window};
use super::{fail, playing, reading, require_account};
use crate::app::Notice;
use crate::dialogs;
use crate::sounds::Sound;

/// Uma entrada do menu de ações.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    ReadComment,
    ReadPost,
    Replies,
    PostComments,
    Reply,
    Rate(Rating),
    Edit,
    Delete,
    Vote,
    Write,
    Order,
    LoadAll,
    Back,
    Reload,
}

/// As entradas do menu para a linha `item` da lista `level`: primeiro o que vale para ela,
/// depois o que vale para a lista inteira.
fn entries(level: &Level, item: Option<&Item>, depth: usize, can_reorder: bool) -> Vec<(String, Command)> {
    let mut entries: Vec<(String, Command)> = Vec::new();
    match item {
        Some(Item::Comment(comment)) => {
            entries.push((tr("Ler o comentário inteiro (Enter)"), Command::ReadComment));
            if comment.has_replies {
                entries.push((tr("Ver respostas (Seta para a direita)"), Command::Replies));
            }
            if comment.can_reply {
                entries.push((tr("Responder..."), Command::Reply));
            }
            entries.extend(
                yt_comments::rating_operations(comment).into_iter().map(|(rating, text)| (text, Command::Rate(rating))),
            );
            if comment.can_edit {
                entries.push((tr("Editar o meu comentário..."), Command::Edit));
            }
            if comment.can_delete {
                entries.push((tr("Apagar o meu comentário..."), Command::Delete));
            }
        }
        Some(Item::Post(post)) => {
            entries.push((tr("Ler o post inteiro (Enter)"), Command::ReadPost));
            entries.push((tr("Ver comentários (Seta para a direita)"), Command::PostComments));
            if post.is_votable() {
                entries.push((tr("Votar na enquete..."), Command::Vote));
            }
        }
        None => {}
    }
    if level.has_write_row() {
        entries.push((tr("Escrever um comentário..."), Command::Write));
    }
    if can_reorder && matches!(level.request, Request::Comments { .. }) {
        let newest = matches!(level.request, Request::Comments { newest: true, .. });
        let text = if newest { "Ordenar pelos principais" } else { "Ordenar pelos mais recentes" };
        entries.push((tr(text), Command::Order));
    }
    if level.has_more {
        entries.push((tr("Carregar a lista inteira"), Command::LoadAll));
    }
    if depth > 1 {
        entries.push((tr("Voltar à lista anterior (Backspace)"), Command::Back));
    }
    entries.push((tr("Atualizar a lista (F5)"), Command::Reload));
    entries
}

/// Shift+F10: o menu de ações da linha em foco.
pub(super) fn show_menu(win: &Rc<Window>) {
    const FIRST: i32 = 7300;
    let focused = win.focused().map(|(_, item)| item);
    // Só o YouTube.js muda a ordem, e a conversa de uma notificação já vem na ordem dela.
    let can_reorder = win.app.state.borrow().settings.bool("youtube_music_use_youtubejs");
    let entries = {
        let levels = win.levels.borrow();
        let Some(level) = levels.last() else { return };
        let linked = matches!(&level.request, Request::Comments { linked, .. } if !linked.is_empty());
        entries(level, focused.as_ref(), levels.len(), can_reorder && !linked)
    };
    let mut menu = Menu::builder().build();
    for (index, (text, _)) in entries.iter().enumerate() {
        menu.append(FIRST + index as i32, text, "", ItemKind::Normal);
    }
    let owner = win.clone();
    menu.on_selected(move |event| {
        let command = usize::try_from(event.get_id() - FIRST).ok().and_then(|index| entries.get(index));
        if let Some((_, command)) = command {
            run(&owner, *command);
        }
    });
    win.list.popup_menu(&mut menu, None);
}

fn run(win: &Rc<Window>, command: Command) {
    let focused = win.focused().map(|(_, item)| item);
    match (command, focused) {
        (Command::ReadComment | Command::ReadPost, Some(item)) => read(win, &item),
        (Command::Replies | Command::PostComments, _) => {
            win.open_children();
        }
        (Command::Reply, Some(Item::Comment(comment))) => reply(win, comment),
        (Command::Rate(rating), Some(Item::Comment(comment))) => rate(win, comment, rating),
        (Command::Edit, Some(Item::Comment(comment))) => edit(win, comment),
        (Command::Delete, Some(Item::Comment(comment))) => delete(win, comment),
        (Command::Vote, Some(Item::Post(post))) => vote(win, &post),
        (Command::Write, _) => write(win),
        (Command::Order, _) => win.toggle_order(),
        (Command::LoadAll, _) => win.load_all(),
        (Command::Back, _) => win.go_back(),
        (Command::Reload, _) => win.reload(),
        _ => {}
    }
}

/// O som de uma avaliação: curtir é um, o resto é o outro.
fn sound_for(rating: Rating) -> Sound {
    if rating == Rating::Like { Sound::Like } else { Sound::Unlike }
}

/// O texto que a pessoa escreveu, ou nada se desistiu ou deixou em branco.
fn ask(win: &Window, title: &str, label: &str, initial: &str) -> Option<String> {
    let text = reading::ask(&win.dialog, title, label, initial)?;
    if text.trim().is_empty() {
        win.app.announce(tr("Nada foi escrito: o comentário não foi enviado."), Notice::Errors);
        return None;
    }
    Some(text)
}

fn failed(win: &Window, message: &str, detail: &str) {
    fail(&win.app, &win.dialog, message, detail);
}

/// Enter: o comentário ou o post inteiro, numa caixa de leitura.
pub(super) fn read(win: &Rc<Window>, item: &Item) {
    match item {
        Item::Comment(comment) => {
            let title = tr!("Comentário de {author}", author = comment.author);
            reading::read(&win.dialog, &title, &tr("Comentário"), &comment.reading_text(), &[]);
        }
        Item::Post(post) => read_post(win, post),
    }
}

/// O que a caixa de um post leva a fazer depois de fechada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PostAction {
    Comments,
    PlayVideo,
    Vote,
}

fn post_actions(post: &Post) -> Vec<(String, PostAction)> {
    let mut actions = vec![(tr("Ver &comentários"), PostAction::Comments)];
    if !post.attachment_video_id.is_empty() {
        actions.push((tr("&Tocar o vídeo do post"), PostAction::PlayVideo));
    }
    if post.is_votable() {
        actions.push((tr("&Votar na enquete..."), PostAction::Vote));
    }
    actions
}

fn read_post(win: &Rc<Window>, post: &Post) {
    let actions = post_actions(post);
    let labels: Vec<String> = actions.iter().map(|(label, _)| label.clone()).collect();
    let title = yt_posts::reading_title(post);
    let chosen = reading::read(&win.dialog, &title, &tr("Post"), &post.reading_text(), &labels);
    // A caixa já fechou: só agora a ação segue.
    match chosen.and_then(|index| actions.get(index)) {
        Some((_, PostAction::Comments)) => {
            win.open_post_comments(post);
        }
        Some((_, PostAction::PlayVideo)) => play_video(win, post),
        Some((_, PostAction::Vote)) => vote(win, post),
        None => {}
    }
}

fn play_video(win: &Rc<Window>, post: &Post) {
    let Some(url) = post.video_url() else { return };
    let title = match post.attachment_text.trim() {
        "" => tr!("Vídeo do YouTube ({id})", id = post.attachment_video_id),
        text => text.to_owned(),
    };
    let announcement = tr!("Vídeo do YouTube aberto: {title}.", title = title);
    playing::open_video(&win.app, &url, &title, 0, announcement);
}

/// Escreve um comentário novo na lista que está à vista.
pub(super) fn write(win: &Rc<Window>) {
    let source: Option<Source> = match win.levels.borrow().last().map(|level| &level.request) {
        Some(Request::Comments { source, .. }) => Some(source.clone()),
        _ => None,
    };
    let Some(source) = source else { return };
    if !require_account(&win.app) {
        return;
    }
    let (title, label) = (tr("Escrever um comentário"), tr("Comentário, publicado com a sua conta do YouTube:"));
    let Some(text) = ask(win, &title, &label, "") else { return };
    win.background(
        move |access| yt_comments::write(&source, &text, access),
        |win, done| match done {
            Ok(()) => {
                win.app.play_sound(Sound::Success);
                win.app.announce(tr("Comentário publicado."), Notice::Confirmations);
                win.reload();
            }
            Err(detail) => failed(win, &tr("Não foi possível publicar o comentário."), &detail),
        },
    );
}

fn reply(win: &Rc<Window>, comment: Comment) {
    if !require_account(&win.app) {
        return;
    }
    let title = tr!("Responder a {author}", author = comment.author);
    let label = tr("Resposta, publicada com a sua conta do YouTube:");
    let Some(text) = ask(win, &title, &label, "") else { return };
    let parent = comment.id.clone();
    win.background(move |access| yt_comments::reply(&comment, &text, access), move |win, done| match done {
        Ok(()) => {
            win.app.play_sound(Sound::Success);
            win.app.announce(tr("Resposta publicada."), Notice::Confirmations);
            // Se a lista à vista são as respostas deste comentário, ela ganha a nova.
            let here = matches!(win.levels.borrow().last().map(|level| &level.request), Some(Request::Replies(c)) if c.id == parent);
            if here {
                win.reload();
            }
        }
        Err(detail) => failed(win, &tr("Não foi possível publicar a resposta."), &detail),
    });
}

fn rate(win: &Rc<Window>, comment: Comment, rating: Rating) {
    if !require_account(&win.app) {
        return;
    }
    win.background(
        move |access| yt_comments::rate(&comment, rating, access),
        move |win, done| match done {
            Ok(updated) => {
                win.app.play_sound(sound_for(rating));
                win.update_comment(&updated);
                win.app.announce(rating.done_message(), Notice::Confirmations);
            }
            Err(detail) => failed(win, &tr("Não foi possível avaliar o comentário."), &detail),
        },
    );
}

fn edit(win: &Rc<Window>, comment: Comment) {
    if !require_account(&win.app) {
        return;
    }
    let (title, label) = (tr("Editar o meu comentário"), tr("Novo texto do comentário:"));
    let Some(text) = ask(win, &title, &label, &comment.text) else { return };
    // Nada mudou: não há o que enviar.
    if text.trim() == comment.text.trim() {
        return;
    }
    win.background(
        move |access| yt_comments::edit(&comment, &text, access),
        |win, done| match done {
            Ok(updated) => {
                win.app.play_sound(Sound::Success);
                win.update_comment(&updated);
                win.app.announce(tr("Comentário editado."), Notice::Confirmations);
            }
            Err(detail) => failed(win, &tr("Não foi possível editar o comentário."), &detail),
        },
    );
}

fn delete(win: &Rc<Window>, comment: Comment) {
    if !require_account(&win.app) {
        return;
    }
    let message = tr("Apagar este comentário da sua conta do YouTube? Isto não pode ser desfeito.");
    if !reading::confirm_irreversible(&win.dialog, &tr("Apagar o meu comentário"), &message) {
        return;
    }
    let id = comment.id.clone();
    win.background(
        move |access| yt_comments::delete(&comment, access),
        move |win, done| match done {
            Ok(()) => {
                win.app.play_sound(Sound::Success);
                win.remove_comment(&id);
                win.app.announce(tr("Comentário apagado."), Notice::Confirmations);
            }
            Err(detail) => failed(win, &tr("Não foi possível apagar o comentário."), &detail),
        },
    );
}

/// Escolhe uma opção da enquete de um post e registra o voto.
fn vote(win: &Rc<Window>, post: &Post) {
    if !post.is_votable() || !require_account(&win.app) {
        return;
    }
    let label = tr!("Enquete de {author}. Votar em:", author = post.author);
    let Some(choice) = dialogs::choose(&win.dialog, &tr("Votar na enquete"), &label, &post.poll_choices, 0) else {
        return;
    };
    let Some(chosen) = post.poll_choices.get(choice).cloned() else { return };
    let post = post.clone();
    win.background(
        move |access| yt_posts::vote(&post, choice, access),
        move |win, done| match done {
            Ok(()) => {
                win.app.play_sound(Sound::Success);
                win.app.announce(tr!("Voto registrado: {choice}.", choice = chosen), Notice::Confirmations);
            }
            Err(detail) => failed(win, &tr("O YouTube não registrou o voto."), &detail),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comment(extra: serde_json::Value) -> Comment {
        let mut entry = json!({ "id": "c1", "author": "@ana", "text": "oi" });
        entry.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        Comment::from_entry(&entry, "").unwrap()
    }

    fn level_with(item: Item, can_comment: bool, has_more: bool) -> Level {
        let source = Source::Video("https://www.youtube.com/watch?v=abc".into());
        let request = Request::Comments { source, newest: false, linked: String::new() };
        let mut level = Level::new("Comentários".into(), request);
        level.items.push(item);
        level.can_comment = can_comment;
        level.has_more = has_more;
        level
    }

    fn commands(entries: &[(String, Command)]) -> Vec<Command> {
        entries.iter().map(|(_, command)| *command).collect()
    }

    #[test]
    fn a_plain_comment_can_only_be_read() {
        let item = Item::Comment(comment(json!({})));
        let level = level_with(item.clone(), false, false);
        let entries = entries(&level, Some(&item), 1, false);
        assert_eq!(commands(&entries), [Command::ReadComment, Command::Reload]);
    }

    #[test]
    fn a_rateable_comment_with_replies_offers_them() {
        let item = Item::Comment(comment(json!({ "has_replies": true, "can_reply": true, "can_rate": true })));
        let level = level_with(item.clone(), true, true);
        let entries = entries(&level, Some(&item), 2, true);
        assert_eq!(
            commands(&entries),
            [
                Command::ReadComment,
                Command::Replies,
                Command::Reply,
                Command::Rate(Rating::Like),
                Command::Rate(Rating::Dislike),
                Command::Write,
                Command::Order,
                Command::LoadAll,
                Command::Back,
                Command::Reload,
            ]
        );
    }

    #[test]
    fn only_my_own_comment_can_be_edited_or_deleted() {
        let mine = Item::Comment(comment(json!({ "mine": true, "can_edit": true, "can_delete": true })));
        let level = level_with(mine.clone(), false, false);
        let all = commands(&entries(&level, Some(&mine), 1, false));
        assert!(all.contains(&Command::Edit) && all.contains(&Command::Delete));
        let other = Item::Comment(comment(json!({})));
        let all = commands(&entries(&level, Some(&other), 1, false));
        assert!(!all.contains(&Command::Edit) && !all.contains(&Command::Delete));
    }

    #[test]
    fn the_order_entry_says_which_order_comes_next() {
        let item = Item::Comment(comment(json!({})));
        let mut level = level_with(item.clone(), false, false);
        let text = |level: &Level| {
            entries(level, Some(&item), 1, true).into_iter().find(|(_, c)| *c == Command::Order).unwrap().0
        };
        assert_eq!(text(&level), "Ordenar pelos mais recentes");
        level.request = Request::Comments { source: Source::Video("x".into()), newest: true, linked: String::new() };
        assert_eq!(text(&level), "Ordenar pelos principais");
    }

    #[test]
    fn a_post_reads_and_opens_its_comments() {
        let post =
            Post::from_entry(&json!({ "id": "p1", "channel_id": "UC1", "author": "Canal", "text": "oi" })).unwrap();
        let item = Item::Post(post);
        let level = Level::new("Posts".into(), Request::Posts { channel_id: "UC1".into() });
        let entries = entries(&level, Some(&item), 1, true);
        assert_eq!(commands(&entries), [Command::ReadPost, Command::PostComments, Command::Reload]);
    }

    #[test]
    fn the_post_dialog_offers_the_video_and_the_poll_when_there_are_any() {
        let plain =
            Post::from_entry(&json!({ "id": "p1", "channel_id": "UC1", "author": "Canal", "text": "oi" })).unwrap();
        assert_eq!(post_actions(&plain).len(), 1);
        let rich = Post {
            attachment_video_id: "abcdefghijk".into(),
            has_poll: true,
            can_vote: true,
            poll_choices: vec!["Sim".into(), "Não".into()],
            ..plain
        };
        let kinds: Vec<PostAction> = post_actions(&rich).into_iter().map(|(_, kind)| kind).collect();
        assert_eq!(kinds, [PostAction::Comments, PostAction::PlayVideo, PostAction::Vote]);
    }

    #[test]
    fn liking_has_its_own_sound() {
        assert!(matches!(sound_for(Rating::Like), Sound::Like));
        assert!(matches!(sound_for(Rating::Dislike), Sound::Unlike));
        assert!(matches!(sound_for(Rating::Unlike), Sound::Unlike));
    }
}
