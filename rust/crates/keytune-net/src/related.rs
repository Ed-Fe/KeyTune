//! O que tocar depois de um vídeo: a rádio do YouTube Music ou, num vídeo do
//! YouTube comum, os que o próprio YouTube sugere. A rádio só entende músicas.

use std::collections::HashSet;

use keytune_core::bookmarks::youtube_video_id;

use crate::account::Account;
use crate::http::{Error, Result};
use crate::youtube::Video;
use crate::{PAGE_SIZE, music, youtubejs};

/// Quantas vezes se busca de novo quando só vêm faixas já conhecidas.
const ATTEMPTS: usize = 3;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Related {
    pub items: Vec<Video>,
    /// Por onde a rádio continua, para a próxima busca não repetir as mesmas.
    pub next: Option<String>,
}

pub fn is_music(link: &str) -> bool {
    link.contains("://music.youtube.com/")
}

/// Faixas novas a partir de `seeds`, na ordem: se a rádio da primeira só tem o que
/// já se conhece, a seguinte é tentada. `next` continua uma rádio anterior.
pub fn find(
    seeds: &[String],
    next: Option<String>,
    known: HashSet<String>,
    account: Option<&Account>,
) -> Result<Related> {
    collect(seeds, next, known, |link, next| {
        if is_music(link) {
            let id = youtube_video_id(link).unwrap_or_default();
            music::radio(id, next)
        } else {
            youtubejs::related(link, account).map(|items| (items, None)).map_err(Error::Network)
        }
    })
}

fn collect(
    seeds: &[String],
    mut next: Option<String>,
    mut known: HashSet<String>,
    mut fetch: impl FnMut(&str, Option<&str>) -> Result<(Vec<Video>, Option<String>)>,
) -> Result<Related> {
    known.extend(seeds.iter().take(1).filter_map(|link| youtube_video_id(link)).map(str::to_owned));
    let mut seeds = seeds.iter();
    let mut seed = seeds.next();
    for _ in 0..ATTEMPTS {
        let Some(link) = seed else { break };
        let continued = next.take();
        let (found, following) = match fetch(link, continued.as_deref()) {
            // A continuação pode ter vencido: abre uma rádio nova com a mesma faixa.
            Err(_) if continued.is_some() => continue,
            answer => answer?,
        };
        let items: Vec<Video> =
            found.into_iter().filter(|video| known.insert(video.id.clone())).take(PAGE_SIZE).collect();
        if !items.is_empty() {
            return Ok(Related { items, next: following });
        }
        // Esgotada a continuação, a mesma faixa ainda pode abrir outra rádio.
        if continued.is_none() {
            seed = seeds.next();
        }
    }
    Ok(Related::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> Video {
        Video { id: id.into(), title: id.into(), channel: String::new(), duration_ms: 0, music: true }
    }

    fn link(id: &str) -> String {
        format!("https://music.youtube.com/watch?v={id}")
    }

    #[test]
    fn only_new_tracks_come_back() {
        let (seed, old, new) = ("aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc");
        let known = HashSet::from([old.to_owned()]);
        let answer =
            |_: &str, _: Option<&str>| Ok((vec![video(seed), video(old), video(new), video(new)], Some("2".into())));
        let found = collect(&[link(seed)], None, known, answer).unwrap();
        assert_eq!(found, Related { items: vec![video(new)], next: Some("2".into()) });
    }

    #[test]
    fn another_seed_is_tried_when_nothing_is_new() {
        let (last, earlier, new) = ("aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc");
        let mut asked = Vec::new();
        let known = HashSet::from([earlier.to_owned()]);
        let found = collect(&[link(last), link(earlier)], Some("velha".into()), known, |seed, next| {
            asked.push((seed.to_owned(), next.map(str::to_owned)));
            if next.is_some() {
                return Err(Error::Status(400));
            }
            Ok((vec![video(if seed == link(last) { earlier } else { new })], None))
        });
        assert_eq!(found.unwrap().items, [video(new)]);
        assert_eq!(asked, [(link(last), Some("velha".to_owned())), (link(last), None), (link(earlier), None)]);
    }

    #[test]
    fn failures_and_empty_answers_end_the_search() {
        assert!(collect(&[link("aaaaaaaaaaa")], None, HashSet::new(), |_, _| Err(Error::Status(500))).is_err());
        let found = collect(&[link("aaaaaaaaaaa")], None, HashSet::new(), |_, _| Ok((Vec::new(), None)));
        assert_eq!(found, Ok(Related::default()));
    }
}
