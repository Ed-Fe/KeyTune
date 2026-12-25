//! O que se faz com um comentário ou um post da aba KeyTube: ler, escrever, responder, avaliar, editar,
//! apagar, votar, mudar a ordem e carregar a lista inteira. As caixas de texto são janelas; o resto
//! acontece na própria lista, sem tirar o foco dela.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::Page;
use keytune_net::yt_comments::{self, Comment, Rating, Source};
use keytune_net::yt_posts::{self, Post};
use keytune_net::yt_request::Access;

use super::{Browse, Command, Entry, Folder, Item, Level, Screen, load_page, yt_live_tab};
use crate::app::{App, Notice};
use crate::dialogs;
use crate::sounds::Sound;
use crate::yt_details::{self, fail, playing, reading, require_account};

/// Quantos itens "a lista inteira" junta, e até onde ela vai.
const WHOLE_PAGE: usize = 100;
const WHOLE_LIMIT: usize = 1000;

/// Roda `work` fora da tela, com o acesso do momento, e entrega a resposta a `done`.
fn background<T: Send + 'static>(
    app: &Rc<App>,
    work: impl FnOnce(&Access) -> T + Send + 'static,
    done: impl FnOnce(&Rc<App>, T) + 'static,
) {
    let access = yt_details::access(app);
    app.in_background("yt-levels", move || work(&access), done);
}

fn failed(app: &App, message: &str, detail: &str) {
    fail(app, &app.ui.frame, message, detail);
}

/// O texto que a pessoa escreveu, ou nada se desistiu ou deixou em branco.
fn ask(app: &App, title: &str, label: &str, initial: &str) -> Option<String> {
    let text = reading::ask(&app.ui.frame, title, label, initial)?;
    if text.trim().is_empty() {
        app.announce(tr("Nada foi escrito: o comentário não foi enviado."), Notice::Errors);
        return None;
    }
    Some(text)
}

/// A pasta da lista que está no topo da aba, se é uma destas.
fn top_folder(screen: &Screen) -> Option<Folder> {
    match screen.levels.borrow().last()?.folder.as_ref()? {
        Browse::Levels(folder) => Some(folder.clone()),
        _ => None,
    }
}

// ---- Ler --------------------------------------------------------------------

/// Enter num comentário: o comentário inteiro, numa caixa de leitura.
pub(super) fn read_comment(app: &Rc<App>, comment: &Comment) {
    let title = tr!("Comentário de {author}", author = comment.author);
    reading::read(&app.ui.frame, &title, &tr("Comentário"), &comment.reading_text(), &[]);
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

/// Enter num post: o post inteiro, com os botões do que se faz com ele.
pub(super) fn read_post(app: &Rc<App>, screen: &Rc<Screen>, post: &Post) {
    let actions = post_actions(post);
    let labels: Vec<String> = actions.iter().map(|(label, _)| label.clone()).collect();
    let title = yt_posts::reading_title(post);
    let chosen = reading::read(&app.ui.frame, &title, &tr("Post"), &post.reading_text(), &labels);
    // A caixa já fechou: só agora a ação segue.
    match chosen.and_then(|index| actions.get(index)) {
        Some((_, PostAction::Comments)) => open_post_comments(app, screen, post),
        Some((_, PostAction::PlayVideo)) => play_video(app, post),
        Some((_, PostAction::Vote)) => vote(app, post),
        None => {}
    }
}

/// Os comentários de um post, por cima da lista.
pub(super) fn open_post_comments(app: &Rc<App>, screen: &Rc<Screen>, post: &Post) {
    let source = Source::Post { post_id: post.id.clone(), channel_id: post.channel_id.clone() };
    let folder =
        Folder::Comments { source, title: yt_posts::comments_title(post), newest: false, linked: String::new() };
    super::open(app, screen, folder);
}

fn play_video(app: &Rc<App>, post: &Post) {
    let Some(url) = post.video_url() else { return };
    let title = match post.attachment_text.trim() {
        "" => tr!("Vídeo do YouTube ({id})", id = post.attachment_video_id),
        text => text.to_owned(),
    };
    let announcement = tr!("Vídeo do YouTube aberto: {title}.", title = title);
    playing::open_video(app, &url, &title, 0, announcement);
}

// ---- Escrever, responder, avaliar, editar e apagar --------------------------

/// Escreve um comentário novo na lista que está à vista.
pub(super) fn write(app: &Rc<App>, screen: &Rc<Screen>) {
    let Some(Folder::Comments { source, .. }) = top_folder(screen) else { return };
    if !require_account(app) {
        return;
    }
    let (title, label) = (tr("Escrever um comentário"), tr("Comentário, publicado com a sua conta do YouTube:"));
    let Some(text) = ask(app, &title, &label, "") else { return };
    let (screen, wanted) = (screen.clone(), source.clone());
    background(
        app,
        move |access| yt_comments::write(&source, &text, access),
        move |app, done| match done {
            Ok(()) => {
                app.play_sound(Sound::Success);
                app.announce(tr("Comentário publicado."), Notice::Confirmations);
                // Se a lista ainda é a mesma, ela ganha o comentário novo.
                if matches!(top_folder(&screen), Some(Folder::Comments { source, .. }) if source == wanted) {
                    app.reload(&screen);
                }
            }
            Err(detail) => failed(app, &tr("Não foi possível publicar o comentário."), &detail),
        },
    );
}

fn reply(app: &Rc<App>, screen: &Rc<Screen>, comment: Comment) {
    if !require_account(app) {
        return;
    }
    let title = tr!("Responder a {author}", author = comment.author);
    let label = tr("Resposta, publicada com a sua conta do YouTube:");
    let Some(text) = ask(app, &title, &label, "") else { return };
    let (screen, parent) = (screen.clone(), comment.id.clone());
    background(
        app,
        move |access| yt_comments::reply(&comment, &text, access),
        move |app, done| match done {
            Ok(()) => {
                app.play_sound(Sound::Success);
                app.announce(tr("Resposta publicada."), Notice::Confirmations);
                // Se a lista à vista são as respostas deste comentário, ela ganha a nova.
                if matches!(top_folder(&screen), Some(Folder::Replies(shown)) if shown.id == parent) {
                    app.reload(&screen);
                }
            }
            Err(detail) => failed(app, &tr("Não foi possível publicar a resposta."), &detail),
        },
    );
}

/// O som de uma avaliação: curtir é um, o resto é o outro.
fn sound_for(rating: Rating) -> Sound {
    if rating == Rating::Like { Sound::Like } else { Sound::Unlike }
}

fn rate(app: &Rc<App>, screen: &Rc<Screen>, comment: Comment, rating: Rating) {
    if !require_account(app) {
        return;
    }
    let screen = screen.clone();
    background(
        app,
        move |access| yt_comments::rate(&comment, rating, access),
        move |app, done| match done {
            Ok(updated) => {
                app.play_sound(sound_for(rating));
                replace_comment(app, &screen, &updated);
                app.announce(rating.done_message(), Notice::Confirmations);
            }
            Err(detail) => failed(app, &tr("Não foi possível avaliar o comentário."), &detail),
        },
    );
}

fn edit(app: &Rc<App>, screen: &Rc<Screen>, comment: Comment) {
    if !require_account(app) {
        return;
    }
    let (title, label) = (tr("Editar o meu comentário"), tr("Novo texto do comentário:"));
    let Some(text) = ask(app, &title, &label, &comment.text) else { return };
    // Nada mudou: não há o que enviar.
    if text.trim() == comment.text.trim() {
        return;
    }
    let screen = screen.clone();
    background(
        app,
        move |access| yt_comments::edit(&comment, &text, access),
        move |app, done| match done {
            Ok(updated) => {
                app.play_sound(Sound::Success);
                replace_comment(app, &screen, &updated);
                app.announce(tr("Comentário editado."), Notice::Confirmations);
            }
            Err(detail) => failed(app, &tr("Não foi possível editar o comentário."), &detail),
        },
    );
}

fn delete(app: &Rc<App>, screen: &Rc<Screen>, comment: Comment) {
    if !require_account(app) {
        return;
    }
    let message = tr("Apagar este comentário da sua conta do YouTube? Isto não pode ser desfeito.");
    if !dialogs::confirm_no(&app.ui.frame, &tr("Apagar o meu comentário"), &message) {
        return;
    }
    let (screen, id) = (screen.clone(), comment.id.clone());
    background(
        app,
        move |access| yt_comments::delete(&comment, access),
        move |app, done| match done {
            Ok(()) => {
                app.play_sound(Sound::Success);
                remove_comment(app, &screen, &id);
                app.announce(tr("Comentário apagado."), Notice::Confirmations);
            }
            Err(detail) => failed(app, &tr("Não foi possível apagar o comentário."), &detail),
        },
    );
}

/// Escolhe uma opção da enquete de um post e registra o voto.
fn vote(app: &Rc<App>, post: &Post) {
    if !post.is_votable() || !require_account(app) {
        return;
    }
    let label = tr!("Enquete de {author}. Votar em:", author = post.author);
    let Some(choice) = dialogs::choose(&app.ui.frame, &tr("Votar na enquete"), &label, &post.poll_choices, 0) else {
        return;
    };
    let Some(chosen) = post.poll_choices.get(choice).cloned() else { return };
    let post = post.clone();
    background(
        app,
        move |access| yt_posts::vote(&post, choice, access),
        move |app, done| match done {
            Ok(()) => {
                app.play_sound(Sound::Success);
                app.announce(tr!("Voto registrado: {choice}.", choice = chosen), Notice::Confirmations);
            }
            Err(detail) => failed(app, &tr("O YouTube não registrou o voto."), &detail),
        },
    );
}

/// Troca o comentário que o YouTube devolveu mudado em todas as listas da aba, com o foco onde estava.
fn replace_comment(app: &App, screen: &Screen, updated: &Comment) {
    yt_live_tab::change_rows(app, screen, |items| {
        for item in items.iter_mut() {
            if matches!(item, Item::Levels(Entry::Comment(comment)) if comment.id == updated.id) {
                *item = Item::Levels(Entry::Comment(updated.clone()));
            }
        }
    });
}

/// Tira um comentário apagado de todas as listas; o foco fica perto de onde ele estava.
fn remove_comment(app: &App, screen: &Screen, id: &str) {
    yt_live_tab::change_rows(app, screen, |items| {
        items.retain(|item| !matches!(item, Item::Levels(Entry::Comment(comment)) if comment.id == id));
    });
}

// ---- A lista toda -----------------------------------------------------------

/// A ordem trocada: a lista do topo é lida do zero na outra ordem, no lugar da atual.
pub(super) fn toggle_order(app: &Rc<App>, screen: &Rc<Screen>) {
    let Some(Folder::Comments { source, title, newest, linked }) = top_folder(screen) else { return };
    if screen.loading.get() {
        return;
    }
    let folder = Folder::Comments { source, title, newest: !newest, linked };
    let shown = folder.level_title();
    app.announce(tr!("Abrindo {title}.", title = shown), Notice::Navigation);
    let level = Level { title: shown, folder: Some(Browse::Levels(folder)), ..Level::default() };
    app.fetch(screen, level, |app, screen, level| {
        let text = crate::online::summary(&level, false);
        if let Some(top) = screen.levels.borrow_mut().last_mut() {
            *top = level;
        }
        app.show_level(screen);
        app.announce(text, Notice::Navigation);
    });
}

/// Junta páginas, de `WHOLE_PAGE` em `WHOLE_PAGE`, até a lista acabar ou chegar a `limit` itens. Se uma
/// página falha depois de outras terem chegado, fica o que veio e a lista segue aberta para mais.
fn gather(
    start: usize,
    limit: usize,
    mut next: impl FnMut(usize, usize) -> Result<Page<Item>, String>,
) -> Result<(Vec<Item>, bool, usize), String> {
    let (mut items, mut has_more, mut asked) = (Vec::new(), true, 0);
    while has_more && asked < limit {
        let count = WHOLE_PAGE.min(limit - asked);
        match next(start + asked, count) {
            Ok(page) => {
                asked += count;
                let before = items.len();
                items.extend(page.items);
                // Uma página vazia encerra a lista, mesmo que ela diga que há mais.
                has_more = page.has_more && items.len() > before;
            }
            Err(error) if items.is_empty() => return Err(error),
            Err(_) => break,
        }
    }
    Ok((items, has_more, asked))
}

/// "Carregar a lista inteira": páginas de cem até a lista acabar ou chegar a mil.
pub(super) fn load_whole(app: &Rc<App>, screen: &Rc<Screen>) {
    let Some((folder, start, has_more)) =
        screen.levels.borrow().last().and_then(|level| match level.folder.as_ref()? {
            Browse::Levels(folder) => Some((folder.clone(), level.next_start, level.has_more)),
            _ => None,
        })
    else {
        return;
    };
    if !has_more {
        app.announce(tr("Esta lista já está inteira."), Notice::Errors);
        return;
    }
    if screen.loading.get() {
        return;
    }
    app.keep_selection(screen);
    let ticket = screen.ticket.get() + 1;
    screen.ticket.set(ticket);
    screen.loading.set(true);
    app.play_sound(Sound::Loading);
    app.announce(tr("Carregando a lista inteira."), Notice::Progress);
    let (screen, error) = (screen.clone(), folder.error_message());
    let limit = WHOLE_LIMIT.saturating_sub(start).max(WHOLE_PAGE);
    background(
        app,
        move |access| gather(start, limit, |from, count| load_page(&folder, from, count, access)),
        move |app, found| {
            // A pessoa já foi para outra lista.
            if screen.ticket.get() != ticket {
                return;
            }
            screen.loading.set(false);
            match found {
                Ok((items, has_more, asked)) => append(app, &screen, items, has_more, asked),
                Err(detail) => failed(app, &error, &detail),
            }
        },
    );
}

/// Põe no fim da lista do topo o que a lista inteira trouxe, e diz quantos itens vieram.
fn append(app: &Rc<App>, screen: &Rc<Screen>, items: Vec<Item>, has_more: bool, asked: usize) {
    let (new, total) = {
        let mut levels = screen.levels.borrow_mut();
        let Some(level) = levels.last_mut() else { return };
        let known: std::collections::HashSet<String> = level.items.iter().map(Item::id).collect();
        let fresh: Vec<Item> = items.into_iter().filter(|item| !known.contains(&item.id())).collect();
        level.has_more = has_more && !fresh.is_empty();
        level.next_start += asked;
        level.selected = level.items.len();
        let new = fresh.iter().filter(|item| !matches!(item, Item::Levels(entry) if entry.is_action())).count();
        level.items.extend(fresh);
        (new, level.items.len())
    };
    app.show_level(screen);
    app.announce(yt_details::more_text(new, total), Notice::Navigation);
}

// ---- O menu Ações -----------------------------------------------------------

/// O que se pode fazer com a linha `entry`, no menu Ações.
pub(super) fn entry_commands(entry: &Entry, commands: &mut Vec<(String, bool, Command)>) {
    match entry {
        Entry::Comment(comment) => comment_commands(comment, commands),
        Entry::Post(post) => post_commands(post, commands),
        Entry::WriteComment => {
            let label = entry.label();
            commands.push((label, true, Box::new(|app, screen| write(app, screen))));
        }
        Entry::Chapter { .. } => {}
    }
}

fn comment_commands(comment: &Comment, commands: &mut Vec<(String, bool, Command)>) {
    let read = comment.clone();
    commands.push((tr("Ler o comentário inteiro (Enter)"), true, Box::new(move |app, _| read_comment(app, &read))));
    if comment.has_replies {
        let parent = comment.clone();
        let open: Command = Box::new(move |app, screen| super::open(app, screen, Folder::Replies(parent.clone())));
        commands.push((tr("Ver respostas (Seta para a direita)"), true, open));
    }
    if comment.can_reply {
        let target = comment.clone();
        commands.push((tr("Responder..."), true, Box::new(move |app, screen| reply(app, screen, target.clone()))));
    }
    for (rating, text) in yt_comments::rating_operations(comment) {
        let target = comment.clone();
        commands.push((text, true, Box::new(move |app, screen| rate(app, screen, target.clone(), rating))));
    }
    if comment.can_edit {
        let target = comment.clone();
        let label = tr("Editar o meu comentário...");
        commands.push((label, true, Box::new(move |app, screen| edit(app, screen, target.clone()))));
    }
    if comment.can_delete {
        let target = comment.clone();
        let label = tr("Apagar o meu comentário...");
        commands.push((label, true, Box::new(move |app, screen| delete(app, screen, target.clone()))));
    }
}

fn post_commands(post: &Post, commands: &mut Vec<(String, bool, Command)>) {
    let read = post.clone();
    let label = tr("Ler o post inteiro (Enter)");
    commands.push((label, true, Box::new(move |app, screen| read_post(app, screen, &read))));
    let comments = post.clone();
    let label = tr("Ver comentários (Seta para a direita)");
    commands.push((label, true, Box::new(move |app, screen| open_post_comments(app, screen, &comments))));
    if post.is_votable() {
        let poll = post.clone();
        commands.push((tr("Votar na enquete..."), true, Box::new(move |app, _| vote(app, &poll))));
    }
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

    fn labels(entry: &Entry) -> Vec<String> {
        let mut commands = Vec::new();
        entry_commands(entry, &mut commands);
        commands.into_iter().map(|(text, ..)| text).collect()
    }

    #[test]
    fn a_plain_comment_can_only_be_read() {
        assert_eq!(labels(&Entry::Comment(comment(json!({})))), ["Ler o comentário inteiro (Enter)"]);
    }

    #[test]
    fn a_rateable_comment_with_replies_offers_them() {
        let found = comment(json!({ "has_replies": true, "can_reply": true, "can_rate": true }));
        assert_eq!(
            labels(&Entry::Comment(found)),
            [
                "Ler o comentário inteiro (Enter)",
                "Ver respostas (Seta para a direita)",
                "Responder...",
                "Curtir o comentário",
                "Não gostei do comentário",
            ]
        );
    }

    #[test]
    fn the_account_comment_can_be_edited_and_deleted() {
        let mine = comment(json!({ "mine": true, "can_edit": true, "can_delete": true }));
        let all = labels(&Entry::Comment(mine));
        assert!(all.contains(&"Editar o meu comentário...".to_owned()));
        assert!(all.contains(&"Apagar o meu comentário...".to_owned()));
    }

    #[test]
    fn a_post_reads_opens_its_comments_and_votes_only_when_it_can() {
        let post = Post { id: "p1".into(), channel_id: "UC".into(), ..Post::default() };
        assert_eq!(
            labels(&Entry::Post(post.clone())),
            ["Ler o post inteiro (Enter)", "Ver comentários (Seta para a direita)"]
        );
        let poll = Post { has_poll: true, can_vote: true, poll_choices: vec!["Sim".into(), "Não".into()], ..post };
        assert!(labels(&Entry::Post(poll.clone())).contains(&"Votar na enquete...".to_owned()));
        let kinds: Vec<PostAction> = post_actions(&poll).into_iter().map(|(_, action)| action).collect();
        assert_eq!(kinds, [PostAction::Comments, PostAction::Vote]);
        let video = Post { attachment_video_id: "dQw4w9WgXcQ".into(), ..Post::default() };
        let kinds: Vec<PostAction> = post_actions(&video).into_iter().map(|(_, action)| action).collect();
        assert_eq!(kinds, [PostAction::Comments, PostAction::PlayVideo]);
    }

    #[test]
    fn the_whole_list_stops_at_the_limit_or_when_a_page_comes_empty() {
        let item = |index: usize| Item::Levels(Entry::Comment(comment(json!({ "id": format!("c{index}") }))));
        let mut calls = Vec::new();
        let (items, has_more, asked) = gather(50, 250, |from, count| {
            calls.push((from, count));
            Ok(Page { items: (0..count).map(item).collect(), has_more: true, next: None })
        })
        .unwrap();
        assert_eq!(calls, [(50, 100), (150, 100), (250, 50)]);
        assert_eq!((items.len(), has_more, asked), (250, true, 250));
        // Uma página vazia encerra, mesmo dizendo que há mais.
        let (items, has_more, _) =
            gather(0, 1000, |_, _| Ok(Page { items: Vec::new(), has_more: true, next: None })).unwrap();
        assert!(items.is_empty() && !has_more);
    }

    #[test]
    fn a_failure_after_some_pages_keeps_what_came() {
        let mut turn = 0;
        let (items, has_more, _) = gather(0, 1000, |_, count| {
            turn += 1;
            if turn == 1 {
                Ok(Page {
                    items: (0..count).map(|_| Item::Levels(Entry::WriteComment)).collect(),
                    has_more: true,
                    next: None,
                })
            } else {
                Err("sem rede".to_owned())
            }
        })
        .unwrap();
        assert_eq!(items.len(), 100);
        assert!(has_more);
        assert_eq!(gather(0, 1000, |_, _| Err("sem rede".to_owned())).unwrap_err(), "sem rede");
    }
}
