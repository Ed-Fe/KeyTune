//! Retomada dos vídeos do YouTube a partir da barra de progresso da conta (`resume_hints.py`).
//!
//! As listas do YouTube mostram até onde a conta assistiu cada vídeo. A posição vale uma vez, na
//! próxima vez que o vídeo começar a tocar a partir da lista, e só nas mesmas condições da retomada
//! comum (vídeo longo o bastante e longe das pontas), para que uma música nunca recomece no meio.
//! Depois que o vídeo toca no KeyTube, a barra antiga da lista deixa de valer: daí em diante quem sabe
//! onde ele parou é a biblioteca.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};

use keytune_core::bookmarks::youtube_video_id;
use keytune_library::should_remember;
use keytune_net::youtube::Video;

use crate::app::App;

#[derive(Default)]
struct Hints {
    /// Onde retomar cada vídeo, em milissegundos.
    positions: HashMap<String, i64>,
    /// Os vídeos que já começaram a tocar nesta sessão.
    played: HashSet<String>,
    /// Os começos, em ms, dos capítulos que a pessoa escolheu para cada vídeo, na ordem em que os escolheu.
    /// Vários capítulos do mesmo vídeo têm o mesmo endereço, então formam uma fila: cada começo do vídeo
    /// gasta o mais antigo, como o `_youtube_chapter_starts` do Python.
    chapters: HashMap<String, VecDeque<i64>>,
}

thread_local! {
    static HINTS: RefCell<Hints> = RefCell::new(Hints::default());
}

/// Se retomar `position_ms` de um vídeo de `duration_ms` segue as regras de retomada: ligada, vídeo
/// longo o bastante e longe das pontas.
fn is_useful(position_ms: i64, duration_ms: i64, enabled: bool, minimum_ms: i64, edge_ms: i64) -> bool {
    enabled && should_remember(position_ms, duration_ms, minimum_ms, edge_ms)
}

/// Guarda onde retomar `video`, que a lista mostrou parado em `resume_seconds`, se vale retomar.
pub fn remember(app: &App, video: &Video, resume_seconds: u64) {
    if resume_seconds == 0 || video.music {
        return;
    }
    let position_ms = i64::try_from(resume_seconds.saturating_mul(1000)).unwrap_or(0);
    let useful = {
        let state = app.state.borrow();
        let settings = &state.settings;
        is_useful(
            position_ms,
            video.duration_ms,
            settings.bool("smart_library_resume_enabled"),
            settings.int("smart_library_resume_minimum_minutes") * 60_000,
            settings.int("smart_library_resume_edge_seconds") * 1000,
        )
    };
    if !useful {
        return;
    }
    HINTS.with(|hints| {
        let mut hints = hints.borrow_mut();
        // Já tocou nesta sessão: a barra da lista pode ser de antes disso.
        if !hints.played.contains(&video.id) {
            hints.positions.insert(video.id.clone(), position_ms);
        }
    });
}

/// Guarda o começo do capítulo que a pessoa escolheu no vídeo `video_id`: vale mesmo num vídeo curto ou
/// que já tocou, porque escolher um capítulo é um pedido explícito.
pub fn remember_chapter(video_id: &str, start_seconds: i64) {
    let start_ms = start_seconds.max(0).saturating_mul(1000);
    HINTS.with(|hints| hints.borrow_mut().chapters.entry(video_id.to_owned()).or_default().push_back(start_ms));
}

/// Se o vídeo `path` vai começar num capítulo escolhido: então nada de passagem (crossfade) do começo.
pub fn chapter_pending(path: &str) -> bool {
    let Some(id) = youtube_video_id(path) else { return false };
    HINTS.with(|hints| hints.borrow().chapters.get(id).is_some_and(|queue| !queue.is_empty()))
}

/// O começo do capítulo escolhido para `path`, em ms, que é gasto: o mais antigo da fila do vídeo. O
/// capítulo manda sobre qualquer outra posição, e a dica da barra da lista é gasta junto.
pub fn take_chapter(path: &str) -> Option<i64> {
    let id = youtube_video_id(path)?;
    let start = HINTS.with(|hints| {
        let mut hints = hints.borrow_mut();
        let queue = hints.chapters.get_mut(id)?;
        let start = queue.pop_front();
        if queue.is_empty() {
            hints.chapters.remove(id);
        }
        start
    })?;
    take(path);
    Some(start)
}

/// A posição de retomada do vídeo `path`, ou 0. Chamar sempre que ele começa a tocar: a dica vale uma
/// vez só, e o vídeo fica marcado como tocado para que uma lista antiga não a traga de volta.
pub fn take(path: &str) -> i64 {
    let Some(id) = youtube_video_id(path) else { return 0 };
    HINTS.with(|hints| {
        let mut hints = hints.borrow_mut();
        hints.played.insert(id.to_owned());
        hints.positions.remove(id).unwrap_or(0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    fn put(id: &str, position_ms: i64) {
        HINTS.with(|hints| hints.borrow_mut().positions.insert(id.to_owned(), position_ms));
    }

    #[test]
    fn only_long_videos_far_from_the_edges_are_worth_resuming() {
        let (minimum, edge) = (5 * MINUTE, 30_000);
        assert!(is_useful(20 * MINUTE, 60 * MINUTE, true, minimum, edge));
        // Uma música não recomeça no meio.
        assert!(!is_useful(90_000, 3 * MINUTE, true, minimum, edge));
        // Nas pontas, tanto faz.
        assert!(!is_useful(10_000, 60 * MINUTE, true, minimum, edge));
        assert!(!is_useful(60 * MINUTE - 10_000, 60 * MINUTE, true, minimum, edge));
        // Com a retomada desligada, nada.
        assert!(!is_useful(20 * MINUTE, 60 * MINUTE, false, minimum, edge));
        assert!(!is_useful(0, 60 * MINUTE, true, minimum, edge));
    }

    #[test]
    fn a_hint_is_used_once_by_any_address_of_the_video() {
        put("hintvideo01", 754_000);
        assert_eq!(take("https://www.youtube.com/watch?v=hintvideo01"), 754_000);
        assert_eq!(take("https://music.youtube.com/watch?v=hintvideo01"), 0);
    }

    #[test]
    fn a_video_that_already_played_gets_no_new_hint() {
        assert_eq!(take("https://www.youtube.com/watch?v=hintvideo02"), 0);
        HINTS.with(|hints| {
            let hints = hints.borrow();
            assert!(hints.played.contains("hintvideo02"));
        });
    }

    #[test]
    fn the_chapters_chosen_are_spent_in_the_order_they_were_chosen() {
        let path = "https://www.youtube.com/watch?v=chapvideo01";
        assert!(!chapter_pending(path));
        remember_chapter("chapvideo01", 65);
        remember_chapter("chapvideo01", 125);
        assert!(chapter_pending(path));
        assert!(chapter_pending("https://music.youtube.com/watch?v=chapvideo01"));
        // Cada começo do vídeo gasta um, do mais antigo ao mais novo, por qualquer endereço do vídeo.
        assert_eq!(take_chapter("https://music.youtube.com/watch?v=chapvideo01"), Some(65_000));
        assert!(chapter_pending(path));
        assert_eq!(take_chapter(path), Some(125_000));
        assert!(!chapter_pending(path));
        assert_eq!(take_chapter(path), None);
        // O começo do vídeo também é um capítulo escolhido.
        remember_chapter("chapvideo01", 0);
        assert_eq!(take_chapter(path), Some(0));
    }

    #[test]
    fn a_chosen_chapter_spends_the_hint_of_the_list_too() {
        put("chapvideo02", 754_000);
        remember_chapter("chapvideo02", 30);
        assert_eq!(take_chapter("https://www.youtube.com/watch?v=chapvideo02"), Some(30_000));
        assert_eq!(take("https://www.youtube.com/watch?v=chapvideo02"), 0);
    }

    #[test]
    fn what_is_not_a_video_has_no_chapter() {
        assert!(!chapter_pending("C:\\Musicas\\a.mp3"));
        assert_eq!(take_chapter("https://radio.example/stream"), None);
    }

    #[test]
    fn what_is_not_a_video_has_no_hint() {
        assert_eq!(take("C:\\Musicas\\a.mp3"), 0);
        assert_eq!(take("https://radio.example/stream"), 0);
    }
}
