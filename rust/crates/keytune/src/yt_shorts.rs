//! Modo Shorts: os shorts do YouTube tocam numa aba, cada um repete até a pessoa passar para o
//! próximo, e a fila ganha mais shorts quando está acabando (`youtube_music/shorts.py` do Python).

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::constants::REPEAT_ONE;
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::youtube::Video;
use keytune_net::yt_discover::{self, Entry, Node};

use crate::app::{App, Notice};
use crate::dialogs;
use crate::sounds::Sound;

/// O que marca a aba como uma sessão de Shorts.
pub const SOURCE: &str = "keytune://shorts";

/// Quantos shorts faltam para o fim da fila quando a próxima leva é pedida.
const REFILL_THRESHOLD: usize = 3;

/// Os pedidos de mais shorts: só um de cada vez.
#[derive(Debug, Default)]
struct Refill {
    loading: bool,
    /// Quem pediu o próximo short passa para ele quando a leva chegar.
    advance_when_loaded: bool,
}

thread_local! {
    static REFILL: RefCell<Refill> = RefCell::new(Refill::default());
}

/// O que o leitor de tela fala a cada short: o título e o canal.
pub fn label_of(video: &Video) -> String {
    match video.channel.trim() {
        "" => video.title.clone(),
        channel => format!("{} — {channel}", video.title),
    }
}

/// Quantos shorts ainda faltam depois do que toca.
fn remaining(count: usize, current: Option<usize>) -> usize {
    count.saturating_sub(1).saturating_sub(current.unwrap_or(0))
}

/// Se é hora de buscar mais: a fila está acabando, ou a pessoa já pediu o que não existe mais.
fn needs_more(remaining: usize, forced: bool) -> bool {
    forced || remaining <= REFILL_THRESHOLD
}

/// Os shorts da leva que ainda não estão na fila, sem repetir nenhum.
fn fresh(known: &[String], found: Vec<Video>) -> Vec<Video> {
    let mut seen: HashSet<String> = known.iter().filter_map(|path| youtube_video_id(path)).map(str::to_owned).collect();
    found.into_iter().filter(|video| seen.insert(video.id.clone())).collect()
}

/// Os vídeos de uma página de shorts.
fn videos_of(entries: Vec<Entry>) -> Vec<Video> {
    entries
        .into_iter()
        .filter_map(|entry| if let Entry::Video(video, _) = entry { Some(video) } else { None })
        .collect()
}

/// A aba de Shorts: a que toca, se for ela, ou a primeira que houver.
fn session_tab(app: &App) -> Option<usize> {
    let state = app.state.borrow();
    let is_session =
        |tab: usize| state.tabs.get(tab).is_some_and(|entry| entry.playlist.source_path.as_deref() == Some(SOURCE));
    if is_session(state.playing_tab) {
        return Some(state.playing_tab);
    }
    (0..state.tabs.len()).find(|tab| is_session(*tab))
}

/// Abre a aba **Shorts** e toca o primeiro; cada short repete até a tecla de próximo.
pub fn start(app: &Rc<App>) {
    let Some(account) = app.account() else {
        app.announce(tr("Conecte a conta do YouTube para fazer isto."), Notice::Errors);
        return;
    };
    let locale = app.youtube_locale();
    app.announce(tr("Abrindo os Shorts."), Notice::Navigation);
    let work = move || {
        let page = yt_discover::load(&Node::Shorts, 0, Some(&account), &locale)?;
        let videos = videos_of(page.items);
        if videos.is_empty() {
            return Err(tr("O YouTube não trouxe nenhum short agora."));
        }
        Ok(videos)
    };
    app.in_background("shorts", work, |app, found| match found {
        Ok(videos) => open(app, &videos),
        Err(detail) => {
            app.play_sound(Sound::Failure);
            let text = format!(
                "{}\n\n{}",
                tr("Não foi possível abrir os Shorts agora."),
                tr!("Detalhes: {detail}", detail = detail)
            );
            dialogs::warn(&app.ui.frame, "KeyTube", &text);
        }
    });
}

fn open(app: &Rc<App>, videos: &[Video]) {
    let items: Vec<(String, Option<String>)> =
        videos.iter().map(|video| (video.url(), Some(label_of(video)))).collect();
    let first = label_of(&videos[0]);
    let announcement = tr!("Shorts: {title}. Próximo item passa para o seguinte.", title = first);
    app.open_prepared_playlist(items, tr("Shorts"), SOURCE.to_owned(), announcement);
    if let Some(tab) = session_tab(app) {
        app.state.borrow_mut().tabs[tab].playlist.set_repeat_mode(REPEAT_ONE);
    }
}

/// Depois de passar para o próximo short: se a fila está acabando, busca mais, sem pressa.
pub fn refill_if_low(app: &Rc<App>) {
    refill(app, false);
}

/// Pediram o próximo short e a fila acabou. `true` se é uma sessão de Shorts: ela busca mais e passa
/// para o primeiro novo quando chegar.
pub fn next_at_the_end(app: &Rc<App>) -> bool {
    if session_tab(app).is_none() {
        return false;
    }
    refill(app, true);
    true
}

fn refill(app: &Rc<App>, forced: bool) {
    let Some(tab) = session_tab(app) else { return };
    if REFILL.with(|refill| {
        let mut refill = refill.borrow_mut();
        if refill.loading {
            // A leva já está a caminho: quem pediu o próximo passa para ele quando ela chegar.
            refill.advance_when_loaded = forced || refill.advance_when_loaded;
        }
        refill.loading
    }) {
        return;
    }
    let (last, left) = {
        let state = app.state.borrow();
        let playlist = &state.tabs[tab].playlist;
        (playlist.items().last().cloned().unwrap_or_default(), remaining(playlist.len(), playlist.current_index()))
    };
    if last.trim().is_empty() || !needs_more(left, forced) {
        return;
    }
    let Some(account) = app.account() else { return };
    REFILL.with(|refill| refill.borrow_mut().loading = true);
    let locale = app.youtube_locale();
    let work = move || yt_discover::shorts_after(&last, &account, &locale);
    app.in_background("shorts", work, move |app, found| {
        let advance = REFILL.with(|refill| {
            let mut refill = refill.borrow_mut();
            refill.loading = false;
            std::mem::take(&mut refill.advance_when_loaded) || forced
        });
        // Uma falha na busca é a mesma coisa que nada de novo: só importa para quem pediu o próximo.
        finish(app, found.unwrap_or_default(), advance);
    });
}

fn finish(app: &Rc<App>, found: Vec<Video>, advance: bool) {
    let nothing = |app: &Rc<App>| {
        if advance {
            app.announce(tr("O YouTube não trouxe mais shorts agora."), Notice::Errors);
        }
    };
    let Some(tab) = session_tab(app) else { return };
    let new = {
        let state = app.state.borrow();
        fresh(state.tabs[tab].playlist.items(), found)
    };
    if new.is_empty() {
        nothing(app);
        return;
    }
    let added = {
        let mut state = app.state.borrow_mut();
        let items = new.iter().map(|video| (video.url(), Some(label_of(video))));
        state.tabs[tab].playlist.append(items)
    };
    app.refresh_list(tab);
    let Some(first) = added.first() else {
        nothing(app);
        return;
    };
    let row = app.state.borrow().tabs[tab].playlist.index_of(first);
    if let (true, Some(row)) = (advance && app.state.borrow().playing_tab == tab, row) {
        app.play_item(tab, row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(id: &str, title: &str, channel: &str) -> Video {
        Video { id: id.into(), title: title.into(), channel: channel.into(), duration_ms: 0, music: false }
    }

    #[test]
    fn a_short_is_read_with_its_title_and_channel() {
        assert_eq!(label_of(&short("aaaaaaaaaaa", "Gato", "Canal")), "Gato — Canal");
        assert_eq!(label_of(&short("aaaaaaaaaaa", "Gato", "  ")), "Gato");
    }

    #[test]
    fn more_shorts_are_fetched_when_three_or_fewer_are_left() {
        assert_eq!(remaining(15, Some(0)), 14);
        assert_eq!(remaining(15, Some(14)), 0);
        assert_eq!(remaining(0, None), 0);
        assert!(!needs_more(remaining(15, Some(5)), false));
        assert!(needs_more(remaining(15, Some(11)), false));
        assert!(needs_more(remaining(15, Some(14)), false));
        // Pediram o próximo: busca mesmo com a fila cheia.
        assert!(needs_more(remaining(15, Some(0)), true));
    }

    #[test]
    fn the_new_shorts_never_repeat_the_queue_or_each_other() {
        let known = vec!["https://www.youtube.com/watch?v=aaaaaaaaaaa".to_owned()];
        let found = vec![
            short("aaaaaaaaaaa", "Velho", ""),
            short("bbbbbbbbbbb", "Novo", ""),
            short("bbbbbbbbbbb", "Novo de novo", ""),
            short("ccccccccccc", "Outro", ""),
        ];
        let ids: Vec<String> = fresh(&known, found).into_iter().map(|video| video.id).collect();
        assert_eq!(ids, ["bbbbbbbbbbb", "ccccccccccc"]);
        assert!(fresh(&known, Vec::new()).is_empty());
    }

    #[test]
    fn only_the_videos_of_a_page_are_shorts() {
        let entries = vec![
            Entry::Video(short("aaaaaaaaaaa", "Gato", ""), Default::default()),
            Entry::folder(Node::Shorts, "Shorts"),
        ];
        assert_eq!(videos_of(entries).len(), 1);
    }
}
