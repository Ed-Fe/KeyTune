//! Enter numa playlist ou num álbum da aba KeyTube: as faixas dela entram na playlist e tocam, em vez
//! de a lista abrir por cima (`_add_youtube_music_search_results_to_current_playlist` do Python). Quem
//! entra nela é a seta para a direita.

use keytune_core::i18n::{fill, tr, trn};
use keytune_net::account::Account;
use keytune_net::music::List;

use super::Item;
use super::yt_download_lists::{Origin, origin_of};
use crate::yt_playlist_link;

/// O que a seleção virou: as faixas de cada playlist e as mídias soltas, na ordem em que estavam.
#[derive(Debug, Default)]
pub(super) struct Expanded {
    /// O caminho e o nome de cada faixa que entra na playlist.
    pub media: Vec<(String, String)>,
    /// As linhas de onde elas vieram, para a biblioteca se lembrar delas.
    pub items: Vec<Item>,
    /// Quantas playlists e álbuns foram abertos.
    pub lists: usize,
    /// Quantos itens da seleção não deram nenhuma faixa.
    pub skipped: usize,
}

/// Se alguma linha da seleção é uma playlist ou um álbum.
pub(super) fn has_lists(items: &[Item]) -> bool {
    items.iter().any(|item| origin_of(item).is_some())
}

/// Lê as faixas de cada playlist da seleção. Roda fora da tela.
pub(super) fn expand(items: &[Item], account: Option<&Account>) -> Result<Expanded, String> {
    let mut expanded = Expanded::default();
    for item in items {
        if let Some((origin, title)) = origin_of(item) {
            let videos = match &origin {
                // Como o Python: pelo YouTube Music e, se ele não souber, pelo yt-dlp.
                Origin::Music(List::Playlist(id)) => yt_playlist_link::content_of(id, title, account)?.tracks,
                Origin::Music(list) => yt_playlist_link::music_tracks(list, account)?,
                Origin::Videos(source) => yt_playlist_link::listed_videos(source)?,
            };
            if videos.is_empty() {
                expanded.skipped += 1;
                continue;
            }
            expanded.lists += 1;
            for video in videos {
                expanded.media.push((video.url(), yt_playlist_link::label_of(&video)));
                expanded.items.push(Item::Video(Box::new(video)));
            }
        } else if let Some(entry) = item.media() {
            expanded.media.push(entry);
            expanded.items.push(item.clone());
        } else {
            expanded.skipped += 1;
        }
    }
    if expanded.media.is_empty() {
        return Err(tr("A seleção atual não tem resultados reproduzíveis para adicionar à playlist escolhida."));
    }
    Ok(expanded)
}

/// O que se diz depois de pôr as faixas na playlist `title`: quantas entraram, quantas playlists foram
/// abertas e quantos itens ficaram de fora.
pub(super) fn added_text(added: usize, title: &str, lists: usize, skipped: usize) -> String {
    let text = trn(
        "{count} item adicionado à playlist: {title}.",
        "{count} itens adicionados à playlist: {title}.",
        added as i64,
    );
    let mut text = fill(&text, &[("count", &added.to_string()), ("title", title)]);
    if lists > 0 {
        let more = trn(
            "{count} playlist da busca foi expandida.",
            "{count} playlists da busca foram expandidas.",
            lists as i64,
        );
        text = format!("{text} {}", fill(&more, &[("count", &lists.to_string())]));
    }
    if skipped > 0 {
        let more =
            trn("{count} item da seleção foi ignorado.", "{count} itens da seleção foram ignorados.", skipped as i64);
        text = format!("{text} {}", fill(&more, &[("count", &skipped.to_string())]));
    }
    text
}

#[cfg(test)]
mod tests {
    use keytune_net::youtube::Source;

    use super::super::Folder;
    use super::*;

    fn folder(folder: Folder, title: &str) -> Item {
        Item::folder(folder, title, "")
    }

    #[test]
    fn playlists_and_albums_are_lists_but_the_other_folders_are_not() {
        let playlist = folder(Folder::Tracks(List::Playlist("PL1".into())), "Treino");
        let album = folder(Folder::Tracks(List::Album("MPRE1".into())), "Disco");
        let youtube = folder(Folder::Videos(Source::List("https://www.youtube.com/playlist?list=PL2".into())), "Aulas");
        assert!(has_lists(&[playlist, album, youtube]));
        // Curtidas e histórico são pastas da conta: o Enter entra nelas.
        assert!(!has_lists(&[folder(Folder::Tracks(List::Liked), "Curtidas")]));
        assert!(!has_lists(&[folder(Folder::Tracks(List::History), "Histórico")]));
        assert!(!has_lists(&[folder(Folder::Artist("UC1".into()), "Artista")]));
        // Uma busca por um link não é uma playlist da lista.
        assert!(!has_lists(&[folder(Folder::Videos(Source::List("https://example.com/x".into())), "Busca")]));
    }

    #[test]
    fn the_message_says_how_many_came_in_and_what_was_left_out() {
        assert_eq!(added_text(1, "Treino", 0, 0), "1 item adicionado à playlist: Treino.");
        assert_eq!(
            added_text(12, "Treino", 1, 0),
            "12 itens adicionados à playlist: Treino. 1 playlist da busca foi expandida."
        );
        assert_eq!(
            added_text(30, "Treino", 2, 1),
            "30 itens adicionados à playlist: Treino. 2 playlists da busca foram expandidas. 1 item da seleção foi ignorado."
        );
        assert_eq!(
            added_text(3, "Treino", 0, 2),
            "3 itens adicionados à playlist: Treino. 2 itens da seleção foram ignorados."
        );
    }
}
