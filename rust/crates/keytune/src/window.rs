//! A montagem da janela principal.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use keytune_audio::Deck;
use keytune_core::i18n::tr;
use keytune_core::playlist::{Playlist, build_title};
use keytune_core::session::Session;
use keytune_core::settings::Settings;
use keytune_core::shortcuts::{Keymap, Scope};
use keytune_core::tr;
use wxdragon::prelude::*;

use crate::app::{App, Attempt, Notice, Page, Rows, State, Tab, Ui, current};
use crate::files::OpenMode;
use crate::keys::Key;
use crate::quick::Adopted;
use crate::speech::Speaker;

const HINT: &str =
    "Enter ativa. Delete remove. Shift+F10 abre ações. Digite letras para localizar. Tab volta ao player.";

fn build_page(notebook: &Notebook, rows: &Rc<RefCell<Rows>>) -> Page {
    let panel = Panel::builder(notebook).build();
    let columns = BoxSizer::builder(Orientation::Horizontal).build();

    let side = Panel::builder(&panel).build();
    let side_sizer = BoxSizer::builder(Orientation::Vertical).build();
    // O rótulo vem logo antes da lista: é dele que o Windows tira o nome dela.
    let header = StaticText::builder(&side).with_label(&tr("Playlist")).build();
    let list = ListCtrl::builder(&side)
        .with_style(ListCtrlStyle::Report | ListCtrlStyle::Virtual | ListCtrlStyle::NoHeader)
        .build();
    list.set_accessibility_label(&tr("Lista de itens"));
    list.insert_column(0, "", ListColumnFormat::Left, 280);
    let shown = rows.clone();
    list.set_virtual_text_callback(move |row, _| shown.borrow().text(row));
    side.on_size(move |event| {
        list.set_column_width(0, (side.get_client_size().width - 40).max(40));
        event.skip(true);
    });
    let hint = StaticText::builder(&side).with_label(&tr(HINT)).build();
    // O painel da sessão AutoDJ fica acima do resto, e o sizer só aceita itens no fim.
    crate::autodj::attach(&side, &side_sizer, rows);
    side_sizer.add(&header, 0, SizerFlag::All | SizerFlag::Expand, 10);
    side_sizer.add(&list, 1, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 10);
    side_sizer.add(&hint, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 10);
    side.set_sizer(side_sizer, true);
    side.set_min_size(Size::new(300, 320));

    // Recebe o foco e as teclas do player; o vídeo é desenhado aqui dentro.
    let surface = Panel::builder(&panel).with_style(PanelStyle::TabTraversal).build();
    // Sem isto o Windows gasta as setas e o Tab na navegação entre controles.
    const WANTS_CHARS: i64 = 0x0004_0000;
    surface.set_style_raw(surface.get_style_raw() | WANTS_CHARS);
    surface.set_can_focus(true);
    surface.set_background_color(Colour::rgb(0, 0, 0));
    surface.set_name(&tr("Área do player"));
    surface.set_accessibility_label(&tr("Área do player"));

    columns.add(&side, 0, SizerFlag::Expand | SizerFlag::All, 4);
    columns.add(&surface, 1, SizerFlag::Expand | SizerFlag::All, 4);
    panel.set_sizer(columns, true);
    Page { panel, header, list, surface, side: Some(side) }
}

fn new_tab(notebook: &Notebook, playlist: Playlist) -> Tab {
    let rows = Rc::new(RefCell::new(Rows::default()));
    let page = build_page(notebook, &rows);
    notebook.add_page(&page.panel, &playlist.title, false, None);
    Tab::new(playlist, page, rows)
}

fn bind_page(tab: &Tab) {
    let list = tab.page.list;
    list.on_item_activated(move |event| {
        // O Enter já foi tratado como tecla; aqui chega o duplo clique.
        if let (Some(app), Ok(row)) = (current(), usize::try_from(event.get_item_index())) {
            let visible = app.visible_tab();
            app.play_item(visible, row);
        }
    });
}

impl App {
    /// Cria uma playlist vazia no fim das abas.
    pub fn add_tab(&self) -> usize {
        self.play_sound(crate::sounds::Sound::TabOpened);
        self.add_silent_tab()
    }

    pub fn add_silent_tab(&self) -> usize {
        self.add_silent_tab_replacing(None)
    }

    /// Como [`Self::add_silent_tab`], mas sem contar a aba `closing`, que está para fechar: a que a
    /// substitui leva o número que ela tinha, como no Python.
    pub fn add_silent_tab_replacing(&self, closing: Option<usize>) -> usize {
        let state = self.state.borrow();
        let existing =
            state.tabs.iter().enumerate().filter(|(index, tab)| tab.is_playlist() && Some(*index) != closing).count();
        let mut playlist = Playlist::new(tr!("Playlist {number}", number = existing + 1));
        playlist.set_shuffle(state.settings.bool("shuffle_new_playlists"));
        playlist.set_repeat_mode(state.settings.text("repeat_mode_new_playlists"));
        // Criar a página pode disparar eventos que também leem o estado.
        drop(state);
        let tab = new_tab(&self.ui.notebook, playlist);
        bind_page(&tab);
        let mut state = self.state.borrow_mut();
        state.tabs.push(tab);
        let index = state.tabs.len() - 1;
        drop(state);
        self.refresh_list(index);
        index
    }
}

/// O tempo de cada fase da abertura, para comparar com o Python.
pub struct Startup {
    start: Instant,
    pub report: bool,
}

impl Startup {
    pub fn new(start: Instant, report: bool) -> Self {
        Self { start, report }
    }

    fn mark(&self, phase: &str) {
        if self.report {
            println!("{phase}: {:.0} ms", self.start.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

/// Monta e mostra a janela. O que pode esperar fica para depois dela.
pub fn open(
    settings: Settings,
    storage: std::path::PathBuf,
    paths: Vec<String>,
    startup: Startup,
    adopted: Option<Adopted>,
) {
    let session = if settings.bool("restore_session_on_startup") { Session::load(&storage) } else { None };
    let session = session.unwrap_or_default();
    let size = session
        .get("window_size")
        .filter(|_| settings.bool("remember_window_size"))
        .and_then(|size| Some((size.get(0)?.as_i64()?, size.get(1)?.as_i64()?)))
        .filter(|(width, height)| (400..10_000).contains(width) && (300..10_000).contains(height))
        .unwrap_or((980, 620));

    let frame = Frame::builder().with_title("KeyTune").with_size(Size::new(size.0 as i32, size.1 as i32)).build();
    crate::icon::set_window_icon(&frame);
    let root = Panel::builder(&frame).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let notebook = Notebook::builder(&root).build();
    let progress = Panel::builder(&root).build();
    let progress_sizer = BoxSizer::builder(Orientation::Vertical).build();
    let time_label = StaticText::builder(&progress).with_label(&tr("Tempo: nenhuma mídia carregada.")).build();
    let gauge = Gauge::builder(&progress).with_range(1000).build();
    gauge.set_accessibility_label(&tr("Barra de tempo"));
    gauge.set_accessibility_value(&time_label.get_label());
    let time_row = BoxSizer::builder(Orientation::Horizontal).build();
    time_row.add(&time_label, 1, SizerFlag::AlignCenterVertical, 0);
    let show_lyrics = crate::lyrics::build_switch(&progress);
    time_row.add(&show_lyrics, 0, SizerFlag::AlignCenterVertical | SizerFlag::Left, 10);
    progress_sizer.add_sizer(&time_row, 0, SizerFlag::All | SizerFlag::Expand, 10);
    progress_sizer.add(&gauge, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 10);
    progress.set_sizer(progress_sizer, true);
    let (explorer, explored) = crate::explorer::build(&root);
    let lyrics = crate::lyrics::build(&root, show_lyrics);
    let middle = BoxSizer::builder(Orientation::Horizontal).build();
    middle.add(&explorer.panel, 0, SizerFlag::Expand | SizerFlag::All, 4);
    middle.add(&notebook, 2, SizerFlag::Expand, 0);
    middle.add(&lyrics.panel(), 1, SizerFlag::Expand | SizerFlag::All, 4);
    sizer.add_sizer(&middle, 1, SizerFlag::Expand, 0);
    sizer.add(&progress, 0, SizerFlag::Expand | SizerFlag::All, 4);
    root.set_sizer(sizer, true);
    crate::task_progress::install(frame.create_status_bar(1, 0, ID_ANY as i32, "statusbar"));

    let mut playlists = session.playlists();
    let restored = !playlists.is_empty();
    let volume = if restored { session.volume() } else { settings.int("default_volume") };
    if !restored && adopted.is_none() {
        playlists.push(Playlist::new(tr!("Playlist {number}", number = 1)));
    }
    // O que o player rápido tocava ganha uma playlist dela, que é a que se vê.
    let adopted = adopted.map(|adopted| {
        let mut playlist = Playlist::new(build_title(&adopted.paths));
        playlist.set_items(adopted.paths, None, Some(0));
        playlist.remember_position(0, true);
        playlists.push(playlist);
        (adopted.deck, adopted.volume, adopted.rate)
    });
    let tabs: Vec<Tab> = playlists.into_iter().map(|playlist| new_tab(&notebook, playlist)).collect();
    tabs.iter().for_each(bind_page);
    let selected = session.get("selected_tab").and_then(|tab| tab.as_u64()).unwrap_or(0) as usize;
    let selected = if adopted.is_some() { tabs.len() - 1 } else { selected.min(tabs.len() - 1) };
    let number = |key: &str| session.get(key).and_then(|value| value.as_f64());
    let rate = number("playback_rate").unwrap_or(1.0).clamp(0.25, 3.0);
    let state = State {
        volume: adopted.as_ref().map_or(volume, |(_, volume, _)| *volume),
        monitor_volume: session.monitor_volume(),
        rate: adopted.as_ref().map_or(rate, |(_, _, rate)| *rate),
        pitch: (number("pitch_semitones").unwrap_or(0.0) as i64).clamp(-12, 12),
        keymap: Keymap::new(Scope::Local, &settings.object("custom_shortcuts")),
        settings,
        session,
        tabs,
        playing_tab: selected,
        deck: None,
        audio_error: None,
        attempt: Attempt::default(),
        ab_start: None,
        sleep_timer: None,
        sleep_warned: i64::MAX,
        last_search: String::new(),
        last_chapter: None,
        resolving: None,
        ready: false,
    };
    let app = App::install(
        Ui { frame, root, progress, explorer, lyrics, notebook, time_label, gauge },
        state,
        explored,
        Speaker::start(),
        storage,
    );
    app.rebuild_menu();

    // As demais abas são preenchidas quando a pessoa entra nelas.
    notebook.change_selection(selected);
    app.refresh_list(selected);
    app.refresh_title();
    bind_window(&app);
    frame.centre();
    frame.show(true);
    if let Some(page) = app.page(selected) {
        page.surface.set_focus();
    }
    startup.mark("janela visível");

    let mut later = Some((paths, startup, restored, adopted.map(|(deck, ..)| deck)));
    call_after(Box::new(move || {
        if let (Some(app), Some((paths, startup, restored, adopted))) = (current(), later.take()) {
            startup.mark("janela respondendo");
            finish_startup(&app, paths, restored, adopted);
            startup.mark("restante pedido");
        }
    }));
}

fn finish_startup(app: &Rc<App>, paths: Vec<String>, restored: bool, adopted: Option<Deck>) {
    let is_adopted = adopted.is_some();
    // Na primeira vez quem toca é o som da tela de boas-vindas.
    if app.state.borrow().settings.bool("welcome_screen_completed") {
        app.play_sound(crate::sounds::Sound::AppOpened);
    }
    app.greet_on_special_date();
    app.start_audio(adopted);
    app.start_library();
    app.state.borrow_mut().ready = true;
    app.every(500, App::tick);
    app.every(250, App::tick_lyrics);
    app.every(1000, App::tick_sleep_timer);
    app.every(1000, App::answer_requests);
    app.apply_global_hotkeys();
    app.watch_window();
    crate::announcer::warm_up();
    app.refresh_tray();
    app.start_media_keys();
    app.every(1000, |app| app.refresh_media_keys());
    app.refresh_monitor();
    app.start_extras();
    app.open_youtube_on_startup();
    let explorer = app.state.borrow().session.get("explorer").cloned();
    app.restore_explorer(explorer);
    // Uma queda não pode levar a sessão inteira.
    app.every(60_000, |app| app.save_session());
    if is_adopted {
        let tab = app.state.borrow().playing_tab;
        app.announce(crate::commands::describe_tab(&app.state.borrow(), tab), Notice::Navigation);
        app.show_playing_status();
        return;
    }
    if !paths.is_empty() {
        app.open_paths(paths, OpenMode::Alone);
        return;
    }
    let (tab, start, playing, has_media) = {
        let state = app.state.borrow();
        let playlist = state.playing();
        (state.playing_tab, playlist.position_ms(), playlist.was_playing(), playlist.current_path().is_some())
    };
    if restored && has_media {
        let announcement = Some(crate::commands::describe_tab(&app.state.borrow(), tab));
        app.play_current(tab, start, !playing, Attempt { announcement, ..Attempt::default() });
    } else if !restored {
        app.announce(tr("Nenhuma mídia tocando agora."), Notice::Errors);
    }
}

/// Se nenhum controle da janela principal tem o foco do teclado. Acontece quando uma janela aberta
/// por um menu fecha: o Windows devolve a atividade à janela principal e o foco fica num painel
/// que só contém os controles, ou em nada; o leitor de tela só lê o título da janela.
#[cfg(windows)]
fn nothing_holds_focus() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    // SAFETY: `GetFocus` só consulta a thread que chama, a da tela.
    unsafe { GetFocus().is_null() }
}

/// Avisa o leitor de tela de onde o foco já está. Quando uma janela de diálogo fecha, o Windows
/// devolve o foco ao controle de antes enquanto a janela principal ainda não é a ativa; o leitor
/// ignora esse aviso e fica no título da janela, sem ler nada, porque depois o foco não muda mais.
#[cfg(windows)]
fn tell_reader_where_focus_is() {
    use windows_sys::Win32::UI::Accessibility::NotifyWinEvent;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EVENT_OBJECT_FOCUS, OBJID_CLIENT};
    // SAFETY: as duas chamadas só leem o estado da thread da tela; o aviso aceita qualquer janela.
    unsafe {
        let focused = GetFocus();
        if !focused.is_null() {
            NotifyWinEvent(EVENT_OBJECT_FOCUS, focused, OBJID_CLIENT, 0);
        }
    }
}

#[cfg(not(windows))]
fn nothing_holds_focus() -> bool {
    false
}

#[cfg(not(windows))]
fn tell_reader_where_focus_is() {}

/// Para toda janela que pode ter outra por cima (um diálogo dentro de um diálogo, uma caixa de
/// mensagem, a escolha de um arquivo): quando ela volta a ser a ativa, avisa o leitor de tela de onde
/// o foco está. É o mesmo aviso que a janela principal recebe em `restore_lost_focus`; sem ele o
/// leitor fica no título da janela até a pessoa apertar uma tecla. Na primeira ativação não avisa:
/// o leitor já lê a janela que se abre.
pub(crate) fn tell_reader_on_return(window: &impl WindowEvents) {
    let was_left = std::cell::Cell::new(false);
    window.on_activate(move |event| {
        if let WindowEventData::Activate(change) = &event {
            if !change.is_active() {
                was_left.set(true);
            } else if was_left.replace(false) {
                call_after(Box::new(tell_reader_where_focus_is));
            }
        }
        // O wx também precisa dele, para devolver o foco ao controle de antes.
        event.skip(true);
    });
}

impl App {
    /// Devolve o foco ao que a pessoa estava usando na aba à vista, se ele se perdeu; se não se
    /// perdeu, só garante que o leitor de tela sabe onde ele está.
    pub(crate) fn restore_lost_focus(&self) {
        if !self.state.borrow().ready || !self.ui.frame.is_enabled() {
            // Com um diálogo aberto por cima a janela principal está desabilitada: o Windows não deixa pôr
            // o foco nela (erro 0x57, "SetFocus failed"), e o foco volta sozinho quando o diálogo fechar.
            return;
        }
        let on_a_container = self.ui.frame.has_focus()
            || self.ui.root.has_focus()
            || self.state.borrow().tabs.iter().any(|tab| tab.page.panel.has_focus());
        if !on_a_container && !nothing_holds_focus() {
            return tell_reader_where_focus_is();
        }
        self.focus_visible_tab();
    }

    /// Põe o foco no que a aba à vista tem para usar: a lista, nas telas, ou a área do player.
    pub(crate) fn focus_visible_tab(&self) {
        if !self.ui.frame.is_enabled() {
            return;
        }
        let tab = self.visible_tab();
        let is_screen = self.state.borrow().tabs.get(tab).is_some_and(Tab::is_screen);
        if !self.focus_equalizer(tab)
            && let Some(page) = self.page(tab)
        {
            if is_screen { page.list.set_focus() } else { page.surface.set_focus() }
        }
    }
}

fn bind_window(app: &Rc<App>) {
    let frame = app.ui.frame;
    frame.on_char_hook(|event| {
        let handled = match (current(), Key::from_event(&event)) {
            (Some(app), Some(key)) => {
                app.key_held.set(crate::keys::is_held(&event));
                app.on_key(key)
            }
            _ => false,
        };
        event.skip(!handled);
    });
    frame.on_activate(|event| {
        if let (Some(app), WindowEventData::Activate(change)) = (current(), &event) {
            app.active.set(change.is_active());
            if change.is_active() {
                call_after(Box::new(|| {
                    if let Some(app) = current() {
                        app.restore_lost_focus();
                    }
                }));
            }
        }
        event.skip(true);
    });
    crate::menu_state::bind(&frame);
    frame.on_menu(|event| {
        if let (Some(app), Some(command)) = (current(), crate::menu::command_for(event.get_id())) {
            app.run(command);
        } else if let Some(app) = current()
            && !crate::recents::menu_selected(&app, event.get_id())
            && !crate::smart::menu_selected(&app, event.get_id())
        {
            crate::plugins::menu_selected(&app, event.get_id());
        }
    });
    app.ui.notebook.on_page_changed(|event| {
        if let (Some(app), Some(tab)) = (current(), event.get_selection().and_then(|tab| usize::try_from(tab).ok())) {
            app.refresh_list(tab);
            app.refresh_title();
            crate::plugins::tab_changed(tab);
        }
    });
    frame.on_close(move |event| {
        if let Some(app) = current() {
            if !app.is_closing() && app.closes_to_tray() {
                if let WindowEventData::General(event) = &event {
                    event.veto();
                }
                return app.hide_to_tray();
            }
            let confirm = app.state.borrow().settings.bool("confirm_on_exit") && !app.ending_session.get();
            if confirm && !app.is_closing() {
                let text = tr("Deseja realmente sair do KeyTune?");
                // Como no Python: o título é "Confirmar saída" e o Enter responde Não.
                if !crate::dialogs::confirm_no(&app.ui.frame, &tr("Confirmar saída"), &text) {
                    if let WindowEventData::General(event) = &event {
                        event.veto();
                    }
                    app.tray.exiting.set(false);
                    return;
                }
            }
            app.shut_down();
        }
        event.skip(true);
    });
    FileDropTarget::builder(&frame)
        .with_on_drop_files(|paths, _, _| {
            if let Some(app) = current() {
                app.open_paths(paths, OpenMode::Here);
            }
            true
        })
        .build();
}
