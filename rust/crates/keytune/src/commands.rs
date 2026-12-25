//! Os comandos do teclado e dos menus.

use std::rc::Rc;
use std::time::{Duration, Instant};

use keytune_core::constants::{LARGE_SEEK_STEP_MS, SLEEP_TIMER_PRESET_MINUTES, SLEEP_TIMER_WARNING_MINUTES};
use keytune_core::i18n::{tr, trn};
use keytune_core::playlist::Direction;
use keytune_core::text::normalize_search_text;
use keytune_core::tr;
use keytune_net::music::Rating;
use wxdragon::prelude::*;

use crate::app::{AbStart, App, Notice, SleepTimer, State, clock, focused_row, select_row, selected_rows};
use crate::dialogs::{self, ListAnswer};
use crate::files::OpenMode;
use crate::keys::Key;
use crate::online::Kind;
use crate::playback::chapter_name;
use crate::sounds::Sound;

/// Se a letra seguinte demorar mais que isso, a busca recomeça.
const TYPE_AHEAD_RESET: Duration = Duration::from_millis(1000);

/// "Aba 2: Título. Faixa. Item 1 de 5."
pub fn describe_tab(state: &State, tab: usize) -> String {
    let playlist = &state.tabs[tab].playlist;
    let head = tr!("Aba {num}: {title}.", num = tab + 1, title = playlist.title);
    let note = crate::autodj::tab_note(state, tab);
    let with_note = |message: String| match &note {
        Some(note) => format!("{message} {note}"),
        None => message,
    };
    let Some(index) = playlist.current_index() else {
        return with_note(format!("{head} {}", tr("Nenhuma mídia tocando agora.")));
    };
    let name = playlist.current_label().unwrap_or_default();
    // Só a playlist com AutoDJ próprio fala dele: as outras seguem as preferências.
    with_note(if playlist.len() > 1 {
        let position =
            tr!("{name}. Item {current} de {total}.", name = name, current = index + 1, total = playlist.len());
        format!("{head} {position}")
    } else {
        format!("{head} {name}")
    })
}

fn seconds_left(end: Instant) -> i64 {
    end.saturating_duration_since(Instant::now()).as_secs_f64().round() as i64
}

fn sleep_timer_text(timer: SleepTimer) -> String {
    let SleepTimer::Until(end) = timer else { return tr("Temporizador: ao fim da faixa atual.") };
    let (minutes, seconds) = (seconds_left(end) / 60, seconds_left(end) % 60);
    let remaining = match (minutes, seconds) {
        (0, _) => tr!("{seconds} s", seconds = seconds),
        (_, 0) => tr!("{minutes} min", minutes = minutes),
        _ => tr!("{minutes} min e {seconds} s", minutes = minutes, seconds = seconds),
    };
    tr!("Temporizador: tempo restante {remaining}.", remaining = remaining)
}

impl App {
    /// Trata uma tecla. `false` deixa o controle em foco ficar com ela.
    pub fn on_key(self: &Rc<Self>, key: Key) -> bool {
        let tab = self.visible_tab();
        let Some(page) = self.page(tab) else { return false };
        let own = key.shortcut().and_then(|shortcut| {
            self.on_lyrics_key(&shortcut)
                .or_else(|| self.on_explorer_key(key, &shortcut))
                .or_else(|| crate::autodj::on_key(self, tab, &shortcut))
        });
        if let Some(handled) = own.or_else(|| self.on_screen_key(tab, key)) {
            return handled;
        }
        let in_list = page.list.has_focus();
        let in_player = page.surface.has_focus();
        let Some(shortcut) = key.shortcut() else { return false };

        match shortcut.as_str() {
            "Escape" if self.leave_fullscreen() => return true,
            "Ctrl+Tab" => {
                self.cycle_tabs(true);
                return true;
            }
            "Ctrl+Shift+Tab" => {
                self.cycle_tabs(false);
                return true;
            }
            "Ctrl+C" => return self.run_true("copy_selection"),
            "Ctrl+V" => return self.run_true("paste"),
            "Ctrl+Shift+V" => return self.run_true("paste_without_playing"),
            "Tab" | "Shift+Tab" if in_list || in_player => return self.run_true("toggle_item_navigation"),
            "Escape" if in_list => return self.run_true("toggle_item_navigation"),
            _ => {}
        }
        if in_list && self.on_list_key(tab, key, &shortcut) {
            return true;
        }
        // Teclas simples só valem no player: num botão, o Espaço é do botão;
        // na lista, as setas andam e as letras procuram.
        if !in_player && keytune_core::shortcuts::is_bare(&shortcut) {
            return false;
        }
        if shortcut == "Enter" {
            self.play_visible();
            return true;
        }
        let command = self.state.borrow().keymap.action(&shortcut);
        command.is_some_and(|command| self.run_true(command))
    }

    fn run_true(self: &Rc<Self>, command: &str) -> bool {
        self.run(command);
        true
    }

    fn on_list_key(self: &Rc<Self>, tab: usize, key: Key, shortcut: &str) -> bool {
        let Some(page) = self.page(tab) else { return false };
        match shortcut {
            "Enter" => {
                if let Some(row) = focused_row(&page.list) {
                    self.play_item(tab, row);
                }
                true
            }
            "Delete" | "Back" => {
                self.remove_rows(tab, &selected_rows(&page.list));
                true
            }
            "Shift+F10" | "Menu" => {
                self.show_item_menu(tab);
                true
            }
            "Up" | "Down" => {
                self.play_edge_sound(&page.list, shortcut == "Down");
                false
            }
            _ if key.modifiers.control || key.modifiers.alt => false,
            _ => match u32::try_from(key.code).ok().and_then(char::from_u32) {
                Some(letter) if letter.is_alphanumeric() && key.code < WXK_START => self.type_letter(tab, letter),
                _ => false,
            },
        }
    }

    fn type_letter(&self, tab: usize, letter: char) -> bool {
        let Some(page) = self.page(tab) else { return false };
        let found = {
            let mut state = self.state.borrow_mut();
            let Some(tab) = state.tabs.get_mut(tab) else { return false };
            let now = Instant::now();
            let restart = tab.last_letter.is_none_or(|last| now - last > TYPE_AHEAD_RESET);
            tab.last_letter = Some(now);
            tab.type_ahead.type_char(letter, focused_row(&page.list), restart)
        };
        if let Some(row) = found {
            select_row(&page.list, row);
        }
        true
    }

    fn show_item_menu(self: &Rc<Self>, tab: usize) {
        let Some(page) = self.page(tab) else { return };
        let mut menu = Menu::builder().build();
        let commands = [
            ("copy_selection", "Copiar seleção\tCtrl+C"),
            ("copy_selection_path", "Copiar caminho da seleção"),
            ("paste", "Colar\tCtrl+V"),
            ("paste_without_playing", "Colar sem tocar\tCtrl+Shift+V"),
            ("enqueue_item", "Adicionar à &Fila\tCtrl+Shift+F"),
            ("edit_tags", "Editar ta&gs... (Ctrl+I)"),
            ("convert_selection", "Converter &seleção... (Ctrl+Shift+K na lista)"),
            ("download_selection", "Baixar &seleção... (Ctrl+Shift+B na lista)"),
            ("remove_selected", "Remover seleção"),
        ];
        const FIRST: i32 = 7500;
        for (index, (_, label)) in commands.iter().enumerate() {
            menu.append(FIRST + index as i32, &tr(label), "", ItemKind::Normal);
        }
        crate::autodj::extend_item_menu(self, tab, &menu);
        // Um vídeo do YouTube sozinho ganha os detalhes e os comentários.
        const YOUTUBE: i32 = 7600;
        let youtube = match self.selected_paths().as_slice() {
            [path] => crate::yt_details::playlist_actions(self, path),
            _ => Vec::new(),
        };
        for (index, (text, _)) in youtube.iter().enumerate() {
            menu.append(YOUTUBE + index as i32, text, "", ItemKind::Normal);
        }
        let app = self.clone();
        menu.on_selected(move |event| {
            if let Some((_, open)) = usize::try_from(event.get_id() - YOUTUBE).ok().and_then(|i| youtube.get(i)) {
                open(&app);
            } else if let Some((command, _)) =
                usize::try_from(event.get_id() - FIRST).ok().and_then(|i| commands.get(i))
            {
                app.run(command);
            } else {
                crate::autodj::on_item_menu(&app, event.get_id());
            }
        });
        page.list.popup_menu(&mut menu, None);
    }

    pub fn run(self: &Rc<Self>, command: &str) {
        let (step, seek) = {
            let state = self.state.borrow();
            (state.settings.int("volume_step"), state.settings.int("seek_step_seconds") * 1000)
        };
        match command {
            "play_pause" => self.toggle_pause(),
            "stop" => self.stop(),
            "previous_track" | "previous_track_alt" => self.play_adjacent(Direction::Previous),
            "next_track" | "next_track_alt" => self.play_adjacent(Direction::Next),
            "volume_up" => self.change_volume(step, false),
            "volume_down" => self.change_volume(-step, false),
            "toggle_shuffle" => self.toggle_shuffle(),
            "cycle_repeat" => self.cycle_repeat(),
            "autoplay_next" => self.toggle_autoplay_next(),
            "increase_rate" => self.change_rate(Some(0.25)),
            "decrease_rate" => self.change_rate(Some(-0.25)),
            "reset_rate" => self.change_rate(None),
            "increase_pitch" => self.change_pitch(Some(1)),
            "decrease_pitch" => self.change_pitch(Some(-1)),
            "reset_pitch" => self.change_pitch(None),
            "seek_backward" => self.seek_by(-seek),
            "seek_forward" => self.seek_by(seek),
            "seek_backward_large" => self.seek_by(-LARGE_SEEK_STEP_MS),
            "seek_forward_large" => self.seek_by(LARGE_SEEK_STEP_MS),
            "seek_start" => self.seek_to_edge(false),
            "seek_end" => self.seek_to_edge(true),
            "announce_time" => self.announce_time(),
            "announce_volume" => self.announce_volume(),
            "announce_status" => self.announce_status(),
            "first_item" => self.play_boundary(false),
            "last_item" => self.play_boundary(true),
            "previous_chapter" => self.go_to_chapter(Direction::Previous),
            "next_chapter" => self.go_to_chapter(Direction::Next),
            "media_chapters" => {
                if !crate::yt_details::choose_chapter(self) {
                    self.choose_chapter()
                }
            }
            "toggle_ab_repeat" => self.toggle_ab_repeat(),
            "clear_ab_repeat" => self.clear_ab_repeat(),
            "cycle_audio_output" => self.choose_output(),
            "choose_audio_track" => {
                if !crate::yt_details::choose_audio(self) {
                    self.choose_track("audio")
                }
            }
            "choose_subtitle" => self.choose_track("sub"),
            "load_subtitle" => self.load_subtitle(),
            "toggle_read_subtitles" => self.toggle_setting(
                "read_subtitles",
                "toggle_read_subtitles",
                "Leitura de legendas ligada.",
                "Leitura de legendas desligada.",
            ),
            "toggle_volume_normalization" => self.toggle_sound(
                "audio_normalization_enabled",
                "Normalização de volume ligada.",
                "Normalização de volume desligada.",
            ),
            "toggle_skip_silence" => {
                self.toggle_sound(
                    "audio_skip_silence_enabled",
                    "Pular silêncio ligado. As pausas longas passam rápido; rádios ao vivo tocam normal.",
                    "Pular silêncio desligado.",
                );
            }
            "cycle_replaygain" => self.cycle_replaygain(),
            "next_equalizer_preset" => self.step_preset(true),
            "previous_equalizer_preset" => self.step_preset(false),
            "open_equalizer" => self.show_equalizer(),
            "sleep_timer" => self.configure_sleep_timer(),
            "sleep_timer_end_of_track" => self.set_sleep_timer(SleepTimer::EndOfTrack),
            "sleep_timer_status" => self.announce_sleep_timer(),
            "sleep_timer_cancel" => self.cancel_sleep_timer(),
            "open_file" => self.choose_files(OpenMode::Here),
            "open_without_playing" => self.choose_files(OpenMode::Append),
            "open_folder" => self.toggle_explorer(),
            "recent_media_files" => self.open_recent("recent_media_files", "Arquivos recentes"),
            "recent_folders" => self.open_recent("recent_folders", "Pastas recentes"),
            "recent_playlists" => self.open_recent("recent_playlists", "Playlists recentes"),
            "copy_selection" => self.copy_selection(),
            "copy_selection_path" => self.copy_selection_path(),
            "copy_playing_path" => self.copy_playing(),
            "paste" => self.paste(OpenMode::Here),
            "paste_without_playing" => self.paste(OpenMode::Append),
            "save_playlist" => self.save_playlist(),
            "new_playlist" => {
                let tab = self.add_tab();
                self.show_tab(tab, true);
            }
            "next_tab" => self.cycle_tabs(true),
            "previous_tab" => self.cycle_tabs(false),
            "close_tab" => self.close_tab(),
            "close_media" => self.close_media(),
            "play_selected" => {
                let tab = self.playlist_tab();
                if let Some(row) = self.page(tab).and_then(|page| focused_row(&page.list)) {
                    self.play_item(tab, row);
                }
            }
            "remove_selected" => {
                let tab = self.playlist_tab();
                if let Some(page) = self.page(tab) {
                    self.remove_rows(tab, &selected_rows(&page.list));
                }
            }
            "move_item_up" => self.move_item(Direction::Previous),
            "move_item_down" => self.move_item(Direction::Next),
            "enqueue_item" => self.enqueue(),
            "manage_queue" => self.manage_queue(),
            "toggle_item_navigation" => self.toggle_navigation(),
            "find_item" => self.find_item(),
            "find_next" => self.repeat_search(true),
            "find_previous" => self.repeat_search(false),
            "add_bookmark" => self.add_bookmark(),
            "next_bookmark" => self.step_bookmark(true),
            "previous_bookmark" => self.step_bookmark(false),
            "bookmarks_list" => self.show_bookmarks(),
            "repeat_between_bookmarks" => self.repeat_between_bookmarks(),
            "toggle_favorite" => self.toggle_favorite(),
            "rate_0" | "rate_1" | "rate_2" | "rate_3" | "rate_4" | "rate_5" => {
                self.rate(i64::from(command.as_bytes()[5] - b'0'));
            }
            "announce_library_marks" => self.announce_marks(),
            "search_library" => self.search_library(),
            "continue_listening" => self.continue_listening(),
            "open_favorites" => self.open_favorites(),
            "playback_history" => self.show_history(),
            "clear_playback_history" => self.clear_history(|| {}),
            "retrospective" => self.show_retrospective(),
            "index_library_folder" => self.index_folder(),
            "refresh_library_index" => self.refresh_index(),
            "clear_resume_positions" => self.clear_positions(),
            "clear_library_index" => self.clear_library(),
            "library_statistics" => self.library_statistics(),
            "open_radio" => self.open_screen(Kind::Radio),
            "open_podcasts" => self.open_screen(Kind::Podcasts),
            "open_youtube_music" => self.open_screen(Kind::Youtube),
            "like_media" => self.rate_on_youtube(Rating::Like),
            "dislike_media" => self.rate_on_youtube(Rating::Dislike),
            "add_to_youtube_playlist" => self.add_current_to_youtube_playlist(),
            "start_radio" => self.start_radio(),
            "toggle_related_autoplay" => self.toggle_related(),
            "toggle_lyrics" => self.toggle_lyrics(),
            "preferences" => self.show_preferences(),
            "customize_keyboard" => self.customize_keyboard(),
            "toggle_video_output" => self.toggle_video_output(),
            "toggle_video_fullscreen" => self.toggle_fullscreen(),
            "changelog" => self.show_changelog(),
            "open_manual" => self.show_manual(),
            "download_current" => self.download_current(),
            "download" => self.download_focused(),
            "download_selection" => self.download_selection(),
            "download_playlist" => self.download_playlist(),
            "convert" => self.convert_focused(),
            "convert_current" => self.convert_current(),
            "convert_selection" => self.convert_selection(),
            "edit_tags" => self.edit_tags(),
            "save_copy_with_effects" => self.save_copy(),
            "smart_playlists" => self.show_smart_playlists(),
            "keyboard_help" => self.show_shortcuts(),
            "about" => self.show_about(),
            "exit" => self.exit(),
            "hide_to_tray" => self.hide_to_tray(),
            "toggle_tray" => self.toggle_tray(),
            "broadcast_volume_up" => self.change_broadcast_volume(step),
            "broadcast_volume_down" => self.change_broadcast_volume(-step),
            // Os que ainda não foram migrados dizem isso, em vez de não fazer nada.
            _ => {
                if !self.run_extra(command) {
                    self.announce(tr("Esta função ainda não está na versão em Rust."), Notice::Errors);
                }
            }
        }
    }

    // Abas

    pub fn refresh_tab_title(&self, tab: usize) {
        let title = self.state.borrow().tabs.get(tab).map(|tab| tab.playlist.title.clone());
        if let Some(title) = title {
            self.ui.notebook.set_page_text(tab, &title);
        }
    }

    /// Uma aba vazia para receber o que foi aberto: a que está à vista, se der.
    pub fn empty_tab(&self) -> usize {
        let visible = self.playlist_tab();
        let is_empty = self.state.borrow().tabs[visible].playlist.is_empty();
        if is_empty { visible } else { self.add_tab() }
    }

    pub fn show_tab(&self, tab: usize, announce: bool) {
        // `change_selection` não avisa a troca: quem fala é esta função.
        self.ui.notebook.change_selection(tab);
        self.refresh_list(tab);
        let is_screen = self.state.borrow().tabs.get(tab).is_some_and(|tab| tab.screen.is_some());
        if let Some(page) = self.page(tab) {
            if is_screen { page.list.set_focus() } else { page.surface.set_focus() }
        }
        if announce && is_screen {
            let title = self.state.borrow().tabs[tab].playlist.title.clone();
            self.announce(tr!("Aba {num}: {title}.", num = tab + 1, title = title), Notice::Navigation);
        } else if announce {
            let text = describe_tab(&self.state.borrow(), tab);
            self.announce(text, Notice::Navigation);
        }
    }

    fn cycle_tabs(&self, forward: bool) {
        let count = self.state.borrow().tabs.len();
        if count < 2 {
            return;
        }
        let current = self.visible_tab();
        self.show_tab(if forward { (current + 1) % count } else { (current + count - 1) % count }, true);
    }

    fn close_tab(self: &Rc<Self>) {
        let tab = self.visible_tab();
        let title = self.state.borrow().tabs[tab].playlist.title.clone();
        let is_playing = self.state.borrow().playing_tab == tab;
        if is_playing {
            let mut state = self.state.borrow_mut();
            state.resolving = None;
            state.drop_next_track();
        }
        if is_playing && let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.stop();
        }
        // Sem nenhuma playlist não há onde tocar.
        let is_last = {
            let state = self.state.borrow();
            !state.tabs.iter().enumerate().any(|(index, other)| index != tab && other.screen.is_none())
        };
        if is_last {
            self.add_silent_tab();
        }
        {
            let mut state = self.state.borrow_mut();
            state.tabs.remove(tab);
            if state.playing_tab > tab {
                state.playing_tab -= 1;
            }
            state.playing_tab = state.playing_tab.min(state.tabs.len() - 1);
            if state.tabs[state.playing_tab].screen.is_some() {
                state.playing_tab = state.tabs.iter().position(|tab| tab.screen.is_none()).unwrap_or(0);
            }
        }
        self.ui.notebook.remove_page(tab);
        self.play_sound(Sound::TabClosed);
        let next = tab.min(self.state.borrow().tabs.len() - 1);
        self.show_tab(next, false);
        self.refresh_title();
        self.refresh_time();
        let text = if is_last {
            tr!("Fechou {title}. Nova playlist vazia.", title = title)
        } else {
            let state = self.state.borrow();
            let next = &state.tabs[next].playlist;
            let closed = tr!("Fechou {title}.", title = title);
            format!("{closed} {}. {}", next.title, crate::playback::describe_position(next))
        };
        self.announce(text, Notice::Navigation);
    }

    fn close_media(&self) {
        let had_media = self.state.borrow().has_media();
        if !had_media {
            self.announce(tr("Nenhuma mídia carregada."), Notice::Errors);
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            self.stop_waiting_for_related();
            state.resolving = None;
            state.drop_next_track();
            state.playing_mut().remember_position(0, false);
            // A aba do arquivo avulso esvazia e continua pronta para o próximo.
            if state.playing().standalone_tab {
                state.playing_mut().set_items(Vec::new(), None, None);
                state.playing_mut().standalone_tab = true;
            }
            if let Some(deck) = &mut state.deck {
                deck.stop();
            }
        }
        let tab = self.state.borrow().playing_tab;
        self.refresh_list(tab);
        self.refresh_title();
        self.refresh_time();
        self.announce(tr("Mídia fechada."), Notice::Playback);
    }

    fn toggle_navigation(&self) {
        let tab = self.visible_tab();
        // Nas abas de rádios e podcasts o Tab comum já anda entre os campos.
        let is_screen = self.state.borrow().tabs[tab].screen.is_some();
        let Some(page) = self.page(tab).filter(|_| !is_screen) else { return };
        if page.list.has_focus() {
            page.surface.set_focus();
        } else {
            if focused_row(&page.list).is_none() {
                select_row(&page.list, 0);
            }
            page.list.set_focus();
        }
    }

    // Itens

    fn remove_rows(self: &Rc<Self>, tab: usize, rows: &[usize]) {
        let Some(page) = self.page(tab) else { return };
        let names: Vec<String> = {
            let state = self.state.borrow();
            let labels = state.tabs[tab].playlist.labels();
            rows.iter().filter_map(|row| labels.get(*row).cloned()).collect()
        };
        let (removed, was_playing, left) = {
            let mut state = self.state.borrow_mut();
            let playing_tab = state.playing_tab == tab;
            if playing_tab {
                state.drop_next_track();
            }
            let playlist = &mut state.tabs[tab].playlist;
            let was_playing = playing_tab && playlist.current_index().is_some_and(|index| rows.contains(&index));
            let removed = playlist.remove(rows);
            let left = playlist.len();
            if removed && was_playing {
                state.resolving = None;
                if let Some(deck) = &mut state.deck {
                    deck.stop();
                }
            }
            (removed, was_playing, left)
        };
        if !removed {
            return;
        }
        self.refresh_list(tab);
        if left > 0 {
            select_row(&page.list, rows[0].min(left - 1));
        }
        if was_playing {
            self.refresh_title();
            self.refresh_time();
        }
        let text = match (names.as_slice(), left) {
            ([name], 0) => tr!("{prefix}: {name}. Playlist vazia.", prefix = tr("Item removido"), name = name),
            ([name], _) => tr!(
                "{prefix}: {name}. {count} itens na playlist.",
                prefix = tr("Item removido"),
                name = name,
                count = left
            ),
            (names, 0) => {
                tr!("{prefix}: {count} itens. Playlist vazia.", prefix = tr("Itens removidos"), count = names.len())
            }
            (names, _) => tr!(
                "{prefix}: {removed} itens removidos. {count} itens na playlist.",
                prefix = tr("Itens removidos"),
                removed = names.len(),
                count = left
            ),
        };
        self.announce(text, Notice::Confirmations);
        // A faixa que tocava saiu: a que ficou no lugar dela assume.
        if was_playing && left > 0 {
            self.play_item(tab, rows[0].min(left - 1));
        }
    }

    fn move_item(&self, direction: Direction) {
        let tab = self.playlist_tab();
        let Some(page) = self.page(tab) else { return };
        let focused = page.list.has_focus().then(|| focused_row(&page.list)).flatten();
        let moved = {
            let mut state = self.state.borrow_mut();
            let playlist = &mut state.tabs[tab].playlist;
            match focused.or(playlist.current_index()) {
                None => Err("Nenhum item atual para reordenar."),
                Some(_) if playlist.len() < 2 => Err("A playlist precisa de pelo menos dois itens para reordenar."),
                Some(index) => match (playlist.move_item(index, direction), direction) {
                    (Some(target), _) => Ok((target, playlist.len(), playlist.labels()[target].clone())),
                    (None, Direction::Previous) => Err("O item já está no topo da playlist."),
                    (None, Direction::Next) => Err("O item já está no final da playlist."),
                },
            }
        };
        match moved {
            Ok((target, total, name)) => {
                self.refresh_list(tab);
                select_row(&page.list, target);
                let text = tr!(
                    "Item movido para a posição {pos} de {total}: {name}.",
                    pos = target + 1,
                    total = total,
                    name = name
                );
                self.announce(text, Notice::Confirmations);
            }
            Err(text) => self.announce(tr(text), Notice::Navigation),
        }
    }

    /// Põe a seleção na fila, ou tira o que já está nela.
    fn enqueue(&self) {
        let tab = self.playlist_tab();
        let Some(page) = self.page(tab) else { return };
        let rows = selected_rows(&page.list);
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        let found = {
            let mut state = self.state.borrow_mut();
            let playlist = &mut state.tabs[tab].playlist;
            let rows = if rows.is_empty() { playlist.current_index().into_iter().collect() } else { rows };
            let entries: Vec<(String, String)> = rows
                .iter()
                .filter_map(|row| Some((playlist.items().get(*row)?.clone(), playlist.labels()[*row].clone())))
                .collect();
            for (path, label) in &entries {
                if playlist.queue().any(|queued| queued == path) {
                    playlist.dequeue(path);
                    removed.push(label.clone());
                } else if playlist.enqueue(path, None) {
                    added.push(label.clone());
                }
            }
            !entries.is_empty()
        };
        let text = match (added.as_slice(), removed.as_slice()) {
            _ if !found => return self.announce(tr("Nenhum item selecionado para adicionar à fila."), Notice::Errors),
            ([], []) => return self.announce(tr("Nenhum item pôde ser adicionado à fila."), Notice::Errors),
            ([item], []) => tr!("{item} adicionado à fila de reprodução.", item = item),
            (items, []) => tr!("{count} itens adicionados à fila de reprodução.", count = items.len()),
            ([], [item]) => tr!("{item} removido da fila de reprodução.", item = item),
            ([], items) => tr!("{count} itens removidos da fila de reprodução.", count = items.len()),
            (added, removed) => tr!(
                "{added} itens adicionados e {removed} removidos da fila de reprodução.",
                added = added.len(),
                removed = removed.len()
            ),
        };
        self.play_sound(if added.is_empty() { Sound::QueueRemoved } else { Sound::QueueAdded });
        self.announce(text, Notice::Confirmations);
    }

    fn manage_queue(self: &Rc<Self>) {
        let tab = self.playlist_tab();
        let mut selected = 0;
        loop {
            let (paths, names): (Vec<String>, Vec<String>) = {
                let state = self.state.borrow();
                let playlist = &state.tabs[tab].playlist;
                playlist
                    .queue()
                    .filter_map(|path| Some((path.to_owned(), playlist.labels()[playlist.index_of(path)?].clone())))
                    .unzip()
            };
            if paths.is_empty() {
                let text = "A fila de reprodução está vazia. Use Ctrl+Shift+F para adicionar itens.";
                self.announce(tr(text), Notice::Errors);
                return;
            }
            let actions = [tr("&Remover"), tr("&Subir"), tr("&Descer"), tr("&Limpar tudo")];
            let title = tr("Gerenciar fila de reprodução");
            let answer = dialogs::list(&self.ui.frame, &title, &tr("&Itens na fila:"), &names, selected, &actions);
            let (action, row) = match answer {
                ListAnswer::Action(3, _) => (3, 0),
                ListAnswer::Action(action, Some(row)) => (action, row),
                _ => return,
            };
            if action == 3 {
                let text = tr!("Deseja remover todos os {count} itens da fila de reprodução?", count = names.len());
                if dialogs::confirm(&self.ui.frame, &tr("Limpar a fila de reprodução"), &text) {
                    self.state.borrow_mut().tabs[tab].playlist.clear_queue();
                    self.announce(tr("Fila de reprodução esvaziada."), Notice::Confirmations);
                    return;
                }
                continue;
            }
            selected = row;
            let name = &names[row];
            if action == 0 {
                self.play_sound(Sound::QueueRemoved);
            }
            let text = {
                let mut state = self.state.borrow_mut();
                let playlist = &mut state.tabs[tab].playlist;
                if action == 0 {
                    playlist.dequeue(&paths[row]);
                    if names.len() > 1 {
                        tr!("{item} removido da fila.", item = name)
                    } else {
                        tr!("{item} removido. A fila está vazia.", item = name)
                    }
                } else {
                    let up = action == 1;
                    match playlist.move_queued(row, if up { Direction::Previous } else { Direction::Next }) {
                        Some(target) => {
                            selected = target;
                            let (pos, total) = (target + 1, names.len());
                            tr!("{item} movido para a posição {pos} de {total}.", item = name, pos = pos, total = total)
                        }
                        None if up => tr("O item já está no topo da fila."),
                        None => tr("O item já está no fim da fila."),
                    }
                }
            };
            self.announce(text, Notice::Confirmations);
            if names.len() == 1 && action == 0 {
                return;
            }
        }
    }

    pub fn copy_text(&self, text: &str, message: String) {
        if Clipboard::get().set_text(text) {
            self.announce(message, Notice::Confirmations);
        } else {
            self.announce(tr("Não foi possível acessar a área de transferência."), Notice::Errors);
        }
    }

    /// Copia arquivos do computador como arquivos, para colar também no Windows.
    /// Com um link no meio, só o texto serve.
    pub fn copy_files(&self, paths: &[String], message: String) {
        if paths.iter().any(|path| keytune_core::media::is_remote(path)) {
            return self.copy_text(&paths.join("\n"), message);
        }
        let mut files = FileDataObject::new();
        paths.iter().for_each(|path| files.add_file(path));
        let clipboard = Clipboard::get();
        let copied = clipboard.locker().is_some_and(|_open| clipboard.set_data(&mut files));
        if copied {
            self.announce(message, Notice::Confirmations);
        } else {
            self.announce(tr("Não foi possível acessar a área de transferência."), Notice::Errors);
        }
    }

    fn selected_paths(&self) -> Vec<String> {
        let tab = self.playlist_tab();
        let Some(page) = self.page(tab) else { return Vec::new() };
        let state = self.state.borrow();
        let items = state.tabs[tab].playlist.items();
        selected_rows(&page.list).iter().filter_map(|row| items.get(*row).cloned()).collect()
    }

    /// Copia os caminhos como texto, e não os arquivos.
    fn copy_selection_path(&self) {
        let paths = self.selected_paths();
        let message = match paths.as_slice() {
            [] => return self.announce(tr("Nenhum item selecionado para copiar."), Notice::Errors),
            [path] if keytune_core::media::is_remote(path) => tr("Link copiado."),
            [_] => tr("Caminho copiado."),
            paths => tr!("{count} itens copiados.", count = paths.len()),
        };
        self.copy_text(&paths.join("\n"), message);
    }

    fn copy_selection(&self) {
        let paths = self.selected_paths();
        match paths.len() {
            0 => self.announce(tr("Nenhum item selecionado para copiar."), Notice::Errors),
            1 => self.copy_files(&paths, tr("Item copiado.")),
            count => self.copy_files(&paths, tr!("{count} itens copiados.", count = count)),
        }
    }

    fn copy_playing(&self) {
        let path = self.state.borrow().player().path;
        match path {
            Some(path) => {
                let is_link = keytune_core::media::is_remote(&path);
                let text = if is_link { "Link da mídia atual copiado." } else { "Caminho da mídia atual copiado." };
                self.copy_text(&path, tr(text));
            }
            None => self.announce(tr("Nenhuma mídia está sendo reproduzida no momento."), Notice::Errors),
        }
    }

    fn paste(self: &Rc<Self>, mode: OpenMode) {
        let clipboard = Clipboard::get();
        let files = FileDataObject::new();
        let has_files = clipboard.locker().is_some_and(|_open| clipboard.get_data(&files));
        let text = if has_files { files.get_files().join("\n") } else { clipboard.get_text().unwrap_or_default() };
        let paths: Vec<String> =
            text.lines().map(|line| line.trim().trim_matches('"').to_owned()).filter(|line| !line.is_empty()).collect();
        if paths.is_empty() {
            self.announce(tr("A área de transferência está vazia."), Notice::Errors);
        } else if paths.iter().any(|path| !keytune_core::media::is_remote(path) && !std::path::Path::new(path).exists())
        {
            self.announce(tr("Conteúdo da área de transferência não suportado."), Notice::Errors);
        } else {
            self.open_paths(paths, mode);
        }
    }

    // Busca na lista

    /// Se há uma lista à vista para localizar; senão avisa. As abas de rádios,
    /// podcasts e YouTube têm a busca delas.
    fn can_search_items(&self) -> bool {
        let has_items = if self.is_explorer_focused() {
            !self.explorer_labels().is_empty()
        } else {
            let state = self.state.borrow();
            let tab = &state.tabs[self.visible_tab()];
            tab.screen.is_none() && !tab.playlist.is_empty()
        };
        if !has_items {
            self.announce(tr("Não há itens para localizar nesta aba."), Notice::Errors);
        }
        has_items
    }

    fn find_item(&self) {
        if !self.can_search_items() {
            return;
        }
        let in_explorer = self.is_explorer_focused();
        let last = self.state.borrow().last_search.clone();
        let Some(text) = dialogs::ask_text(&self.ui.frame, &tr("Localizar item"), &tr("&Localizar"), &last) else {
            return;
        };
        let text = text.trim().to_owned();
        if text.is_empty() {
            self.announce(tr("Digite um texto para localizar."), Notice::Errors);
            return;
        }
        self.state.borrow_mut().last_search = text;
        self.search(in_explorer, true, true);
    }

    fn repeat_search(&self, forward: bool) {
        if self.state.borrow().last_search.is_empty() {
            self.find_item()
        } else if self.can_search_items() {
            self.search(self.is_explorer_focused(), forward, false)
        }
    }

    fn search(&self, in_explorer: bool, forward: bool, include_current: bool) {
        let tab = self.playlist_tab();
        let Some(page) = self.page(tab) else { return };
        let list = if in_explorer { self.ui.explorer.list } else { page.list };
        let focused = focused_row(&list);
        let (query, matches, count) = {
            let state = self.state.borrow();
            let needle = normalize_search_text(&state.last_search);
            let labels = if in_explorer { self.explorer_labels() } else { state.tabs[tab].playlist.labels().to_vec() };
            let matches: Vec<usize> = (0..labels.len())
                .filter(|row| !needle.is_empty() && normalize_search_text(&labels[*row]).contains(&needle))
                .collect();
            (state.last_search.clone(), matches, labels.len())
        };
        let start = focused.unwrap_or(if forward { 0 } else { count.saturating_sub(1) });
        let include_current = include_current || focused.is_none();
        let ahead = |row: usize| if forward { row > start } else { row < start };
        let accepts = |row: &usize| ahead(*row) || (include_current && *row == start);
        let direct =
            if forward { matches.iter().copied().find(accepts) } else { matches.iter().rev().copied().find(accepts) };
        // Passou da ponta: recomeça do outro lado.
        let found = direct.or(if forward { matches.first() } else { matches.last() }.copied());
        let Some(row) = found else {
            let text = tr!("Nenhum item corresponde a \"{query}\".", query = query);
            self.status(&text);
            self.announce(text, Notice::Errors);
            return;
        };
        list.set_focus();
        select_row(&list, row);
        // Mover o foco já faz o leitor de tela ler o item; a posição fica na barra de status.
        let position = matches.iter().position(|found| *found == row).unwrap_or(0) + 1;
        let total = matches.len();
        let text = match (direct.is_none() && row != start, forward) {
            (true, true) => tr!(
                "Busca \"{query}\": resultado {position} de {total}, voltando ao início da lista.",
                query = query,
                position = position,
                total = total
            ),
            (true, false) => tr!(
                "Busca \"{query}\": resultado {position} de {total}, voltando ao fim da lista.",
                query = query,
                position = position,
                total = total
            ),
            _ => tr!(
                "Busca \"{query}\": resultado {position} de {total}.",
                query = query,
                position = position,
                total = total
            ),
        };
        self.status(&text);
    }

    // Capítulos e repetição A-B

    fn go_to_chapter(&self, direction: Direction) {
        let player = self.state.borrow().player();
        if player.chapters.is_empty() {
            self.announce(tr("Esta mídia não tem capítulos."), Notice::Errors);
            return;
        }
        let position = player.position_ms.unwrap_or(0);
        let current = player.chapters.iter().rposition(|(start, _)| *start <= position).unwrap_or(0);
        let target = match direction {
            Direction::Next => Some(current + 1).filter(|index| *index < player.chapters.len()),
            // Já dentro do capítulo, volta ao começo dele.
            Direction::Previous if position - player.chapters[current].0 > 3000 => Some(current),
            Direction::Previous => current.checked_sub(1),
        };
        match target {
            Some(index) => self.jump_to_chapter(&player.chapters, index),
            None => {
                let last = direction == Direction::Next;
                let text = if last { "Este é o último capítulo." } else { "Este é o primeiro capítulo." };
                self.announce(tr(text), Notice::Navigation);
            }
        }
    }

    fn jump_to_chapter(&self, chapters: &[(i64, String)], index: usize) {
        self.seek_to(chapters[index].0);
        self.state.borrow_mut().last_chapter = Some(index);
        self.announce(chapter_name(chapters, index), Notice::Navigation);
    }

    fn choose_chapter(&self) {
        let player = self.state.borrow().player();
        if player.chapters.is_empty() {
            self.announce(tr("Esta mídia não tem capítulos."), Notice::Errors);
            return;
        }
        let names: Vec<String> = (0..player.chapters.len())
            .map(|index| format!("{} — {}", chapter_name(&player.chapters, index), clock(player.chapters[index].0)))
            .collect();
        let position = player.position_ms.unwrap_or(0);
        let current = player.chapters.iter().rposition(|(start, _)| *start <= position).unwrap_or(0);
        if let Some(index) = dialogs::choose(&self.ui.frame, &tr("Capítulos"), &tr("&Capítulos:"), &names, current) {
            self.jump_to_chapter(&player.chapters, index);
        }
    }

    fn toggle_ab_repeat(&self) {
        let player = self.state.borrow().player();
        let (Some(path), Some(position)) = (player.path.clone(), player.position_ms) else {
            self.announce(tr("Nenhuma mídia carregada."), Notice::Errors);
            return;
        };
        if player.live {
            self.announce(tr("Transmissões ao vivo não aceitam repetição A-B."), Notice::Errors);
            return;
        }
        if player.ab_loop.is_some() {
            self.clear_ab_repeat();
            return;
        }
        let start = self.state.borrow().ab_start.clone().filter(|start| start.path == path);
        match start {
            None => {
                self.state.borrow_mut().ab_start = Some(AbStart { path, position_ms: position });
                let text =
                    tr!("Início da repetição em {position}. Marque o fim do trecho.", position = clock(position));
                self.announce(text, Notice::Confirmations);
            }
            Some(start) => {
                let (from, to) = (start.position_ms.min(position), start.position_ms.max(position));
                if to - from < 500 {
                    let text = tr!(
                        "O trecho precisa ter pelo menos meio segundo. O início continua em {position}.",
                        position = clock(start.position_ms)
                    );
                    self.announce(text, Notice::Errors);
                    return;
                }
                self.start_ab_loop(from, to);
            }
        }
    }

    pub fn start_ab_loop(&self, from: i64, to: i64) {
        {
            let mut state = self.state.borrow_mut();
            state.ab_start = None;
            if let Some(deck) = &state.deck {
                deck.active().set_ab_loop(Some((from, to)));
                deck.active().seek_to(from);
            }
        }
        let text = tr!("Repetindo de {start} a {end}.", start = clock(from), end = clock(to));
        self.announce(text, Notice::Confirmations);
    }

    fn clear_ab_repeat(&self) {
        let (looping, started) = {
            let mut state = self.state.borrow_mut();
            let looping = state.player().ab_loop.is_some();
            if looping && let Some(deck) = &state.deck {
                deck.active().set_ab_loop(None);
            }
            (looping, state.ab_start.take().is_some())
        };
        if looping {
            self.announce(tr("Repetição A-B desligada."), Notice::Confirmations);
        } else if started {
            self.announce(tr("Início da repetição desmarcado."), Notice::Confirmations);
        } else {
            self.announce(tr("Nenhuma repetição A-B ligada."), Notice::Errors);
        }
    }

    // Som

    fn toggle_autoplay_next(&self) {
        let enabled = !self.state.borrow().settings.bool("autoplay_next");
        self.set_setting("autoplay_next", enabled);
        self.check_menu("autoplay_next", enabled);
        let status = tr(if enabled { "ativada" } else { "desativada" });
        self.announce(tr!("Reprodução automática {status}.", status = status), Notice::State);
    }

    fn toggle_setting(&self, key: &str, menu: &str, on: &str, off: &str) {
        let enabled = !self.state.borrow().settings.bool(key);
        self.set_setting(key, enabled);
        self.check_menu(menu, enabled);
        self.announce(tr(if enabled { on } else { off }), Notice::State);
    }

    fn toggle_sound(&self, key: &str, on: &str, off: &str) {
        let enabled = !self.state.borrow().settings.bool(key);
        self.set_setting(key, enabled);
        self.apply_filters();
        self.announce(tr(if enabled { on } else { off }), Notice::State);
    }

    fn cycle_replaygain(&self) {
        let (mode, name, description) = match self.state.borrow().settings.text("audio_replaygain_mode") {
            "off" => ("track", "Por faixa", "Cada faixa toca no volume medido para ela."),
            "track" => {
                ("album", "Por álbum", "O álbum inteiro sobe ou desce junto, sem mudar a diferença entre as faixas.")
            }
            _ => ("off", "Desligado", "O ganho gravado nos arquivos é ignorado."),
        };
        self.set_setting("audio_replaygain_mode", mode);
        self.apply_filters();
        let mut text = tr!("ReplayGain: {mode}. {description}", mode = tr(name), description = tr(description));
        if mode != "off" && self.state.borrow().settings.bool("audio_normalization_enabled") {
            text = format!("{text} {}", tr("A normalização de volume fica só para os arquivos sem ReplayGain."));
        }
        self.announce(text, Notice::State);
    }

    /// Troca o preset da aba, se ela tem o dela, ou o geral.
    pub fn use_preset(&self, id: &str, name: &str) {
        self.select_preset(id);
        self.announce(tr!("Equalizador: {name}.", name = name), Notice::State);
    }

    pub fn select_preset(&self, id: &str) {
        {
            let mut state = self.state.borrow_mut();
            if state.playing().equalizer_custom {
                let playlist = state.playing_mut();
                playlist.equalizer_enabled = true;
                playlist.equalizer_preset_id = id.to_owned();
            } else {
                state.settings.set("equalizer_enabled", true);
                state.settings.set("equalizer_preset_id", id);
            }
        }
        self.save_settings();
        self.apply_filters();
    }

    fn presets(&self) -> (Vec<(String, String)>, Option<usize>) {
        let state = self.state.borrow();
        let presets: Vec<(String, String)> = keytune_core::sound::presets(&state.settings)
            .into_iter()
            .map(|preset| {
                let name = if preset.id.starts_with("builtin:") { tr(&preset.name) } else { preset.name };
                (preset.id, name)
            })
            .collect();
        let playlist = state.playing();
        let (enabled, id) = if playlist.equalizer_custom {
            (playlist.equalizer_enabled, playlist.equalizer_preset_id.as_str())
        } else {
            (state.settings.bool("equalizer_enabled"), state.settings.text("equalizer_preset_id"))
        };
        let current = presets.iter().position(|(preset, _)| preset == id).filter(|_| enabled);
        (presets, current)
    }

    fn step_preset(&self, forward: bool) {
        let (presets, current) = self.presets();
        let count = presets.len();
        let index = match current {
            None => 0,
            Some(index) if forward => (index + 1) % count,
            Some(index) => (index + count - 1) % count,
        };
        self.use_preset(&presets[index].0, &presets[index].1);
    }

    pub fn disable_equalizer(&self) {
        let own_tab = {
            let mut state = self.state.borrow_mut();
            let own = state.playing().equalizer_custom;
            if own {
                state.playing_mut().equalizer_enabled = false;
            } else {
                state.settings.set("equalizer_enabled", false);
            }
            own.then(|| state.playing().title.clone())
        };
        self.save_settings();
        self.apply_filters();
        let text = match own_tab {
            Some(tab) => tr!("Equalizador desativado na aba {tab}.", tab = tab),
            None => tr("Equalizador desativado."),
        };
        self.announce(text, Notice::State);
    }

    pub fn choose_effect(&self) {
        if let Some((name, description)) =
            self.choose_sound("audio_effect", &keytune_core::sound::catalog().effects, "Efeito es&pecial")
        {
            let text = tr!("Efeito especial: {effect}. {description}", effect = name, description = description);
            self.announce(text, Notice::State);
        }
    }

    pub fn choose_compressor(&self) {
        if let Some((name, description)) =
            self.choose_sound("audio_compressor_mode", &keytune_core::sound::catalog().compressors, "&Compressor")
        {
            let text = tr!("Compressor: {mode}. {description}", mode = name, description = description);
            self.announce(text, Notice::State);
        }
    }

    fn choose_sound(
        &self,
        key: &str,
        choices: &[keytune_core::sound::Choice],
        label: &str,
    ) -> Option<(String, String)> {
        let names: Vec<String> = choices.iter().map(|choice| tr(&choice.name)).collect();
        let current = self.state.borrow().settings.text(key).to_owned();
        let selected = choices.iter().position(|choice| choice.id == current).unwrap_or(0);
        let index = dialogs::choose(&self.ui.frame, &tr("Efeitos"), &tr(label), &names, selected)?;
        self.set_setting(key, choices[index].id.clone());
        self.apply_filters();
        Some((names[index].clone(), tr(&choices[index].description)))
    }

    fn choose_output(&self) {
        let (devices, current) = {
            let state = self.state.borrow();
            (state.player().devices, state.settings.text("audio_output_device_id").to_owned())
        };
        let mut names = vec![tr("Padrão do sistema")];
        names.extend(devices.iter().map(|device| device.name.clone()));
        let selected = devices.iter().position(|device| device.id == current).map_or(0, |index| index + 1);
        let title = tr("Selecionar dispositivo de áudio");
        let Some(index) = dialogs::choose(&self.ui.frame, &title, &tr("&Dispositivo de áudio:"), &names, selected)
        else {
            return;
        };
        let id = index.checked_sub(1).map_or(String::new(), |index| devices[index].id.clone());
        if let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.set_output_device(&id);
        }
        self.set_setting("audio_output_device_id", id);
        self.refresh_monitor();
        let text = if index == 0 {
            tr("Dispositivo de áudio alterado para o padrão do sistema.")
        } else {
            tr!("Dispositivo de áudio alterado para {label}.", label = names[index])
        };
        self.announce(text, Notice::Playback);
    }

    fn choose_track(&self, kind: &str) {
        let player = self.state.borrow().player();
        let tracks: Vec<_> = player.tracks.iter().filter(|track| track.kind == kind).collect();
        let is_subtitle = kind == "sub";
        if tracks.is_empty() || (!is_subtitle && tracks.len() < 2) {
            let text = if is_subtitle {
                "Não há legendas nesta mídia."
            } else {
                "Esta mídia tem só uma faixa de áudio."
            };
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let mut names: Vec<String> = tracks
            .iter()
            .map(|track| {
                let parts: Vec<&str> = [track.title.as_str(), track.language.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect();
                if parts.is_empty() { tr!("Faixa {number}", number = track.id) } else { parts.join(", ") }
            })
            .collect();
        if is_subtitle {
            names.push(tr("Nenhuma"));
        }
        let selected = tracks.iter().position(|track| track.selected).unwrap_or(names.len() - 1);
        let label = tr(if is_subtitle { "Legenda desta mídia:" } else { "Faixa de áudio desta mídia:" });
        let title = tr(if is_subtitle { "Escolher legenda" } else { "Faixa de áudio" });
        let Some(index) = dialogs::choose(&self.ui.frame, &title, &label, &names, selected) else { return };
        if let Some(deck) = &self.state.borrow().deck {
            match (is_subtitle, tracks.get(index)) {
                (true, track) => deck.active().set_subtitle_track(track.map(|track| track.id)),
                (false, Some(track)) => deck.active().set_audio_track(track.id),
                (false, None) => {}
            }
        }
        if is_subtitle && index == tracks.len() {
            self.announce(tr("Nenhuma legenda selecionada."), Notice::Confirmations);
        } else if is_subtitle {
            self.announce(tr!("Legenda: {name}.", name = names[index]), Notice::Confirmations);
        } else {
            self.announce(tr!("Faixa de áudio: {name}.", name = names[index]), Notice::State);
        }
    }

    fn load_subtitle(&self) {
        if !self.state.borrow().has_media() {
            self.announce(tr("Nenhuma mídia carregada."), Notice::Errors);
            return;
        }
        let folder = self.state.borrow().settings.text("last_open_dir").to_owned();
        let Some(path) = dialogs::open_subtitle(&self.ui.frame, &folder) else { return };
        if let Some(deck) = &self.state.borrow().deck {
            deck.active().add_subtitle(&path, true);
        }
        let name = keytune_core::paths::basename(&path);
        self.announce(tr!("Legenda carregada: {name}.", name = name), Notice::Confirmations);
    }

    // Temporizador

    fn configure_sleep_timer(&self) {
        let presets = SLEEP_TIMER_PRESET_MINUTES;
        let mut names: Vec<String> =
            presets.iter().map(|minutes| tr!("{minutes} minutos", minutes = minutes)).collect();
        names.extend(["Ao fim da faixa atual", "Tempo personalizado (minutos)", "Não usar temporizador"].map(tr));
        let current = self.state.borrow().sleep_timer;
        let label = current.map_or_else(|| tr("Encerrar a reprodução"), sleep_timer_text);
        let title = tr("Temporizador");
        let Some(index) = dialogs::choose(&self.ui.frame, &title, &label, &names, 3) else { return };
        let minutes = match index.checked_sub(presets.len()) {
            None => presets[index],
            Some(0) => return self.set_sleep_timer(SleepTimer::EndOfTrack),
            Some(1) => match dialogs::ask_minutes(&self.ui.frame, &title) {
                Some(minutes) => minutes,
                None => return,
            },
            Some(_) => return self.cancel_sleep_timer(),
        };
        self.set_sleep_timer(SleepTimer::Until(Instant::now() + Duration::from_secs(minutes as u64 * 60)));
    }

    fn set_sleep_timer(&self, timer: SleepTimer) {
        {
            let mut state = self.state.borrow_mut();
            state.sleep_timer = Some(timer);
            state.sleep_warned = 0;
            // O fim é o da faixa que se ouve, e não o da que ia entrar.
            if timer == SleepTimer::EndOfTrack && state.attempt.automatic {
                state.drop_next_track();
            }
        }
        let text = match timer {
            SleepTimer::EndOfTrack => sleep_timer_text(timer),
            SleepTimer::Until(end) => {
                let minutes = (seconds_left(end) + 59) / 60;
                trn("Temporizador ligado: {minutes} minuto.", "Temporizador ligado: {minutes} minutos.", minutes)
                    .replace("{minutes}", &minutes.to_string())
            }
        };
        self.announce(text, Notice::Confirmations);
    }

    fn cancel_sleep_timer(&self) {
        let had = self.state.borrow_mut().sleep_timer.take().is_some();
        let text = if had { "Temporizador cancelado." } else { "Nenhum temporizador ativo." };
        self.announce(tr(text), Notice::Confirmations);
    }

    fn announce_sleep_timer(&self) {
        let timer = self.state.borrow().sleep_timer;
        self.announce(timer.map_or_else(|| tr("Nenhum temporizador ativo."), sleep_timer_text), Notice::Answer);
    }

    /// Uma vez por segundo: avisa o tempo que falta e pausa na hora.
    pub fn tick_sleep_timer(self: &Rc<Self>) {
        let Some(SleepTimer::Until(end)) = self.state.borrow().sleep_timer else { return };
        let left = seconds_left(end);
        if left <= 0 {
            let playing = {
                let mut state = self.state.borrow_mut();
                state.sleep_timer = None;
                let player = state.player();
                let playing = player.path.is_some() && !player.paused && !player.ended;
                if playing {
                    state.drop_next_track();
                    state.set_paused(true);
                }
                playing
            };
            let text =
                if playing { "Temporizador concluído. Reprodução pausada." } else { "Temporizador concluído." };
            self.announce(tr(text), Notice::Timer);
            self.status(&tr(text));
            return;
        }
        let minutes = (left + 59) / 60;
        if SLEEP_TIMER_WARNING_MINUTES.contains(&minutes) && self.state.borrow().sleep_warned != minutes {
            self.state.borrow_mut().sleep_warned = minutes;
            self.play_sound(Sound::TimerWarning);
            let text = trn("Temporizador: falta {minutes} minuto.", "Temporizador: faltam {minutes} minutos.", minutes);
            self.announce(text.replace("{minutes}", &minutes.to_string()), Notice::Timer);
        }
    }

    // Ajuda

    fn show_shortcuts(&self) {
        let text = {
            let state = self.state.borrow();
            let mut lines = Vec::new();
            for action in keytune_core::shortcuts::actions(keytune_core::shortcuts::Scope::Local) {
                let shortcut = state.keymap.shortcut(&action.id);
                if !shortcut.is_empty() {
                    lines.push(format!("{shortcut} — {}", tr(&action.label)));
                }
            }
            lines.join("\n")
        };
        let title = tr("Ajuda rápida de atalhos");
        dialogs::read_text(&self.ui.frame, &title, &tr("&Ajuda rápida de atalhos:"), &text);
    }

    fn show_about(&self) {
        let text = format!(
            "KeyTune {}\n{}\n\nCopyright (c) 2026 Eduardo Ferreira\nMIT",
            keytune_core::constants::APP_VERSION,
            tr("Versão em Rust, em teste.")
        );
        dialogs::read_text(&self.ui.frame, &tr("Sobre o KeyTune"), &tr("Sobre o KeyTune"), &text);
    }
}
