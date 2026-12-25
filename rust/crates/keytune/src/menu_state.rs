//! Quais itens da barra de menus valem agora (`menu_availability.py`).
//!
//! Os itens que não se aplicam ficam desligados só enquanto o menu está aberto:
//! os atalhos continuam usando o contexto na hora da tecla e, se não houver o
//! que fazer, dizem isso em voz alta. Nada aqui fala nem muda o foco.

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::media::is_remote;
use keytune_tasks::convert::kind_of;
use keytune_tasks::download::source_url;
use keytune_tasks::tags::is_taggable;
use wxdragon::prelude::*;

use crate::app::{App, current};

/// O que o programa sabe neste instante, o bastante para decidir cada item.
#[derive(Debug, Default, Clone)]
pub struct Facts {
    /// A playlist que toca tem um item atual.
    pub has_path: bool,
    /// O player tem uma mídia aberta.
    pub loaded: bool,
    pub live: bool,
    pub converting: bool,
    pub downloading: bool,
    pub saving_copy: bool,
    /// O item atual é um arquivo de áudio ou vídeo do computador.
    pub current_is_local_media: bool,
    pub current_is_taggable: bool,
    pub current_has_source_url: bool,
    pub current_is_youtube: bool,
    pub selection_convertible: bool,
    pub selection_downloadable: bool,
    pub playlist_downloadable: bool,
    pub audio_tracks: usize,
    pub subtitle_tracks: usize,
    /// Há uma lista à vista com itens para localizar.
    pub searchable: bool,
    /// A biblioteca inteligente está aberta.
    pub library: bool,
    /// Há seleção, ou uma mídia atual, para favoritar e avaliar.
    pub library_targets: bool,
    pub sleep_timer: bool,
}

/// Os itens que só se desligam com o menu aberto.
const LIBRARY: [&str; 11] = [
    "search_library",
    "continue_listening",
    "open_favorites",
    "playback_history",
    "retrospective",
    "clear_playback_history",
    "index_library_folder",
    "refresh_library_index",
    "clear_resume_positions",
    "clear_library_index",
    "library_statistics",
];
const MARKS: [&str; 8] =
    ["toggle_favorite", "announce_library_marks", "rate_0", "rate_1", "rate_2", "rate_3", "rate_4", "rate_5"];

/// O item que continua desligado depois de o menu fechar, como no Python:
/// "Cancelar temporizador" só vale com um temporizador ligado.
const PERSISTENT: &str = "sleep_timer_cancel";

/// Cada comando que depende do contexto e se ele está disponível.
pub fn availability(facts: &Facts) -> Vec<(&'static str, bool)> {
    let youtube = facts.current_is_youtube;
    let mut found = vec![
        ("convert_current", facts.converting || facts.current_is_local_media),
        ("convert_selection", facts.converting || facts.selection_convertible),
        ("download_current", facts.downloading || (!facts.live && facts.current_has_source_url)),
        ("download_selection", facts.selection_downloadable),
        ("download_playlist", facts.playlist_downloadable),
        ("edit_tags", facts.has_path && facts.current_is_taggable),
        ("close_media", facts.has_path),
        ("stop", facts.loaded),
        ("choose_audio_track", youtube || (facts.loaded && facts.audio_tracks > 1)),
        ("load_subtitle", facts.loaded),
        ("choose_subtitle", facts.loaded && facts.subtitle_tracks > 0),
        ("start_radio", youtube),
        ("add_to_youtube_playlist", youtube),
        ("media_comments", youtube),
        ("media_details", youtube),
        ("media_live_chat", youtube && (!facts.loaded || facts.live)),
        ("media_transcript", youtube),
        // Durante uma cópia o comando continua ativo, para oferecer o cancelamento.
        ("save_copy_with_effects", facts.saving_copy || facts.current_is_local_media),
        ("find_item", facts.searchable),
        ("find_next", facts.searchable),
        ("find_previous", facts.searchable),
    ];
    found.extend(LIBRARY.iter().map(|command| (*command, facts.library)));
    found.extend(MARKS.iter().map(|command| (*command, facts.library && facts.library_targets)));
    found.push((PERSISTENT, facts.sleep_timer));
    found
}

impl App {
    /// O que vale agora. Só lê o estado: nada de disco nem de rede.
    fn menu_facts(&self) -> Facts {
        let chosen_in_list = self.chosen_in_list();
        let chosen_in_playlist = self.playlist_downloads();
        let state = self.state.borrow();
        let player = state.player();
        let playlist = state.playing();
        let path = playlist.current_path().unwrap_or_default().to_owned();
        let local = |path: &str| !path.is_empty() && !path.contains("://") && kind_of(path).is_some();
        let tracks = |kind: &str| player.tracks.iter().filter(|track| track.kind == kind).count();
        let visible = state.tabs.get(self.visible_tab());
        let has_items = visible.is_some_and(|tab| tab.screen.is_none() && !tab.playlist.is_empty());
        Facts {
            has_path: !path.is_empty(),
            loaded: player.path.is_some(),
            live: player.live,
            converting: self.converting.borrow().is_some(),
            downloading: self.downloading.borrow().is_some(),
            saving_copy: self.saving_copy.borrow().is_some(),
            current_is_local_media: local(&path),
            current_is_taggable: is_taggable(&path),
            current_has_source_url: source_url(&path).is_some(),
            current_is_youtube: keytune_core::bookmarks::youtube_video_id(&path).is_some(),
            selection_convertible: chosen_in_list
                .iter()
                .any(|item| !is_remote(&item.path) && kind_of(&item.path).is_some()),
            selection_downloadable: chosen_in_list.iter().any(|item| source_url(&item.path).is_some()),
            playlist_downloadable: chosen_in_playlist,
            audio_tracks: tracks("audio"),
            subtitle_tracks: tracks("sub"),
            searchable: if self.is_explorer_focused() { !self.explorer_labels().is_empty() } else { has_items },
            library: self.library_ready(),
            library_targets: !self.library_targets().is_empty(),
            sleep_timer: state.sleep_timer.is_some(),
        }
    }

    /// Se algum item da playlist da aba pode ser baixado. Pastas não têm playlist.
    fn playlist_downloads(&self) -> bool {
        let state = self.state.borrow();
        let Some(tab) = state.tabs.get(self.playlist_tab()) else { return false };
        !tab.playlist.is_folder_tab() && tab.playlist.items().iter().any(|path| source_url(path).is_some())
    }
}

/// Os itens que o menu aberto desligou, para ligar de novo ao fechar.
#[derive(Default)]
pub struct Suspended(RefCell<Vec<Id>>);

thread_local! {
    static SUSPENDED: Suspended = Suspended::default();
}

fn refresh(app: &App) {
    // Se o estado está sendo mexido agora, o menu abre como estava.
    if app.state.try_borrow_mut().is_err() {
        return;
    }
    let Some(bar) = app.ui.frame.get_menu_bar() else { return };
    let rules = availability(&app.menu_facts());
    SUSPENDED.with(|suspended| {
        let mut suspended = suspended.0.borrow_mut();
        restore_into(&bar, &mut suspended);
        for (command, available) in rules {
            let Some(id) = crate::menu::id_for(command) else { continue };
            if command == PERSISTENT {
                bar.enable_item(id, available);
            } else if !available && bar.is_item_enabled(id) {
                bar.enable_item(id, false);
                suspended.push(id);
            }
        }
    });
}

fn restore_into(bar: &MenuBar, suspended: &mut Vec<Id>) {
    for id in suspended.drain(..) {
        bar.enable_item(id, true);
    }
}

fn restore(app: &App) {
    let Some(bar) = app.ui.frame.get_menu_bar() else { return };
    SUSPENDED.with(|suspended| restore_into(&bar, &mut suspended.0.borrow_mut()));
}

/// Põe o item que vale o tempo todo (o que cancela o temporizador) de acordo com o estado, sem
/// esperar um menu abrir: o atalho dele só funciona com o item ligado.
pub fn sync(app: &App) {
    let Ok(state) = app.state.try_borrow() else { return };
    let wanted = state.sleep_timer.is_some();
    drop(state);
    let (Some(bar), Some(id)) = (app.ui.frame.get_menu_bar(), crate::menu::id_for(PERSISTENT)) else { return };
    if bar.is_item_enabled(id) != wanted {
        bar.enable_item(id, wanted);
    }
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(app: &Rc<App>) {
    sync(app);
    app.every(500, |app| sync(app));
}

/// Liga a disponibilidade dos itens à abertura e ao fechamento dos menus.
pub fn bind(frame: &Frame) {
    frame.on_menu_opened(|event| {
        event.skip(true);
        if event.is_popup() {
            return;
        }
        if let Some(app) = current() {
            refresh(&app);
        }
    });
    frame.on_menu_closed(|event| {
        event.skip(true);
        if event.is_popup() {
            return;
        }
        if let Some(app) = current() {
            restore(&app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(facts: &Facts, command: &str) -> bool {
        availability(facts).into_iter().find(|(name, _)| *name == command).map(|(_, available)| available).unwrap()
    }

    #[test]
    fn every_command_exists_in_the_menu() {
        for (command, _) in availability(&Facts::default()) {
            assert!(crate::menu::id_for(command).is_some(), "{command} não está no menu");
        }
    }

    #[test]
    fn empty_player_turns_off_what_needs_media() {
        let facts = Facts::default();
        for command in ["stop", "close_media", "edit_tags", "convert_current", "download_current", "load_subtitle"] {
            assert!(!rule(&facts, command), "{command}");
        }
        for command in ["start_radio", "media_comments", "media_details", "media_transcript", "media_live_chat"] {
            assert!(!rule(&facts, command), "{command}");
        }
    }

    #[test]
    fn running_task_keeps_its_command_to_offer_the_cancel() {
        let facts = Facts { converting: true, downloading: true, saving_copy: true, ..Facts::default() };
        for command in ["convert_current", "convert_selection", "download_current", "save_copy_with_effects"] {
            assert!(rule(&facts, command), "{command}");
        }
    }

    #[test]
    fn live_media_cannot_be_downloaded() {
        let facts = Facts { current_has_source_url: true, live: true, ..Facts::default() };
        assert!(!rule(&facts, "download_current"));
        let facts = Facts { current_has_source_url: true, ..Facts::default() };
        assert!(rule(&facts, "download_current"));
    }

    #[test]
    fn youtube_items_follow_the_current_media() {
        let facts = Facts { current_is_youtube: true, ..Facts::default() };
        assert!(rule(&facts, "start_radio") && rule(&facts, "choose_audio_track"));
        // A transmissão ao vivo só importa quando há mídia aberta.
        assert!(rule(&facts, "media_live_chat"));
        let loaded = Facts { current_is_youtube: true, loaded: true, ..Facts::default() };
        assert!(!rule(&loaded, "media_live_chat"));
        let live = Facts { live: true, ..loaded };
        assert!(rule(&live, "media_live_chat"));
    }

    #[test]
    fn tracks_need_a_choice() {
        let one = Facts { loaded: true, audio_tracks: 1, ..Facts::default() };
        assert!(!rule(&one, "choose_audio_track") && !rule(&one, "choose_subtitle"));
        let many = Facts { loaded: true, audio_tracks: 2, subtitle_tracks: 1, ..Facts::default() };
        assert!(rule(&many, "choose_audio_track") && rule(&many, "choose_subtitle"));
    }

    #[test]
    fn library_items_need_the_library_and_marks_need_targets() {
        let off = Facts { library_targets: true, ..Facts::default() };
        assert!(!rule(&off, "search_library") && !rule(&off, "toggle_favorite") && !rule(&off, "rate_3"));
        let on = Facts { library: true, ..Facts::default() };
        assert!(rule(&on, "search_library") && !rule(&on, "toggle_favorite") && !rule(&on, "announce_library_marks"));
        let selected = Facts { library: true, library_targets: true, ..Facts::default() };
        assert!(rule(&selected, "rate_0") && rule(&selected, "toggle_favorite"));
    }

    #[test]
    fn timer_can_only_be_cancelled_while_running() {
        assert!(!rule(&Facts::default(), PERSISTENT));
        assert!(rule(&Facts { sleep_timer: true, ..Facts::default() }, PERSISTENT));
    }

    #[test]
    fn search_follows_the_visible_list() {
        assert!(!rule(&Facts::default(), "find_item"));
        let facts = Facts { searchable: true, ..Facts::default() };
        assert!(rule(&facts, "find_item") && rule(&facts, "find_next") && rule(&facts, "find_previous"));
    }
}
