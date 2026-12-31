//! O que o menu de ações da lista faz com os itens do YouTube que estão selecionados: curtir, marcar
//! como não gostei e tirar da playlist da conta (`youtube_music/playlists.py`). A rede fica sempre
//! fora da thread da tela.

use std::rc::Rc;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::{fill, tr, trn};
use keytune_core::tr;
use keytune_net::music::{self, Outcome, Rating};
use keytune_net::yt_playlists as playlists;
use wxdragon::prelude::MessageDialogStyle;

use crate::account::with_details;
use crate::app::{App, Notice};
use crate::dialogs;

/// Os ids de vídeo dos itens, sem repetir, na ordem em que vieram. O que não é do YouTube fica de fora.
pub fn video_ids(paths: &[String]) -> Vec<String> {
    let ids: Vec<String> = paths.iter().filter_map(|path| youtube_video_id(path).map(str::to_owned)).collect();
    playlists::unique_ids(&ids)
}

/// O id da playlist da conta que a aba mostra, se dá para tirar faixas dela: a origem é
/// "ytmusic://playlist/ID" ou "ytmusic://mix/ID", e as rádios e mixes do YouTube (ids com "RD") não
/// são editáveis (`_current_tab_youtube_music_playlist_id`).
pub fn editable_playlist_id(source: Option<&str>) -> Option<String> {
    let source = source?.trim();
    let rest = source.get(..10).filter(|start| start.eq_ignore_ascii_case("ytmusic://")).map(|_| &source[10..])?;
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (kind, path) = rest.split_once('/').unwrap_or((rest, ""));
    let id = path.trim_matches('/');
    let known_kind = ["playlist", "mix"].contains(&kind.to_lowercase().as_str());
    (known_kind && !id.is_empty() && !id.to_uppercase().starts_with("RD")).then(|| id.to_owned())
}

/// As linhas da lista que são alguma destas faixas, para espelhar o que saiu da playlist da conta.
pub fn rows_of_videos(items: &[String], ids: &[String]) -> Vec<usize> {
    let wanted = |path: &String| youtube_video_id(path).is_some_and(|id| ids.iter().any(|other| other == id));
    items.iter().enumerate().filter(|(_, path)| wanted(path)).map(|(row, _)| row).collect()
}

/// O que se diz depois de avaliar: quantos itens mudaram, ou que já estavam assim. O texto fala de
/// YouTube Music só se tudo veio de lá.
pub fn rating_message(rating: Rating, changed: usize, from_music: bool) -> String {
    let count = changed.to_string();
    let n = changed as i64;
    let text = match (rating, changed, from_music) {
        (Rating::Like, 0, true) => tr("Os itens selecionados já estão curtidos no YouTube Music."),
        (Rating::Like, 0, false) => tr("Os itens selecionados já estão curtidos no YouTube."),
        (Rating::Dislike, 0, true) => tr("Os itens selecionados já estão marcados como não gostei no YouTube Music."),
        (Rating::Dislike, 0, false) => tr("Os itens selecionados já estão marcados como não gostei no YouTube."),
        (Rating::Like, _, true) => trn("Item curtido no YouTube Music.", "{count} itens curtidos no YouTube Music.", n),
        (Rating::Like, _, false) => trn("Item curtido no YouTube.", "{count} itens curtidos no YouTube.", n),
        (Rating::Dislike, _, true) => trn(
            "Item marcado como não gostei no YouTube Music.",
            "{count} itens marcados como não gostei no YouTube Music.",
            n,
        ),
        (Rating::Dislike, _, false) => {
            trn("Item marcado como não gostei no YouTube.", "{count} itens marcados como não gostei no YouTube.", n)
        }
    };
    fill(&text, &[("count", &count)])
}

fn is_music_link(path: &str) -> bool {
    path.to_lowercase().contains("music.youtube.com")
}

impl App {
    /// "Curtir" e "Não gostei" para os itens selecionados do YouTube.
    pub fn rate_selection_on_youtube(self: &Rc<Self>, paths: &[String], rating: Rating) {
        let ids = video_ids(paths);
        if ids.is_empty() {
            return self
                .announce(tr("A seleção atual não contém itens do YouTube Music ou do YouTube."), Notice::Errors);
        }
        let from_music = paths.iter().filter(|path| youtube_video_id(path).is_some()).all(|path| is_music_link(path));
        let Some(account) = self.account() else { return self.connect_account() };
        if self.is_rating.replace(true) {
            return;
        }
        let known: Vec<_> = ids.iter().map(|id| (id.clone(), self.known_rating(id))).collect();
        let work = move || {
            let mut changed = Vec::new();
            for (id, known) in known {
                match music::change_rating(&id, rating, known, &account) {
                    Ok(Outcome::Already) => {}
                    Ok(Outcome::Sent) => changed.push(id),
                    Ok(Outcome::Unchecked(reason)) => {
                        log::warn!("Rating sent without checking the previous one: {reason}");
                        changed.push(id);
                    }
                    Err(error) => return (changed, Some(error)),
                }
            }
            (changed, None)
        };
        self.in_background("avaliar", work, move |app, (changed, failure)| {
            app.is_rating.set(false);
            app.record_feedback(changed.iter().map(|id| (id.as_str(), rating == Rating::Dislike)));
            {
                let mut ratings = app.ratings.borrow_mut();
                for id in &changed {
                    ratings.insert(id.clone(), (rating, std::time::Instant::now()));
                }
            }
            if !changed.is_empty() {
                app.refresh_liked();
            }
            if let Some(error) = failure {
                let text = with_details("Não foi possível avaliar a seleção atual no YouTube.", &error);
                return dialogs::warn(&app.ui.frame, "KeyTube", &text);
            }
            let message = rating_message(rating, changed.len(), from_music);
            app.status(&message);
            app.announce(message, Notice::Confirmations);
        });
    }

    /// "Remover da playlist do YouTube Music": tira da conta as faixas selecionadas da aba `tab`, depois
    /// de confirmar, e então da lista.
    pub fn remove_from_youtube_playlist(self: &Rc<Self>, tab: usize, paths: &[String]) {
        let (title, source, folder) = {
            let state = self.state.borrow();
            let Some(found) = state.tabs.get(tab) else { return };
            let playlist = &found.playlist;
            (playlist.title.clone(), playlist.source_path.clone(), playlist.is_folder_tab())
        };
        if folder {
            return self.announce(tr("Abra uma playlist do YouTube Music para remover faixas dela."), Notice::Errors);
        }
        let Some(playlist_id) = editable_playlist_id(source.as_deref()) else {
            return self.announce(tr("A aba atual não é uma playlist editável do YouTube Music."), Notice::Errors);
        };
        let ids = video_ids(paths);
        if ids.is_empty() {
            return self.announce(tr("A seleção não contém faixas do YouTube Music para remover."), Notice::Errors);
        }
        let Some(account) = self.account() else { return self.connect_account() };
        let count = ids.len();
        let question = trn(
            "Remover {count} faixa da playlist \"{title}\" no YouTube Music?",
            "Remover {count} faixas da playlist \"{title}\" no YouTube Music?",
            count as i64,
        );
        let message = format!(
            "{}\n\n{}",
            fill(&question, &[("count", &count.to_string()), ("title", &title)]),
            tr("Isso altera a playlist diretamente na sua conta e não pode ser desfeito pelo player.")
        );
        let heading = tr("Remover da playlist do YouTube Music");
        if !dialogs::confirm_no_with_icon(&self.ui.frame, &heading, &message, MessageDialogStyle::IconWarning) {
            return;
        }
        let label = tr(if count == 1 { "faixa" } else { "faixas" });
        self.announce(
            tr!("Removendo {count} {label} da playlist {title}...", count = count, label = label, title = title),
            Notice::Progress,
        );
        let removed_ids = ids.clone();
        let work = move || playlists::remove_tracks(&playlist_id, &ids, &account);
        self.in_background("playlists", work, move |app, removed| match removed {
            Ok(removed) => {
                let text = trn(
                    "{count} faixa removida da playlist {title} no YouTube Music.",
                    "{count} faixas removidas da playlist {title} no YouTube Music.",
                    removed as i64,
                );
                let message = fill(&text, &[("count", &removed.to_string()), ("title", &title)]);
                app.status(&message);
                // Se a aba ainda é a mesma playlist, a lista passa a mostrar o que a conta tem agora.
                let rows = {
                    let state = app.state.borrow();
                    state
                        .tabs
                        .get(tab)
                        .filter(|found| found.playlist.source_path == source)
                        .map(|found| rows_of_videos(found.playlist.items(), &removed_ids))
                        .unwrap_or_default()
                };
                if rows.is_empty() {
                    app.announce(message, Notice::Confirmations);
                } else {
                    app.remove_rows_with(tab, &rows, tr("Removido da playlist do YouTube Music"));
                }
                app.reload_youtube_list();
            }
            Err(error) => {
                let text = with_details("Não foi possível remover da playlist do YouTube Music.", &error);
                dialogs::warn(&app.ui.frame, "YouTube Music", &text);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "dQw4w9WgXcQ";

    fn watch(host: &str, id: &str) -> String {
        format!("https://{host}/watch?v={id}")
    }

    #[test]
    fn only_youtube_items_have_ids_and_each_one_comes_once() {
        let paths = vec![
            watch("music.youtube.com", ID),
            "C:\\musicas\\a.mp3".to_owned(),
            watch("www.youtube.com", ID),
            watch("www.youtube.com", "9bZkp7q19f0"),
        ];
        assert_eq!(video_ids(&paths), [ID, "9bZkp7q19f0"]);
        assert!(video_ids(&["a.mp3".to_owned()]).is_empty());
    }

    #[test]
    fn only_a_users_playlist_can_lose_tracks() {
        assert_eq!(editable_playlist_id(Some("ytmusic://playlist/PLabc123")).as_deref(), Some("PLabc123"));
        assert_eq!(editable_playlist_id(Some("  YTMUSIC://Playlist/PLabc123/ ")).as_deref(), Some("PLabc123"));
        assert_eq!(editable_playlist_id(Some("ytmusic://mix/PLabc123?x=1#y")).as_deref(), Some("PLabc123"));
        // Rádios e mixes pessoais do YouTube (ids com RD) não aceitam edição.
        assert_eq!(editable_playlist_id(Some("ytmusic://mix/RDAMVMdQw4w9WgXcQ")), None);
        assert_eq!(editable_playlist_id(Some("ytmusic://playlist/rdabc")), None);
        assert_eq!(editable_playlist_id(Some("ytmusic://playlist/")), None);
        assert_eq!(editable_playlist_id(Some("ytmusic://search/rock")), None);
        assert_eq!(editable_playlist_id(Some("C:\\musicas\\lista.m3u")), None);
        assert_eq!(editable_playlist_id(None), None);
    }

    #[test]
    fn the_rows_to_drop_are_every_copy_of_the_removed_tracks() {
        let items = vec![
            watch("music.youtube.com", ID),
            "a.mp3".to_owned(),
            watch("www.youtube.com", ID),
            watch("x.com", "zzz"),
        ];
        assert_eq!(rows_of_videos(&items, &[ID.to_owned()]), [0, 2]);
        assert!(rows_of_videos(&items, &[]).is_empty());
    }

    #[test]
    fn the_message_follows_the_python_wording() {
        let say = rating_message;
        assert_eq!(say(Rating::Like, 0, true), "Os itens selecionados já estão curtidos no YouTube Music.");
        assert_eq!(say(Rating::Like, 0, false), "Os itens selecionados já estão curtidos no YouTube.");
        assert_eq!(
            say(Rating::Dislike, 0, true),
            "Os itens selecionados já estão marcados como não gostei no YouTube Music."
        );
        assert_eq!(say(Rating::Like, 1, true), "Item curtido no YouTube Music.");
        assert_eq!(say(Rating::Like, 3, true), "3 itens curtidos no YouTube Music.");
        assert_eq!(say(Rating::Like, 2, false), "2 itens curtidos no YouTube.");
        assert_eq!(say(Rating::Dislike, 1, false), "Item marcado como não gostei no YouTube.");
        assert_eq!(say(Rating::Dislike, 4, true), "4 itens marcados como não gostei no YouTube Music.");
    }
}
