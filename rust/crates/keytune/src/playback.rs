//! Tocar, avançar e reagir ao que o player avisa.

use std::rc::Rc;
use std::time::Duration;

use keytune_audio::{Deck, DeckEvent, Event, LoadError, Media, Mpv, PlayerOptions, find_library, search_folders};
use keytune_core::bookmarks::youtube_video_id;
use keytune_core::constants::{PLAYBACK_RESTART_THRESHOLD_MS, REPEAT_ALL, REPEAT_OFF, REPEAT_ONE, REPEAT_STOP};
use keytune_core::i18n::tr;
use keytune_core::playlist::{Direction, Playlist, Snapshot};
use keytune_core::settings::Settings;
use keytune_core::sound::{ChainOptions, filter_chain};
use keytune_core::tr;
use keytune_net::{podcasts, radio};
use wxdragon::prelude::*;

use crate::app::{App, Attempt, Notice, Resolving, SleepTimer, State, clock};
use failure::{load_failure_detail, spoken_audio_failure};

mod crossfade;
mod failure;
mod prefetch;

pub(crate) use crossfade::startup_headroom_ms;
pub(crate) use prefetch::media_for_transition;

/// Faixas seguidas que podem falhar antes de parar e avisar.
const MAX_AUTO_SKIPS: usize = 5;

pub fn open_mpv() -> Result<Mpv, LoadError> {
    match find_library(&search_folders()) {
        Some(path) => Mpv::open(Some(&path)),
        // No Windows só vale o MPV que vem com o KeyTune ou foi indicado.
        None if cfg!(windows) => Err(LoadError::NotFound),
        None => Mpv::open(None),
    }
}

/// Como abrir uma mídia. `None` quando o endereço dela ainda precisa ser localizado.
pub(crate) fn media_for(path: &str) -> Option<Media> {
    let address = |mark: &str| path.find(mark).map(|position| path[..position].to_owned());
    if let Some(address) = address(radio::MARK) {
        return Some(Media { address: Some(address), live: true, ..Media::new(path) });
    }
    if let Some(address) = address(podcasts::MARK) {
        return Some(Media { address: Some(address), ..Media::new(path) });
    }
    youtube_video_id(path).is_none().then(|| Media::new(path))
}

/// O nome da faixa como a lista mostra.
pub fn label(playlist: &Playlist) -> String {
    playlist.current_label().unwrap_or_default().to_owned()
}

/// "Nome. Item 3 de 10."
pub fn describe_position(playlist: &Playlist) -> String {
    match playlist.current_index() {
        None => tr!("Nenhuma mídia tocando agora."),
        Some(_) if playlist.len() <= 1 => label(playlist),
        Some(index) => tr!(
            "{name}. Item {current} de {total}.",
            name = label(playlist),
            current = index + 1,
            total = playlist.len()
        ),
    }
}

fn repeat_label(mode: &str) -> String {
    tr(match mode {
        REPEAT_ONE => "Repetir faixa atual",
        REPEAT_ALL => "Repetir playlist",
        REPEAT_STOP => "Tocar apenas esta faixa",
        _ => "Repetição desligada",
    })
}

/// Os filtros para um preset, sem e com o ganho gravado no arquivo, e o modo do
/// ReplayGain no MPV.
pub fn chains(settings: &Settings, preset: Option<&str>, pitch: i64) -> (String, String, String) {
    chains_with(settings, preset, pitch, &[])
}

/// Como [`chains`], com o grupo de filtros do equalizador da mistura do AutoDJ na cadeia.
pub fn chains_with(
    settings: &Settings,
    preset: Option<&str>,
    pitch: i64,
    mix_filters: &[String],
) -> (String, String, String) {
    let replaygain = match settings.text("audio_replaygain_mode") {
        mode @ ("track" | "album") => mode,
        _ => "no",
    };
    let chain = |skip_normalization| {
        let options = ChainOptions { preset, pitch_semitones: pitch, skip_normalization, mix_filters };
        filter_chain(settings, &options)
    };
    (chain(false), chain(replaygain != "no"), replaygain.to_owned())
}

/// Entrega um aviso do player à janela aberta, a completa ou a rápida.
pub fn deliver(event: DeckEvent) {
    call_after(Box::new(move || match crate::app::current() {
        Some(app) if !app.is_closing() => app.on_deck_event(event),
        Some(_) => {}
        None => crate::quick::on_deck_event(event),
    }));
    wake_up_idle();
}

/// Mostra o tempo no texto e na barra.
///
/// O leitor de tela lê na barra o mesmo texto, e não a porcentagem dela: com um
/// número, o NVDA a trata como a de um download e apita a música inteira.
pub fn show_time(label: &StaticText, gauge: &Gauge, player: &keytune_audio::State) {
    let (text, value) = time_bar(player);
    if label.get_label() != text {
        label.set_label(&text);
        gauge.set_accessibility_value(&text);
    }
    if gauge.get_value() != value {
        gauge.set_value(value);
    }
}

/// O texto do tempo e a posição da barra, de 0 a 1000.
fn time_bar(player: &keytune_audio::State) -> (String, i32) {
    if player.loading {
        return (tr("Tempo: carregando a mídia."), 0);
    } else if player.path.is_none() {
        return (tr("Tempo: nenhuma mídia carregada."), 0);
    } else if player.live {
        return (tr("Tempo: transmissão ao vivo"), 1000);
    }
    let position = player.position_ms.unwrap_or(0);
    let Some(total) = player.duration_ms.filter(|total| *total > 0) else {
        return (tr!("Tempo: {current} / duração desconhecida", current = clock(position)), 0);
    };
    let position = position.min(total);
    let percent = (position as f64 / total as f64 * 100.0).round() as i64;
    let text = tr!(
        "Tempo: {current} / {total} ({percent}%)",
        current = clock(position),
        total = clock(total),
        percent = percent
    );
    (text, (position * 1000 / total) as i32)
}

impl App {
    /// Prepara o som em segundo plano. A janela já está em uso.
    ///
    /// Com `adopted`, o player já existe e segue tocando.
    pub fn start_audio(&self, adopted: Option<Deck>) {
        let mut state = self.state.borrow_mut();
        let options = PlayerOptions {
            video: !state.settings.bool("disable_video_output"),
            output_device: state.settings.text("audio_output_device_id").to_owned(),
            window: Some(self.page_window(&state)),
        };
        let (window, video) = (options.window, options.video);
        let mut deck = adopted.unwrap_or_else(|| Deck::new(open_mpv, options, deliver));
        if let Some(window) = window {
            deck.set_window(window);
        }
        // O player rápido não mostra imagem.
        deck.set_video(video);
        deck.set_volume(crate::monitor::output_volume(&state));
        deck.set_rate(state.rate);
        state.deck = Some(deck);
        drop(state);
        self.apply_filters();
    }

    pub fn page_window(&self, state: &State) -> i64 {
        state.tabs[state.playing_tab].page.surface.get_handle() as i64
    }

    pub fn apply_filters(&self) {
        let mut state = self.state.borrow_mut();
        let (chain, with_replaygain, replaygain) = {
            let (settings, playlist) = (&state.settings, state.playing());
            let (enabled, preset) = if playlist.equalizer_custom {
                (playlist.equalizer_enabled, playlist.equalizer_preset_id.as_str())
            } else {
                (settings.bool("equalizer_enabled"), settings.text("equalizer_preset_id"))
            };
            let mix_filters = crate::autodj::mix_filters(&state);
            chains_with(settings, enabled.then_some(preset), state.pitch, &mix_filters)
        };
        if let Some(deck) = &mut state.deck {
            deck.set_filters(chain, with_replaygain, &replaygain);
        }
        drop(state);
        // A aba do equalizador, se está à vista, mostra o que acabou de mudar.
        self.refresh_equalizer();
    }

    fn on_deck_event(self: &Rc<Self>, event: DeckEvent) {
        match event {
            DeckEvent::Ready(Ok(())) => {}
            DeckEvent::Ready(Err(error)) => {
                let error = error.to_string();
                // Ler a DLL para saber o que falta pode demorar: fora da tela.
                self.in_background(
                    "mpv-diagnosis",
                    || keytune_help::mpv_library::describe_mpv_load_failure(find_library(&search_folders())),
                    move |app, hint| {
                        let detail = load_failure_detail(&hint, &error);
                        app.state.borrow_mut().audio_error = Some(detail.clone());
                        app.explain_missing_audio();
                        app.status(&spoken_audio_failure(&detail));
                    },
                );
            }
            DeckEvent::Player(slot, event) => {
                let (is_active, pending) = {
                    let state = self.state.borrow();
                    let Some(deck) = &state.deck else { return };
                    (deck.active_slot() == slot, deck.pending_load())
                };
                match event {
                    // A faixa preparada para a passagem abriu: agora ela começa.
                    Event::Loaded { load } if !is_active && pending == Some(load) => self.begin_crossfade(),
                    // Ela não abriu: a atual vai até o fim e o avanço normal decide.
                    Event::Failed { load, .. } if !is_active && pending == Some(load) => self.abandon_crossfade(),
                    // A faixa seguinte aberta antes da hora, no player livre.
                    Event::Loaded { load } if !is_active => self.preload_opened(load),
                    Event::Failed { load, .. } if !is_active => self.preload_failed(load),
                    Event::DevicesChanged | Event::Subtitle { .. } if !is_active => {}
                    _ if !is_active => {}
                    event => self.on_player_event(event),
                }
            }
        }
    }

    fn on_player_event(self: &Rc<Self>, event: Event) {
        let current = self.state.borrow().player().load;
        match event {
            Event::Loaded { load } if load == current => {
                let text = {
                    let mut state = self.state.borrow_mut();
                    state.attempt.failures = 0;
                    state.last_chapter = None;
                    // Sem pedido da pessoa, uma transmissão ao vivo diz que é uma.
                    crate::yt_live_stream::start_announcement(state.attempt.announcement.take(), &state.player())
                };
                if let Some(text) = text {
                    self.announce(text, Notice::TrackChange);
                }
                self.show_playing_status();
                self.refresh_time();
                self.refresh_media_keys();
                crate::plugins::media_changed(self);
                self.announce_track(Duration::ZERO);
                self.count_radio_click();
                self.remember_radio_playback();
            }
            Event::Ended { load } if load == current => self.on_media_end(),
            Event::DevicesChanged => self.note_devices(),
            Event::Failed { load, detail } if load == current => {
                let paused = self.state.borrow().player().paused;
                self.on_media_failed(&detail, paused);
            }
            Event::Subtitle { load, text } if load == current => self.speak_subtitle(load, &text),
            _ => {}
        }
    }

    /// Avisa o diretório de que a rádio foi ouvida.
    fn count_radio_click(&self) {
        let path = self.state.borrow().player().path.unwrap_or_default();
        if let Some((_, id)) = path.split_once(radio::MARK).filter(|(_, id)| !id.is_empty()) {
            let id = id.to_owned();
            self.in_background("radio", move || radio::count_click(&id), |_, ()| {});
        }
    }

    pub fn explain_missing_audio(&self) {
        let detail = self.state.borrow().audio_error.clone().unwrap_or_default();
        self.announce(spoken_audio_failure(&detail), Notice::Errors);
    }

    /// Toca a faixa atual de uma aba, que passa a ser a dona do som.
    pub fn play_current(self: &Rc<Self>, tab: usize, start_ms: i64, paused: bool, attempt: Attempt) {
        if tab >= self.state.borrow().tabs.len() {
            return;
        }
        // As tags do arquivo estão sendo gravadas: a faixa só abre quando terminarem.
        let Some(attempt) = crate::tags::hold_playback(self, tab, start_ms, paused, attempt) else { return };
        self.stop_waiting_for_related();
        let Some((start_ms, attempt)) = self.skip_disliked(tab, start_ms, attempt) else { return };
        if self.state.borrow().playing_tab != tab {
            self.state.borrow_mut().drop_next_track();
        }
        // Só guardam algo se a playlist ainda aponta para o que está tocando.
        self.save_resume_position(true);
        self.state.borrow_mut().keep_position();
        let window = {
            let mut state = self.state.borrow_mut();
            state.playing_tab = tab;
            self.page_window(&state)
        };
        self.apply_filters();
        {
            let mut state = self.state.borrow_mut();
            let Some(path) = state.playing().current_path().map(str::to_owned) else { return };
            state.playing_mut().remember_position(start_ms, !paused);
            if state.ab_start.as_ref().is_some_and(|start| start.path != path) {
                state.ab_start = None;
            }
            state.attempt = attempt;
            if state.audio_error.is_some() {
                drop(state);
                self.explain_missing_audio();
                return;
            }
            state.resolving = None;
            // Um vídeo do YouTube já localizado (`prefetch`) abre na hora, sem esperar a rede.
            let preference = state.settings.text("youtube_audio_language").to_owned();
            let Some(media) = media_for_transition(&path, &preference) else {
                state.resolving = Some(Resolving { path: path.clone(), paused });
                if let Some(deck) = &mut state.deck {
                    deck.set_window(window);
                    deck.stop();
                }
                drop(state);
                self.after_track_change(tab);
                self.resolve(path, start_ms);
                return;
            };
            if let Some(deck) = &mut state.deck {
                deck.set_window(window);
                deck.load(media, start_ms, paused);
            }
        }
        self.after_track_change(tab);
    }

    /// Passa adiante das faixas marcadas como não gostei. `None` quando não sobrou nenhuma
    /// para tocar: a reprodução para.
    fn skip_disliked(self: &Rc<Self>, tab: usize, start_ms: i64, mut attempt: Attempt) -> Option<(i64, Attempt)> {
        let (skipped, name, others) = {
            let state = self.state.borrow();
            let playlist = &state.tabs[tab].playlist;
            let Some(path) = playlist.current_path() else { return Some((start_ms, attempt)) };
            (path.to_owned(), label(playlist), playlist.len().saturating_sub(1))
        };
        if !self.is_disliked(&skipped) {
            return Some((start_ms, attempt));
        }
        let allowed = (0..others).any(|_| {
            let next = {
                let playlist = &mut self.state.borrow_mut().tabs[tab].playlist;
                let wrap = playlist.repeat_mode() == REPEAT_ALL;
                playlist.advance(Direction::Next, wrap).map(str::to_owned)
            };
            next.is_some_and(|path| !self.is_disliked(&path))
        });
        if !allowed {
            {
                let mut state = self.state.borrow_mut();
                state.drop_next_track();
                state.playing_tab = tab;
                state.resolving = None;
                state.playing_mut().remember_position(0, false);
                if let Some(deck) = &mut state.deck {
                    deck.stop();
                }
            }
            self.after_track_change(tab);
            let text = tr("Nenhuma faixa disponível: as músicas restantes estão marcadas como não gostei.");
            self.announce(text, Notice::Errors);
            return None;
        }
        self.announce(tr!("Faixa marcada como não gostei ignorada: {name}.", name = name), Notice::Playback);
        attempt.announcement = Some(describe_position(&self.state.borrow().tabs[tab].playlist));
        Some((self.resume_position(tab), attempt))
    }

    /// Faz da faixa que já toca a atual de `tab`, sem reabrir nada e sem voltar ao começo: a mesma mídia
    /// segue de onde estava, agora como dona daquela aba. `false` se não é a mesma mídia, se ainda abre
    /// ou termina, ou se é um vídeo, que está preso à janela da aba onde abriu.
    pub fn continue_in(self: &Rc<Self>, tab: usize, announcement: String) -> bool {
        {
            let mut state = self.state.borrow_mut();
            let player = state.player();
            let wanted = state.tabs.get(tab).and_then(|found| found.playlist.current_path());
            let same = player.path.is_some() && player.path.as_deref() == wanted;
            let video = player.tracks.iter().any(|track| track.kind == "video" && !track.album_art);
            let busy = state.resolving.is_some()
                || state.deck.as_ref().is_none_or(|deck| deck.pending_load().is_some() || deck.is_mixing());
            if !same || video || busy || player.loading || player.ended {
                return false;
            }
            // A playlist de onde a faixa sai guarda o ponto em que ela está.
            state.keep_position();
            state.playing_tab = tab;
            state.attempt = Attempt::default();
            let position = player.position_ms.unwrap_or(0);
            state.tabs[tab].playlist.remember_position(position, !player.paused);
        }
        self.apply_filters();
        self.after_track_change(tab);
        self.announce(announcement, Notice::TrackChange);
        self.show_playing_status();
        true
    }

    /// Localiza um vídeo do YouTube e só então toca.
    fn resolve(self: &Rc<Self>, path: String, start_ms: i64) {
        let (youtubejs, preference, locale) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            let preference = settings.text("youtube_audio_language").to_owned();
            (settings.bool("youtube_music_use_youtubejs"), preference, crate::yt_details::locale(settings))
        };
        let (link, account) = (path.clone(), self.account());
        self.in_background(
            "youtube",
            move || keytune_net::yt_audio::stream(&link, youtubejs, account.as_deref(), &preference, &locale),
            move |app, found| {
                // A pessoa já fechou esta mídia ou foi para outra.
                let wanted = app.state.borrow_mut().resolving.take_if(|wanted| wanted.path == path);
                let Some(Resolving { paused, .. }) = wanted else { return };
                match found {
                    Ok(stream) => {
                        if crate::yt_live_stream::resolved(app, &path, stream.live) {
                            return;
                        }
                        let media = Media {
                            address: Some(stream.url),
                            headers: stream.headers,
                            live: stream.live,
                            ..Media::new(path)
                        };
                        if let Some(deck) = &mut app.state.borrow_mut().deck {
                            deck.load(media, start_ms, paused);
                        }
                    }
                    Err(error) => app.on_media_failed(&error.to_string(), paused),
                }
            },
        );
    }

    fn after_track_change(&self, tab: usize) {
        self.refresh_list(tab);
        self.refresh_title();
        self.refresh_time();
    }

    /// Enter num item da lista.
    pub fn play_item(self: &Rc<Self>, tab: usize, index: usize) {
        self.state.borrow_mut().drop_next_track();
        self.save_resume_position(true);
        let (announcement, saved_ms) = {
            let mut state = self.state.borrow_mut();
            if state.tabs.get(tab).is_none_or(|entry| index >= entry.playlist.len()) {
                return;
            }
            let other_tab = state.playing_tab != tab;
            state.keep_position();
            let entry = &mut state.tabs[tab];
            // O item em que a playlist de outra aba parou volta do ponto dela, como no Python.
            let saved_ms = (other_tab && entry.playlist.current_index() == Some(index))
                .then(|| entry.playlist.position_ms())
                .filter(|position| *position > 0);
            if saved_ms.is_none() {
                entry.playlist.select(index);
            }
            (describe_position(&entry.playlist), saved_ms)
        };
        let start_ms = saved_ms.unwrap_or_else(|| self.resume_position(tab));
        self.play_current(tab, start_ms, false, Attempt { announcement: Some(announcement), ..Attempt::default() });
    }

    /// Enter com o foco no player: a playlist à vista assume, de onde parou.
    pub fn play_visible(self: &Rc<Self>) {
        let tab = self.playlist_tab();
        let (empty, is_playing_tab, paused, position) = {
            let state = self.state.borrow();
            let playlist = &state.tabs[tab].playlist;
            let player = state.player();
            let loaded = state.playing_tab == tab && player.path.is_some();
            (playlist.current_path().is_none(), loaded, player.paused, playlist.position_ms())
        };
        if empty {
            self.announce(tr("A playlist atual está vazia."), Notice::Errors);
        } else if !is_playing_tab {
            // Sem mensagem, o Python diz onde a playlist está: "Nome. Item N de M."
            let announcement = Some(describe_position(&self.state.borrow().tabs[tab].playlist));
            self.play_current(tab, position, false, Attempt { announcement, ..Attempt::default() });
        } else if paused {
            self.toggle_pause();
        }
    }

    pub fn toggle_pause(self: &Rc<Self>) {
        let player = self.state.borrow().player();
        if player.path.is_none() {
            let tab = self.playlist_tab();
            let has_media = self.state.borrow().tabs[tab].playlist.current_path().is_some();
            if has_media {
                self.play_visible()
            } else {
                self.run("open_file")
            }
            return;
        }
        if player.ended {
            let tab = self.state.borrow().playing_tab;
            let announcement = Some(tr("Reprodução retomada."));
            self.play_current(tab, 0, false, Attempt { announcement, ..Attempt::default() });
            return;
        }
        self.silence_announcer();
        if player.paused {
            self.restore_after_announcer();
        }
        let name = {
            let mut state = self.state.borrow_mut();
            state.drop_next_track();
            state.set_paused(!player.paused);
            label(state.playing())
        };
        if player.paused {
            self.announce(tr("Reprodução retomada."), Notice::Playback);
            self.status(&tr!("Tocando: {name}", name = name));
        } else {
            self.announce(tr("Pausado."), Notice::Playback);
            self.status(&tr!("Pausado: {name}", name = name));
        }
    }

    pub fn stop(&self) {
        crate::tags::cancel_held();
        self.stop_waiting_for_related();
        self.silence_announcer();
        {
            let mut state = self.state.borrow_mut();
            state.resolving = None;
            state.drop_next_track();
            state.playing_mut().remember_position(0, false);
            if let Some(deck) = &mut state.deck {
                deck.fade_out(keytune_audio::Player::stop);
            }
        }
        self.announce(tr("Parado."), Notice::Playback);
        self.status(&tr("Parado."));
    }

    /// Faixa anterior ou próxima a pedido da pessoa.
    pub fn play_adjacent(self: &Rc<Self>, direction: Direction) {
        // Quem ouve ainda a atual conta a partir dela. Dois pedidos seguidos somam.
        if self.state.borrow().attempt.automatic {
            self.state.borrow_mut().drop_next_track();
        }
        self.save_resume_position(true);
        // Pulando para a frente, a transição que o AutoDJ preparou também vale.
        let manual_mix = if direction == Direction::Next { crate::autodj::manual_mix(self) } else { None };
        let (tab, moved, before) = {
            let mut state = self.state.borrow_mut();
            let tab = state.playing_tab;
            if state.playing().is_empty() {
                drop(state);
                self.announce(tr("Nenhuma playlist carregada."), Notice::Errors);
                return;
            }
            // Já no meio da faixa, Anterior volta ao começo dela.
            let position = state.player().position_ms.unwrap_or(0);
            if direction == Direction::Previous && position > PLAYBACK_RESTART_THRESHOLD_MS {
                if let Some(deck) = &state.deck {
                    deck.active().seek_to(0);
                }
                drop(state);
                self.announce(tr("Início do item atual."), Notice::Playback);
                return;
            }
            let before = state.playing().snapshot();
            let wrap = state.playing().repeat_mode() == REPEAT_ALL;
            let moved = state.playing_mut().advance(direction, wrap).is_some();
            (tab, moved, before)
        };
        if !moved {
            // Nos Shorts o fim da fila busca mais, e o novo toca quando chegar.
            if direction == Direction::Next
                && (crate::autodj::defer_advance(self)
                    || crate::yt_shorts::next_at_the_end(self)
                    || self.continue_with_related())
            {
                return;
            }
            let text = match direction {
                Direction::Next => "Você já está no último item.",
                Direction::Previous => "Você já está no primeiro item.",
            };
            self.announce(tr(text), Notice::Navigation);
            return;
        }
        let announcement = Some(describe_position(self.state.borrow().playing()));
        let attempt = Attempt { direction: Some(direction), before: Some(before), announcement, ..Attempt::default() };
        crate::yt_shorts::refill_if_low(self);
        let crossfade = self.state.borrow().settings.bool("crossfade_on_manual_track_change");
        let mixed = match manual_mix {
            Some(prepared) => {
                let copy = Attempt {
                    direction: attempt.direction,
                    before: attempt.before.clone(),
                    announcement: attempt.announcement.clone(),
                    ..Attempt::default()
                };
                crate::autodj::start_mix(self, prepared, copy)
            }
            None => false,
        };
        if !(mixed || crossfade && self.start_crossfade(self.crossfade_ms(), &attempt)) {
            let start_ms = self.resume_position(tab);
            self.play_current(tab, start_ms, false, attempt);
        }
    }

    pub fn play_boundary(self: &Rc<Self>, last: bool) {
        self.state.borrow_mut().drop_next_track();
        let result = {
            let mut state = self.state.borrow_mut();
            let tab = state.playing_tab;
            let playlist = state.playing_mut();
            let target = if last { playlist.len().saturating_sub(1) } else { 0 };
            if playlist.is_empty() {
                Err(("Nenhuma playlist carregada.", Notice::Errors))
            } else if playlist.current_index() == Some(target) {
                let text = if last { "Você já está no último item." } else { "Você já está no primeiro item." };
                Err((text, Notice::Navigation))
            } else {
                Ok((tab, target))
            }
        };
        match result {
            Ok((tab, target)) => self.play_item(tab, target),
            Err((text, notice)) => self.announce(tr(text), notice),
        }
    }

    // Passagem entre faixas

    fn crossfade_ms(&self) -> i64 {
        let state = self.state.borrow();
        crossfade::crossfade_ms(state.playing().autodj.crossfade_seconds, state.settings.int("crossfade_seconds"))
    }

    /// Prepara a faixa que a playlist já aponta. `false` se não há o que passar.
    fn start_crossfade(self: &Rc<Self>, duration_ms: i64, attempt: &Attempt) -> bool {
        let mut state = self.state.borrow_mut();
        let player = state.player();
        if duration_ms <= 0 || !player.playing || player.live || player.ended {
            return false;
        }
        let Some(path) = state.playing().current_path().map(str::to_owned) else { return false };
        if self.is_disliked(&path) {
            return false;
        }
        // Um capítulo escolhido começa no ponto dele, sem passagem do começo.
        if crate::yt_resume::chapter_pending(&path) {
            return false;
        }
        // O endereço de um vídeo do YouTube tem de ter sido localizado antes (`prefetch`).
        let preference = state.settings.text("youtube_audio_language").to_owned();
        let Some(media) = media_for_transition(&path, &preference) else { return false };
        // Só áudio passa por passagem: um vídeo em cima do outro não faz sentido.
        if !crossfade::is_audio_track(&path) || !player.path.as_deref().is_some_and(crossfade::is_audio_track) {
            return false;
        }
        if crate::autodj::next_failed(&state) {
            return false;
        }
        state.attempt = Attempt {
            direction: attempt.direction,
            before: attempt.before.clone(),
            announcement: attempt.announcement.clone(),
            failures: 0,
            automatic: attempt.automatic,
        };
        let Some(deck) = &mut state.deck else { return false };
        deck.prepare_crossfade(media, 0, Duration::from_millis(duration_ms as u64));
        // Entrou pela passagem, do começo: a posição da lista do YouTube não vale mais.
        crate::yt_resume::take(&path);
        let opened = deck.pending_is_ready();
        drop(state);
        // A faixa já estava aberta (pré-carregada): nenhum aviso de "abriu" vai chegar.
        if opened {
            self.begin_crossfade();
        }
        true
    }

    pub(crate) fn begin_crossfade(self: &Rc<Self>) {
        // Uma passagem do AutoDJ espera a faixa que sai chegar ao ponto marcado.
        if crate::autodj::hold_mix(self) {
            return;
        }
        self.restore_after_announcer();
        let (tab, text, lasts) = {
            let mut state = self.state.borrow_mut();
            let lasts = state.deck.as_mut().map(|deck| deck.begin_crossfade());
            state.playing_mut().remember_position(0, true);
            state.last_chapter = None;
            state.attempt.automatic = false;
            let requested = state.attempt.announcement.take();
            (state.playing_tab, crate::yt_live_stream::start_announcement(requested, &state.player()), lasts)
        };
        if let Some(text) = text {
            self.announce(text, Notice::TrackChange);
        }
        self.after_track_change(tab);
        self.show_playing_status();
        crate::plugins::media_changed(self);
        self.remember_radio_playback();
        // Só quando a passagem acabar: mexer no volume agora a cortaria. Ela pode ter durado menos
        // que o pedido, se a faixa nova demorou a abrir.
        let wait = match crate::autodj::mix_wait_ms() {
            Some(wait_ms) => Duration::from_millis(wait_ms.max(0) as u64),
            None => lasts.unwrap_or_else(|| Duration::from_millis(self.crossfade_ms().max(0) as u64)),
        };
        self.announce_track(wait);
    }

    /// A faixa seguinte não abriu: volta a playlist para a que ainda toca.
    fn abandon_crossfade(self: &Rc<Self>) {
        let (tab, ended) = {
            let mut state = self.state.borrow_mut();
            // Um endereço do YouTube que o MPV não abriu não serve de novo.
            crossfade::forget_stream(&state);
            // Sem isto o tick pediria a mesma faixa de novo, a cada meio segundo.
            crate::autodj::remember_failed_next(&state);
            state.drop_next_track();
            (state.playing_tab, state.player().ended)
        };
        self.after_track_change(tab);
        // A atual acabou enquanto a outra abria: ninguém mais vai avançar.
        if ended {
            self.on_media_end();
        }
    }

    /// Chamado duas vezes por segundo: começa a passagem perto do fim.
    fn maybe_crossfade(self: &Rc<Self>) {
        // Com uma transição preparada, é o AutoDJ quem decide quando e como passar.
        if crate::autodj::maybe_mix(self) {
            return;
        }
        let duration = self.crossfade_ms();
        if duration <= 0 {
            return;
        }
        let attempt = {
            let mut state = self.state.borrow_mut();
            let mode = state.playing().repeat_mode().to_owned();
            let player = state.player();
            let (Some(position), Some(total)) = (player.position_ms, player.duration_ms) else { return };
            let busy = state.deck.as_ref().is_none_or(|deck| deck.pending_load().is_some());
            let stops_here = mode == REPEAT_ONE
                || mode == REPEAT_STOP
                || !crate::autodj::autoplays(&state)
                || state.sleep_timer == Some(SleepTimer::EndOfTrack);
            let too_early = total - position > crossfade::crossfade_window_ms(duration);
            // Faixa curta demais para caber a passagem inteira.
            let too_short = total < duration * 2;
            if busy || stops_here || too_early || too_short || !player.playing || player.ab_loop.is_some() {
                return;
            }
            let before = state.playing().snapshot();
            if state.playing_mut().advance(Direction::Next, mode == REPEAT_ALL).is_none() {
                return;
            }
            let announcement = Some(describe_position(state.playing()));
            Attempt {
                direction: Some(Direction::Next),
                before: Some(before),
                announcement,
                failures: 0,
                automatic: true,
            }
        };
        if !self.start_crossfade(duration, &attempt)
            && let Some(before) = attempt.before
        {
            self.state.borrow_mut().playing_mut().restore(before);
        }
    }

    // Fim e falha

    fn on_media_end(self: &Rc<Self>) {
        // Uma transmissão ao vivo que para de chegar é reaberta: não é o fim da faixa.
        if crate::yt_live_stream::stopped(self) {
            return;
        }
        // A seguinte ainda está abrindo e entra assim que puder.
        if self.state.borrow().next_track_is_opening() {
            return;
        }
        self.save_resume_position(true);
        let (tab, mode, autoplay, sleeps) = {
            let mut state = self.state.borrow_mut();
            state.playing_mut().remember_position(0, false);
            let mode = state.playing().repeat_mode().to_owned();
            let sleeps = state.sleep_timer == Some(SleepTimer::EndOfTrack);
            if sleeps {
                state.sleep_timer = None;
            }
            (state.playing_tab, mode, crate::autodj::autoplays(&state), sleeps)
        };
        if sleeps {
            let text = tr("Temporizador: fim da faixa. Reprodução encerrada.");
            self.status(&text);
            self.announce(text, Notice::Timer);
            return;
        }
        if mode == REPEAT_ONE {
            let position = describe_position(self.state.borrow().playing());
            let announcement = Some(tr!("Repetindo faixa atual. {position}", position = position));
            self.play_current(tab, 0, false, Attempt { announcement, ..Attempt::default() });
            return;
        }
        if mode == REPEAT_STOP || !autoplay {
            self.announce(tr("Faixa finalizada."), Notice::Playback);
            return;
        }
        let next = {
            let mut state = self.state.borrow_mut();
            let before = state.playing().snapshot();
            let old = state.playing().current_index();
            let playlist = state.playing_mut();
            let moved = playlist.advance(Direction::Next, mode == REPEAT_ALL).is_some();
            let new_lap = !playlist.shuffle() && playlist.current_index() <= old;
            let prefix = if new_lap { tr("Nova volta da playlist. ") } else { String::new() };
            let text = format!("{prefix}{}", describe_position(playlist));
            if moved { Ok((before, text)) } else { Err(playlist.title.clone()) }
        };
        match next {
            Ok((before, text)) => {
                let attempt = Attempt {
                    direction: Some(Direction::Next),
                    before: Some(before),
                    announcement: Some(text),
                    ..Attempt::default()
                };
                let start_ms = self.resume_position(tab);
                self.play_current(tab, start_ms, false, attempt);
            }
            Err(_) if crate::autodj::defer_advance(self) || self.continue_with_related() => {}
            Err(title) => self.announce(tr!("Playlist {title} finalizada.", title = title), Notice::Playback),
        }
    }

    /// A faixa não tocou: pula no sentido em que a pessoa ia, ou volta e avisa.
    fn on_media_failed(self: &Rc<Self>, detail: &str, paused: bool) {
        if crate::yt_live_stream::failed(self) {
            return;
        }
        let detail = &crate::yt_live_stream::explain_failure(detail);
        let (tab, name, skip) = {
            let mut state = self.state.borrow_mut();
            state.drop_next_track();
            // Um endereço guardado que o MPV não abriu não serve de novo.
            crossfade::forget_stream(&state);
            let tab = state.playing_tab;
            let name = label(state.playing());
            let failures = state.attempt.failures;
            let direction = state.attempt.direction;
            let limit = MAX_AUTO_SKIPS.min(state.playing().len().saturating_sub(1));
            let skip = direction.filter(|_| failures < limit).and_then(|direction| {
                let before = state.playing().snapshot();
                let failed = state.playing().current_path()?.to_owned();
                let playlist = state.playing_mut();
                playlist.forget_failed(&failed, direction);
                let wrap = playlist.repeat_mode() == REPEAT_ALL;
                if playlist.advance(direction, wrap).is_some_and(|path| path != failed) {
                    Some((direction, failures + 1))
                } else {
                    playlist.restore(before);
                    None
                }
            });
            state.playing_mut().remember_position(0, false);
            (tab, name, skip)
        };
        if let Some((direction, failures)) = skip {
            self.status(&tr!("Falha ao reproduzir {name}. Pulando para a próxima...", name = name));
            let (announcement, before): (_, Option<Snapshot>) = {
                let mut state = self.state.borrow_mut();
                (Some(describe_position(state.playing())), state.attempt.before.take())
            };
            let attempt = Attempt { direction: Some(direction), before, announcement, failures, ..Attempt::default() };
            self.play_current(tab, 0, paused, attempt);
            return;
        }
        self.after_track_change(tab);
        let text = if detail.is_empty() {
            tr("Não foi possível reproduzir a mídia.")
        } else {
            tr!("Não foi possível reproduzir a mídia: {detail}.", detail = detail.trim_end_matches('.'))
        };
        self.announce(&text, Notice::Errors);
        self.status(&text);
    }

    // Tempo, volume, velocidade e tom

    pub fn seek_by(&self, delta_ms: i64) {
        self.with_seekable(|app, player| {
            // Recalculado daqui: apertos seguidos somam, sem esperar o MPV.
            let target = (player.position_ms.unwrap_or(0) + delta_ms).max(0);
            if let Some(deck) = &app.state.borrow().deck {
                deck.active().seek_by(target - player.position_ms.unwrap_or(0));
            }
            app.note_subtitle_seek();
        });
    }

    pub fn seek_to_edge(&self, end: bool) {
        self.with_seekable(|app, player| {
            let target = if end { player.duration_ms.unwrap_or(1000) - 1000 } else { 0 };
            app.seek_to(target.max(0));
            let text = if end { "Fim do arquivo." } else { "Início do arquivo." };
            app.announce(tr(text), Notice::Playback);
        });
    }

    pub fn seek_to(&self, position_ms: i64) {
        // A passagem pedida ou em curso não vale depois do salto.
        self.settle_transition();
        if let Some(deck) = &self.state.borrow().deck {
            deck.active().seek_to(position_ms);
        }
        self.note_subtitle_seek();
    }

    /// Desfaz a passagem pedida (a playlist volta à faixa que toca) e encerra a que corre.
    fn settle_transition(&self) {
        self.state.borrow_mut().drop_next_track();
        if let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.settle();
        }
    }

    fn with_seekable(&self, action: impl FnOnce(&Self, &keytune_audio::State)) {
        self.settle_transition();
        let player = self.state.borrow().player();
        if player.live {
            self.announce(tr("Não é possível avançar ou voltar em uma transmissão ao vivo."), Notice::Errors);
        } else if player.path.is_some() && !player.loading {
            action(self, &player);
        }
    }

    pub fn change_volume(&self, delta: i64, announce: bool) {
        let mut reached_fifth_attempt = false;
        let monitoring;
        let volume = {
            let mut state = self.state.borrow_mut();
            // Com a monitoração ligada, as setas são do fone.
            monitoring = crate::monitor::is_on(&state);
            if !monitoring {
                reached_fifth_attempt = self.count_max_volume(state.volume, delta);
            }
            let volume = if monitoring { &mut state.monitor_volume } else { &mut state.volume };
            *volume = (*volume + delta).clamp(0, 100);
            let volume = *volume;
            drop(state);
            if monitoring {
                self.refresh_monitor()
            } else {
                self.apply_volume()
            }
            volume
        };
        if monitoring {
            // Com a monitoração, a tecla de volume sempre diz de qual volume se trata.
            self.announce(tr!("Volume da monitoração: {volume}%.", volume = volume), Notice::Playback);
        } else if announce {
            self.announce(format!("{volume}%."), Notice::Answer);
        }
        if reached_fifth_attempt {
            self.announce_max_volume();
        }
    }

    pub fn change_rate(&self, delta: Option<f64>) {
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

    pub fn change_pitch(&self, delta: Option<i64>) {
        let pitch = {
            let mut state = self.state.borrow_mut();
            state.pitch = delta.map_or(0, |delta| (state.pitch + delta).clamp(-12, 12));
            state.pitch
        };
        self.apply_filters();
        self.announce(tr!("Tom: {pitch}.", pitch = pitch_label(pitch)), Notice::SpeedPitch);
    }

    pub fn toggle_shuffle(&self) {
        let (tab, enabled) = {
            let mut state = self.state.borrow_mut();
            let tab = self.order_tab(&state);
            let playlist = &mut state.tabs[tab].playlist;
            playlist.set_shuffle(!playlist.shuffle());
            (tab, playlist.shuffle())
        };
        let status = tr(if enabled { "ativado" } else { "desativado" });
        self.announce(tr!("Modo aleatório {status}.", status = status), Notice::State);
        self.status(&tr!("Aleatório: {status}.", status = status));
        self.refresh_list(tab);
    }

    pub fn cycle_repeat(&self) {
        let mode = {
            let mut state = self.state.borrow_mut();
            let tab = self.order_tab(&state);
            let playlist = &mut state.tabs[tab].playlist;
            let next = match playlist.repeat_mode() {
                REPEAT_OFF => REPEAT_ONE,
                REPEAT_ONE => REPEAT_ALL,
                REPEAT_ALL => REPEAT_STOP,
                _ => REPEAT_OFF,
            };
            playlist.set_repeat_mode(next);
            next
        };
        self.announce(format!("{}.", repeat_label(mode)), Notice::State);
        self.status(&tr!("Repetir: {mode}.", mode = repeat_label(mode)));
    }

    /// A aba que o aleatório e a repetição mudam: a que toca; sem mídia, a que está à vista.
    fn order_tab(&self, state: &State) -> usize {
        if state.has_media() {
            state.playing_tab
        } else {
            usize::try_from(self.ui.notebook.selection()).unwrap_or(0).min(state.tabs.len() - 1)
        }
    }

    // Anúncios

    pub fn announce_time(&self) {
        let player = self.state.borrow().player();
        if player.loading {
            self.announce(tr("A mídia ainda está carregando."), Notice::Errors);
        } else if player.path.is_none() {
            self.announce(tr("Nenhuma mídia carregada."), Notice::Errors);
        } else {
            self.announce(time_text(&player), Notice::Answer);
        }
    }

    pub fn announce_volume(&self) {
        let text = {
            let state = self.state.borrow();
            crate::monitor::volume_text(&state).unwrap_or_else(|| format!("{}%.", state.volume))
        };
        self.announce(text, Notice::Answer);
    }

    pub fn announce_status(&self) {
        let mut parts = Vec::new();
        {
            let state = self.state.borrow();
            let (playlist, player) = (state.playing(), state.player());
            match playlist.current_index() {
                None => parts.push(tr("Nenhuma mídia tocando agora.")),
                Some(index) => {
                    let name = label(playlist);
                    if player.loading {
                        parts.push(tr!("{name}.", name = name));
                        parts.push(tr("A mídia ainda está carregando."));
                    } else {
                        let playing = tr(if player.path.is_some() && !player.paused { "tocando" } else { "pausado" });
                        parts.push(tr!("{name}, {state}.", name = name, state = playing));
                        // O que a rádio diz vem logo depois do nome, antes do tempo.
                        let is_radio =
                            player.path.as_deref().is_some_and(|path| path.contains(keytune_net::radio::MARK));
                        if is_radio && !player.stream_title.is_empty() {
                            parts.push(tr!("Tocando na rádio: {title}.", title = player.stream_title));
                        }
                        parts.push(time_text(&player));
                    }
                    if playlist.len() > 1 {
                        parts.push(tr!("Item {current} de {total}.", current = index + 1, total = playlist.len()));
                    }
                    if let Some((start, end)) = player.ab_loop {
                        parts.push(tr!("Repetindo de {start} a {end}.", start = clock(start), end = clock(end)));
                    } else if let Some(start) =
                        state.ab_start.as_ref().filter(|start| player.path.as_ref() == Some(&start.path))
                    {
                        parts.push(tr!("Início da repetição em {position}.", position = clock(start.position_ms)));
                    }
                }
            }
            let volume = || tr!("Volume {volume}%.", volume = state.volume);
            parts.push(crate::monitor::volume_text(&state).unwrap_or_else(volume));
            if (state.rate - 1.0).abs() > f64::EPSILON {
                parts.push(tr!("Velocidade {rate}.", rate = format!("{}x", state.rate)));
            }
            if state.pitch != 0 {
                parts.push(tr!("Tom: {pitch}.", pitch = pitch_label(state.pitch)));
            }
            if playlist.shuffle() {
                parts.push(tr("Aleatório ligado."));
            }
            if playlist.repeat_mode() != REPEAT_OFF {
                parts.push(format!("{}.", repeat_label(playlist.repeat_mode())));
            }
        }
        let visible = self.visible_tab();
        let state = self.state.borrow();
        if visible != state.playing_tab {
            parts.push(tr!("Aba atual: {title}.", title = state.tabs[visible].playlist.title));
        }
        if let Some(timer) = state.sleep_timer {
            parts.push(crate::commands::sleep_timer_text(timer));
        }
        drop(state);
        self.announce(parts.join(" "), Notice::Answer);
    }

    pub fn show_playing_status(&self) {
        let (name, player) = {
            let state = self.state.borrow();
            (label(state.playing()), state.player())
        };
        let text = if player.paused {
            tr!("Pausado: {name}", name = name)
        } else {
            crate::yt_live_stream::playing_status(&player, &name)
        };
        self.status(&text);
    }

    /// Duas vezes por segundo: a barra de tempo e o que depende da posição.
    pub fn tick(self: &Rc<Self>) {
        self.refresh_time();
        self.track_playback();
        self.check_pending_crossfade();
        self.prefetch_next_stream();
        self.check_preload();
        self.maybe_crossfade();
        self.prepare_related();
        crate::yt_playing_chapters::watch(self);
        self.announce_chapter();
    }

    pub fn refresh_time(&self) {
        let player = self.state.borrow().player();
        show_time(&self.ui.time_label, &self.ui.gauge, &player);
    }

    fn announce_chapter(&self) {
        let name = {
            let mut state = self.state.borrow_mut();
            let player = state.player();
            let Some(position) = player.position_ms else { return };
            // Os do arquivo e, sem eles, os que o YouTube trouxe para o vídeo.
            let chapters = crate::yt_playing_chapters::chapters_for(&player);
            let index = chapters.iter().rposition(|(start, _)| *start <= position);
            let first_look = state.last_chapter.is_none();
            if index.is_none() || state.last_chapter == index {
                return;
            }
            state.last_chapter = index;
            // Ao abrir a mídia o capítulo em curso não é novidade.
            if first_look { None } else { index.map(|index| crate::chapters::announcement(&chapters, index)) }
        };
        if let Some(name) = name {
            self.announce(name, Notice::Chapters);
        }
    }
}

pub fn chapter_name(chapters: &[(i64, String)], index: usize) -> String {
    match chapters.get(index) {
        Some((_, name)) if !name.trim().is_empty() => name.clone(),
        _ => tr!("Capítulo {number}", number = index + 1),
    }
}

fn pitch_label(semitones: i64) -> String {
    if semitones == 0 {
        tr("tom original")
    } else {
        tr("{semitones:+d} semitons").replace("{semitones:+d}", &format!("{semitones:+}"))
    }
}

pub fn time_text(player: &keytune_audio::State) -> String {
    let position = player.position_ms.unwrap_or(0);
    if player.live {
        return crate::yt_live_stream::watching(player).unwrap_or_else(|| tr("Transmissão ao vivo."));
    }
    match player.duration_ms {
        None => format!("{}.", clock(position)),
        Some(total) => {
            let percent = (position as f64 / total as f64 * 100.0).round().clamp(0.0, 100.0);
            tr!(
                "{current} de {total}. {percent}%.",
                current = clock(position),
                total = clock(total),
                percent = percent as i64
            )
        }
    }
}
