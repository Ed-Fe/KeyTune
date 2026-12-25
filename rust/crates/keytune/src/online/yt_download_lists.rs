//! Baixar playlists e álbuns achados no KeyTube: cada um vai inteiro para uma subpasta com o nome
//! dele (`download_youtube_music_search_selection` do Python).

use std::collections::HashSet;

use keytune_core::i18n::tr;
use keytune_net::account::Account;
use keytune_net::music::List;
use keytune_net::youtube::{Source, Video};
use keytune_tasks::download::{Item as Download, folder_name};
use keytune_tasks::names::unique_stem as unique_folder_name;

use super::{Folder, Item};
use crate::yt_playlist_link;

/// De onde se leem as faixas de uma lista.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Origin {
    Music(List),
    Videos(Source),
}

/// Uma linha da seleção que vai para o download.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pick {
    /// Uma mídia só, que vai direto para a pasta de destino.
    Single { url: String, title: String },
    /// Uma playlist ou um álbum, baixado inteiro numa subpasta.
    List { origin: Origin, title: String },
}

/// De onde se leem as faixas, se a linha é uma playlist ou um álbum, e o nome dela.
pub(crate) fn origin_of(item: &Item) -> Option<(Origin, &str)> {
    match item {
        Item::Folder { folder: Folder::Tracks(list @ (List::Playlist(_) | List::Album(_))), title, .. } => {
            Some((Origin::Music(list.clone()), title))
        }
        Item::Folder { folder: Folder::Videos(source @ Source::List(link)), title, .. } if link.contains("list=") => {
            Some((Origin::Videos(source.clone()), title))
        }
        _ => None,
    }
}

/// O que cada linha selecionada vira. Só entra o que dá para baixar.
pub(crate) fn picks(items: &[Item]) -> Vec<Pick> {
    let pick = |item: &Item| match origin_of(item) {
        Some((origin, title)) => Some(Pick::List { origin, title: title.to_owned() }),
        None => item.media().map(|(url, title)| Pick::Single { url, title }),
    };
    items.iter().filter_map(pick).collect()
}

/// Se a seleção tem alguma playlist ou álbum.
pub(crate) fn has_lists(picks: &[Pick]) -> bool {
    picks.iter().any(|pick| matches!(pick, Pick::List { .. }))
}

/// Quantas playlists e álbuns a seleção tem, e o nome do primeiro.
pub(crate) fn list_count(picks: &[Pick]) -> (usize, String) {
    let titles: Vec<&str> = picks
        .iter()
        .filter_map(|pick| if let Pick::List { title, .. } = pick { Some(title.as_str()) } else { None })
        .collect();
    (titles.len(), titles.first().copied().unwrap_or_default().to_owned())
}

/// Os itens a baixar das faixas de uma lista, na pasta `folder`: cada um sabe o lugar que tem na lista.
/// No YouTube Music o artista e o título vêm separados; no YouTube só vale o título.
pub(crate) fn list_items(videos: &[Video], folder: &str, playlist: &str) -> Vec<Download> {
    let size = videos.len();
    let item = |(index, video): (usize, &Video)| {
        let artist = video.channel.trim();
        let known = video.music && !artist.is_empty();
        Download {
            url: video.url(),
            title: yt_playlist_link::label_of(video),
            folder: folder.to_owned(),
            position: index + 1,
            playlist_size: size,
            playlist: playlist.to_owned(),
            artist: if known { artist.to_owned() } else { String::new() },
            name_title: if known { video.title.clone() } else { String::new() },
        }
    };
    videos.iter().enumerate().map(item).collect()
}

/// Lê as faixas de cada lista da seleção e monta os itens a baixar, na ordem da seleção. Roda fora da
/// tela. Uma lista vazia fica de fora; sem nenhuma faixa no fim, é um erro.
pub(crate) fn expand(picks: Vec<Pick>, account: Option<&Account>) -> Result<Vec<Download>, String> {
    let mut items = Vec::new();
    let mut used = HashSet::new();
    for pick in picks {
        match pick {
            Pick::Single { url, title } => items.push(Download { url, title, ..Download::default() }),
            Pick::List { origin, title } => {
                let videos = match &origin {
                    Origin::Music(list) => yt_playlist_link::music_tracks(list, account)?,
                    Origin::Videos(source) => yt_playlist_link::listed_videos(source)?,
                };
                if videos.is_empty() {
                    continue;
                }
                // Duas listas com o mesmo nome não se misturam: a segunda vira "nome (2)".
                let folder = unique_folder_name(&folder_name(&title), &mut used);
                items.extend(list_items(&videos, &folder, &title));
            }
        }
    }
    if items.is_empty() {
        return Err(tr("A seleção atual não tem faixas que possam ser baixadas."));
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, title: &str, channel: &str, music: bool) -> Video {
        Video { id: id.into(), title: title.into(), channel: channel.into(), duration_ms: 1000, music }
    }

    fn folder(folder: Folder, title: &str) -> Item {
        Item::folder(folder, title, "")
    }

    #[test]
    fn playlists_and_albums_are_lists_and_videos_are_singles() {
        let items = vec![
            folder(Folder::Tracks(List::Playlist("PL1".into())), "Treino"),
            Item::Video(Box::new(video("abcdefghijk", "Solta", "Ana", true))),
            folder(Folder::Tracks(List::Album("MPRE1".into())), "Disco"),
            folder(Folder::Videos(Source::List("https://www.youtube.com/playlist?list=PL2".into())), "Aulas"),
            folder(Folder::Tracks(List::Liked), "Curtidas"),
            folder(Folder::Artist("UC1".into()), "Ana"),
        ];
        let found = picks(&items);
        assert_eq!(found.len(), 4);
        assert!(
            matches!(&found[0], Pick::List { origin: Origin::Music(List::Playlist(id)), title } if id == "PL1" && title == "Treino")
        );
        assert!(matches!(&found[1], Pick::Single { url, .. } if url.ends_with("abcdefghijk")));
        assert!(matches!(&found[2], Pick::List { origin: Origin::Music(List::Album(_)), .. }));
        assert!(matches!(&found[3], Pick::List { origin: Origin::Videos(_), .. }));
        assert!(has_lists(&found));
        assert_eq!(list_count(&found), (3, "Treino".to_owned()));
    }

    #[test]
    fn a_selection_of_videos_has_no_lists() {
        let items = vec![Item::Video(Box::new(video("abcdefghijk", "Solta", "Ana", true)))];
        let found = picks(&items);
        assert!(!has_lists(&found));
        assert_eq!(list_count(&found), (0, String::new()));
    }

    #[test]
    fn the_tracks_keep_their_place_and_their_artist_in_the_list() {
        let videos = [video("aaaaaaaaaaa", "Primeira", "Ana", true), video("bbbbbbbbbbb", "Segunda", "", true)];
        let items = list_items(&videos, "Treino", "Treino");
        assert_eq!(items.len(), 2);
        assert_eq!(
            (items[0].folder.as_str(), items[0].position, items[0].playlist_size, items[0].title.as_str()),
            ("Treino", 1, 2, "Ana — Primeira")
        );
        assert_eq!((items[0].artist.as_str(), items[0].name_title.as_str()), ("Ana", "Primeira"));
        assert_eq!((items[1].artist.as_str(), items[1].name_title.as_str()), ("", ""));
        let youtube = list_items(&[video("ccccccccccc", "Aula", "Canal", false)], "Aulas", "Aulas");
        assert_eq!((youtube[0].artist.as_str(), youtube[0].title.as_str()), ("", "Aula"));
    }

    #[test]
    fn two_lists_with_the_same_name_get_different_folders() {
        let mut used = HashSet::new();
        let names: Vec<String> = ["Mix", "Mix", "mix", "Outra"]
            .into_iter()
            .map(|title| unique_folder_name(&folder_name(title), &mut used))
            .collect();
        assert_eq!(names, ["Mix", "Mix (2)", "mix (3)", "Outra"]);
    }

    #[test]
    fn nothing_to_expand_is_an_error() {
        assert_eq!(expand(Vec::new(), None).unwrap_err(), "A seleção atual não tem faixas que possam ser baixadas.");
        let single = Pick::Single { url: "https://www.youtube.com/watch?v=abcdefghijk".into(), title: "Solta".into() };
        let items = expand(vec![single], None).unwrap();
        assert_eq!((items.len(), items[0].folder.as_str(), items[0].position), (1, "", 0));
    }
}
