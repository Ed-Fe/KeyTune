//! Um player: uma instância do MPV e a thread que cuida dela.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use serde_json::Value;

use crate::ffi::{END_FILE_ERROR, Handle, LoadError, Mpv, MpvEvent, Waker};
use crate::silence::{SKIP_SPEED, SilenceTracker};

const SILENCE_PROPERTY: &str = "af-metadata/keytune_silence";

/// O que o player observa no MPV.
const OBSERVED: [&str; 15] = [
    "time-pos",
    "duration",
    "pause",
    "core-idle",
    "eof-reached",
    "audio-device-list",
    "track-list",
    "chapter-list",
    "media-title",
    "icy-title",
    "sub-text",
    "aid",
    "sid",
    "seekable",
    SILENCE_PROPERTY,
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Media {
    /// Quem é a mídia para o resto do programa.
    pub path: String,
    /// O endereço que o MPV abre, quando não é o próprio `path`.
    pub address: Option<String>,
    pub headers: Vec<(String, String)>,
    /// Transmissão ao vivo: entra sempre no ponto atual.
    pub live: bool,
    /// `None` segue a escolha do player.
    pub video: Option<bool>,
    pub audio_track: Option<i64>,
}

impl Media {
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into(), ..Self::default() }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerOptions {
    pub video: bool,
    pub output_device: String,
    /// A janela onde o vídeo aparece.
    pub window: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutputDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: i64,
    /// "audio", "video" ou "sub".
    pub kind: String,
    pub title: String,
    pub language: String,
    pub selected: bool,
    /// Capa de álbum, que o MPV mostra como vídeo.
    pub album_art: bool,
    /// O MPV a marcou como imagem: uma legenda assim não tem texto (`track-list/N/image`).
    pub image: bool,
    /// A legenda veio de um arquivo ao lado, e não de dentro da mídia.
    pub external: bool,
    /// O formato da faixa no MPV: "subrip", "hdmv_pgs_subtitle"... (`track-list/N/codec`).
    pub codec: String,
}

/// Os formatos de legenda desenhada: não há texto neles (`_IMAGE_SUBTITLE_CODECS` do Python).
const IMAGE_SUBTITLE_CODECS: [&str; 9] = [
    "hdmv_pgs_subtitle",
    "pgssub",
    "dvd_subtitle",
    "dvdsub",
    "vobsub",
    "dvb_subtitle",
    "dvbsub",
    "xsub",
    "dvb_teletext",
];

impl Track {
    /// Uma legenda que é imagem (PGS, VobSub e afins), sem texto para ler.
    pub fn is_image_subtitle(&self) -> bool {
        self.image || IMAGE_SUBTITLE_CODECS.contains(&self.codec.trim().to_lowercase().as_str())
    }
}

/// O retrato do player, para ler sem esperar por ele.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// Qual carga está valendo: sobe a cada mídia pedida ou parada.
    pub load: u64,
    pub path: Option<String>,
    /// O MPV ainda está abrindo a mídia: posição e duração são desconhecidas.
    pub loading: bool,
    pub paused: bool,
    pub playing: bool,
    pub ended: bool,
    pub live: bool,
    pub seekable: bool,
    pub position_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub rate: f64,
    pub title: String,
    /// O nome da música que uma rádio informa.
    pub stream_title: String,
    pub tracks: Vec<Track>,
    /// Início e nome de cada capítulo.
    pub chapters: Vec<(i64, String)>,
    pub devices: Vec<OutputDevice>,
    pub has_replaygain: bool,
    /// Início e fim do trecho em repetição.
    pub ab_loop: Option<(i64, i64)>,
    /// O texto da legenda que está na tela agora; vazio entre uma fala e outra.
    pub subtitle: String,
    /// A mídia inteira, do começo ao fim, já está no cache do MPV (só as de rede usam o cache).
    /// É a resposta do último [`Player::probe_cache`] desta mídia.
    pub fully_cached: bool,
}

/// O que o player avisa. Cada aviso traz o número da carga a que pertence.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Loaded {
        load: u64,
    },
    Ended {
        load: u64,
    },
    Failed {
        load: u64,
        detail: String,
    },
    Subtitle {
        load: u64,
        text: String,
    },
    /// Mudou algo que a tela mostra. Os números estão em [`Player::state`].
    Changed,
    DevicesChanged,
}

enum Request {
    Load { load: u64, media: Media, start_ms: i64, paused: bool },
    Stop { load: u64 },
    Pause(bool),
    SeekTo(i64),
    SeekBy(i64),
    Volume(f64),
    Rate(f64),
    Filters { chain: String, chain_with_replaygain: String, replaygain: String },
    OutputDevice(String),
    RecoverOutput,
    Window(i64),
    VideoTrack(bool),
    AudioTrack(i64),
    SubtitleTrack(Option<i64>),
    AddSubtitle { path: String, select: bool },
    AbLoop(Option<(i64, i64)>),
    HoldSilence(bool),
    SuspendSilence(bool),
    ProbeCache,
    FilterCommand { label: String, command: String, argument: String, target: String },
    Quit,
}

type Shared = Arc<Mutex<State>>;

fn lock(state: &Shared) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Fecha o MPV ao ser descartado.
pub struct Player {
    requests: Sender<Request>,
    waker: Arc<Mutex<Option<Waker>>>,
    state: Shared,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    /// Cria o player numa thread própria. `on_event` é chamado nessa thread.
    ///
    /// Volta na hora. `on_ready` diz se o MPV abriu; os pedidos feitos antes
    /// esperam na fila.
    pub fn spawn(
        open: impl FnOnce() -> Result<Mpv, LoadError> + Send + 'static,
        options: PlayerOptions,
        on_ready: impl FnOnce(Result<(), LoadError>) + Send + 'static,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Self {
        let (requests, inbox) = channel();
        let waker = Arc::new(Mutex::new(None));
        let state: Shared = Arc::new(Mutex::new(State { rate: 1.0, ..State::default() }));
        let (thread_waker, thread_state) = (waker.clone(), state.clone());
        let thread = thread::Builder::new().name("keytune-mpv".into()).spawn(move || {
            match open().and_then(|mpv| create(&mpv, &options)) {
                Ok(handle) => {
                    *thread_waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle.waker());
                    on_ready(Ok(()));
                    Worker::new(handle, thread_state, Box::new(on_event)).run(&inbox, &thread_waker);
                }
                Err(error) => on_ready(Err(error)),
            }
        });
        Self { requests, waker, state, thread: thread.ok() }
    }

    fn send(&self, request: Request) {
        // Sem a thread (MPV ausente) o pedido não tem quem o atenda.
        if self.requests.send(request).is_ok()
            && let Some(waker) = &*self.waker.lock().unwrap_or_else(PoisonError::into_inner)
        {
            waker.wake();
        }
    }

    /// Abre uma mídia no lugar da atual. Devolve o número da carga, que os
    /// eventos dela repetem.
    pub fn load(&self, media: Media, start_ms: i64, paused: bool) -> u64 {
        let load = {
            let mut state = lock(&self.state);
            let load = state.load + 1;
            *state = State {
                load,
                path: Some(media.path.clone()),
                loading: true,
                paused,
                live: media.live,
                rate: state.rate,
                devices: std::mem::take(&mut state.devices),
                ..State::default()
            };
            load
        };
        self.send(Request::Load { load, media, start_ms, paused });
        load
    }

    pub fn stop(&self) {
        let load = {
            let mut state = lock(&self.state);
            let load = state.load + 1;
            let devices = std::mem::take(&mut state.devices);
            *state = State { load, rate: state.rate, devices, ..State::default() };
            load
        };
        self.send(Request::Stop { load });
    }

    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    pub fn set_paused(&self, paused: bool) {
        self.send(Request::Pause(paused));
    }

    pub fn seek_to(&self, position_ms: i64) {
        self.send(Request::SeekTo(position_ms));
    }

    pub fn seek_by(&self, delta_ms: i64) {
        self.send(Request::SeekBy(delta_ms));
    }

    /// De 0 a 100.
    pub fn set_volume(&self, volume: f64) {
        self.send(Request::Volume(volume));
    }

    pub fn set_rate(&self, rate: f64) {
        self.send(Request::Rate(rate));
    }

    /// Troca os filtros. `chain_with_replaygain` vale nos arquivos que têm
    /// ReplayGain gravado, e `replaygain` é o modo do MPV ("no", "track", "album").
    pub fn set_filters(&self, chain: String, chain_with_replaygain: String, replaygain: &str) {
        self.send(Request::Filters { chain, chain_with_replaygain, replaygain: replaygain.to_owned() });
    }

    pub fn set_output_device(&self, id: &str) {
        self.send(Request::OutputDevice(id.to_owned()));
    }

    /// Volta a abrir a saída de som, se o MPV tinha ficado sem nenhuma.
    pub fn recover_output(&self) {
        self.send(Request::RecoverOutput);
    }

    pub fn set_window(&self, window: i64) {
        self.send(Request::Window(window));
    }

    pub fn set_video(&self, enabled: bool) {
        self.send(Request::VideoTrack(enabled));
    }

    pub fn set_audio_track(&self, id: i64) {
        self.send(Request::AudioTrack(id));
    }

    pub fn set_subtitle_track(&self, id: Option<i64>) {
        self.send(Request::SubtitleTrack(id));
    }

    pub fn add_subtitle(&self, path: &str, select: bool) {
        self.send(Request::AddSubtitle { path: path.to_owned(), select });
    }

    pub fn set_ab_loop(&self, points: Option<(i64, i64)>) {
        self.send(Request::AbLoop(points));
    }

    /// Segura o pular silêncio enquanto a passagem para a próxima se aproxima.
    pub fn hold_silence_skip(&self, held: bool) {
        self.send(Request::HoldSilence(held));
    }

    /// Suspende o pular silêncio durante a passagem, que manda na velocidade. Ao
    /// contrário do `hold_silence_skip`, a mídia que abre depois não o solta.
    pub fn suspend_silence_skip(&self, suspended: bool) {
        self.send(Request::SuspendSilence(suspended));
    }

    /// Pergunta ao MPV se a mídia toda já está no cache do demuxer. A resposta chega em
    /// [`State::fully_cached`], sem aviso: quem precisa dela pergunta de tempos em tempos.
    pub fn probe_cache(&self) {
        self.send(Request::ProbeCache);
    }

    /// Manda um comando a um filtro com nome da cadeia (`af-command`), como mover o
    /// ganho de um equalizador no meio da faixa. Sem o filtro na cadeia o MPV recusa e
    /// nada muda.
    pub fn command_audio_filter(&self, label: &str, command: &str, argument: &str, target: &str) {
        self.send(Request::FilterCommand {
            label: label.to_owned(),
            command: command.to_owned(),
            argument: argument.to_owned(),
            target: target.to_owned(),
        });
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Request::Quit);
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != thread::current().id()
        {
            let _ = thread.join();
        }
    }
}

fn create(mpv: &Mpv, options: &PlayerOptions) -> Result<Handle, LoadError> {
    let mut settings = vec![
        ("config", "no"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("osc", "no"),
        ("ytdl", "no"),
        // Para no último instante em vez de fechar o arquivo: o fim da faixa
        // chega por `eof-reached`.
        ("keep-open", "yes"),
        // A saída de som sumiu (fone desconectado): continua andando em
        // silêncio até outra aparecer.
        ("audio-fallback-to-null", "yes"),
        ("network-timeout", "60"),
        ("stream-lavf-o", "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5"),
        // As legendas ao lado do arquivo são escolhidas pelo KeyTune.
        ("sub-auto", "no"),
        ("sub-codepage", "auto"),
        ("idle", "yes"),
    ];
    let window = options.window.map(|window| window.to_string());
    if let Some(window) = &window {
        settings.push(("wid", window));
    }
    if !options.video {
        settings.push(("vid", "no"));
    }
    let handle = mpv.create(&settings)?;
    let _ = set_output(&handle, &options.output_device);
    for property in OBSERVED {
        handle.observe(property);
    }
    Ok(handle)
}

fn set_output(handle: &Handle, id: &str) -> Result<(), String> {
    let default = if cfg!(windows) { "wasapi" } else { "auto" };
    handle.set("audio-device", if id.is_empty() { default } else { id })
}

fn seconds(ms: i64) -> String {
    format!("{:.3}", ms as f64 / 1000.0)
}

fn milliseconds(seconds: Option<&str>) -> Option<i64> {
    seconds.and_then(|text| text.parse::<f64>().ok()).map(|seconds| (seconds * 1000.0).round() as i64)
}

struct Worker {
    mpv: Handle,
    state: Shared,
    emit: Box<dyn Fn(Event)>,
    load: u64,
    /// O arquivo pedido por último e o que o MPV abriu por último. Um aviso
    /// atrasado do anterior não vale para o novo.
    requested_entry: Option<i64>,
    started_entry: Option<i64>,
    /// `eof-reached` ainda é o da mídia anterior até passar por falso.
    ignore_eof: bool,
    messages: Vec<String>,
    rate: f64,
    applied_rate: f64,
    silence: SilenceTracker,
    chains: (String, String),
    applied_chain: String,
}

impl Worker {
    fn new(mpv: Handle, state: Shared, emit: Box<dyn Fn(Event)>) -> Self {
        Self {
            mpv,
            state,
            emit,
            load: 0,
            requested_entry: None,
            started_entry: None,
            ignore_eof: false,
            messages: Vec::new(),
            rate: 1.0,
            applied_rate: 1.0,
            silence: SilenceTracker::default(),
            chains: Default::default(),
            applied_chain: String::new(),
        }
    }

    fn run(mut self, inbox: &Receiver<Request>, waker: &Mutex<Option<Waker>>) {
        loop {
            loop {
                match inbox.try_recv() {
                    Ok(Request::Quit) | Err(TryRecvError::Disconnected) => {
                        // Ninguém mais pode acordar o MPV depois que ele for encerrado.
                        waker.lock().unwrap_or_else(PoisonError::into_inner).take();
                        return;
                    }
                    Ok(request) => self.handle(request),
                    Err(TryRecvError::Empty) => break,
                }
            }
            // O limite é só uma garantia: um pedido novo acorda a espera.
            match self.mpv.wait(1.0) {
                MpvEvent::Shutdown => {
                    waker.lock().unwrap_or_else(PoisonError::into_inner).take();
                    return;
                }
                event => self.event(event),
            }
        }
    }

    /// Mexe no retrato, se ele ainda for da carga desta thread.
    fn update(&self, change: impl FnOnce(&mut State)) -> bool {
        let mut state = lock(&self.state);
        if state.load != self.load {
            return false;
        }
        change(&mut state);
        true
    }

    fn handle(&mut self, request: Request) {
        let result = match request {
            Request::Load { load, media, start_ms, paused } => {
                self.start(load, &media, start_ms, paused);
                Ok(())
            }
            Request::Stop { load } => {
                self.begin(load);
                self.mpv.command(&["stop"])
            }
            Request::Pause(paused) => self.mpv.set("pause", if paused { "yes" } else { "no" }),
            Request::SeekTo(position) => self.mpv.command(&["seek", &seconds(position.max(0)), "absolute"]),
            Request::SeekBy(delta) => self.mpv.command(&["seek", &seconds(delta), "relative"]),
            Request::Volume(volume) => self.mpv.set("volume", &format!("{:.2}", volume.clamp(0.0, 100.0))),
            Request::Rate(rate) => {
                self.rate = rate.clamp(0.25, 4.0);
                self.update(|state| state.rate = rate);
                self.apply_rate();
                Ok(())
            }
            Request::Filters { chain, chain_with_replaygain, replaygain } => {
                self.chains = (chain, chain_with_replaygain);
                let result = self.mpv.set("replaygain", &replaygain);
                self.apply_filters();
                result
            }
            Request::OutputDevice(id) => set_output(&self.mpv, &id),
            Request::RecoverOutput if self.mpv.get("current-ao").as_deref() == Some("null") => {
                self.mpv.command(&["ao-reload"])
            }
            Request::RecoverOutput => Ok(()),
            Request::Window(window) => self.mpv.set("wid", &window.to_string()),
            Request::VideoTrack(enabled) => self.mpv.set("vid", if enabled { "auto" } else { "no" }),
            Request::AudioTrack(id) => self.mpv.set("aid", &id.to_string()),
            Request::SubtitleTrack(id) => self.mpv.set("sid", &id.map_or("no".to_owned(), |id| id.to_string())),
            Request::AddSubtitle { path, select } => {
                self.mpv.command(&["sub-add", &path, if select { "select" } else { "auto" }])
            }
            Request::AbLoop(points) => self.ab_loop(points),
            Request::HoldSilence(held) => {
                self.silence.hold(held);
                self.apply_rate();
                Ok(())
            }
            Request::SuspendSilence(suspended) => {
                self.silence.suspend(suspended);
                self.apply_rate();
                Ok(())
            }
            Request::ProbeCache => {
                let cached = parse_fully_cached(self.mpv.get("demuxer-cache-state").as_deref());
                self.update(|state| state.fully_cached = cached);
                Ok(())
            }
            // Quem pede não sabe se a entrada já está na cadeia: a recusa não é erro da mídia.
            Request::FilterCommand { label, command, argument, target } => {
                let _ = self.mpv.command(&["af-command", &label, &command, &argument, &target]);
                Ok(())
            }
            Request::Quit => Ok(()),
        };
        // Um pedido recusado (ir para um ponto de uma rádio, por exemplo) não
        // muda nada; o motivo entra no detalhe se a mídia falhar.
        if let Err(error) = result {
            self.remember(error);
        }
    }

    fn begin(&mut self, load: u64) {
        self.ignore_eof = self.mpv.get("eof-reached").as_deref() == Some("yes");
        self.load = load;
        self.requested_entry = None;
        self.messages.clear();
        self.silence.discontinuity();
        self.apply_rate();
        let _ = self.ab_loop(None);
    }

    fn start(&mut self, load: u64, media: &Media, start_ms: i64, paused: bool) {
        self.begin(load);
        let _ = self.mpv.set("pause", if paused { "yes" } else { "no" });
        self.set_headers(&media.headers);
        let aid = media.audio_track.map_or("auto".to_owned(), |id| id.to_string());
        let _ = self.mpv.set("aid", &aid);
        if let Some(video) = media.video {
            let _ = self.mpv.set("vid", if video { "auto" } else { "no" });
        }
        // Vai junto com a carga: pedir o ponto depois disputaria com a abertura.
        let start = if start_ms > 0 && !media.live { seconds(start_ms) } else { "none".into() };
        let _ = self.mpv.set("start", &start);
        match self.mpv.command(&["loadfile", media.address.as_deref().unwrap_or(&media.path), "replace"]) {
            Ok(()) => self.requested_entry = self.mpv.get("playlist/0/id").and_then(|id| id.parse().ok()),
            Err(detail) => self.fail(detail),
        }
    }

    /// Um cabeçalho por vez: assim uma vírgula no valor não o parte em dois.
    fn set_headers(&self, headers: &[(String, String)]) {
        let _ = self.mpv.command(&["change-list", "http-header-fields", "clr", ""]);
        for (name, value) in headers {
            if !name.trim().is_empty() && !value.trim().is_empty() && !value.contains(['\r', '\n']) {
                let field = format!("{}: {}", name.trim(), value.trim());
                let _ = self.mpv.command(&["change-list", "http-header-fields", "append", &field]);
            }
        }
    }

    fn ab_loop(&self, points: Option<(i64, i64)>) -> Result<(), String> {
        let points = points.filter(|(start, end)| end > start);
        let value = |point: Option<i64>| point.map_or("no".to_owned(), seconds);
        self.update(|state| state.ab_loop = points);
        self.mpv.set("ab-loop-a", &value(points.map(|p| p.0)))?;
        self.mpv.set("ab-loop-b", &value(points.map(|p| p.1)))
    }

    fn apply_rate(&mut self) {
        let may_skip = {
            let state = lock(&self.state);
            // Vídeo ficaria acelerado na imagem, e ao vivo não há o que adiantar.
            let has_video =
                state.tracks.iter().any(|track| track.kind == "video" && track.selected && !track.album_art);
            !state.live && state.duration_ms.is_some() && !has_video
        };
        let rate = if self.silence.active && may_skip { self.rate.max(SKIP_SPEED) } else { self.rate };
        if (rate - self.applied_rate).abs() > f64::EPSILON && self.mpv.set("speed", &rate.to_string()).is_ok() {
            self.applied_rate = rate;
        }
    }

    fn apply_filters(&mut self) {
        let has_replaygain = lock(&self.state).has_replaygain;
        let chain = if has_replaygain { &self.chains.1 } else { &self.chains.0 };
        if *chain != self.applied_chain {
            match self.mpv.set("af", chain) {
                Ok(()) => self.applied_chain.clone_from(chain),
                Err(error) => self.remember(error),
            }
        }
    }

    fn remember(&mut self, message: String) {
        // Endereços de vídeo trazem senhas temporárias depois do "?".
        let message = message.split('?').next().unwrap_or_default().to_owned();
        if self.messages.len() >= 5 {
            self.messages.remove(0);
        }
        self.messages.push(message);
    }

    fn fail(&mut self, detail: String) {
        self.messages.push(detail);
        let detail = std::mem::take(&mut self.messages).join(" | ");
        if self.update(|state| {
            state.loading = false;
            state.playing = false;
        }) {
            (self.emit)(Event::Failed { load: self.load, detail });
        }
    }

    fn event(&mut self, event: MpvEvent) {
        match event {
            MpvEvent::Log(message) => self.remember(message),
            MpvEvent::StartFile(entry) => {
                self.started_entry = Some(entry);
                self.silence.hold(false);
                self.silence.discontinuity();
                self.apply_rate();
            }
            MpvEvent::Seek => {
                self.silence.discontinuity();
                self.apply_rate();
            }
            MpvEvent::EndFile { reason: END_FILE_ERROR, error, entry_id } => {
                if self.requested_entry.is_none_or(|requested| requested == entry_id) {
                    self.fail(error);
                }
            }
            MpvEvent::FileLoaded if self.is_current() => {
                let duration = milliseconds(self.mpv.get("duration").as_deref()).filter(|ms| *ms > 0);
                // Juntos: quem vê a mídia aberta já vê quanto ela dura.
                if self.update(|state| {
                    state.loading = false;
                    state.duration_ms = duration;
                }) {
                    // Os números que chegaram durante a abertura podiam ser da
                    // mídia anterior e foram ignorados.
                    for name in ["time-pos", "duration", "track-list", "chapter-list", "media-title", "seekable"] {
                        let value = self.mpv.get(name);
                        self.property(name, value.as_deref());
                    }
                    (self.emit)(Event::Loaded { load: self.load });
                }
            }
            MpvEvent::Property(name, value) if name == SILENCE_PROPERTY => {
                self.silence.feed(value);
                self.apply_rate();
            }
            MpvEvent::Property(name, value) => self.property(&name, value.as_deref()),
            _ => {}
        }
    }

    fn is_current(&self) -> bool {
        self.requested_entry.is_none() || self.requested_entry == self.started_entry
    }

    fn property(&mut self, name: &str, value: Option<&str>) {
        let flag = value == Some("yes");
        let milliseconds = milliseconds(value);
        match name {
            // Sem aviso: a tela lê a posição quando precisa.
            "time-pos" => {
                self.update(|state| {
                    if !state.loading {
                        state.position_ms = milliseconds.map(|ms| ms.max(0));
                    }
                });
                return;
            }
            "duration" => {
                self.update(|state| {
                    if !state.loading {
                        state.duration_ms = milliseconds.filter(|ms| *ms > 0);
                    }
                });
            }
            "eof-reached" => {
                self.eof(flag);
                return;
            }
            "pause" => {
                self.update(|state| state.paused = flag);
            }
            "core-idle" => {
                self.update(|state| state.playing = !flag);
            }
            "seekable" => {
                self.update(|state| state.seekable = flag);
            }
            "media-title" => {
                self.update(|state| state.title = value.unwrap_or_default().to_owned());
            }
            "icy-title" => {
                self.update(|state| state.stream_title = value.unwrap_or_default().to_owned());
            }
            "track-list" => {
                let (tracks, replaygain) = parse_tracks(value);
                self.update(|state| {
                    if !state.loading {
                        state.tracks = tracks;
                        state.has_replaygain = replaygain;
                    }
                });
                self.apply_filters();
            }
            "chapter-list" => {
                let chapters = crate::chapters::parse(value);
                self.update(|state| {
                    if !state.loading {
                        state.chapters = chapters;
                    }
                });
            }
            "audio-device-list" => {
                let devices = parse_devices(value);
                let mut state = lock(&self.state);
                if state.devices != devices {
                    state.devices = devices;
                    drop(state);
                    (self.emit)(Event::DevicesChanged);
                }
                return;
            }
            "sub-text" => {
                if self.is_current() {
                    let text = value.unwrap_or_default().to_owned();
                    self.update(|state| state.subtitle.clone_from(&text));
                    (self.emit)(Event::Subtitle { load: self.load, text });
                }
                return;
            }
            _ => return,
        }
        (self.emit)(Event::Changed);
    }

    fn eof(&mut self, reached: bool) {
        if !reached {
            self.ignore_eof = false;
            self.update(|state| state.ended = false);
            return;
        }
        if self.ignore_eof || !self.is_current() {
            return;
        }
        let mut first = false;
        self.update(|state| first = !std::mem::replace(&mut state.ended, true));
        if first {
            (self.emit)(Event::Ended { load: self.load });
        }
    }
}

/// O `demuxer-cache-state` do MPV diz que o cache tem o começo e o fim da mídia
/// (`is_fully_cached` do Python). Sem o estado, ou com um texto que não é o dele, não.
fn parse_fully_cached(value: Option<&str>) -> bool {
    let Some(Value::Object(state)) = value.and_then(|text| serde_json::from_str(text).ok()) else { return false };
    let flag = |key: &str| match state.get(key) {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0),
        _ => false,
    };
    flag("eof-cached") && flag("bof-cached")
}

fn parse_list(value: Option<&str>) -> Vec<HashMap<String, Value>> {
    value.and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default()
}

fn text_field(item: &HashMap<String, Value>, key: &str) -> String {
    item.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn parse_tracks(value: Option<&str>) -> (Vec<Track>, bool) {
    let items = parse_list(value);
    let flag = |item: &HashMap<String, Value>, key: &str| item.get(key).and_then(Value::as_bool).unwrap_or_default();
    let audio: Vec<_> = items.iter().filter(|item| text_field(item, "type") == "audio").collect();
    let chosen = audio.iter().find(|item| flag(item, "selected")).or(audio.first());
    let replaygain = chosen.is_some_and(|item| item.get("replaygain-track-gain").is_some_and(|gain| !gain.is_null()));
    let tracks = items
        .iter()
        .map(|item| Track {
            id: item.get("id").and_then(Value::as_i64).unwrap_or_default(),
            kind: text_field(item, "type"),
            title: text_field(item, "title"),
            language: text_field(item, "lang"),
            selected: flag(item, "selected"),
            album_art: flag(item, "albumart"),
            image: flag(item, "image"),
            external: flag(item, "external"),
            codec: text_field(item, "codec"),
        })
        .collect();
    (tracks, replaygain)
}

fn parse_devices(value: Option<&str>) -> Vec<OutputDevice> {
    parse_list(value)
        .iter()
        .map(|item| {
            let (id, description) = (text_field(item, "name"), text_field(item, "description"));
            OutputDevice { name: if description.is_empty() { id.clone() } else { description }, id }
        })
        // "auto" e "wasapi" são o padrão do sistema, que tem a opção dele.
        .filter(|device| device.id.contains('/') || device.id.contains('\\'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O `track-list` do MPV de um filme com áudio, uma legenda de texto, uma de imagem e uma externa.
    const TRACK_LIST: &str = r#"[
        {"id":1,"type":"video","codec":"h264","selected":true,"albumart":false,"image":false},
        {"id":1,"type":"audio","codec":"aac","lang":"por","title":"Dublado","selected":true,"replaygain-track-gain":-3.5},
        {"id":2,"type":"audio","codec":"ac3","lang":"eng","selected":false},
        {"id":1,"type":"sub","codec":"subrip","lang":"por","selected":false,"external":false},
        {"id":2,"type":"sub","codec":"hdmv_pgs_subtitle","lang":"eng","selected":true,"external":false},
        {"id":3,"type":"sub","codec":"SubRip","title":"Legendas.pt","selected":false,"external":true},
        {"id":4,"type":"sub","codec":"ass","image":true,"selected":false}
    ]"#;

    #[test]
    fn a_media_is_fully_cached_only_with_both_ends_in_the_cache() {
        let state = |bof: &str, eof: &str| {
            format!(r#"{{"cache-end":212.5,"bof-cached":{bof},"eof-cached":{eof},"idle":true}}"#)
        };
        assert!(parse_fully_cached(Some(&state("true", "true"))));
        assert!(!parse_fully_cached(Some(&state("true", "false"))), "falta o fim");
        assert!(!parse_fully_cached(Some(&state("false", "true"))), "falta o começo");
        // Sem as chaves, sem estado ou com um texto que não é um objeto: não está.
        assert!(!parse_fully_cached(Some(r#"{"cache-end":3.0}"#)));
        assert!(!parse_fully_cached(Some("[]")));
        assert!(!parse_fully_cached(Some("")));
        assert!(!parse_fully_cached(Some("yes")));
        assert!(!parse_fully_cached(None));
        // Como o `bool()` do Python, um número diferente de zero também vale.
        assert!(parse_fully_cached(Some(r#"{"bof-cached":1,"eof-cached":1}"#)));
        assert!(!parse_fully_cached(Some(r#"{"bof-cached":0,"eof-cached":1}"#)));
    }

    #[test]
    fn the_codec_and_the_origin_of_each_track_are_kept() {
        let (tracks, replaygain) = parse_tracks(Some(TRACK_LIST));
        assert!(replaygain);
        let subs: Vec<_> = tracks.iter().filter(|track| track.kind == "sub").collect();
        assert_eq!(subs.len(), 4);
        assert_eq!(subs[1].codec, "hdmv_pgs_subtitle");
        assert!(subs[1].selected && !subs[1].external);
        assert!(subs[2].external);
        assert_eq!(subs[2].title, "Legendas.pt");
    }

    #[test]
    fn only_picture_subtitles_are_images() {
        let (tracks, _) = parse_tracks(Some(TRACK_LIST));
        let images: Vec<i64> = tracks
            .iter()
            .filter(|track| track.kind == "sub" && track.is_image_subtitle())
            .map(|track| track.id)
            .collect();
        // O PGS pelo formato e o quarto pela marca `image` do MPV; o SubRip, em qualquer caixa, é texto.
        assert_eq!(images, [2, 4]);
    }

    #[test]
    fn every_picture_codec_of_the_python_list_counts() {
        for codec in [
            "hdmv_pgs_subtitle",
            "pgssub",
            "dvd_subtitle",
            "dvdsub",
            "vobsub",
            "dvb_subtitle",
            "dvbsub",
            "xsub",
            "dvb_teletext",
            " PGSSUB ",
        ] {
            let track = Track {
                id: 1,
                kind: "sub".to_owned(),
                title: String::new(),
                language: String::new(),
                selected: true,
                album_art: false,
                image: false,
                external: false,
                codec: codec.to_owned(),
            };
            assert!(track.is_image_subtitle(), "{codec}");
        }
        assert!(parse_tracks(Some("[]")).0.is_empty());
        assert!(parse_tracks(None).0.is_empty());
    }
}
