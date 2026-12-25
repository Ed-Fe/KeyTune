//! A sessão AutoDJ vista como dados da playlist: origem, restantes, pausa e a
//! fila preparada. Nada aqui toca a tela (`frames/autodj.py`, parte das sessões).

use std::collections::HashSet;

use keytune_core::i18n::tr;
use keytune_core::paths::display_name;
use keytune_core::playlist::{Direction, Playlist};
use keytune_core::tr;
use serde_json::Value;

/// Quantas faixas a sessão mantém preparadas à frente da atual.
pub const QUEUE_SIZE: usize = 5;
/// Quantas candidatas a sessão tenta analisar de cada vez.
pub const MAX_CANDIDATES: usize = 8;
/// Quantas faixas seguintes uma transição avalia fora de uma sessão.
pub const TRANSITION_CANDIDATES: usize = 6;
/// Quantas faixas tocadas a sessão lembra.
const HISTORY_LIMIT: usize = 50;

pub fn is_session(playlist: &Playlist) -> bool {
    playlist.carried("autodj_session").and_then(Value::as_bool).unwrap_or(false)
}

fn texts(playlist: &Playlist, key: &str) -> Vec<String> {
    let items = playlist.carried(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    items.iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn set_texts(playlist: &mut Playlist, key: &str, items: &[String]) {
    playlist.set_carried(key, Value::from(items.to_vec()));
}

pub fn remaining(playlist: &Playlist) -> Vec<String> {
    texts(playlist, "autodj_remaining_items")
}

pub fn set_remaining(playlist: &mut Playlist, items: &[String]) {
    set_texts(playlist, "autodj_remaining_items", items);
}

pub fn source_title(playlist: &Playlist) -> Option<String> {
    playlist.carried("autodj_source_title").and_then(Value::as_str).filter(|title| !title.is_empty()).map(str::to_owned)
}

pub fn is_paused(playlist: &Playlist) -> bool {
    playlist.carried("autodj_preparation_paused").and_then(Value::as_bool).unwrap_or(false)
}

pub fn set_paused(playlist: &mut Playlist, paused: bool) {
    playlist.set_carried("autodj_preparation_paused", Value::Bool(paused));
}

/// Anota a faixa que acabou de sair do lugar de "atual".
pub fn remember_played(playlist: &mut Playlist, path: &str) {
    let mut history = texts(playlist, "autodj_history");
    history.push(path.to_owned());
    let excess = history.len().saturating_sub(HISTORY_LIMIT);
    history.drain(..excess);
    set_texts(playlist, "autodj_history", &history);
}

/// O que está em andamento e faz esperar antes de começar uma sessão.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Busy {
    /// Os recursos adicionais (o FFmpeg) estão sendo instalados.
    pub installing: bool,
    /// Ainda estão chegando itens para a playlist à vista (uma pasta ou playlist sendo lida).
    pub loading: bool,
}

/// Por que a sessão não pode começar, ou `None` se pode.
pub fn start_error(
    enabled: bool,
    own_enabled: Option<bool>,
    source: Option<&Playlist>,
    busy: Busy,
) -> Option<String> {
    if !enabled {
        return Some(if own_enabled == Some(false) {
            tr("O AutoDJ está desligado nesta playlist. Mude em Reprodução, AutoDJ desta playlist.")
        } else {
            tr("O AutoDJ está desativado. Ative em Preferências, Recursos adicionais.")
        });
    }
    if busy.installing {
        return Some(tr("Os recursos adicionais do AutoDJ estão sendo instalados. Aguarde a instalação terminar."));
    }
    let Some(source) = source.filter(|source| !source.is_folder_tab()) else {
        return Some(tr("Abra uma playlist comum para iniciar uma sessão AutoDJ."));
    };
    if busy.loading {
        return Some(tr("A playlist ainda está carregando. Aguarde e tente novamente."));
    }
    if is_session(source) {
        return Some(tr("Esta playlist já é uma sessão AutoDJ. Abra outra playlist para iniciar uma nova sessão."));
    }
    match source.len() {
        0 => Some(tr("A playlist atual está vazia. Adicione pelo menos duas faixas para iniciar o AutoDJ.")),
        1 => Some(tr("A playlist precisa ter pelo menos duas faixas para iniciar o AutoDJ.")),
        _ => None,
    }
}

/// Monta a sessão numa playlist vazia: só a faixa de partida, o resto fica à espera.
pub fn begin(session: &mut Playlist, source: &Playlist) {
    let items = source.items().to_vec();
    let labels = source.labels().to_vec();
    let seed = source.current_index().filter(|index| *index < items.len()).unwrap_or(0);
    let rest: Vec<String> = items[seed + 1..].iter().chain(&items[..seed]).cloned().collect();
    session.title = tr!("AutoDJ — {title}", title = source.title);
    session.set_items(vec![items[seed].clone()], Some(vec![labels[seed].clone()]), Some(0));
    // A sessão segue o AutoDJ da playlist de onde saiu.
    session.autodj = source.autodj.clone();
    session.set_carried("autodj_session", Value::Bool(true));
    session.set_carried("autodj_source_title", Value::from(source.title.clone()));
    set_texts(session, "autodj_source_items", &items);
    set_texts(session, "autodj_source_labels", &labels);
    set_remaining(session, &rest);
    set_texts(session, "autodj_history", &[]);
    set_paused(session, false);
    session.clear_autodj_next();
    session.set_shuffle(false);
    session.set_repeat_mode("off");
}

/// Encerra a sessão e deixa a sequência preparada como uma playlist comum.
pub fn end(playlist: &mut Playlist) {
    let title = source_title(playlist);
    playlist.set_carried("autodj_session", Value::Bool(false));
    set_remaining(playlist, &[]);
    set_texts(playlist, "autodj_source_items", &[]);
    set_texts(playlist, "autodj_source_labels", &[]);
    set_texts(playlist, "autodj_history", &[]);
    set_paused(playlist, false);
    playlist.clear_autodj_next();
    playlist.set_carried("autodj_source_title", Value::Null);
    if let Some(title) = title {
        playlist.title = tr!("Sequência AutoDJ — {title}", title = title);
    }
}

/// O nome da faixa na playlist de origem.
pub fn source_label(playlist: &Playlist, path: &str) -> String {
    let (items, labels) = (texts(playlist, "autodj_source_items"), texts(playlist, "autodj_source_labels"));
    items
        .iter()
        .zip(&labels)
        .find(|(item, _)| item.as_str() == path)
        .map_or_else(|| display_name(path).to_owned(), |(_, label)| label.clone())
}

/// O artista de um rótulo "Artista — Título", ou nada.
pub fn artist_from_label(label: &str) -> String {
    let label = label.trim();
    label.split_once(" — ").map(|(artist, _)| artist.trim().to_owned()).unwrap_or_default()
}

pub fn source_artist(playlist: &Playlist, path: &str) -> String {
    artist_from_label(&source_label(playlist, path))
}

/// O artista de uma faixa da playlist, pelo nome que a lista mostra.
pub fn artist_of(playlist: &Playlist, path: &str) -> String {
    playlist
        .index_of(path)
        .and_then(|index| playlist.labels().get(index))
        .map(|label| artist_from_label(label))
        .unwrap_or_default()
}

/// Os artistas das últimas faixas, até a atual.
pub fn recent_artists(playlist: &Playlist, limit: usize) -> Vec<String> {
    let Some(current) = playlist.current_index() else { return Vec::new() };
    let first = (current + 1).saturating_sub(limit);
    (first..=current)
        .filter_map(|index| playlist.items().get(index))
        .map(|path| artist_of(playlist, path))
        .filter(|artist| !artist.is_empty())
        .collect()
}

/// As faixas que já estão na fila, depois da atual.
pub fn prepared(playlist: &Playlist) -> Vec<String> {
    let first = playlist.current_index().map_or(0, |current| current + 1);
    playlist.items().get(first..).unwrap_or_default().to_vec()
}

/// Quantas faixas faltam para a fila ficar cheia.
pub fn needed(playlist: &Playlist) -> usize {
    QUEUE_SIZE.saturating_sub(prepared(playlist).len())
}

/// Junta ao fim da playlist faixas ainda fora dela e tira das restantes tudo o que já está lá.
pub fn append(playlist: &mut Playlist, paths: Option<&[String]>, count: Option<usize>) -> Vec<String> {
    if count == Some(0) {
        return Vec::new();
    }
    let available = paths.map_or_else(|| remaining(playlist), <[String]>::to_vec);
    let mut unavailable: HashSet<String> = playlist.items().iter().cloned().collect();
    let mut selected = Vec::new();
    for path in available {
        if path.is_empty() || unavailable.contains(&path) {
            continue;
        }
        unavailable.insert(path.clone());
        selected.push(path);
        if count.is_some_and(|limit| selected.len() >= limit) {
            break;
        }
    }
    // Um item repetido na origem não pode voltar à fila: a playlist guarda cada caminho uma vez.
    let rest: Vec<String> = remaining(playlist).into_iter().filter(|path| !unavailable.contains(path)).collect();
    set_remaining(playlist, &rest);
    if !selected.is_empty() {
        let added: Vec<(String, Option<String>)> =
            selected.iter().map(|path| (path.clone(), Some(source_label(playlist, path)))).collect();
        playlist.append(added);
    }
    selected
}

/// Tira da fila preparada (depois da atual) as faixas pedidas. `false` se nenhuma estava lá.
pub fn remove_prepared(playlist: &mut Playlist, paths: &[String]) -> bool {
    let current = playlist.current_path().map(str::to_owned);
    let removable: HashSet<&str> =
        paths.iter().map(String::as_str).filter(|path| Some(*path) != current.as_deref()).collect();
    let first = playlist.current_index().map_or(0, |index| index + 1);
    let indexes: Vec<usize> =
        (first..playlist.len()).filter(|index| removable.contains(playlist.items()[*index].as_str())).collect();
    if indexes.is_empty() {
        return false;
    }
    let removed = playlist.remove(&indexes);
    playlist.clear_autodj_next();
    removed
}

/// Junta músicas escolhidas à sessão. Devolve só as novas.
pub fn add_media(playlist: &mut Playlist, paths: &[String], is_audio: &dyn Fn(&str) -> bool) -> Vec<String> {
    let known: HashSet<String> = texts(playlist, "autodj_source_items").into_iter().collect();
    let mut seen = HashSet::new();
    let added: Vec<String> = paths
        .iter()
        .filter(|path| !known.contains(*path) && is_audio(path) && seen.insert((*path).clone()))
        .cloned()
        .collect();
    if added.is_empty() {
        return added;
    }
    let mut source = texts(playlist, "autodj_source_items");
    let mut labels = texts(playlist, "autodj_source_labels");
    source.extend(added.iter().cloned());
    labels.extend(added.iter().map(|path| display_name(path).to_owned()));
    set_texts(playlist, "autodj_source_items", &source);
    set_texts(playlist, "autodj_source_labels", &labels);
    let mut rest = remaining(playlist);
    rest.extend(added.iter().cloned());
    set_remaining(playlist, &rest);
    added
}

/// As faixas que a transição avalia para vir depois da atual.
pub fn candidate_paths(playlist: &Playlist, limit: usize, is_audio: &dyn Fn(&str) -> bool) -> Vec<String> {
    let wrap = playlist.repeat_mode() == keytune_core::constants::REPEAT_ALL;
    if playlist.queue().next().is_some() {
        return playlist.peek(Direction::Next, wrap).into_iter().collect();
    }
    if is_session(playlist) {
        return playlist.peek(Direction::Next, false).into_iter().collect();
    }
    let current = playlist.current_path().map(str::to_owned);
    let mut copy = playlist.clone();
    let mut found: Vec<String> = Vec::new();
    for _ in 0..playlist.len() {
        let Some(path) = copy.advance(Direction::Next, wrap).map(str::to_owned) else { break };
        if Some(&path) != current.as_ref() && is_audio(&path) && !found.contains(&path) {
            found.push(path);
        }
        if found.len() >= limit {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(names: &[&str]) -> Playlist {
        let mut playlist = Playlist::new("Origem");
        let items: Vec<String> = names.iter().map(|name| format!("C:/musicas/{name}.mp3")).collect();
        let labels: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        playlist.set_items(items, Some(labels), Some(0));
        playlist
    }

    fn started(names: &[&str], seed: usize) -> Playlist {
        let mut source = playlist(names);
        source.select(seed);
        let mut session = Playlist::new("nova");
        begin(&mut session, &source);
        session
    }

    fn path(name: &str) -> String {
        format!("C:/musicas/{name}.mp3")
    }

    #[test]
    fn a_session_starts_with_only_the_seed_and_the_rest_waits() {
        let session = started(&["a", "b", "c", "d"], 2);
        assert!(is_session(&session));
        assert_eq!(session.title, "AutoDJ — Origem");
        assert_eq!(session.items(), [path("c")]);
        assert_eq!(remaining(&session), [path("d"), path("a"), path("b")]);
        assert_eq!(source_title(&session).as_deref(), Some("Origem"));
        assert!(!is_paused(&session));
        assert_eq!(session.repeat_mode(), "off");
        assert!(!session.shuffle());
    }

    #[test]
    fn the_session_round_trips_through_the_saved_playlist() {
        let session = started(&["a", "b", "c"], 0);
        let restored = Playlist::from_value(&session.to_value());
        assert!(is_session(&restored));
        assert_eq!(remaining(&restored), remaining(&session));
        assert_eq!(source_label(&restored, &path("b")), "b");
    }

    #[test]
    fn a_session_cannot_start_in_the_wrong_places() {
        let source = playlist(&["a", "b"]);
        let idle = Busy::default();
        assert_eq!(start_error(true, None, Some(&source), idle), None);
        assert!(
            start_error(false, Some(false), Some(&source), idle)
                .unwrap()
                .starts_with("O AutoDJ está desligado nesta playlist.")
        );
        assert!(start_error(false, None, Some(&source), idle).unwrap().starts_with("O AutoDJ está desativado."));
        assert!(start_error(true, None, None, idle).unwrap().starts_with("Abra uma playlist comum"));
        assert!(
            start_error(true, None, Some(&playlist(&[])), idle).unwrap().starts_with("A playlist atual está vazia.")
        );
        assert!(
            start_error(true, None, Some(&playlist(&["a"])), idle).unwrap().starts_with("A playlist precisa ter")
        );
        let running = started(&["a", "b"], 0);
        assert!(start_error(true, None, Some(&running), idle).unwrap().starts_with("Esta playlist já é uma sessão"));
    }

    #[test]
    fn a_session_waits_for_the_installation_and_for_the_playlist_to_finish_loading() {
        let source = playlist(&["a", "b"]);
        let loading = Busy { loading: true, ..Busy::default() };
        assert_eq!(
            start_error(true, None, Some(&source), loading).as_deref(),
            Some("A playlist ainda está carregando. Aguarde e tente novamente.")
        );
        let installing = Busy { installing: true, ..Busy::default() };
        assert!(start_error(true, None, Some(&source), installing).unwrap().starts_with("Os recursos adicionais"));
        // Desligado vem antes; sem playlist comum, não adianta falar de carregamento.
        assert!(start_error(false, None, Some(&source), loading).unwrap().starts_with("O AutoDJ está desativado."));
        assert!(start_error(true, None, None, loading).unwrap().starts_with("Abra uma playlist comum"));
    }

    #[test]
    fn appending_takes_from_the_remaining_and_skips_what_is_already_there() {
        let mut session = started(&["a", "b", "c", "d", "e"], 0);
        assert_eq!(append(&mut session, None, Some(2)), [path("b"), path("c")]);
        assert_eq!(session.items(), [path("a"), path("b"), path("c")]);
        assert_eq!(remaining(&session), [path("d"), path("e")]);
        assert_eq!(session.labels()[1], "b");
        // O que a análise escolheu entra, e some das restantes.
        assert_eq!(append(&mut session, Some(&[path("e"), path("b")]), None), [path("e")]);
        assert_eq!(remaining(&session), [path("d")]);
        assert!(append(&mut session, None, Some(0)).is_empty());
    }

    #[test]
    fn the_queue_is_topped_up_to_five() {
        let mut session = started(&["a", "b", "c", "d", "e", "f", "g"], 0);
        assert_eq!(needed(&session), 5);
        append(&mut session, None, Some(3));
        assert_eq!(prepared(&session).len(), 3);
        assert_eq!(needed(&session), 2);
        append(&mut session, None, None);
        assert_eq!(needed(&session), 0);
    }

    #[test]
    fn prepared_tracks_can_be_removed_but_never_the_current_one() {
        let mut session = started(&["a", "b", "c", "d"], 0);
        append(&mut session, None, None);
        assert!(!remove_prepared(&mut session, &[path("a")]));
        assert!(remove_prepared(&mut session, &[path("b"), path("c")]));
        assert_eq!(session.items(), [path("a"), path("d")]);
        assert_eq!(session.current_path(), Some(path("a").as_str()));
    }

    #[test]
    fn music_added_to_the_session_is_new_and_audio() {
        let mut session = started(&["a", "b"], 0);
        let is_audio = |path: &str| path.ends_with(".mp3");
        let added = add_media(&mut session, &[path("b"), path("x"), path("x"), "C:/v/y.mp4".to_owned()], &is_audio);
        assert_eq!(added, [path("x")]);
        assert_eq!(remaining(&session), [path("b"), path("x")]);
        assert_eq!(source_label(&session, &path("x")), "x.mp3");
        assert!(add_media(&mut session, &[path("x")], &is_audio).is_empty());
    }

    #[test]
    fn ending_keeps_the_prepared_tracks_as_a_plain_playlist() {
        let mut session = started(&["a", "b", "c"], 0);
        append(&mut session, None, Some(1));
        end(&mut session);
        assert!(!is_session(&session));
        assert_eq!(session.title, "Sequência AutoDJ — Origem");
        assert_eq!(session.items().len(), 2);
        assert!(remaining(&session).is_empty());
        assert_eq!(source_title(&session), None);
    }

    #[test]
    fn artists_come_from_the_label_before_the_dash() {
        assert_eq!(artist_from_label("Anitta — Envolver"), "Anitta");
        assert_eq!(artist_from_label("Sem artista"), "");
        let mut playlist = Playlist::new("x");
        playlist.set_items(
            vec![path("1"), path("2"), path("3"), path("4")],
            Some(vec!["A — um".into(), "B — dois".into(), "dois sem".into(), "C — quatro".into()]),
            Some(3),
        );
        assert_eq!(recent_artists(&playlist, 3), ["B", "C"]);
        playlist.select(2);
        assert_eq!(recent_artists(&playlist, 3), ["A", "B"]);
        assert_eq!(artist_of(&playlist, &path("2")), "B");
    }

    #[test]
    fn candidates_follow_the_playback_order_and_skip_video() {
        let is_audio = |path: &str| path.ends_with(".mp3");
        let mut playlist = Playlist::new("x");
        let items = vec![path("a"), "C:/v/b.mp4".to_owned(), path("c"), path("d")];
        playlist.set_items(items, None, Some(0));
        assert_eq!(candidate_paths(&playlist, 6, &is_audio), [path("c"), path("d")]);
        assert_eq!(candidate_paths(&playlist, 1, &is_audio), [path("c")]);
        playlist.set_repeat_mode("all");
        playlist.select(2);
        assert_eq!(candidate_paths(&playlist, 6, &is_audio), [path("d"), path("a")]);
    }

    #[test]
    fn a_session_offers_only_the_next_track_and_so_does_a_queue() {
        let is_audio = |_: &str| true;
        let mut session = started(&["a", "b", "c"], 0);
        append(&mut session, None, None);
        assert_eq!(candidate_paths(&session, 6, &is_audio), [path("b")]);
        let mut plain = playlist(&["a", "b", "c"]);
        plain.enqueue(&path("c"), None);
        assert_eq!(candidate_paths(&plain, 6, &is_audio), [path("c")]);
    }

    #[test]
    fn the_history_keeps_the_last_fifty() {
        let mut session = started(&["a", "b"], 0);
        for number in 0..60 {
            remember_played(&mut session, &format!("x{number}"));
        }
        let history = texts(&session, "autodj_history");
        assert_eq!((history.len(), history[0].as_str()), (50, "x10"));
    }
}
