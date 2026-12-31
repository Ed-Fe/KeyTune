//! O estado da janela principal e as peças que os comandos usam.
//!
//! Tudo aqui roda na thread da tela e nada espera: som, disco e fala têm as
//! threads deles e respondem por [`post`].

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use keytune_audio::{Deck, State as PlayerState};
use keytune_core::bookmarks::Bookmarks;
use keytune_core::playlist::{Playlist, Snapshot};
use keytune_core::session::Session;
use keytune_core::settings::Settings;
use keytune_core::shortcuts::{Keymap, Scope};
use keytune_core::text::TypeAhead;
use keytune_core::tr;
use keytune_net::account::Account;
use keytune_net::browser_login::Cancel;
use keytune_net::music::Rating;
use keytune_net::youtube::Stop;
use wxdragon::prelude::*;

use crate::background::Waiting;
use crate::equalizer::EqualizerTab;
use crate::keyboard::HotkeySlot;
use crate::library::LibraryState;
use crate::online::Screen;
use crate::speech::Speaker;

/// As categorias de aviso das preferências (`announcements.py`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// Resposta direta a uma pergunta (tempo, volume, status): sempre falada.
    Answer,
    Playback,
    TrackChange,
    SpeedPitch,
    State,
    Navigation,
    Progress,
    Confirmations,
    Errors,
    Chapters,
    Timer,
    Downloads,
    ChatMessages,
    ChatStatus,
    Notifications,
}

impl Notice {
    fn id(self) -> Option<&'static str> {
        Some(match self {
            Self::Answer => return None,
            Self::Playback => "playback",
            Self::TrackChange => "track_change",
            Self::SpeedPitch => "speed_pitch",
            Self::State => "state",
            Self::Navigation => "navigation",
            Self::Progress => "progress",
            Self::Confirmations => "confirmations",
            Self::Errors => "errors",
            Self::Chapters => "chapters",
            Self::Timer => "timer",
            Self::Downloads => "downloads",
            Self::ChatMessages => "chat_messages",
            Self::ChatStatus => "chat_status",
            Self::Notifications => "notifications",
        })
    }

    /// Acontece sem a pessoa pedir.
    fn is_event(self) -> bool {
        matches!(
            self,
            Self::Chapters
                | Self::Timer
                | Self::Downloads
                | Self::ChatMessages
                | Self::ChatStatus
                | Self::Notifications
        )
    }
}

/// As linhas que a lista mostra. Ficam à parte porque o Windows as pede a
/// qualquer momento, até no meio de um comando.
#[derive(Default)]
pub struct Rows {
    pub labels: Vec<String>,
    pub current: Option<usize>,
    /// O aviso de lista vazia.
    pub placeholder: Option<String>,
    /// O favorito e as estrelas, por linha.
    pub marks: HashMap<usize, String>,
    /// O que o AutoDJ diz de cada faixa da sessão: tocada, tocando, analisada...
    pub statuses: HashMap<usize, String>,
}

impl Rows {
    pub fn text(&self, row: i64) -> String {
        let Ok(row) = usize::try_from(row) else { return String::new() };
        if let Some(text) = &self.placeholder {
            return if row == 0 { text.clone() } else { String::new() };
        }
        let Some(label) = self.labels.get(row) else { return String::new() };
        let playing = if self.current == Some(row) { "▶ " } else { "" };
        let status = self.statuses.get(&row).map(|status| format!(" — {status}")).unwrap_or_default();
        match self.marks.get(&row) {
            Some(marks) => format!("{playing}{label}{status} — {marks}"),
            None => format!("{playing}{label}{status}"),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Page {
    pub panel: Panel,
    pub header: StaticText,
    pub list: ListCtrl,
    pub surface: Panel,
    /// A coluna da lista, que some na tela cheia. Só as playlists têm.
    pub side: Option<Panel>,
}

pub struct Tab {
    pub playlist: Playlist,
    pub page: Page,
    pub rows: Rc<RefCell<Rows>>,
    pub type_ahead: TypeAhead,
    pub last_letter: Option<Instant>,
    /// A versão dos itens que a lista mostra.
    pub shown_revision: Option<u64>,
    /// As abas de rádios, podcasts e YouTube. A playlist delas fica vazia.
    pub screen: Option<Rc<Screen>>,
    /// Por onde continua a rádio que encheu esta playlist.
    pub radio: Option<String>,
    /// A aba do equalizador. A playlist dela também fica vazia.
    pub equalizer: Option<Rc<EqualizerTab>>,
}

impl Tab {
    pub fn new(playlist: Playlist, page: Page, rows: Rc<RefCell<Rows>>) -> Self {
        Self {
            playlist,
            page,
            rows,
            type_ahead: TypeAhead::default(),
            last_letter: None,
            shown_revision: None,
            screen: None,
            radio: None,
            equalizer: None,
        }
    }

    /// Uma tela (rádios, podcasts, YouTube, equalizador) e não uma playlist.
    pub fn is_screen(&self) -> bool {
        self.screen.is_some() || self.equalizer.is_some()
    }

    pub fn is_playlist(&self) -> bool {
        !self.is_screen()
    }
}

#[derive(Clone, Copy)]
pub struct Ui {
    pub frame: Frame,
    pub root: Panel,
    pub progress: Panel,
    pub explorer: crate::explorer::Panels,
    pub lyrics: crate::lyrics::Panels,
    pub notebook: Notebook,
    pub time_label: StaticText,
    pub gauge: Gauge,
}

/// Onde a repetição A-B começou, à espera do fim.
#[derive(Debug, Clone, PartialEq)]
pub struct AbStart {
    pub path: String,
    pub position_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SleepTimer {
    Until(Instant),
    EndOfTrack,
}

/// O que se sabe da faixa pedida por último, para o caso de ela falhar.
#[derive(Default)]
pub struct Attempt {
    /// Para onde a pessoa ia: a faixa que falha é pulada nesse sentido.
    pub direction: Option<keytune_core::playlist::Direction>,
    pub before: Option<Snapshot>,
    pub announcement: Option<String>,
    /// Pulos automáticos seguidos.
    pub failures: usize,
    /// Passagem que começou sozinha perto do fim, e não a pedido da pessoa.
    pub automatic: bool,
}

/// Uma mídia da internet cujo endereço ainda está sendo localizado.
pub struct Resolving {
    pub path: String,
    /// A pessoa pausou antes de ela abrir: abre pausada.
    pub paused: bool,
}

pub struct State {
    pub settings: Settings,
    pub session: Session,
    pub keymap: Keymap,
    pub tabs: Vec<Tab>,
    /// A aba dona do som. Pode não ser a que está à vista.
    pub playing_tab: usize,
    pub deck: Option<Deck>,
    pub audio_error: Option<String>,
    pub volume: i64,
    /// O volume da saída de monitoração.
    pub monitor_volume: i64,
    pub rate: f64,
    pub pitch: i64,
    pub attempt: Attempt,
    pub ab_start: Option<AbStart>,
    pub sleep_timer: Option<SleepTimer>,
    pub sleep_warned: i64,
    pub last_search: String,
    pub last_chapter: Option<usize>,
    pub resolving: Option<Resolving>,
    pub ready: bool,
}

impl State {
    pub fn playing(&self) -> &Playlist {
        &self.tabs[self.playing_tab].playlist
    }

    pub fn playing_mut(&mut self) -> &mut Playlist {
        &mut self.tabs[self.playing_tab].playlist
    }

    pub fn player(&self) -> PlayerState {
        if let Some(Resolving { path, paused }) = &self.resolving {
            return PlayerState { path: Some(path.clone()), loading: true, paused: *paused, ..PlayerState::default() };
        }
        self.deck.as_ref().map(|deck| deck.active().state()).unwrap_or_default()
    }

    /// Guarda onde a mídia atual está, se é ela mesma que o player tem aberta.
    pub fn keep_position(&mut self) {
        let player = self.player();
        let same = player.path.as_deref() == self.playing().current_path();
        if let (Some(position), true, false, false) = (player.position_ms, same, player.ended, player.loading) {
            let was_playing = self.playing().was_playing();
            self.playing_mut().remember_position(position, was_playing);
        }
    }

    /// Pausa ou retoma, mesmo uma mídia que ainda está abrindo.
    pub fn set_paused(&mut self, paused: bool) {
        // Enquanto ela abre não há posição: vale a que foi pedida.
        let position = self.player().position_ms.unwrap_or_else(|| self.playing().position_ms());
        self.playing_mut().remember_position(position, !paused);
        if let Some(resolving) = &mut self.resolving {
            resolving.paused = paused;
        } else if let Some(deck) = &mut self.deck {
            if paused {
                deck.fade_out(|player| player.set_paused(true));
            } else {
                deck.active().set_paused(false);
            }
        }
    }

    /// Se a faixa seguinte já foi pedida para a passagem e ainda não abriu.
    pub fn next_track_is_opening(&self) -> bool {
        self.deck.as_ref().is_some_and(|deck| deck.pending_load().is_some())
    }

    /// Desiste da faixa seguinte que ainda abria: a playlist volta à que toca.
    pub fn drop_next_track(&mut self) {
        if !self.next_track_is_opening() {
            return;
        }
        if let Some(deck) = &mut self.deck {
            deck.cancel_pending();
        }
        let attempt = std::mem::take(&mut self.attempt);
        if let Some(before) = attempt.before {
            self.playing_mut().restore(before);
        }
    }

    /// O dispositivo por onde a música sai agora. Vazio é o padrão do sistema.
    pub fn output_device(&self) -> String {
        let saved = || self.settings.text("audio_output_device_id");
        self.deck.as_ref().map_or_else(saved, Deck::output_device).to_owned()
    }

    /// Se há mídia no player, tocando ou pausada.
    pub fn has_media(&self) -> bool {
        self.player().path.is_some()
    }
}

pub struct App {
    pub ui: Ui,
    pub state: RefCell<State>,
    pub speaker: Speaker,
    pub storage: PathBuf,
    pub waiting: Waiting,
    pub library: RefCell<LibraryState>,
    pub bookmarks: RefCell<Bookmarks>,
    pub hotkeys: HotkeySlot,
    pub downloading: RefCell<Option<Stop>>,
    pub converting: RefCell<Option<Stop>>,
    pub saving_copy: RefCell<Option<Stop>>,
    pub lyrics: RefCell<crate::lyrics::Shown>,
    pub explorer: RefCell<crate::explorer::Shown>,
    pub tray: crate::tray::Tray,
    pub media_keys: crate::media_keys::MediaKeys,
    pub monitor: crate::monitor::Monitor,
    pub announcer: crate::announcer::Announcer,
    /// O Windows está desligando.
    pub ending_session: Cell<bool>,
    /// Se o explorador e a letra estavam à vista antes da tela cheia.
    pub docked: Cell<[bool; 2]>,
    /// Se há tags sendo lidas ou gravadas.
    pub editing_tags: Cell<bool>,
    /// A conta do YouTube. `None` por fora: o arquivo ainda não foi lido.
    pub account: RefCell<Option<Option<Arc<Account>>>>,
    /// O navegador aberto para a pessoa entrar na conta.
    pub signing_in: RefCell<Option<Cancel>>,
    /// O que foi curtido ou não desde a abertura, e quando.
    pub ratings: RefCell<HashMap<String, (Rating, Instant)>>,
    /// Se a tecla em uso é só a repetição de uma que continua apertada.
    pub key_held: Cell<bool>,
    /// A busca do que tocar depois da última faixa.
    pub related: RefCell<Option<crate::related::Request>>,
    /// Uma avaliação por vez: apertar de novo não envia outra.
    pub is_rating: Cell<bool>,
    /// Quando as avaliações da conta foram lidas pela última vez.
    pub feedback_synced: Cell<Option<Instant>>,
    timers: RefCell<Vec<Timer<Frame>>>,
    last_status: RefCell<String>,
    /// Se o KeyTune é o programa em uso.
    pub active: Cell<bool>,
    closing: Cell<bool>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// A janela aberta. Só existe na thread da tela.
pub fn current() -> Option<Rc<App>> {
    APP.with(|app| app.borrow().clone())
}

/// Roda algo na thread da tela, a partir de qualquer outra.
pub fn post(action: impl FnOnce(&Rc<App>) + Send + 'static) {
    call_after(Box::new(move || {
        if let Some(app) = current()
            && !app.closing.get()
        {
            action(&app);
        }
    }));
    wake_up_idle();
}

impl App {
    pub fn install(
        ui: Ui,
        state: State,
        explorer: crate::explorer::Shown,
        speaker: Speaker,
        storage: PathBuf,
    ) -> Rc<Self> {
        let app = Rc::new(Self {
            ui,
            state: RefCell::new(state),
            speaker,
            waiting: Waiting::default(),
            library: RefCell::default(),
            hotkeys: HotkeySlot::default(),
            downloading: RefCell::default(),
            converting: RefCell::default(),
            saving_copy: RefCell::default(),
            lyrics: RefCell::default(),
            explorer: RefCell::new(explorer),
            tray: Default::default(),
            media_keys: Default::default(),
            monitor: Default::default(),
            announcer: Default::default(),
            ending_session: Cell::new(false),
            docked: Cell::default(),
            editing_tags: Cell::new(false),
            account: RefCell::default(),
            signing_in: RefCell::default(),
            ratings: RefCell::default(),
            related: RefCell::default(),
            is_rating: Cell::new(false),
            feedback_synced: Cell::default(),
            key_held: Cell::new(false),
            bookmarks: RefCell::new(Bookmarks::load(&storage)),
            storage,
            timers: RefCell::default(),
            last_status: RefCell::default(),
            active: Cell::new(true),
            closing: Cell::new(false),
        });
        APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
        app
    }

    /// Repete `action` enquanto a janela existir.
    pub fn every(&self, milliseconds: i32, action: impl Fn(&Rc<App>) + 'static) {
        let timer = Timer::new(&self.ui.frame);
        timer.on_tick(move |_| {
            if let Some(app) = current() {
                action(&app);
            }
        });
        timer.start(milliseconds, false);
        self.timers.borrow_mut().push(timer);
    }

    /// Fala um aviso, se as preferências deixarem.
    pub fn announce(&self, text: impl Into<String>, notice: Notice) {
        let interrupt = {
            let state = self.state.borrow();
            let settings = &state.settings;
            if !should_speak(settings, notice, self.active.get()) {
                return;
            }
            settings.bool("announcements_interrupt")
        };
        self.speaker.speak(text, interrupt);
    }

    /// Escreve na barra de status, sem falar. A mensagem some em alguns segundos (ver `status.rs`).
    pub fn status(&self, text: &str) {
        if *self.last_status.borrow() != text {
            self.last_status.replace(text.to_owned());
            self.ui.frame.set_status_text(text, 0);
        }
        crate::status::keep_for(self, text);
    }

    /// Esvazia a barra de status quando o tempo da mensagem acaba.
    pub(crate) fn clear_status(&self) {
        self.last_status.take();
        self.ui.frame.set_status_text("", 0);
    }

    /// A aba à vista.
    pub fn visible_tab(&self) -> usize {
        let count = self.state.borrow().tabs.len();
        usize::try_from(self.ui.notebook.selection()).unwrap_or(0).min(count.saturating_sub(1))
    }

    /// A playlist em que os comandos agem: a que está à vista ou, numa aba de
    /// rádios, podcasts ou YouTube, a que toca.
    pub fn playlist_tab(&self) -> usize {
        let visible = self.visible_tab();
        let state = self.state.borrow();
        if state.tabs[visible].is_screen() { state.playing_tab } else { visible }
    }

    pub fn page(&self, tab: usize) -> Option<Page> {
        self.state.borrow().tabs.get(tab).map(|tab| tab.page)
    }

    /// Atualiza a lista de uma aba. O foco fica na mesma faixa.
    pub fn refresh_list(&self, tab: usize) {
        let (page, rows, count, changed, was_empty, current, old_current, title) = {
            let mut state = self.state.borrow_mut();
            let Some(tab) = state.tabs.get_mut(tab) else { return };
            if tab.is_screen() {
                // O equalizador se atualiza quando a aba aparece; as outras telas, por conta própria.
                let equalizer = tab.equalizer.clone();
                drop(state);
                if let Some(equalizer) = equalizer {
                    equalizer.refresh(self);
                }
                return;
            }
            let playlist = &tab.playlist;
            let changed = tab.shown_revision != Some(playlist.revision());
            let was_empty = tab.shown_revision.is_none() || tab.rows.borrow().labels.is_empty();
            let mut rows = tab.rows.borrow_mut();
            let old_current = rows.current;
            if changed {
                rows.labels = playlist.labels().to_vec();
                rows.marks.clear();
                rows.statuses.clear();
                rows.placeholder = playlist.is_empty().then(|| tr!("Nenhum item nesta playlist."));
                tab.type_ahead.set_labels(playlist.labels().iter().map(String::as_str));
                tab.shown_revision = Some(playlist.revision());
            }
            rows.current = playlist.current_index();
            drop(rows);
            let count = playlist.len();
            let title = keytune_core::i18n::fill(
                &keytune_core::i18n::trn("{title} — {count} item", "{title} — {count} itens", count as i64),
                &[("title", &playlist.title), ("count", &count.to_string())],
            );
            (tab.page, tab.rows.clone(), count, changed, was_empty, playlist.current_index(), old_current, title)
        };
        let rows_shown = if rows.borrow().placeholder.is_some() { 1 } else { count };
        if changed {
            let focused = focused_row(&page.list);
            page.list.set_item_count(rows_shown as i64);
            page.list.refresh(true, None);
            // Numa lista que só cresceu ou encolheu, a pessoa fica onde estava.
            if let Some(row) = if was_empty { current } else { focused.or(current) }.filter(|_| count > 0) {
                select_row(&page.list, row.min(count - 1));
            }
            self.refresh_marks(tab);
        } else if old_current != current {
            for row in [old_current, current].into_iter().flatten().filter(|row| *row < count) {
                page.list.refresh_item(row as i64);
            }
        }
        if page.header.get_label() != title {
            page.header.set_label(&title);
        }
    }

    /// O nome da janela: o que está tocando e, sem nada tocando, a tela que está à vista.
    pub fn refresh_title(&self) {
        let visible = self.visible_tab();
        let title = {
            let state = self.state.borrow();
            let screen = state.tabs.get(visible).filter(|tab| tab.is_screen()).map(|tab| tab.playlist.title.as_str());
            crate::title::window_title(state.playing().current_label(), screen)
        };
        if self.ui.frame.get_title() != title {
            self.ui.frame.set_title(&title);
        }
    }

    /// Recria os menus com os atalhos em vigor.
    pub fn rebuild_menu(&self) {
        let (custom, checks) = {
            let mut state = self.state.borrow_mut();
            let custom = state.settings.object("custom_shortcuts");
            state.keymap = Keymap::new(Scope::Local, &custom);
            let checks = [
                ("autoplay_next", state.settings.bool("autoplay_next")),
                ("toggle_read_subtitles", state.settings.bool("read_subtitles")),
                ("toggle_autodj", state.settings.bool("autodj_enabled")),
            ];
            (custom, checks)
        };
        let shortcut = |command: &str| custom.get(command).and_then(|value| value.as_str()).map(str::to_owned);
        self.ui.frame.set_menu_bar(crate::menu::build(shortcut));
        crate::plugins::menu_rebuilt(self);
        crate::recents::refresh(self);
        crate::smart::refresh_menu(self);
        for (command, checked) in checks {
            self.check_menu(command, checked);
        }
        // O menu novo nasce com tudo ligado: o que depende do estado volta a refleti-lo.
        crate::autodj::update_menu(self);
        crate::youtube_menu::menu_rebuilt();
        crate::menu_state::sync(self);
    }

    pub fn check_menu(&self, command: &str, checked: bool) {
        if let (Some(bar), Some(id)) = (self.ui.frame.get_menu_bar(), crate::menu::id_for(command)) {
            bar.check_item(id, checked);
        }
    }

    /// Troca uma preferência e grava.
    pub fn set_setting(&self, key: &str, value: impl Into<serde_json::Value>) {
        self.state.borrow_mut().settings.set(key, value);
        self.save_settings();
    }

    pub fn save_settings(&self) {
        let settings = self.state.borrow().settings.clone();
        if settings.save(&self.storage).is_err() {
            let text = tr!("Não foi possível salvar as preferências.");
            // Só na barra de status ninguém ouviria o erro; falado uma vez, não a cada tentativa.
            let repeated = *self.last_status.borrow() == text;
            self.status(&text);
            if !repeated {
                self.announce(text, Notice::Errors);
            }
        }
    }

    pub fn save_session(&self) {
        let (visible, explorer) = (self.visible_tab(), self.explorer_session());
        let session = {
            let mut state = self.state.borrow_mut();
            state.keep_position();
            let (volume, rate, pitch) = (state.volume, state.rate, state.pitch);
            let monitor_volume = state.monitor_volume;
            let size = state.settings.bool("remember_window_size").then(|| self.ui.frame.get_size());
            let State { session, tabs, playing_tab, .. } = &mut *state;
            session.set("volume", volume);
            session.set("monitor_volume", monitor_volume);
            session.set("playback_rate", rate);
            session.set("pitch_semitones", pitch);
            let is_playlist = |tab: &&Tab| tab.is_playlist();
            // O arquivo avulso toca numa aba que não está à vista: volta a que se via.
            let standalone = tabs[*playing_tab].playlist.standalone_tab;
            let seen = if standalone && tabs[visible].is_playlist() { visible } else { *playing_tab };
            let selected = tabs[..seen].iter().filter(is_playlist).count();
            session.set("explorer", explorer);
            session.set("selected_tab", selected);
            // O Python monta a sessão do zero: sem lembrar o tamanho, ela não leva `window_size`.
            match size {
                Some(size) => session.set(keytune_core::session::WINDOW_SIZE_KEY, vec![size.width, size.height]),
                None => session.remove(keytune_core::session::WINDOW_SIZE_KEY),
            }
            session.write_radio_recent();
            session.set_playlists(tabs.iter().filter(is_playlist).map(|tab| &tab.playlist));
            session.clone()
        };
        let _ = session.save(&self.storage);
    }

    pub fn is_closing(&self) -> bool {
        self.closing.get()
    }

    /// Guarda tudo e solta o som. Depois disso nada mais é entregue à janela.
    pub fn shut_down(&self) {
        if self.closing.replace(true) {
            return;
        }
        self.state.borrow_mut().drop_next_track();
        crate::tags::stop_writing();
        self.save_session();
        self.save_settings();
        self.timers.borrow_mut().clear();
        // Como no Python: o som de despedida (o da pessoa, se ela escolheu um) toca inteiro, até o limite.
        let goodbye = Instant::now()
            + if self.ending_session.get() { Duration::ZERO } else { self.play_sound(crate::sounds::Sound::AppClosed) };
        // Fechar o MPV pode demorar; a janela some antes.
        self.ui.frame.show(false);
        if let Some(stop) = self.downloading.take() {
            stop.cancel();
        }
        if let Some(stop) = self.saving_copy.take() {
            stop.cancel();
        }
        if let Some(stop) = self.converting.take() {
            stop.cancel();
        }
        if let Some(cancel) = self.signing_in.take() {
            cancel.cancel();
        }
        self.silence_announcer();
        self.stop_monitor();
        self.stop_media_keys();
        self.close_tray();
        self.hotkeys.release();
        self.stop_extras();
        self.close_library();
        let deck = self.state.borrow_mut().deck.take();
        // O MPV e o Node podem demorar a fechar (uma rede que travou): a saída espera um pouco e
        // segue, e o que sobrar morre com o programa.
        let _ = crate::background::within(CLOSE_LIMIT, move || {
            drop(deck);
            // Só depois do MPV: é por ele que a música chega.
            keytune_net::youtubejs::stop();
        });
        crate::tags::wait_for_writing();
        // O programa que sai corta o som.
        std::thread::sleep(crate::sounds::time_left(goodbye, Instant::now(), crate::sounds::GOODBYE_LIMIT));
    }
}

/// Quanto a saída espera por cada coisa que demora a fechar (o MPV, o Node, o banco).
pub const CLOSE_LIMIT: Duration = Duration::from_secs(3);

pub fn select_row(list: &ListCtrl, row: usize) {
    let both = ListItemState::Selected | ListItemState::Focused;
    let mut selected = list.get_first_selected_item();
    while selected >= 0 {
        if selected as usize != row {
            list.set_item_state(i64::from(selected), ListItemState::None, ListItemState::Selected);
        }
        let next = list.get_next_item(i64::from(selected), ListNextItemFlag::All, ListItemState::Selected);
        if next <= selected {
            break;
        }
        selected = next;
    }
    list.set_item_state(row as i64, both, both);
    list.ensure_visible(row as i64);
}

/// Os itens marcados na lista, em ordem.
pub fn selected_rows(list: &ListCtrl) -> Vec<usize> {
    let mut rows = Vec::new();
    let mut row = list.get_first_selected_item();
    while row >= 0 && rows.last() != Some(&(row as usize)) {
        rows.push(row as usize);
        row = list.get_next_item(i64::from(row), ListNextItemFlag::All, ListItemState::Selected);
    }
    rows
}

pub fn focused_row(list: &ListCtrl) -> Option<usize> {
    let row = list.get_next_item(-1, ListNextItemFlag::All, ListItemState::Focused);
    usize::try_from(row).ok()
}

/// "1:02:03" ou "4:05".
/// Se as preferências deixam falar este aviso.
pub fn should_speak(settings: &Settings, notice: Notice, window_active: bool) -> bool {
    let silenced = notice.id().is_some_and(|id| settings.list("announcements_disabled").iter().any(|name| name == id));
    let quiet_in_window = notice.is_event() && !settings.bool("announcements_in_window") && window_active;
    settings.bool("announcements_enabled") && !silenced && !quiet_in_window
}

pub fn clock(milliseconds: i64) -> String {
    keytune_core::text::clock(milliseconds / 1000)
}
