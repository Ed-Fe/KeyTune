//! Gerenciar as playlists da conta do YouTube Music pelo menu Ações da aba KeyTube:
//! criar com nome e privacidade, excluir, tirar faixas e guardar em Assistir mais tarde.
//!
//! Tudo muda a conta de verdade e não tem volta pelo player: o que é destrutivo
//! pergunta antes, com "Não" como resposta padrão.

use std::rc::Rc;
use std::sync::Arc;

use keytune_core::i18n::{fill, tr, trn};
use keytune_core::tr;
use keytune_net::account::Account;
use keytune_net::youtube::Video;
use keytune_net::yt_playlists::{self as playlists, Privacy};
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::sounds::Sound;

const TITLE: &str = "YouTube Music";

/// O que o menu Ações da aba KeyTube sabe do lugar e da seleção.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// Se há uma conta conectada.
    pub connected: bool,
    /// Os vídeos selecionados.
    pub videos: Vec<Video>,
    /// A playlist da conta selecionada na lista de playlists: id e título.
    pub library_playlist: Option<(String, String)>,
    /// A playlist da conta que a lista aberta mostra: id e título.
    pub open_playlist: Option<(String, String)>,
    /// Se a lista aberta é a de Assistir mais tarde.
    pub watch_later_open: bool,
    /// O canal selecionado, ou o da lista aberta: código e nome.
    pub channel: Option<(String, String)>,
    /// O canal do vídeo selecionado, quando a lista o informou: código e nome.
    pub owner: Option<(String, String)>,
}

/// O que um item do menu faz.
pub type Run = Rc<dyn Fn(&Rc<App>)>;

/// Os itens do menu Ações que mexem nas playlists da conta: texto, se estão
/// disponíveis e o que fazem. Só entra o que vale para o lugar e a seleção.
pub fn menu_entries(selection: &Selection) -> Vec<(String, bool, Run)> {
    let mut entries: Vec<(String, bool, Run)> = Vec::new();
    let connected = selection.connected;
    entries.push((tr("Criar nova playlist..."), connected, Rc::new(|app| create_empty(app))));
    if let Some((id, title)) = selection.library_playlist.clone().filter(|(id, _)| !id.starts_with("RD")) {
        entries.push((
            tr("Excluir playlist do YouTube Music..."),
            connected,
            Rc::new(move |app| delete(app, &id, &title)),
        ));
    }
    if let (Some((id, title)), false) = (selection.open_playlist.clone(), selection.videos.is_empty()) {
        let ids: Vec<String> = selection.videos.iter().map(|video| video.id.clone()).collect();
        let run = move |app: &Rc<App>| remove_tracks(app, &id, &title, ids.clone());
        entries.push((tr("Remover da playlist do YouTube Music"), connected, Rc::new(run)));
    }
    // Assistir mais tarde só existe para os vídeos do YouTube comum, um por vez.
    if let [video] = selection.videos.as_slice()
        && !video.music
    {
        let video = video.clone();
        if selection.watch_later_open {
            let run = move |app: &Rc<App>| change_watch_later(app, &video, false);
            entries.push((tr("Tirar de Assistir mais tarde"), connected, Rc::new(run)));
        } else {
            let run = move |app: &Rc<App>| change_watch_later(app, &video, true);
            entries.push((tr("Salvar em Assistir mais tarde"), connected, Rc::new(run)));
        }
    }
    entries
}

/// "Texto\n\nDetalhes: erro", como as outras falhas da conta.
fn with_details(text: &str, error: &dyn std::fmt::Display) -> String {
    format!("{}\n\n{}", tr(text), tr!("Detalhes: {detail}", detail = error))
}

/// A conta, ou o convite para conectá-la.
fn account_or_connect(app: &Rc<App>) -> Option<Arc<Account>> {
    let account = app.account();
    if account.is_none() {
        app.announce(tr("Conecte a conta do YouTube para fazer isto."), Notice::Errors);
    }
    account
}

fn track_label(count: usize) -> String {
    tr(if count == 1 { "faixa" } else { "faixas" })
}

fn confirm_destructive(app: &App, title: &str, message: &str) -> bool {
    app.play_sound(Sound::Question);
    let style = MessageDialogStyle::YesNo | MessageDialogStyle::IconWarning | MessageDialogStyle::NoDefault;
    MessageDialog::builder(&app.ui.frame, message, title).with_style(style).build().show_modal() == ID_YES
}

// Criar

fn create_empty(app: &Rc<App>) {
    if let Some(account) = account_or_connect(app) {
        create(app, account, Vec::new());
    }
}

/// Pede o nome e a privacidade e cria a playlist, já com as faixas (que podem não existir).
pub fn create(app: &Rc<App>, account: Arc<Account>, ids: Vec<String>) {
    let Some((name, privacy)) = ask_new_playlist(app, ids.len()) else { return };
    app.announce(tr!("Criando a playlist \"{name}\" no YouTube Music...", name = name), Notice::Progress);
    let (count, wanted) = (ids.len(), name.clone());
    let work = move || playlists::create_playlist(&wanted, privacy, &ids, &account);
    app.in_background("playlists", work, move |app, created| match created {
        Ok(_) => {
            let message = created_message(&name, privacy, count);
            app.announce(message.clone(), Notice::Confirmations);
            app.status(&message);
            app.reload_youtube_list();
        }
        Err(error) => {
            let text = with_details("Não foi possível criar a playlist no YouTube Music.", &error);
            dialogs::warn(&app.ui.frame, TITLE, &text);
        }
    });
}

fn created_message(name: &str, privacy: Privacy, count: usize) -> String {
    if count == 0 {
        let text = tr("Playlist \"{name}\" ({privacy}) criada no YouTube Music.");
        return fill(&text, &[("name", name), ("privacy", &privacy.adjective())]);
    }
    let text = trn(
        "Playlist \"{name}\" ({privacy}) criada no YouTube Music com {count} faixa.",
        "Playlist \"{name}\" ({privacy}) criada no YouTube Music com {count} faixas.",
        count as i64,
    );
    fill(&text, &[("name", name), ("privacy", &privacy.adjective()), ("count", &count.to_string())])
}

/// A janela de nome e privacidade. `None` se a pessoa desistir.
fn ask_new_playlist(app: &App, track_count: usize) -> Option<(String, Privacy)> {
    let (mut typed, mut choice) = (String::new(), 0);
    loop {
        let (name, privacy) = show_new_playlist(app, track_count, &typed, choice)?;
        let name = name.trim().to_owned();
        if !name.is_empty() {
            return Some((name, Privacy::ALL[privacy]));
        }
        dialogs::warn(
            &app.ui.frame,
            &tr("Criar playlist do YouTube Music"),
            &tr("Informe um nome para a nova playlist."),
        );
        (typed, choice) = (name, privacy);
    }
}

fn show_new_playlist(app: &App, track_count: usize, typed: &str, choice: usize) -> Option<(String, usize)> {
    let dialog = dialogs::new_dialog(&app.ui.frame, &tr("Criar playlist do YouTube Music"), 500, 380);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let intro = if track_count > 0 {
        let text = trn(
            "A nova playlist será criada com {count} faixa da seleção atual.",
            "A nova playlist será criada com {count} faixas da seleção atual.",
            track_count as i64,
        );
        fill(&text, &[("count", &track_count.to_string())])
    } else {
        tr("Informe o nome e a privacidade da nova playlist.")
    };
    let side = SizerFlag::Left | SizerFlag::Right | SizerFlag::Top;
    let intro = StaticText::builder(&dialog).with_label(&intro).build();
    let caption = StaticText::builder(&dialog).with_label(&tr("&Nome da playlist:")).build();
    let name = TextCtrl::builder(&dialog).with_value(typed).with_style(TextCtrlStyle::ProcessEnter).build();
    name.set_accessibility_label(&tr("Nome da nova playlist do YouTube Music"));
    let labels: Vec<String> = Privacy::ALL.iter().map(|privacy| privacy.label()).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let privacy = RadioBox::builder(&dialog, &refs)
        .with_label(&tr("Privacidade"))
        .with_major_dimension(1)
        .with_style(RadioBoxStyle::SpecifyCols)
        .build();
    privacy.set_selection(choice as i32);
    privacy.set_accessibility_label(&tr("Privacidade da nova playlist do YouTube Music"));
    let hint = tr("Privada: só você vê. Não listada: visível para quem tiver o link. \
         Pública: aparece no seu perfil e pode surgir em buscas.");
    let hint = StaticText::builder(&dialog).with_label(&hint).build();
    sizer.add(&intro, 0, side, 10);
    sizer.add(&caption, 0, side, 10);
    sizer.add(&name, 0, SizerFlag::Expand | SizerFlag::All, 10);
    sizer.add(&privacy, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, 10);
    sizer.add(&hint, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, 10);
    dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Criar")), (ID_CANCEL, &tr("Cancelar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    name.on_text_enter(move |_| dialog.end_modal(ID_OK));
    name.set_focus();
    dialog.centre();
    let result = dialog.show_modal();
    let answer = (name.get_value(), usize::try_from(privacy.get_selection()).unwrap_or(0));
    dialog.destroy();
    (result == ID_OK).then_some(answer)
}

// Excluir

fn delete(app: &Rc<App>, id: &str, title: &str) {
    if id.starts_with("RD") {
        return app.announce(tr("Mixes e rádios do YouTube Music não podem ser excluídos."), Notice::Errors);
    }
    let Some(account) = account_or_connect(app) else { return };
    let message = format!(
        "{}\n\n{}",
        tr!("Excluir a playlist \"{title}\" do YouTube Music?", title = title),
        tr("Isso remove a playlist inteira da sua conta e não pode ser desfeito pelo player.")
    );
    if !confirm_destructive(app, &tr("Excluir playlist do YouTube Music"), &message) {
        return;
    }
    app.announce(tr!("Excluindo a playlist \"{title}\" do YouTube Music...", title = title), Notice::Progress);
    let (id, title) = (id.to_owned(), title.to_owned());
    let work = move || playlists::delete_playlist(&id, &account);
    app.in_background("playlists", work, move |app, deleted| match deleted {
        Ok(()) => {
            let message = tr!("Playlist \"{title}\" excluída do YouTube Music.", title = title);
            app.announce(message.clone(), Notice::Confirmations);
            app.status(&message);
            app.reload_youtube_list();
        }
        Err(error) => {
            let text = with_details("Não foi possível excluir a playlist do YouTube Music.", &error);
            dialogs::warn(&app.ui.frame, TITLE, &text);
        }
    });
}

// Tirar faixas

fn remove_tracks(app: &Rc<App>, id: &str, title: &str, ids: Vec<String>) {
    let ids = playlists::unique_ids(&ids);
    if ids.is_empty() {
        return app.announce(tr("A seleção não contém faixas do YouTube Music para remover."), Notice::Errors);
    }
    let Some(account) = account_or_connect(app) else { return };
    let count = ids.len();
    let question = trn(
        "Remover {count} faixa da playlist \"{title}\" no YouTube Music?",
        "Remover {count} faixas da playlist \"{title}\" no YouTube Music?",
        count as i64,
    );
    let message = format!(
        "{}\n\n{}",
        fill(&question, &[("count", &count.to_string()), ("title", title)]),
        tr("Isso altera a playlist diretamente na sua conta e não pode ser desfeito pelo player.")
    );
    if !confirm_destructive(app, &tr("Remover da playlist do YouTube Music"), &message) {
        return;
    }
    let text = "Removendo {count} {label} da playlist {title}...";
    app.announce(tr!(text, count = count, label = track_label(count), title = title), Notice::Progress);
    let (id, title) = (id.to_owned(), title.to_owned());
    let work = move || playlists::remove_tracks(&id, &ids, &account);
    app.in_background("playlists", work, move |app, removed| match removed {
        Ok(removed) => {
            let text = trn(
                "{count} faixa removida da playlist {title} no YouTube Music.",
                "{count} faixas removidas da playlist {title} no YouTube Music.",
                removed as i64,
            );
            let message = fill(&text, &[("count", &removed.to_string()), ("title", &title)]);
            app.announce(message.clone(), Notice::Confirmations);
            app.status(&message);
            // A lista aberta passa a mostrar o que a conta tem agora.
            app.reload_youtube_list();
        }
        Err(error) => {
            let text = with_details("Não foi possível remover da playlist do YouTube Music.", &error);
            dialogs::warn(&app.ui.frame, TITLE, &text);
        }
    });
}

// Assistir mais tarde

fn change_watch_later(app: &Rc<App>, video: &Video, save: bool) {
    let Some(account) = account_or_connect(app) else { return };
    let (id, title) = (video.id.clone(), video.title.clone());
    let work = move || {
        if save {
            playlists::add_video(playlists::WATCH_LATER, &id, &account)
        } else {
            playlists::remove_video(playlists::WATCH_LATER, &id, &account)
        }
    };
    app.in_background("playlists", work, move |app, changed| match changed {
        Ok(()) => {
            // Como na versão em Python, só Assistir mais tarde faz o som de ação da conta que deu certo.
            app.play_sound(Sound::Success);
            let done =
                if save { "{title} salvo em Assistir mais tarde." } else { "{title} tirado de Assistir mais tarde." };
            app.announce(tr!(done, title = title), Notice::Confirmations);
            if !save {
                app.reload_youtube_list();
            }
        }
        Err(error) => {
            app.play_sound(Sound::Failure);
            let failed = if save {
                "Não foi possível salvar em Assistir mais tarde."
            } else {
                "Não foi possível tirar de Assistir mais tarde."
            };
            let detail = tr!("Detalhes: {detail}", detail = error);
            app.announce(format!("{} {detail}", tr(failed)), Notice::Errors);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, music: bool) -> Video {
        Video { id: id.to_owned(), title: format!("Título {id}"), channel: String::new(), duration_ms: 0, music }
    }

    fn texts(selection: &Selection) -> Vec<String> {
        menu_entries(selection).into_iter().map(|(text, _, _)| text).collect()
    }

    #[test]
    fn creating_is_always_offered_and_needs_an_account() {
        let entries = menu_entries(&Selection::default());
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].0.as_str(), entries[0].1), ("Criar nova playlist...", false));
        let connected = Selection { connected: true, ..Selection::default() };
        assert!(menu_entries(&connected)[0].1);
    }

    #[test]
    fn deleting_is_offered_for_a_library_playlist_but_not_for_a_mix() {
        let mine = Selection { library_playlist: Some(("PLabc".into(), "Minha".into())), ..Selection::default() };
        assert!(texts(&mine).contains(&"Excluir playlist do YouTube Music...".to_owned()));
        let mix = Selection { library_playlist: Some(("RDabc".into(), "Mix".into())), ..Selection::default() };
        assert!(!texts(&mix).contains(&"Excluir playlist do YouTube Music...".to_owned()));
    }

    #[test]
    fn removing_needs_an_open_playlist_and_a_selection() {
        let open = Some(("PLabc".to_owned(), "Minha".to_owned()));
        let nothing = Selection { open_playlist: open.clone(), ..Selection::default() };
        assert!(!texts(&nothing).contains(&"Remover da playlist do YouTube Music".to_owned()));
        let some =
            Selection { open_playlist: open, videos: vec![video("a", true)], connected: true, ..Selection::default() };
        assert!(texts(&some).contains(&"Remover da playlist do YouTube Music".to_owned()));
    }

    #[test]
    fn watch_later_is_for_one_regular_video_at_a_time() {
        let regular = Selection { videos: vec![video("a", false)], connected: true, ..Selection::default() };
        assert!(texts(&regular).contains(&"Salvar em Assistir mais tarde".to_owned()));
        let music = Selection { videos: vec![video("a", true)], ..Selection::default() };
        assert!(!texts(&music).contains(&"Salvar em Assistir mais tarde".to_owned()));
        let two = Selection { videos: vec![video("a", false), video("b", false)], ..Selection::default() };
        assert!(!texts(&two).contains(&"Salvar em Assistir mais tarde".to_owned()));
        let inside = Selection { videos: vec![video("a", false)], watch_later_open: true, ..Selection::default() };
        let inside = texts(&inside);
        assert!(inside.contains(&"Tirar de Assistir mais tarde".to_owned()));
        assert!(!inside.contains(&"Salvar em Assistir mais tarde".to_owned()));
    }

    #[test]
    fn the_confirmation_names_the_playlist_privacy_and_count() {
        assert_eq!(
            created_message("Treino", Privacy::Private, 0),
            "Playlist \"Treino\" (privada) criada no YouTube Music."
        );
        assert_eq!(
            created_message("Treino", Privacy::Public, 1),
            "Playlist \"Treino\" (pública) criada no YouTube Music com 1 faixa."
        );
        assert_eq!(
            created_message("Treino", Privacy::Unlisted, 3),
            "Playlist \"Treino\" (não listada) criada no YouTube Music com 3 faixas."
        );
    }

    #[test]
    fn errors_come_with_their_details() {
        let text = with_details("Não foi possível criar a playlist no YouTube Music.", &"sem rede");
        assert_eq!(text, "Não foi possível criar a playlist no YouTube Music.\n\nDetalhes: sem rede");
        assert_eq!(track_label(1), "faixa");
        assert_eq!(track_label(2), "faixas");
    }
}
