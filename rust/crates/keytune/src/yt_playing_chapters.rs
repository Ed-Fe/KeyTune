//! Capítulos de um vídeo do YouTube que tocam sem que o arquivo os traga: o aviso na troca de capítulo
//! e os comandos de capítulo anterior e próximo (`frames/playback/chapters.py`).
//!
//! Os capítulos do arquivo, que o player lê, vêm primeiro. Sem eles, os do YouTube são buscados fora da
//! tela. Com o YouTube.js ligado a busca é leve e acontece sozinha ao começar um vídeo do youtube.com;
//! sem ele, só quando a pessoa pede um capítulo, porque cai no yt-dlp.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_core::playlist::Direction;
use keytune_net::related::is_music;
use keytune_net::yt_chapters;

use crate::app::{App, Notice, current};
use crate::background::Release;
use crate::yt_details;

type Chapter = (i64, String);
type Player = keytune_audio::State;

/// Uma lista pedida antes de os capítulos chegarem só abre se eles chegarem logo; depois disso, abrir uma
/// janela sozinha tiraria o foco de onde a pessoa está (`_PENDING_LIST_MAX_SECONDS` do Python).
const PENDING_LIST_MAX: Duration = Duration::from_secs(10);

/// O que a pessoa pediu enquanto os capítulos vinham a caminho.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pending {
    /// O capítulo anterior ou o próximo.
    Go(Direction),
    /// A lista de capítulos (Ctrl+Alt+P), pedida neste instante.
    List(Instant),
}

#[derive(Debug, Clone, PartialEq)]
enum Fetch {
    /// A busca está em andamento. Com `pending`, a pessoa já pediu algo que espera por ela.
    Loading { pending: Option<Pending> },
    /// A busca terminou; vazia, o vídeo não tem capítulos.
    Done(Vec<Chapter>),
    /// A busca falhou. Só um pedido da pessoa tenta de novo.
    Failed,
}

/// O que se sabe dos capítulos do último vídeo do YouTube que tocou.
#[derive(Debug, Clone, PartialEq)]
struct Known {
    id: String,
    fetch: Fetch,
}

thread_local! {
    static KNOWN: RefCell<Option<Known>> = const { RefCell::new(None) };
}

fn with_known<R>(action: impl FnOnce(&mut Option<Known>) -> R) -> R {
    KNOWN.with(|known| action(&mut known.borrow_mut()))
}

/// O identificador e o endereço do vídeo do YouTube que o player tem, se ele não é uma transmissão ao vivo.
fn video_of(player: &Player) -> Option<(String, String)> {
    let path = player.path.as_deref().filter(|_| !player.live)?;
    Some((youtube_video_id(path)?.to_owned(), path.to_owned()))
}

/// Se a busca pode começar sozinha: só com o YouTube.js ligado e num vídeo do youtube.com.
fn automatic_allowed(path: &str, youtubejs: bool) -> bool {
    youtubejs && youtube_video_id(path).is_some() && !is_music(path)
}

/// Os capítulos da mídia que toca: os do arquivo e, sem eles, os do YouTube que já chegaram.
pub fn chapters_for(player: &Player) -> Vec<Chapter> {
    if !player.chapters.is_empty() {
        return player.chapters.clone();
    }
    let Some((id, _)) = video_of(player) else { return Vec::new() };
    with_known(|known| match known {
        Some(Known { id: known, fetch: Fetch::Done(chapters) }) if *known == id => chapters.clone(),
        _ => Vec::new(),
    })
}

/// Os capítulos do YouTube, na ordem em que começam e em milissegundos.
fn chapters_of(found: &[yt_chapters::Chapter]) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> =
        found.iter().map(|chapter| (chapter.start_seconds.max(0) * 1000, chapter.title.clone())).collect();
    chapters.sort_by_key(|(start, _)| *start);
    chapters
}

/// Duas vezes por segundo: começa sozinha a busca dos capítulos de um vídeo que o arquivo não traz.
pub fn watch(app: &Rc<App>) {
    let player = app.state.borrow().player();
    // O arquivo já abriu e não trouxe capítulos: só então vale perguntar ao YouTube.
    if player.loading || player.duration_ms.is_none() || !player.chapters.is_empty() {
        return;
    }
    let Some((id, path)) = video_of(&player) else { return };
    let youtubejs = app.state.borrow().settings.bool("youtube_music_use_youtubejs");
    if !automatic_allowed(&path, youtubejs) || with_known(|known| known.as_ref().is_some_and(|known| known.id == id)) {
        return;
    }
    start(app, id, path, None);
}

/// O que fazer com um pedido de capítulo anterior ou próximo.
#[derive(Debug, PartialEq)]
enum Step {
    /// Os capítulos já chegaram, ou já se sabe que não há: quem pediu decide.
    Known,
    /// A busca já está a caminho: o pedido espera por ela.
    Waiting,
    /// Nada buscado, ou a busca falhou: começa uma.
    Fetch,
}

/// Anota o pedido da pessoa junto do que se sabe do vídeo `id`.
fn plan(known: &mut Option<Known>, id: &str, request: Pending) -> Step {
    match known {
        Some(Known { id: known_id, fetch }) if known_id == id => match fetch {
            Fetch::Done(_) => Step::Known,
            Fetch::Loading { pending } => {
                *pending = Some(request);
                Step::Waiting
            }
            Fetch::Failed => Step::Fetch,
        },
        _ => Step::Fetch,
    }
}

/// Capítulo anterior ou próximo num vídeo do YouTube cujos capítulos ainda não vieram. `true` se o
/// pedido ficou esperando por eles; `false` quando já se sabe o que dizer (os capítulos, ou que não há).
pub fn request(app: &Rc<App>, direction: Direction) -> bool {
    ask(app, Pending::Go(direction))
}

/// Ctrl+Alt+P num vídeo do YouTube cujos capítulos ainda não vieram: a lista abre quando eles chegarem,
/// se for logo. Devolve o mesmo que `request`.
pub fn request_list(app: &Rc<App>) -> bool {
    ask(app, Pending::List(Instant::now()))
}

fn ask(app: &Rc<App>, request: Pending) -> bool {
    let player = app.state.borrow().player();
    if !player.chapters.is_empty() {
        return false;
    }
    let Some((id, path)) = video_of(&player) else { return false };
    match with_known(|known| plan(known, &id, request)) {
        Step::Known => false,
        Step::Waiting => {
            app.announce(tr("Carregando os capítulos."), Notice::Progress);
            true
        }
        Step::Fetch => {
            app.announce(tr("Carregando os capítulos."), Notice::Progress);
            start(app, id, path, Some(request));
            true
        }
    }
}

fn start(app: &Rc<App>, id: String, path: String, pending: Option<Pending>) {
    with_known(|known| *known = Some(Known { id: id.clone(), fetch: Fetch::Loading { pending } }));
    let access = yt_details::access(app);
    // Se a busca quebrar, ela conta como falha: sem isto o vídeo ficaria "carregando os capítulos" para sempre.
    let release = Release::new({
        let id = id.clone();
        move || {
            if let Some(app) = current() {
                delivered(&app, &id, Err(String::new()));
            }
        }
    });
    app.in_background(
        "yt-play-chapters",
        move || yt_chapters::fetch(&path, &access),
        move |app, found| {
            release.cancel();
            delivered(app, &id, found);
        },
    );
}

/// Se a lista pedida há `waited` já não deve abrir sozinha: chegou tarde e há capítulos para mostrar.
fn list_arrived_too_late(waited: Duration, has_chapters: bool) -> bool {
    has_chapters && waited > PENDING_LIST_MAX
}

/// A busca terminou. O que a pessoa pediu enquanto esperava acontece agora, se ela ainda está no vídeo.
fn delivered(app: &Rc<App>, id: &str, found: Result<Vec<yt_chapters::Chapter>, String>) {
    let fetch = match &found {
        Ok(chapters) => Fetch::Done(chapters_of(chapters)),
        Err(_) => Fetch::Failed,
    };
    let pending = with_known(|known| {
        let known = known.as_mut().filter(|known| known.id == id)?;
        let Fetch::Loading { pending } = &known.fetch else { return None };
        let pending = *pending;
        known.fetch = fetch;
        Some(pending)
    });
    // Outro vídeo tomou o lugar: o que chegou já não interessa.
    let Some(pending) = pending else { return };
    let Some(pending) = pending else { return };
    let still_playing = youtube_video_id(app.state.borrow().player().path.as_deref().unwrap_or_default()) == Some(id);
    match (found, pending) {
        (Err(_), _) => app.announce(tr("Não foi possível carregar os capítulos agora."), Notice::Errors),
        (Ok(_), _) if !still_playing => {}
        (Ok(_), Pending::Go(direction)) => app.go_to_chapter(direction),
        (Ok(chapters), Pending::List(asked_at)) => {
            if list_arrived_too_late(asked_at.elapsed(), !chapters.is_empty()) {
                app.announce(tr("Capítulos carregados. Ctrl+Alt+P abre a lista."), Notice::Progress);
            } else {
                app.choose_chapter();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(path: &str, live: bool, chapters: Vec<Chapter>) -> Player {
        Player { path: Some(path.to_owned()), live, chapters, ..Player::default() }
    }

    fn youtube(id: &str) -> String {
        format!("https://www.youtube.com/watch?v={id}")
    }

    #[test]
    fn the_file_chapters_come_first_and_the_cached_ones_fill_the_gap() {
        let own = vec![(0, "Do arquivo".to_owned())];
        let player = playing(&youtube("chapterfile"), false, own.clone());
        assert_eq!(chapters_for(&player), own);

        with_known(|known| {
            *known = Some(Known {
                id: "chaptercach".to_owned(),
                fetch: Fetch::Done(vec![(0, "Abertura".to_owned()), (60_000, "Parte um".to_owned())]),
            })
        });
        let cached = chapters_for(&playing(&youtube("chaptercach"), false, Vec::new()));
        assert_eq!(cached.len(), 2);
        // Outro vídeo, uma transmissão ao vivo ou algo que não é do YouTube não usam o que ficou.
        assert!(chapters_for(&playing(&youtube("otherthing_"), false, Vec::new())).is_empty());
        assert!(chapters_for(&playing(&youtube("chaptercach"), true, Vec::new())).is_empty());
        assert!(chapters_for(&playing("C:\\Musicas\\a.mp3", false, Vec::new())).is_empty());
        assert!(chapters_for(&Player::default()).is_empty());
    }

    #[test]
    fn the_youtube_chapters_become_milliseconds_in_order() {
        let found = [(90, "Segunda"), (0, "Primeira"), (-5, "Estranha")]
            .map(|(start_seconds, title)| yt_chapters::Chapter { title: title.into(), start_seconds });
        let chapters = chapters_of(&found);
        assert_eq!(chapters, [(0, "Primeira".to_owned()), (0, "Estranha".to_owned()), (90_000, "Segunda".to_owned())]);
    }

    #[test]
    fn only_youtube_com_videos_with_youtubejs_are_fetched_by_themselves() {
        assert!(automatic_allowed(&youtube("dQw4w9WgXcQ"), true));
        assert!(!automatic_allowed(&youtube("dQw4w9WgXcQ"), false));
        assert!(!automatic_allowed("https://music.youtube.com/watch?v=dQw4w9WgXcQ", true));
        assert!(!automatic_allowed("https://radio.example/stream", true));
    }

    #[test]
    fn a_request_waits_for_the_search_that_is_coming_and_asks_again_after_a_failure() {
        let known = |fetch| Some(Known { id: "dQw4w9WgXcQ".to_owned(), fetch });
        let next = Pending::Go(Direction::Next);
        let mut loading = known(Fetch::Loading { pending: None });
        assert_eq!(plan(&mut loading, "dQw4w9WgXcQ", next), Step::Waiting);
        // O último pedido é o que vale.
        let previous = Pending::Go(Direction::Previous);
        assert_eq!(plan(&mut loading, "dQw4w9WgXcQ", previous), Step::Waiting);
        assert_eq!(loading, known(Fetch::Loading { pending: Some(previous) }));
        assert_eq!(plan(&mut known(Fetch::Done(Vec::new())), "dQw4w9WgXcQ", next), Step::Known);
        assert_eq!(plan(&mut known(Fetch::Failed), "dQw4w9WgXcQ", next), Step::Fetch);
        assert_eq!(plan(&mut known(Fetch::Done(Vec::new())), "outroVideo__", next), Step::Fetch);
        assert_eq!(plan(&mut None, "dQw4w9WgXcQ", next), Step::Fetch);
    }

    #[test]
    fn a_list_asked_for_waits_too_and_replaces_an_earlier_request() {
        let known = |fetch| Some(Known { id: "dQw4w9WgXcQ".to_owned(), fetch });
        let list = Pending::List(Instant::now());
        let mut loading = known(Fetch::Loading { pending: Some(Pending::Go(Direction::Next)) });
        assert_eq!(plan(&mut loading, "dQw4w9WgXcQ", list), Step::Waiting);
        assert_eq!(loading, known(Fetch::Loading { pending: Some(list) }));
        // Capítulos já conhecidos: a lista abre na hora, sem nada a esperar.
        assert_eq!(plan(&mut known(Fetch::Done(Vec::new())), "dQw4w9WgXcQ", list), Step::Known);
        assert_eq!(plan(&mut known(Fetch::Failed), "dQw4w9WgXcQ", list), Step::Fetch);
    }

    #[test]
    fn a_list_that_arrives_after_ten_seconds_does_not_open_by_itself() {
        let ten = Duration::from_secs(10);
        assert!(!list_arrived_too_late(Duration::from_secs(2), true));
        assert!(!list_arrived_too_late(ten, true));
        assert!(list_arrived_too_late(ten + Duration::from_millis(1), true));
        // Sem capítulos não há lista a abrir: a mensagem de "não tem capítulos" vale a qualquer hora.
        assert!(!list_arrived_too_late(Duration::from_secs(60), false));
    }

    #[test]
    fn a_live_stream_has_no_chapters_to_look_for() {
        assert!(video_of(&playing(&youtube("dQw4w9WgXcQ"), true, Vec::new())).is_none());
        assert_eq!(
            video_of(&playing(&youtube("dQw4w9WgXcQ"), false, Vec::new())),
            Some(("dQw4w9WgXcQ".to_owned(), youtube("dQw4w9WgXcQ")))
        );
    }
}
