//! O player rápido: uma janela pequena para o arquivo aberto pelo Windows, sem
//! carregar as playlists. Ctrl+Enter passa o que toca para a janela completa, sem
//! cortar o som.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use keytune_audio::{Deck, DeckEvent, Event, Media, PlayerOptions, State as Player};
use keytune_core::constants::LARGE_SEEK_STEP_MS;
use keytune_core::i18n::{tr, trn};
use keytune_core::media::{is_audio, is_media, is_remote};
use keytune_core::paths::{absolute, display_name};
use keytune_core::session::Session;
use keytune_core::settings::Settings;
use keytune_core::tr;
use wxdragon::prelude::*;

use crate::app::{Notice, should_speak};
use crate::keys::Key;
use crate::playback::{self, show_time, time_text};
use crate::speech::Speaker;
use crate::window::Startup;

/// O que toca, entregue à janela completa ainda tocando.
pub struct Adopted {
    pub deck: Deck,
    /// A mídia que toca e as que viriam depois dela.
    pub paths: Vec<String>,
    pub volume: i64,
    pub rate: f64,
}

struct State {
    paths: Vec<String>,
    index: usize,
    volume: i64,
    rate: f64,
    deck: Option<Deck>,
    /// O arquivo atual não abriu.
    failed: bool,
}

struct Quick {
    frame: Frame,
    title: StaticText,
    time: StaticText,
    gauge: Gauge,
    play: Button,
    resume: Button,
    state: RefCell<State>,
    settings: Settings,
    storage: PathBuf,
    speaker: Speaker,
    timers: RefCell<Vec<Timer<Frame>>>,
}

thread_local! {
    static QUICK: RefCell<Option<Rc<Quick>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<Quick>> {
    QUICK.with(|quick| quick.borrow().clone())
}

/// Recebe os avisos do player enquanto ele é do player rápido.
pub fn on_deck_event(event: DeckEvent) {
    if let Some(quick) = current() {
        quick.on_deck_event(event);
    }
}

/// Os arquivos que o player rápido toca, ou nada se o pedido é da janela completa:
/// playlists, pastas, links e, com a imagem ligada, os vídeos.
pub fn paths_for(paths: &[String], settings: &Settings) -> Vec<String> {
    if !settings.bool("quick_player_enabled") {
        return Vec::new();
    }
    let playable = if settings.bool("disable_video_output") { is_media } else { is_audio };
    let accept = |path: &String| {
        let path = path.trim().trim_matches('"');
        let file = absolute(path);
        (!is_remote(path) && playable(path) && file.is_file()).then(|| file.to_string_lossy().into_owned())
    };
    paths.iter().map(accept).collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// O volume da última sessão, se ela é restaurada; senão, o padrão.
fn first_volume(settings: &Settings, storage: &Path) -> i64 {
    let session = settings.bool("restore_session_on_startup").then(|| Session::load(storage)).flatten();
    session.map_or(settings.int("default_volume"), |session| session.volume())
}

pub fn open(settings: Settings, storage: PathBuf, paths: Vec<String>) {
    let style = FrameStyle::Caption | FrameStyle::SystemMenu | FrameStyle::CloseBox | FrameStyle::MinimizeBox;
    let frame = Frame::builder().with_title("KeyTune").with_size(Size::new(520, 300)).with_style(style).build();
    crate::icon::set_window_icon(&frame);
    frame.set_min_size(Size::new(520, 300));
    let panel = Panel::builder(&frame).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let title = StaticText::builder(&panel).with_label("").build();
    let time = StaticText::builder(&panel).with_label(&tr("Tempo: nenhuma mídia carregada.")).build();
    let gauge = Gauge::builder(&panel).with_range(1000).build();
    // Os mesmos nomes da janela principal: o texto do tempo fica como valor, no lugar da porcentagem.
    time.set_accessibility_label(&tr("Tempo da mídia"));
    time.set_accessibility_value(&time.get_label());
    gauge.set_accessibility_label(&tr("Barra de tempo"));
    gauge.set_accessibility_value(&time.get_label());
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    let play = Button::builder(&panel).with_label(&tr("&Pausar")).build();
    let resume = Button::builder(&panel).with_label(&tr("&Continuar no KeyTune completo")).build();
    let help = tr("Abre a janela principal com esta mídia numa playlist nova.");
    resume.set_tooltip(&help);
    resume.set_accessibility_description(&help);
    let keys = "Espaço reproduzir/pausar · ←/→ buscar · ↑/↓ volume · Ctrl+Enter KeyTune completo · Esc fechar";
    let hint = StaticText::builder(&panel).with_label(&tr(keys)).build();
    hint.wrap(460);
    let side = SizerFlag::All | SizerFlag::Expand;
    sizer.add(&title, 0, side, 10);
    sizer.add(&time, 0, side, 10);
    sizer.add(&gauge, 0, side, 10);
    buttons.add(&play, 0, SizerFlag::Right, 6);
    buttons.add(&resume, 0, SizerFlag::All, 0);
    sizer.add_sizer(&buttons, 0, SizerFlag::Left | SizerFlag::Right, 10);
    sizer.add(&hint, 0, side, 10);
    panel.set_sizer(sizer, true);

    let volume = first_volume(&settings, &storage);
    let state = State { paths, index: 0, volume, rate: 1.0, deck: None, failed: false };
    let quick = Rc::new(Quick {
        frame,
        title,
        time,
        gauge,
        play,
        resume,
        state: RefCell::new(state),
        settings,
        storage,
        speaker: Speaker::start(),
        timers: RefCell::default(),
    });
    QUICK.with(|slot| *slot.borrow_mut() = Some(quick.clone()));
    quick.bind();
    quick.show_name();
    frame.centre();
    frame.show(true);
    play.set_focus();
    // A janela aparece antes de o MPV subir, para o Enter responder na hora.
    call_after(Box::new(|| {
        if let Some(quick) = current() {
            quick.start();
        }
    }));
}

impl Quick {
    fn bind(&self) {
        self.play.on_click(|_| {
            if let Some(quick) = current() {
                quick.toggle();
            }
        });
        self.resume.on_click(|_| {
            if let Some(quick) = current() {
                quick.continue_in_full();
            }
        });
        // O botão toma para si qualquer Enter, antes da janela: Ctrl+Enter é visto aqui.
        self.play.on_char_hook(|event| {
            let shortcut = Key::from_event(&event).and_then(|key| key.shortcut());
            match current().filter(|_| shortcut.as_deref() == Some("Ctrl+Enter")) {
                Some(quick) => {
                    // Sem isto o botão ainda receberia o Enter, e pausaria.
                    event.skip(false);
                    quick.continue_later();
                }
                None => event.skip(true),
            }
        });
        self.frame.on_char_hook(|event| {
            let shortcut = Key::from_event(&event).and_then(|key| key.shortcut());
            let handled = match (current(), shortcut) {
                (Some(quick), Some(shortcut)) => quick.on_key(&shortcut),
                _ => false,
            };
            event.skip(!handled);
        });
        self.frame.on_close(|event| {
            if let Some(quick) = QUICK.with(|slot| slot.borrow_mut().take()) {
                quick.release();
            }
            event.skip(true);
        });
        self.every(500, Quick::refresh);
        self.every(1000, Quick::answer_requests);
    }

    fn every(&self, milliseconds: i32, action: fn(&Quick)) {
        let timer = Timer::new(&self.frame);
        timer.on_tick(move |_| {
            if let Some(quick) = current() {
                action(&quick);
            }
        });
        timer.start(milliseconds, false);
        self.timers.borrow_mut().push(timer);
    }

    /// Para os relógios e solta o som, que nada mais usa.
    fn release(&self) {
        self.timers.borrow_mut().clear();
        self.frame.show(false);
        let deck = self.state.borrow_mut().deck.take();
        drop(deck);
    }

    fn start(&self) {
        {
            let mut state = self.state.borrow_mut();
            let device = self.settings.text("audio_output_device_id").to_owned();
            let options = PlayerOptions { video: false, output_device: device, window: None };
            let mut deck = Deck::new(playback::open_mpv, options, playback::deliver);
            deck.set_volume(state.volume as f64);
            let settings = &self.settings;
            let preset = settings.bool("equalizer_enabled").then(|| settings.text("equalizer_preset_id"));
            let (chain, with_replaygain, replaygain) = playback::chains(settings, preset, 0);
            deck.set_filters(chain, with_replaygain, &replaygain);
            state.deck = Some(deck);
        }
        self.load(0);
    }

    fn player(&self) -> Player {
        self.state.borrow().deck.as_ref().map(|deck| deck.active().state()).unwrap_or_default()
    }

    fn name(&self) -> String {
        let state = self.state.borrow();
        state.paths.get(state.index).map(|path| display_name(path).to_owned()).unwrap_or_default()
    }

    fn show_name(&self) {
        let name = self.name();
        self.frame.set_title(&window_title(&name));
        self.title.set_label(&name);
    }

    fn load(&self, start_ms: i64) {
        self.show_name();
        {
            let mut state = self.state.borrow_mut();
            state.failed = false;
            let State { paths, index, deck, .. } = &mut *state;
            if let (Some(deck), Some(path)) = (deck, paths.get(*index)) {
                deck.load(Media::new(path.as_str()), start_ms, false);
            }
        }
        self.show_playing(true);
        self.refresh();
    }

    fn show_playing(&self, playing: bool) {
        let label = tr(if playing { "&Pausar" } else { "&Reproduzir" });
        if self.play.get_label() != label {
            self.play.set_label(&label);
        }
    }

    fn refresh(&self) {
        // O aviso do erro fica na tela até a pessoa tocar de novo.
        if self.state.borrow().failed {
            return;
        }
        show_time(&self.time, &self.gauge, &self.player());
        self.time.set_accessibility_value(&self.time.get_label());
    }

    /// Mostra um texto no lugar do tempo, com a barra vazia.
    fn show_message(&self, text: &str) {
        self.time.set_label(text);
        self.time.set_accessibility_value(text);
        self.gauge.set_accessibility_value(text);
        self.gauge.set_value(0);
    }

    fn announce(&self, text: impl Into<String>, notice: Notice) {
        if should_speak(&self.settings, notice, true) {
            self.speaker.speak(text, self.settings.bool("announcements_interrupt"));
        }
    }

    fn on_deck_event(&self, event: DeckEvent) {
        let load = self.player().load;
        match event {
            DeckEvent::Ready(Err(error)) => {
                self.announce(tr("A biblioteca do MPV não foi encontrada na instalação."), Notice::Errors);
                self.state.borrow_mut().failed = true;
                self.show_message(&error.to_string());
                self.show_playing(false);
            }
            DeckEvent::Player(_, Event::Ended { load: ended }) if ended == load => self.load_next(),
            // Como no Python, o erro para a lista: tocar de novo tenta o mesmo arquivo.
            DeckEvent::Player(_, Event::Failed { load: failed, detail }) if failed == load => {
                self.state.borrow_mut().failed = true;
                let text = failure_text(&detail);
                self.show_message(&text);
                self.show_playing(false);
                self.announce(text, Notice::Errors);
            }
            DeckEvent::Player(_, Event::DevicesChanged) => {
                if let Some(deck) = &mut self.state.borrow_mut().deck {
                    deck.follow_devices(self.settings.text("audio_output_device_id"));
                }
            }
            _ => {}
        }
    }

    /// Passa ao arquivo seguinte, se há um.
    fn load_next(&self) {
        let more = {
            let mut state = self.state.borrow_mut();
            let more = state.index + 1 < state.paths.len();
            state.index += usize::from(more);
            more
        };
        if more { self.load(0) } else { self.show_playing(false) }
    }

    /// Nada toca nem está pausado: tocar é abrir de novo.
    fn is_stopped(&self) -> bool {
        let player = self.player();
        player.ended || player.path.is_none() || self.state.borrow().failed
    }

    fn toggle(&self) {
        let player = self.player();
        let stopped = self.is_stopped();
        if stopped {
            self.load(0);
        } else if let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.active().set_paused(!player.paused);
        }
        let playing = stopped || player.paused;
        self.show_playing(playing);
        self.announce(tr(if playing { "Reprodução retomada." } else { "Pausado." }), Notice::Playback);
    }

    fn seek(&self, delta_ms: i64) {
        let player = self.player();
        if player.ended {
            // No fim o arquivo já foi solto: voltar é abrir de novo perto do fim.
            if let (true, Some(total)) = (delta_ms < 0, player.duration_ms) {
                self.load((total + delta_ms).max(0));
            }
        } else if let Some(deck) = &self.state.borrow().deck {
            deck.active().seek_by(delta_ms);
        }
    }

    fn seek_to_edge(&self, end: bool) {
        let player = self.player();
        if player.ended {
            if end {
                return;
            }
            self.load(0);
        } else if let Some(deck) = &self.state.borrow().deck {
            deck.active().seek_to(if end { (player.duration_ms.unwrap_or(1000) - 1000).max(0) } else { 0 });
        }
        self.announce(tr(if end { "Fim do arquivo." } else { "Início do arquivo." }), Notice::Playback);
    }

    fn change_volume(&self, delta: i64) {
        let mut state = self.state.borrow_mut();
        state.volume = (state.volume + delta).clamp(0, 100);
        let volume = state.volume as f64;
        if let Some(deck) = &mut state.deck {
            deck.set_volume(volume);
        }
    }

    /// `None` volta à velocidade normal.
    fn change_rate(&self, delta: Option<f64>) {
        let rate = {
            let mut state = self.state.borrow_mut();
            state.rate = delta.map_or(1.0, |delta| (state.rate + delta).clamp(0.25, 3.0));
            let rate = state.rate;
            if let Some(deck) = &mut state.deck {
                deck.set_rate(rate);
            }
            rate
        };
        self.announce(tr!("Velocidade de reprodução: {rate}.", rate = format!("{rate}x")), Notice::SpeedPitch);
    }

    fn position(&self) -> String {
        time_text(&self.player())
    }

    fn status(&self) -> String {
        let player = self.player();
        let doing = tr(if player.paused || self.is_stopped() { "pausado" } else { "tocando" });
        let mut parts = vec![tr!("{name}, {state}.", name = self.name(), state = doing), self.position()];
        let state = self.state.borrow();
        if state.paths.len() > 1 {
            parts.push(tr!("Item {current} de {total}.", current = state.index + 1, total = state.paths.len()));
        }
        parts.push(tr!("Volume {volume}%.", volume = state.volume));
        if state.rate != 1.0 {
            parts.push(tr!("Velocidade {rate}.", rate = format!("{}x", state.rate)));
        }
        parts.join(" ")
    }

    fn on_key(&self, shortcut: &str) -> bool {
        let step = self.settings.int("volume_step");
        let seek = self.settings.int("seek_step_seconds") * 1000;
        match shortcut {
            "Ctrl+Enter" => self.continue_in_full(),
            "Escape" => {
                self.frame.close(false);
            }
            // No botão de continuar, o Espaço é dele.
            "Space" if self.resume.has_focus() => return false,
            "Space" => self.toggle(),
            "Left" => self.seek(-seek),
            "Right" => self.seek(seek),
            "Shift+Left" => self.seek(-LARGE_SEEK_STEP_MS),
            "Shift+Right" => self.seek(LARGE_SEEK_STEP_MS),
            "Up" => self.change_volume(step),
            "Down" => self.change_volume(-step),
            "Home" => self.seek_to_edge(false),
            "End" => self.seek_to_edge(true),
            "T" => self.announce(self.position(), Notice::Answer),
            "V" => {
                let volume = self.state.borrow().volume;
                self.announce(format!("{volume}%."), Notice::Answer);
            }
            "S" => self.announce(self.status(), Notice::Answer),
            "]" => self.change_rate(Some(0.25)),
            "[" => self.change_rate(Some(-0.25)),
            "\\" => self.change_rate(None),
            _ => return false,
        }
        true
    }

    /// Outro arquivo aberto pelo Windows toca aqui, no lugar do atual. Abrir o
    /// KeyTune sem arquivo, ou com algo que não cabe aqui, é pedir a janela completa.
    fn answer_requests(&self) {
        for request in crate::instance::take_requests(&self.storage) {
            let (paths, enqueue) = match request {
                crate::instance::Request::Focus => return self.continue_in_full(),
                crate::instance::Request::Open(paths) => (paths, false),
                crate::instance::Request::Enqueue(paths) => (paths, true),
            };
            if paths.is_empty() {
                return self.continue_in_full();
            }
            let mine = paths_for(&paths, &self.settings);
            if enqueue {
                self.enqueue(mine);
                continue;
            }
            if mine.is_empty() {
                return self.hand_over(paths, None);
            }
            {
                let mut state = self.state.borrow_mut();
                state.paths = mine;
                state.index = 0;
            }
            self.load(0);
            self.frame.iconize(false);
            self.frame.raise();
        }
    }

    /// Acrescenta ao fim da lista, sem trocar o que toca nem o foco.
    fn enqueue(&self, mine: Vec<String>) {
        if mine.is_empty() {
            return self.announce(tr("Nenhuma mídia compatível para adicionar."), Notice::Errors);
        }
        let added = {
            let mut state = self.state.borrow_mut();
            let added = new_paths(&state.paths, mine);
            state.paths.extend(added.iter().cloned());
            added
        };
        if added.is_empty() {
            return self.announce(tr("Os itens já estavam na lista."), Notice::Errors);
        }
        let one = "{count} arquivo adicionado à playlist.";
        let text = trn(one, "{count} arquivos adicionados à playlist.", added.len() as i64);
        self.announce(text.replace("{count}", &added.len().to_string()), Notice::Confirmations);
    }

    fn continue_in_full(&self) {
        let stopped = self.is_stopped();
        let (paths, adopted) = {
            let mut state = self.state.borrow_mut();
            let paths = state.paths[state.index..].to_vec();
            let (volume, rate) = (state.volume, state.rate);
            let deck = state.deck.take().filter(|_| !stopped);
            (paths.clone(), deck.map(|deck| Adopted { deck, paths, volume, rate }))
        };
        self.hand_over(if adopted.is_some() { Vec::new() } else { paths }, adopted);
    }

    /// O botão em uso não pode sumir enquanto trata a própria tecla.
    fn continue_later(&self) {
        call_after(Box::new(|| {
            if let Some(quick) = current() {
                quick.continue_in_full();
            }
        }));
    }

    fn hand_over(&self, paths: Vec<String>, adopted: Option<Adopted>) {
        QUICK.with(|slot| slot.borrow_mut().take());
        self.timers.borrow_mut().clear();
        let deck = self.state.borrow_mut().deck.take();
        drop(deck);
        let startup = Startup::new(std::time::Instant::now(), false);
        crate::window::open(self.settings.clone(), self.storage.clone(), paths, startup, adopted);
        // Só some depois de a outra aparecer: no meio, o foco iria para outro programa.
        self.frame.show(false);
        self.frame.destroy();
    }
}

/// O título da janela: o nome do programa e o do arquivo, se há um.
fn window_title(name: &str) -> String {
    if name.is_empty() { "KeyTune".to_owned() } else { format!("KeyTune — {name}") }
}

/// O que se diz quando o arquivo não abre, com o motivo se o MPV deu um.
fn failure_text(detail: &str) -> String {
    let detail = detail.trim();
    if detail.is_empty() {
        tr("Não foi possível reproduzir a mídia.")
    } else {
        tr!("Não foi possível reproduzir a mídia: {detail}.", detail = detail)
    }
}

/// Os arquivos de `wanted` que a lista ainda não tem.
fn new_paths(known: &[String], wanted: Vec<String>) -> Vec<String> {
    wanted.into_iter().filter(|path| !known.contains(path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_names_the_file_only_when_there_is_one() {
        assert_eq!(window_title(""), "KeyTune");
        assert_eq!(window_title("a.mp3"), "KeyTune — a.mp3");
    }

    #[test]
    fn a_failure_says_why_only_when_mpv_did() {
        assert_eq!(failure_text("  "), "Não foi possível reproduzir a mídia.");
        assert_eq!(failure_text("sem som"), "Não foi possível reproduzir a mídia: sem som.");
    }

    #[test]
    fn enqueued_files_that_are_already_in_the_list_are_left_out() {
        let known = vec!["a.mp3".to_owned(), "b.mp3".to_owned()];
        assert_eq!(new_paths(&known, vec!["b.mp3".into(), "c.mp3".into()]), ["c.mp3"]);
        assert!(new_paths(&known, vec!["a.mp3".into()]).is_empty());
    }

    #[test]
    fn only_loose_files_are_for_the_quick_player() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
        for name in ["a.mp3", "b.mp4", "c.m3u8"] {
            std::fs::write(folder.path().join(name), "").unwrap();
        }
        let mut settings = Settings::default();
        let found = |settings: &Settings, names: &[&str]| {
            paths_for(&names.iter().map(|name| path(name)).collect::<Vec<_>>(), settings).len()
        };
        assert_eq!([found(&settings, &["a.mp3", "b.mp4"]), found(&settings, &["a.mp3", "c.m3u8"])], [2, 0]);
        assert_eq!([found(&settings, &["nada.mp3"]), found(&settings, &[""])], [0, 0]);
        settings.set("disable_video_output", false);
        assert_eq!([found(&settings, &["a.mp3"]), found(&settings, &["b.mp4"])], [1, 0]);
        settings.set("quick_player_enabled", false);
        assert_eq!(found(&settings, &["a.mp3"]), 0);
        assert!(paths_for(&["https://x/y.mp3".into()], &Settings::default()).is_empty());
    }
}
