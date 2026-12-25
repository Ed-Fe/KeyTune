//! Dois players para a passagem entre faixas.
//!
//! O segundo só é criado na primeira passagem: quem não usa crossfade não paga
//! por ele. O volume sobe e desce numa thread própria, então uma tela ocupada
//! não deixa a passagem aos degraus.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::ffi::{LoadError, Mpv};
use crate::player::{Event, Media, Player, PlayerOptions, State};
use crate::preload::{Blocked, Preload};

const FADE_STEP: Duration = Duration::from_millis(15);
/// O esmaecer curto antes de pausar ou parar, para o som não estalar.
const SHORT_FADE: Duration = Duration::from_millis(180);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    First,
    Second,
}

impl Slot {
    fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeckEvent {
    /// O som está pronto, ou o motivo de não estar.
    Ready(Result<(), LoadError>),
    Player(Slot, Event),
}

/// O que aconteceu com o dispositivo de som preferido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceChange {
    Same,
    Lost,
    Restored,
}

type Then = Box<dyn FnOnce(&Player) + Send>;
type AfterFade = Arc<Mutex<Option<Then>>>;
type Notify = Arc<dyn Fn(DeckEvent) + Send + Sync>;

/// A última afinação pedida, repetida no segundo player quando ele nasce.
#[derive(Clone, Default)]
struct Tuning {
    filters: Option<(String, String, String)>,
    rate: Option<f64>,
}

/// Os ganhos, em decibéis, dos filtros com nome que a passagem move numa faixa:
/// (nome da entrada na cadeia, ganho).
pub type FilterGains = [(&'static str, f64); 3];

/// O equalizador da mistura num instante da passagem: o grupo de filtros da cadeia `af`
/// e o ganho de cada filtro, na faixa que entra e na que sai.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixFilters {
    /// O rótulo do grupo na cadeia.
    pub label: &'static str,
    pub incoming: FilterGains,
    pub outgoing: FilterGains,
}

/// Os volumes de um instante da passagem do AutoDJ: de 0 a 1, e o ajuste da faixa
/// que entra em decibéis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixLevels {
    pub incoming: f64,
    pub outgoing: f64,
    pub incoming_gain_db: f64,
    /// O corte de graves e médios de cada faixa; `None` quando o perfil não corta.
    pub filters: Option<MixFilters>,
}

/// O que decide o volume que sai, lido a cada passo das rampas: elas seguem a
/// pessoa (setas de volume) e o locutor sem que a passagem seja cortada.
#[derive(Debug)]
struct Levels {
    /// O volume que a pessoa escolheu, de 0 a 100.
    volume: AtomicU64,
    /// Quanto do volume sai agora: menos de 1 enquanto o locutor fala.
    gain: AtomicU64,
    /// Um trecho silenciado (SponsorBlock): vale por cima do volume e do locutor,
    /// que não o desfazem.
    muted: AtomicBool,
}

impl Levels {
    fn new() -> Self {
        Self {
            volume: AtomicU64::new(100.0_f64.to_bits()),
            gain: AtomicU64::new(1.0_f64.to_bits()),
            muted: AtomicBool::new(false),
        }
    }

    fn volume(&self) -> f64 {
        f64::from_bits(self.volume.load(Ordering::SeqCst))
    }

    fn gain(&self) -> f64 {
        f64::from_bits(self.gain.load(Ordering::SeqCst))
    }

    /// O volume do player que toca.
    fn level(&self) -> f64 {
        if self.muted.load(Ordering::SeqCst) { 0.0 } else { self.volume() * self.gain() }
    }
}

/// Os volumes da passagem comum para um progresso de 0 a 1: potência constante,
/// para o volume somado não afundar no meio. Devolve (entra, sai).
fn crossfade_volumes(level: f64, progress: f64) -> (f64, f64) {
    let angle = progress.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2;
    (level * angle.sin(), level * angle.cos())
}

/// Quanto a passagem comum dura de verdade: o que se pediu, mas nunca mais do que resta da faixa que
/// sai, e ao menos meio segundo. Se ela já acabou ou não toca, a nova entra em meio segundo
/// (`_begin_pending_crossfade` do Python).
fn crossfade_span(wanted: Duration, leaving: &State) -> Duration {
    let floor = Duration::from_millis(500);
    if leaving.ended || !leaving.playing {
        return floor;
    }
    match (leaving.position_ms, leaving.duration_ms) {
        (Some(position), Some(total)) if position >= 0 && total > 0 => {
            wanted.min(Duration::from_millis((total - position).max(0) as u64)).max(floor)
        }
        _ => wanted,
    }
}

/// O progresso da passagem do AutoDJ, de 0 a 1: pela posição da faixa que sai e, sem
/// ela (ou com a faixa já terminada), pelo relógio.
fn mix_progress(mix: &Mix, position_ms: Option<i64>, ended: bool, by_clock: f64) -> f64 {
    let span = (mix.outgoing_end_ms - mix.outgoing_start_ms) as f64;
    match position_ms {
        Some(position) if span > 0.0 && !ended => ((position - mix.outgoing_start_ms) as f64 / span).clamp(0.0, 1.0),
        _ => by_clock,
    }
}

/// A velocidade da faixa que entra, de leve acima ou abaixo da combinada, para
/// alcançar o compasso da que sai. `heard` e `position` são as posições das duas.
fn phase_rate(mix: &Mix, user_rate: f64, heard_ms: i64, position_ms: i64) -> f64 {
    let expected = mix.incoming_start_ms as f64 + (position_ms - mix.outgoing_start_ms).max(0) as f64 * mix.tempo_ratio;
    let error = expected - heard_ms as f64;
    let correction = (error / mix.beat_ms * 0.04).clamp(-PHASE_LIMIT, PHASE_LIMIT);
    let base = (user_rate * mix.tempo_ratio).clamp(0.25, 4.0);
    (base * (1.0 + correction)).clamp(0.25, 4.0)
}

/// Quantos passos tem o movimento dos filtros: o MPV refaz o filtro a cada comando, então
/// eles andam em degraus e não a cada volta da rampa.
const FILTER_STEPS: f64 = 20.0;

/// O degrau, de 0 a 20, em que a passagem está.
fn filter_step(progress: f64) -> u32 {
    ((progress.clamp(0.0, 1.0) * FILTER_STEPS) as u32).min(FILTER_STEPS as u32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Incoming,
    Outgoing,
}

/// Um `af-command` a mandar para uma das faixas.
#[derive(Debug, Clone, PartialEq)]
struct FilterCommand {
    side: Side,
    label: &'static str,
    target: &'static str,
    gain: String,
}

/// O texto do ganho como o MPV o recebe: duas casas, sem o zero negativo.
fn gain_text(gain_db: f64) -> String {
    format!("{:.2}", gain_db + 0.0)
}

fn commands_for(side: Side, label: &'static str, gains: &FilterGains, commands: &mut Vec<FilterCommand>) {
    commands.extend(gains.iter().map(|(target, gain_db)| FilterCommand {
        side,
        label,
        target,
        gain: gain_text(*gain_db),
    }));
}

/// Decide quando e o que mandar aos filtros da mistura, sem falar com o MPV.
#[derive(Default)]
struct FilterAutomation {
    step: Option<u32>,
    last: Option<MixFilters>,
}

impl FilterAutomation {
    /// Os comandos desta volta: só quando o degrau muda.
    fn update(&mut self, progress: f64, filters: Option<MixFilters>) -> Vec<FilterCommand> {
        let Some(filters) = filters else { return Vec::new() };
        self.last = Some(filters);
        let step = filter_step(progress);
        if self.step == Some(step) {
            return Vec::new();
        }
        self.step = Some(step);
        let mut commands = Vec::new();
        commands_for(Side::Incoming, filters.label, &filters.incoming, &mut commands);
        commands_for(Side::Outgoing, filters.label, &filters.outgoing, &mut commands);
        commands
    }

    /// Os comandos que devolvem tudo a 0 dB nas duas faixas, se algo chegou a ser movido.
    fn restore(&mut self) -> Vec<FilterCommand> {
        let Some(filters) = self.last.take() else { return Vec::new() };
        self.step = None;
        let flat = |gains: FilterGains| gains.map(|(target, _)| (target, 0.0));
        let mut commands = Vec::new();
        commands_for(Side::Incoming, filters.label, &flat(filters.incoming), &mut commands);
        commands_for(Side::Outgoing, filters.label, &flat(filters.outgoing), &mut commands);
        commands
    }
}

/// Move os filtros da mistura nas duas faixas e os devolve a 0 dB quando a passagem acaba,
/// seja qual for o jeito de a thread terminar.
struct MixFilterGuard {
    automation: FilterAutomation,
    incoming: Arc<Player>,
    outgoing: Arc<Player>,
}

impl MixFilterGuard {
    fn new(incoming: Arc<Player>, outgoing: Arc<Player>) -> Self {
        Self { automation: FilterAutomation::default(), incoming, outgoing }
    }

    fn send(&self, commands: Vec<FilterCommand>) {
        for FilterCommand { side, label, target, gain } in commands {
            let player = if side == Side::Incoming { &self.incoming } else { &self.outgoing };
            player.command_audio_filter(label, "gain", &gain, target);
        }
    }

    fn step(&mut self, progress: f64, filters: Option<MixFilters>) {
        let commands = self.automation.update(progress, filters);
        self.send(commands);
    }
}

impl Drop for MixFilterGuard {
    fn drop(&mut self) {
        let commands = self.automation.restore();
        self.send(commands);
    }
}

/// A passagem do AutoDJ: ela segue a posição da faixa que sai, e não o relógio,
/// e acerta o andamento da que entra.
#[derive(Clone)]
pub struct Mix {
    /// Onde, na faixa que sai, a passagem começa e acaba.
    pub outgoing_start_ms: i64,
    pub outgoing_end_ms: i64,
    /// Onde a faixa que entra começa.
    pub incoming_start_ms: i64,
    /// Quanto a faixa que entra acelera ou freia para casar com a que sai.
    pub tempo_ratio: f64,
    /// A duração de uma batida da faixa que entra, em milissegundos.
    pub beat_ms: f64,
    /// O ReplayGain está ligado: numa faixa que o tem gravado o volume já vem acertado,
    /// e o ajuste da passagem não vale.
    pub replaygain: bool,
    /// Os volumes para um progresso de 0 a 1.
    pub curve: Arc<dyn Fn(f64) -> MixLevels + Send + Sync>,
}

impl std::fmt::Debug for Mix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mix")
            .field("outgoing_start_ms", &self.outgoing_start_ms)
            .field("outgoing_end_ms", &self.outgoing_end_ms)
            .field("incoming_start_ms", &self.incoming_start_ms)
            .field("tempo_ratio", &self.tempo_ratio)
            .finish_non_exhaustive()
    }
}

/// A passagem pedida e ainda não começada.
struct Pending {
    load: u64,
    duration: Duration,
    mix: Option<Mix>,
    /// Quando a passagem foi pedida.
    created: Instant,
    /// A faixa já estava aberta (era a pré-carregada): não há abertura a esperar.
    ready: bool,
}

/// Marca o fim da passagem do AutoDJ, seja qual for o jeito de a thread terminar.
struct LiveMix {
    live: Arc<AtomicU64>,
    ticket: u64,
}

impl Drop for LiveMix {
    fn drop(&mut self) {
        let _ = self.live.compare_exchange(self.ticket, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// Quanto a faixa que entra pode acelerar ou frear para alcançar o compasso.
const PHASE_LIMIT: f64 = 0.012;
const PHASE_STEP: Duration = Duration::from_millis(100);

pub struct Deck {
    first: Arc<Player>,
    second: Option<Arc<Player>>,
    active: Slot,
    /// A passagem pedida e ainda não começada: espera a faixa nova abrir.
    pending: Option<Pending>,
    fading: bool,
    /// A passagem em curso mexe na velocidade da faixa que entra.
    mixing: bool,
    /// A velocidade que a pessoa escolheu, que a passagem do AutoDJ multiplica.
    rate: Arc<AtomicU64>,
    levels: Arc<Levels>,
    /// Cada troca de quem manda no volume invalida a thread de passagem anterior.
    fade: Arc<AtomicU64>,
    /// A senha da passagem do AutoDJ que ainda corre, ou 0.
    live_mix: Arc<AtomicU64>,
    /// A senha da rampa de passagem que ainda corre, ou 0. Enquanto ela vale, o
    /// volume que muda é lido por ela a cada passo.
    running: Arc<AtomicU64>,
    /// Quem mexe no volume segura isto: um passo atrasado não desfaz o último.
    volume_lock: Arc<Mutex<()>>,
    /// O que fazer quando o esmaecer curto acabar (pausar ou parar).
    after_fade: AfterFade,
    options: PlayerOptions,
    tuning: Tuning,
    /// A faixa seguinte já aberta no player livre, à espera da passagem.
    preload: Option<Preload>,
    /// O par de faixas cujo pré-carregamento falhou.
    blocked: Blocked,
    open: Arc<dyn Fn() -> Result<Mpv, LoadError> + Send + Sync>,
    notify: Notify,
}

impl Deck {
    /// Volta na hora; `notify` recebe `Ready` quando o MPV abrir.
    pub fn new(
        open: impl Fn() -> Result<Mpv, LoadError> + Send + Sync + 'static,
        options: PlayerOptions,
        notify: impl Fn(DeckEvent) + Send + Sync + 'static,
    ) -> Self {
        let open: Arc<dyn Fn() -> Result<Mpv, LoadError> + Send + Sync> = Arc::new(open);
        let notify: Notify = Arc::new(notify);
        let ready = notify.clone();
        let first = spawn(Slot::First, &open, &options, &notify, move |result| ready(DeckEvent::Ready(result)));
        Self {
            first,
            second: None,
            active: Slot::First,
            pending: None,
            fading: false,
            mixing: false,
            rate: Arc::new(AtomicU64::new(1.0_f64.to_bits())),
            levels: Arc::new(Levels::new()),
            fade: Arc::default(),
            live_mix: Arc::default(),
            running: Arc::default(),
            volume_lock: Arc::default(),
            after_fade: Arc::default(),
            options,
            tuning: Tuning::default(),
            preload: None,
            blocked: Blocked::default(),
            open,
            notify,
        }
    }

    fn player(&self, slot: Slot) -> Option<&Arc<Player>> {
        match slot {
            Slot::First => Some(&self.first),
            Slot::Second => self.second.as_ref(),
        }
    }

    /// O player que a pessoa controla.
    pub fn active(&self) -> &Player {
        self.player(self.active).unwrap_or(&self.first)
    }

    pub fn active_slot(&self) -> Slot {
        self.active
    }

    /// Pergunta ao player que toca se a mídia dele já está toda no cache. A resposta
    /// chega em [`crate::State::fully_cached`].
    pub fn probe_cache(&self) {
        self.active().probe_cache();
    }

    fn each(&self, action: impl Fn(&Player)) {
        action(&self.first);
        if let Some(second) = &self.second {
            action(second);
        }
    }

    /// Abre uma mídia sem passagem, encerrando qualquer uma em curso.
    pub fn load(&mut self, media: Media, start_ms: i64, paused: bool) -> u64 {
        self.settle();
        // A faixa seguinte guardada era a da música que acaba de ser trocada.
        self.discard_preload();
        // A mídia nova dispensa a pausa que ainda ia acontecer na antiga.
        self.take_after_fade();
        self.apply_volume();
        self.active().load(media, start_ms, paused)
    }

    /// Prepara a faixa seguinte no outro player. A atual segue tocando até
    /// [`Self::begin_crossfade`].
    pub fn prepare_crossfade(&mut self, media: Media, start_ms: i64, duration: Duration) -> u64 {
        self.prepare(media, start_ms, duration, None)
    }

    /// Como [`Self::prepare_crossfade`], para a passagem com batidas do AutoDJ.
    pub fn prepare_mix(&mut self, media: Media, mix: Mix) -> u64 {
        let duration = Duration::from_millis((mix.outgoing_end_ms - mix.outgoing_start_ms).clamp(500, 30_000) as u64);
        let start_ms = mix.incoming_start_ms;
        self.prepare(media, start_ms, duration, Some(mix))
    }

    fn prepare(&mut self, media: Media, start_ms: i64, duration: Duration, mix: Option<Mix>) -> u64 {
        self.settle();
        self.ensure_second();
        self.active().hold_silence_skip(true);
        // A mistura do AutoDJ começa no meio da faixa: não serve a que já está aberta do início.
        let reuse = self
            .preload
            .as_ref()
            .filter(|preload| mix.is_none() && preload.serves(&media.path, start_ms))
            .map(|preload| preload.load);
        let Some(incoming) = self.player(self.active.other()).cloned() else { return 0 };
        let (load, ready) = match reuse {
            // Aberta, parada e muda: só falta dar o play.
            Some(load) => (load, true),
            None => {
                incoming.set_volume(0.0);
                // Pausada até a hora: abrir pode demorar, e o começo não pode se perder.
                let load = incoming.load(media, start_ms, true);
                // Da espera ao fim da passagem ela manda na velocidade: um silêncio no
                // começo da faixa que entra não pode acelerá-la, nem desfazer o andamento da mistura.
                incoming.suspend_silence_skip(true);
                (load, false)
            }
        };
        self.preload = None;
        self.pending = Some(Pending { load, duration, mix, created: Instant::now(), ready });
        load
    }

    /// O segundo player só nasce quando a primeira passagem o pede.
    fn ensure_second(&mut self) {
        if self.second.is_none() {
            let second = spawn(Slot::Second, &self.open, &self.options, &self.notify, |_| {});
            if let Some((chain, with_replaygain, replaygain)) = &self.tuning.filters {
                second.set_filters(chain.clone(), with_replaygain.clone(), replaygain);
            }
            if let Some(rate) = self.tuning.rate {
                second.set_rate(rate);
            }
            self.second = Some(second);
        }
    }

    /// Abre a faixa seguinte, parada e muda, no player livre: na hora da passagem só falta
    /// dar o play. `owner` é a aba dela. `false` se o player livre está ocupado.
    pub fn preload(&mut self, media: Media, owner: usize) -> bool {
        if self.pending.is_some() || self.ramp_follows_levels() || self.is_mixing() {
            return false;
        }
        // Uma passagem que já acabou ainda deixa o player livre por limpar.
        self.end_crossfade();
        self.ensure_second();
        let Some(incoming) = self.player(self.active.other()).cloned() else { return false };
        let path = media.path.clone();
        incoming.set_volume(0.0);
        let load = incoming.load(media, 0, true);
        incoming.suspend_silence_skip(true);
        self.preload = Some(Preload::new(load, path, owner));
        true
    }

    /// A faixa e a aba da pré-carregada, se há uma.
    pub fn preload_target(&self) -> Option<(&str, usize)> {
        self.preload.as_ref().map(|preload| (preload.path.as_str(), preload.owner))
    }

    /// A carga da pré-carregada, para reconhecer os eventos dela.
    pub fn preload_load(&self) -> Option<u64> {
        self.preload.as_ref().map(|preload| preload.load)
    }

    /// A pré-carregada abriu.
    pub fn note_preload_loaded(&mut self, load: u64) -> bool {
        match &mut self.preload {
            Some(preload) if preload.load == load => {
                preload.ready = true;
                true
            }
            _ => false,
        }
    }

    /// O MPV não abriu a pré-carregada: ela é descartada e o par de faixas não é tentado de novo.
    pub fn note_preload_failed(&mut self, load: u64, current: &str) -> bool {
        let Some(preload) = self.preload.as_ref().filter(|preload| preload.load == load) else { return false };
        self.blocked.set(current, &preload.path);
        self.discard_preload();
        true
    }

    /// Abandona a pré-carregada que não abriu a tempo.
    pub fn expire_preload(&mut self, current: &str) -> bool {
        let Some(preload) = self.preload.as_ref().filter(|preload| preload.is_late(Instant::now())) else {
            return false;
        };
        self.blocked.set(current, &preload.path);
        self.discard_preload();
        true
    }

    /// O pré-carregamento deste par de faixas já falhou.
    pub fn preload_is_blocked(&self, current: &str, next: &str) -> bool {
        self.blocked.contains(current, next)
    }

    /// Solta a pré-carregada e esvazia o player livre. A que a passagem já usa não é tocada.
    pub fn discard_preload(&mut self) {
        if self.preload.take().is_none() || self.pending.is_some() || self.fading {
            return;
        }
        if let Some(other) = self.player(self.active.other()) {
            other.stop();
            other.suspend_silence_skip(false);
        }
    }

    /// Há quanto tempo a passagem pedida espera, se há uma.
    pub fn pending_age(&self) -> Option<Duration> {
        self.pending.as_ref().map(|pending| pending.created.elapsed())
    }

    /// O MPV ainda está abrindo a faixa da passagem pedida.
    pub fn pending_is_opening(&self) -> bool {
        let Some(pending) = &self.pending else { return false };
        !pending.ready
            && self.player(self.active.other()).is_some_and(|player| {
                let state = player.state();
                state.load == pending.load && state.loading
            })
    }

    /// A faixa da passagem pedida já estava aberta: nenhum aviso de "abriu" vai chegar.
    pub fn pending_is_ready(&self) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.ready)
    }

    /// A carga preparada, se houver uma.
    pub fn pending_load(&self) -> Option<u64> {
        self.pending.as_ref().map(|pending| pending.load)
    }

    /// Se a passagem preparada é a do AutoDJ.
    pub fn has_pending_mix(&self) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.mix.is_some())
    }

    /// Se há uma passagem pedida ou em curso: ela manda na velocidade das faixas.
    pub fn is_transitioning(&self) -> bool {
        self.pending.is_some() || self.ramp_follows_levels()
    }

    /// Se uma passagem do AutoDJ está correndo agora, entre as duas faixas.
    pub fn is_mixing(&self) -> bool {
        self.live_mix.load(Ordering::SeqCst) != 0
    }

    /// Se já chegou a hora de a passagem do AutoDJ começar: a faixa que sai está
    /// no ponto marcado, ou já não toca.
    pub fn mix_is_due(&self) -> bool {
        let Some(mix) = self.pending.as_ref().and_then(|pending| pending.mix.as_ref()) else { return true };
        let outgoing = self.active().state();
        outgoing.ended || outgoing.position_ms.is_some_and(|position| position >= mix.outgoing_start_ms)
    }

    /// Começa a passagem. O player novo passa a ser o ativo. Devolve quanto ela vai durar.
    pub fn begin_crossfade(&mut self) -> Duration {
        let Some(Pending { duration, mix, .. }) = self.pending.take() else { return Duration::ZERO };
        let outgoing = self.active;
        self.active = outgoing.other();
        let (Some(incoming), Some(outgoing)) = (self.player(self.active).cloned(), self.player(outgoing).cloned())
        else {
            return Duration::ZERO;
        };
        self.fading = true;
        let levels = self.levels.clone();
        if let Some(mix) = mix {
            self.mixing = true;
            let rate = self.rate.clone();
            incoming.set_volume(0.0);
            incoming.set_rate((f64::from_bits(rate.load(Ordering::SeqCst)) * mix.tempo_ratio).clamp(0.25, 4.0));
            incoming.set_paused(false);
            self.run_mix(duration, mix, incoming, outgoing, levels, rate);
            return duration;
        }
        // A faixa nova pode ter demorado a abrir: a passagem não passa do que resta da que sai.
        let duration = crossfade_span(duration, &outgoing.state());
        incoming.set_paused(false);
        self.run_fade(duration, true, move |progress| {
            let (entering, leaving) = crossfade_volumes(levels.level(), progress);
            incoming.set_volume(entering);
            outgoing.set_volume(leaving);
            if progress >= 1.0 {
                outgoing.stop();
                incoming.suspend_silence_skip(false);
            }
        });
        duration
    }

    /// Desiste da faixa preparada. A atual continua.
    pub fn cancel_pending(&mut self) {
        if self.pending.take().is_some() {
            if let Some(incoming) = self.player(self.active.other()) {
                incoming.stop();
                incoming.suspend_silence_skip(false);
            }
            self.active().hold_silence_skip(false);
        }
    }

    /// Encerra a passagem já: fica só o player ativo, no volume dele.
    pub fn settle(&mut self) {
        self.cancel_pending();
        self.end_crossfade();
    }

    /// Encerra só a passagem já começada. Uma faixa ainda por abrir continua esperada.
    fn end_crossfade(&mut self) {
        if std::mem::take(&mut self.fading) {
            {
                // Com a trava: um passo da rampa que já passou da conferida não manda
                // o andamento da passagem depois do da pessoa.
                let _guard = self.volume_lock.lock().unwrap_or_else(PoisonError::into_inner);
                self.fade.fetch_add(1, Ordering::SeqCst);
                if let Some(other) = self.player(self.active.other()) {
                    other.stop();
                }
                // O andamento ajustado para a passagem não fica na faixa que continua.
                if std::mem::take(&mut self.mixing) {
                    self.active().set_rate(f64::from_bits(self.rate.load(Ordering::SeqCst)));
                }
                self.active().suspend_silence_skip(false);
            }
            self.apply_volume();
        }
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.levels.volume.store(volume.to_bits(), Ordering::SeqCst);
        // Mudar o volume no meio do esmaecer não pode cancelar a pausa pedida.
        if let Some(then) = self.take_after_fade() {
            then(self.active());
        }
        self.refresh_level();
    }

    /// Abaixa a música sem mudar o volume da pessoa. Não desfaz uma pausa em curso.
    pub fn set_gain(&mut self, gain: f64) {
        if self.levels.gain() == gain {
            return;
        }
        self.levels.gain.store(gain.to_bits(), Ordering::SeqCst);
        let pausing = self.after_fade.lock().unwrap_or_else(PoisonError::into_inner).is_some();
        if !pausing {
            self.refresh_level();
        }
    }

    /// Silencia a música sem mexer no volume nem no locutor: sai do mudo no que estava.
    /// Não desfaz uma pausa em curso.
    pub fn set_muted(&mut self, muted: bool) {
        if self.levels.muted.swap(muted, Ordering::SeqCst) == muted {
            return;
        }
        let pausing = self.after_fade.lock().unwrap_or_else(PoisonError::into_inner).is_some();
        if !pausing {
            self.refresh_level();
        }
    }

    /// Uma rampa de passagem corre e vai ler o volume no próximo passo.
    fn ramp_follows_levels(&self) -> bool {
        let _guard = self.volume_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let ticket = self.running.load(Ordering::SeqCst);
        ticket != 0 && ticket == self.fade.load(Ordering::SeqCst)
    }

    /// O volume mudou: no meio de uma passagem ela mesma o lê no próximo passo,
    /// e a faixa que entra e a que sai seguem juntas; fora dela, o player ativo
    /// o recebe já.
    fn refresh_level(&mut self) {
        if self.ramp_follows_levels() {
            return;
        }
        self.end_crossfade();
        self.apply_volume();
    }

    fn take_after_fade(&self) -> Option<Then> {
        self.after_fade.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn apply_volume(&self) {
        let _guard = self.volume_lock.lock().unwrap_or_else(PoisonError::into_inner);
        self.fade.fetch_add(1, Ordering::SeqCst);
        self.active().set_volume(self.levels.level());
    }

    /// Abaixa o som e então roda `then`, em outra thread. O volume volta depois.
    pub fn fade_out(&mut self, then: impl FnOnce(&Player) + Send + 'static) {
        self.settle();
        let Some(player) = self.player(self.active).cloned() else { return };
        let levels = self.levels.clone();
        *self.after_fade.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(then));
        let after = self.after_fade.clone();
        self.run_fade(SHORT_FADE, false, move |progress| {
            player.set_volume(levels.level() * (1.0 - progress));
            if progress >= 1.0 {
                if let Some(then) = after.lock().unwrap_or_else(PoisonError::into_inner).take() {
                    then(&player);
                }
                player.set_volume(levels.level());
            }
        });
    }

    /// `follows` marca a rampa de passagem entre faixas, que lê o volume a cada passo.
    fn run_fade(&self, duration: Duration, follows: bool, mut step: impl FnMut(f64) + Send + 'static) {
        let ticket = self.fade.fetch_add(1, Ordering::SeqCst) + 1;
        let (fade, lock, running) = (self.fade.clone(), self.volume_lock.clone(), self.running.clone());
        if follows {
            running.store(ticket, Ordering::SeqCst);
        }
        let ramp = move || {
            let _running = follows.then(|| LiveMix { live: running.clone(), ticket });
            let start = Instant::now();
            loop {
                let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64().max(0.001)).min(1.0);
                {
                    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    if fade.load(Ordering::SeqCst) != ticket {
                        return;
                    }
                    step(progress);
                    if progress >= 1.0 {
                        // Ainda com a trava: quem mexer no volume depois já o aplica.
                        let _ = running.compare_exchange(ticket, 0, Ordering::SeqCst, Ordering::SeqCst);
                    }
                }
                if progress >= 1.0 {
                    return;
                }
                thread::sleep(FADE_STEP);
            }
        };
        let _ = thread::Builder::new().name("keytune-volume".into()).spawn(ramp);
    }

    /// A passagem do AutoDJ, numa thread própria: o progresso vem da posição da
    /// faixa que sai e, a cada 100 ms, a velocidade da que entra corrige o compasso.
    fn run_mix(
        &self,
        duration: Duration,
        mix: Mix,
        incoming: Arc<Player>,
        outgoing: Arc<Player>,
        levels: Arc<Levels>,
        rate: Arc<AtomicU64>,
    ) {
        let ticket = self.fade.fetch_add(1, Ordering::SeqCst) + 1;
        let (fade, lock, running) = (self.fade.clone(), self.volume_lock.clone(), self.running.clone());
        self.live_mix.store(ticket, Ordering::SeqCst);
        running.store(ticket, Ordering::SeqCst);
        let live = LiveMix { live: self.live_mix.clone(), ticket };
        let ramp = move || {
            let _live = live;
            let _running = LiveMix { live: running.clone(), ticket };
            let start = Instant::now();
            let mut last_phase: Option<Instant> = None;
            let mut last_rate: Option<f64> = None;
            let mut filters = MixFilterGuard::new(incoming.clone(), outgoing.clone());
            loop {
                let leaving = outgoing.state();
                let by_clock = (start.elapsed().as_secs_f64() / duration.as_secs_f64().max(0.001)).min(1.0);
                let progress = mix_progress(&mix, leaving.position_ms, leaving.ended, by_clock);
                {
                    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    if fade.load(Ordering::SeqCst) != ticket {
                        return;
                    }
                    let volume = levels.level();
                    let curve = (mix.curve)(progress);
                    let leveled = mix.replaygain && incoming.state().has_replaygain;
                    let boost = if leveled { 1.0 } else { 10f64.powf(curve.incoming_gain_db / 20.0) };
                    incoming.set_volume((volume * curve.incoming * boost).clamp(0.0, 100.0));
                    outgoing.set_volume(if leaving.ended { 0.0 } else { volume * curve.outgoing });
                    filters.step(progress, curve.filters);
                    if last_phase.is_none_or(|at| at.elapsed() >= PHASE_STEP) {
                        last_phase = Some(Instant::now());
                        let user_rate = f64::from_bits(rate.load(Ordering::SeqCst));
                        if let (Some(heard), Some(position)) = (incoming.state().position_ms, leaving.position_ms)
                            && mix.beat_ms > 0.0
                        {
                            let target = phase_rate(&mix, user_rate, heard, position);
                            if last_rate.is_none_or(|before| (before - target).abs() >= 0.0005) {
                                last_rate = Some(target);
                                incoming.set_rate(target);
                            }
                        }
                    }
                    if progress >= 1.0 || by_clock >= 1.0 && leaving.ended {
                        outgoing.stop();
                        incoming.set_rate(f64::from_bits(rate.load(Ordering::SeqCst)));
                        incoming.suspend_silence_skip(false);
                        incoming.set_volume(volume);
                        // Ainda com a trava: quem mexer no volume depois já o aplica.
                        let _ = running.compare_exchange(ticket, 0, Ordering::SeqCst, Ordering::SeqCst);
                        return;
                    }
                }
                thread::sleep(FADE_STEP);
            }
        };
        let _ = thread::Builder::new().name("keytune-mix".into()).spawn(ramp);
    }

    pub fn stop(&mut self) {
        self.settle();
        self.discard_preload();
        self.take_after_fade();
        self.apply_volume();
        self.active().stop();
    }

    pub fn set_rate(&mut self, rate: f64) {
        self.tuning.rate = Some(rate);
        self.rate.store(rate.to_bits(), Ordering::SeqCst);
        self.each(|player| player.set_rate(rate));
    }

    /// Ver [`Player::set_filters`].
    pub fn set_filters(&mut self, chain: String, with_replaygain: String, replaygain: &str) {
        self.each(|player| player.set_filters(chain.clone(), with_replaygain.clone(), replaygain));
        self.tuning.filters = Some((chain, with_replaygain, replaygain.to_owned()));
    }

    pub fn set_output_device(&mut self, id: &str) {
        self.options.output_device = id.to_owned();
        self.each(|player| player.set_output_device(id));
    }

    /// O dispositivo em uso. Vazio é o padrão do sistema.
    pub fn output_device(&self) -> &str {
        &self.options.output_device
    }

    /// A lista de dispositivos mudou: usa `preferred` se ele está ligado, ou o padrão
    /// do sistema enquanto não está.
    pub fn follow_devices(&mut self, preferred: &str) -> DeviceChange {
        let is_there = self.active().state().devices.iter().any(|device| device.id == preferred);
        let target = if is_there { preferred } else { "" };
        let change = match (self.options.output_device == target, is_there) {
            (true, _) => DeviceChange::Same,
            (false, true) => DeviceChange::Restored,
            (false, false) => DeviceChange::Lost,
        };
        if change != DeviceChange::Same {
            self.set_output_device(target);
        }
        self.each(Player::recover_output);
        change
    }

    /// Mostra ou esconde a imagem, também nas próximas faixas.
    pub fn set_video(&mut self, enabled: bool) {
        if self.options.video != enabled {
            self.options.video = enabled;
            self.each(|player| player.set_video(enabled));
        }
    }

    pub fn set_window(&mut self, window: i64) {
        if self.options.window != Some(window) {
            self.options.window = Some(window);
            self.each(|player| player.set_window(window));
        }
    }
}

fn spawn(
    slot: Slot,
    open: &Arc<dyn Fn() -> Result<Mpv, LoadError> + Send + Sync>,
    options: &PlayerOptions,
    notify: &Notify,
    on_ready: impl FnOnce(Result<(), LoadError>) + Send + 'static,
) -> Arc<Player> {
    let (open, notify) = (open.clone(), notify.clone());
    Arc::new(Player::spawn(
        move || open(),
        options.clone(),
        on_ready,
        move |event| notify(DeckEvent::Player(slot, event)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um deck sem MPV: os pedidos aos players se perdem, mas o controle da
    /// passagem (quem manda, o que está em curso) funciona como no uso real.
    fn deck() -> Deck {
        Deck::new(|| Err(LoadError::NotFound), PlayerOptions::default(), |_| {})
    }

    fn leaving(position_ms: i64, duration_ms: i64) -> State {
        State { playing: true, position_ms: Some(position_ms), duration_ms: Some(duration_ms), ..State::default() }
    }

    #[test]
    fn a_crossfade_is_never_longer_than_what_the_leaving_track_has_left() {
        let wanted = Duration::from_secs(6);
        // Cedo na faixa: a passagem inteira.
        assert_eq!(crossfade_span(wanted, &leaving(100_000, 200_000)), wanted);
        // A nova abriu tarde, a 2 s do fim: só cabem 2 s.
        assert_eq!(crossfade_span(wanted, &leaving(198_000, 200_000)), Duration::from_secs(2));
        // Quase no fim, nunca menos de meio segundo.
        assert_eq!(crossfade_span(wanted, &leaving(199_900, 200_000)), Duration::from_millis(500));
    }

    #[test]
    fn a_crossfade_into_a_track_that_already_ended_or_stopped_takes_half_a_second() {
        let wanted = Duration::from_secs(6);
        let ended = State { ended: true, ..leaving(200_000, 200_000) };
        let paused = State { playing: false, paused: true, ..leaving(50_000, 200_000) };
        assert_eq!(crossfade_span(wanted, &ended), Duration::from_millis(500));
        assert_eq!(crossfade_span(wanted, &paused), Duration::from_millis(500));
    }

    #[test]
    fn a_crossfade_keeps_its_length_when_the_leaving_track_has_no_known_end() {
        let wanted = Duration::from_secs(6);
        let live = State { playing: true, ..State::default() };
        assert_eq!(crossfade_span(wanted, &live), wanted);
    }

    fn crossfading_deck() -> Deck {
        let mut deck = deck();
        deck.prepare_crossfade(Media::new("b.mp3"), 0, Duration::from_secs(30));
        deck.begin_crossfade();
        deck
    }

    #[test]
    fn volume_change_does_not_cut_a_running_crossfade() {
        let mut deck = crossfading_deck();
        let incoming = deck.active_slot();
        deck.set_volume(40.0);
        deck.set_gain(0.65);
        assert!(deck.fading, "a passagem seguiu depois de mexer no volume");
        assert!(deck.ramp_follows_levels(), "a rampa segue lendo o volume");
        assert_eq!(deck.active_slot(), incoming);
        deck.settle();
        assert!(!deck.ramp_follows_levels());
    }

    #[test]
    fn the_ramp_reads_the_volume_of_each_step() {
        let mut deck = deck();
        deck.set_volume(40.0);
        deck.set_gain(0.5);
        assert_eq!(deck.levels.level(), 20.0);
        deck.set_volume(80.0);
        assert_eq!(deck.levels.level(), 40.0);
        deck.set_gain(1.0);
        assert_eq!(deck.levels.level(), 80.0);
    }

    fn grid_mix() -> Mix {
        Mix {
            outgoing_start_ms: 10_000,
            outgoing_end_ms: 18_000,
            incoming_start_ms: 500,
            tempo_ratio: 1.0,
            beat_ms: 500.0,
            replaygain: false,
            curve: Arc::new(|_| MixLevels { incoming: 0.0, outgoing: 1.0, incoming_gain_db: 0.0, filters: None }),
        }
    }

    #[test]
    fn a_late_incoming_track_is_sped_up_gently() {
        // A faixa que sai está em 12000 (2 s da mistura): a que entra devia estar em 2500.
        let rate = phase_rate(&grid_mix(), 1.0, 2400, 12_000);
        assert!(rate > 1.0 && rate <= 1.0 + PHASE_LIMIT, "{rate}");
        assert!((rate - 1.008).abs() < 1e-9, "{rate}");
        // Adiantada, freia; no compasso, segue na velocidade combinada.
        assert!(phase_rate(&grid_mix(), 1.0, 2600, 12_000) < 1.0);
        assert_eq!(phase_rate(&grid_mix(), 1.0, 2500, 12_000), 1.0);
        // Muito fora do compasso, a correção para no limite.
        assert_eq!(phase_rate(&grid_mix(), 1.0, 0, 12_000), 1.0 + PHASE_LIMIT);
    }

    #[test]
    fn the_phase_correction_keeps_the_agreed_tempo_and_the_users_speed() {
        let mix = Mix { tempo_ratio: 1.04, ..grid_mix() };
        // No compasso: a velocidade da pessoa vezes a combinada, limitada a 0,25x–4x.
        let heard = 500 + (2000.0 * 1.04) as i64;
        assert!((phase_rate(&mix, 1.5, heard, 12_000) - 1.56).abs() < 1e-3);
        assert_eq!(phase_rate(&mix, 4.0, heard, 12_000), 4.0);
        // Antes do ponto marcado a conta não anda para trás.
        assert!((phase_rate(&mix, 1.0, 500, 9_000) - 1.04).abs() < 1e-9);
    }

    #[test]
    fn the_mix_progress_follows_the_outgoing_position_on_the_beat_grid() {
        let mix = Mix { outgoing_start_ms: 12_000, outgoing_end_ms: 20_000, ..grid_mix() };
        assert_eq!(mix_progress(&mix, Some(16_000), false, 0.9), 0.5);
        assert_eq!(mix_progress(&mix, Some(20_000), false, 0.1), 1.0);
        // Antes do ponto marcado e depois do fim, o progresso fica nas pontas.
        assert_eq!(mix_progress(&mix, Some(11_000), false, 0.5), 0.0);
        assert_eq!(mix_progress(&mix, Some(25_000), false, 0.5), 1.0);
        // Sem posição, ou com a faixa que sai já terminada, vale o relógio.
        assert_eq!(mix_progress(&mix, None, false, 0.3), 0.3);
        assert_eq!(mix_progress(&mix, Some(20_000), true, 0.3), 0.3);
        // Uma janela sem tamanho não divide por zero.
        let empty = Mix { outgoing_end_ms: 12_000, ..mix };
        assert_eq!(mix_progress(&empty, Some(13_000), false, 0.7), 0.7);
    }

    fn cutting(bass: f64, mid: f64) -> Option<MixFilters> {
        Some(MixFilters {
            label: "autodj_mix",
            incoming: [("bass_80", bass), ("bass_180", bass * 0.7), ("mid", mid)],
            outgoing: [("bass_80", 0.0), ("bass_180", 0.0), ("mid", 0.0)],
        })
    }

    #[test]
    fn the_filters_move_in_twenty_steps() {
        assert_eq!(filter_step(0.0), 0);
        assert_eq!(filter_step(0.049), 0);
        assert_eq!(filter_step(0.05), 1);
        assert_eq!(filter_step(0.5), 10);
        assert_eq!(filter_step(1.0), 20);
        assert_eq!(filter_step(1.7), 20);
        assert_eq!(filter_step(-1.0), 0);
    }

    #[test]
    fn the_gain_text_has_two_places_and_no_negative_zero() {
        assert_eq!(gain_text(-8.4), "-8.40");
        assert_eq!(gain_text(0.0), "0.00");
        assert_eq!(gain_text(-0.0), "0.00");
        assert_eq!(gain_text(3.0), "3.00");
    }

    #[test]
    fn the_filters_are_commanded_once_per_step_on_both_tracks() {
        let mut automation = FilterAutomation::default();
        let first = automation.update(0.0, cutting(-12.0, -3.0));
        assert_eq!(first.len(), 6);
        assert_eq!(
            first[0],
            FilterCommand { side: Side::Incoming, label: "autodj_mix", target: "bass_80", gain: "-12.00".into() }
        );
        assert_eq!(first[1].gain, "-8.40");
        assert_eq!(first[2].gain, "-3.00");
        assert!(first[3..].iter().all(|command| command.side == Side::Outgoing && command.gain == "0.00"));
        // Dentro do mesmo degrau nada é mandado de novo.
        assert!(automation.update(0.04, cutting(-11.0, -3.0)).is_empty());
        // No degrau seguinte, sim.
        assert_eq!(automation.update(0.05, cutting(-10.0, -3.0)).len(), 6);
    }

    #[test]
    fn a_profile_that_does_not_cut_sends_nothing_and_has_nothing_to_restore() {
        let mut automation = FilterAutomation::default();
        assert!(automation.update(0.5, None).is_empty());
        assert!(automation.restore().is_empty());
    }

    #[test]
    fn the_end_of_the_mix_puts_every_filter_back_to_zero() {
        let mut automation = FilterAutomation::default();
        automation.update(0.8, cutting(-12.0, -3.0));
        let restore = automation.restore();
        assert_eq!(restore.len(), 6);
        assert!(restore.iter().all(|command| command.gain == "0.00"));
        assert_eq!(restore.iter().filter(|command| command.side == Side::Incoming).count(), 3);
        // Só uma vez.
        assert!(automation.restore().is_empty());
        // Uma passagem nova recomeça do primeiro degrau.
        assert_eq!(automation.update(0.8, cutting(-12.0, -3.0)).len(), 6);
    }

    #[test]
    fn a_mix_with_filters_runs_to_its_end_and_lets_go() {
        let mut deck = deck();
        let mix = Mix {
            outgoing_start_ms: 10_000,
            outgoing_end_ms: 10_500,
            curve: Arc::new(|progress| MixLevels {
                incoming: progress,
                outgoing: 1.0 - progress,
                incoming_gain_db: 0.0,
                filters: cutting(-12.0 * (1.0 - progress), 0.0),
            }),
            ..grid_mix()
        };
        deck.prepare_mix(Media::new("b.mp3"), mix);
        deck.begin_crossfade();
        let limit = Instant::now() + Duration::from_secs(5);
        while deck.is_mixing() {
            assert!(Instant::now() < limit, "a mistura de 500 ms não acabou");
            thread::sleep(Duration::from_millis(5));
        }
        deck.settle();
    }

    #[test]
    fn a_muted_stretch_survives_the_announcer_and_the_volume_keys() {
        let mut deck = deck();
        deck.set_volume(60.0);
        deck.set_muted(true);
        // O locutor abaixa e solta a música no meio do trecho silenciado.
        deck.set_gain(0.65);
        deck.set_gain(1.0);
        deck.set_volume(70.0);
        assert_eq!(deck.levels.level(), 0.0);
        deck.set_gain(0.65);
        deck.set_muted(false);
        // O fim do trecho não passa por cima do locutor que ainda fala.
        assert_eq!(deck.levels.level(), 70.0 * 0.65);
    }

    #[test]
    fn muting_during_a_crossfade_keeps_it_going() {
        let mut deck = crossfading_deck();
        deck.set_muted(true);
        assert!(deck.fading && deck.ramp_follows_levels());
        deck.set_muted(false);
        assert!(deck.fading && deck.ramp_follows_levels());
        deck.settle();
    }

    #[test]
    fn crossfade_keeps_constant_power_at_any_volume() {
        for level in [0.0, 20.0, 65.0, 100.0] {
            for step in 0..=20 {
                let (entering, leaving) = crossfade_volumes(level, f64::from(step) / 20.0);
                let power = entering * entering + leaving * leaving;
                assert!((power - level * level).abs() < 1e-9, "{level} no passo {step}");
            }
        }
        assert_eq!(crossfade_volumes(80.0, -1.0).0, 0.0);
        assert_eq!(crossfade_volumes(80.0, 2.0).1.round(), 0.0);
    }

    #[test]
    fn a_finished_ramp_hands_volume_back_to_the_active_player() {
        let mut deck = deck();
        deck.prepare_crossfade(Media::new("b.mp3"), 0, Duration::from_millis(500));
        deck.begin_crossfade();
        let limit = Instant::now() + Duration::from_secs(5);
        while deck.ramp_follows_levels() {
            assert!(Instant::now() < limit, "a rampa de 500 ms não acabou");
            thread::sleep(Duration::from_millis(5));
        }
        // Depois do fim, o volume novo vai direto ao player e a passagem se encerra.
        deck.set_volume(30.0);
        assert!(!deck.fading);
    }

    #[test]
    fn a_pending_transition_knows_its_age_and_that_it_is_still_opening() {
        let mut deck = deck();
        assert_eq!(deck.pending_age(), None);
        assert!(!deck.pending_is_opening());
        deck.prepare_crossfade(Media::new("b.mp3"), 0, Duration::from_secs(5));
        assert!(deck.pending_age().is_some());
        assert!(deck.pending_is_opening(), "o MPV ainda não avisou que abriu");
        assert!(!deck.pending_is_ready());
        deck.cancel_pending();
        assert_eq!(deck.pending_age(), None);
        assert!(!deck.pending_is_opening());
    }

    #[test]
    fn a_ready_preload_is_what_the_crossfade_uses() {
        let mut deck = deck();
        assert!(deck.preload(Media::new("b.mp3"), 2));
        assert_eq!(deck.preload_target(), Some(("b.mp3", 2)));
        let load = deck.preload_load().expect("pedida");
        assert!(deck.note_preload_loaded(load));
        let pending = deck.prepare_crossfade(Media::new("b.mp3"), 0, Duration::from_secs(5));
        assert_eq!(pending, load, "a mesma carga, sem abrir de novo");
        assert!(deck.pending_is_ready());
        assert!(!deck.pending_is_opening());
        assert_eq!(deck.preload_target(), None, "a passagem a levou");
    }

    #[test]
    fn a_preload_that_is_still_opening_or_is_another_track_is_not_used() {
        let mut deck = deck();
        assert!(deck.preload(Media::new("b.mp3"), 0));
        let load = deck.preload_load().expect("pedida");
        // Ainda abrindo: a passagem pede a faixa de novo.
        let pending = deck.prepare_crossfade(Media::new("b.mp3"), 0, Duration::from_secs(5));
        assert_ne!(pending, load);
        assert!(!deck.pending_is_ready());
        assert_eq!(deck.preload_target(), None);
        deck.cancel_pending();
        // Aberta, mas a seguinte virou outra.
        assert!(deck.preload(Media::new("b.mp3"), 0));
        let load = deck.preload_load().expect("pedida");
        deck.note_preload_loaded(load);
        let pending = deck.prepare_crossfade(Media::new("c.mp3"), 0, Duration::from_secs(5));
        assert_ne!(pending, load);
        assert!(!deck.pending_is_ready());
    }

    #[test]
    fn the_autodj_mix_does_not_take_the_preload() {
        let mut deck = deck();
        assert!(deck.preload(Media::new("b.mp3"), 0));
        let load = deck.preload_load().expect("pedida");
        deck.note_preload_loaded(load);
        let pending = deck.prepare_mix(Media::new("b.mp3"), grid_mix());
        assert_ne!(pending, load, "a mistura entra no meio da faixa");
        assert!(!deck.pending_is_ready());
    }

    #[test]
    fn nothing_is_preloaded_while_a_transition_is_pending_and_a_new_load_drops_it() {
        let mut deck = deck();
        deck.prepare_crossfade(Media::new("b.mp3"), 0, Duration::from_secs(5));
        assert!(!deck.preload(Media::new("c.mp3"), 0));
        deck.cancel_pending();
        assert!(deck.preload(Media::new("c.mp3"), 0));
        deck.load(Media::new("z.mp3"), 0, false);
        assert_eq!(deck.preload_target(), None, "a faixa seguinte era a da música trocada");
    }

    #[test]
    fn a_failed_preload_is_dropped_and_its_pair_is_not_tried_again() {
        let mut deck = deck();
        assert!(deck.preload(Media::new("b.mp3"), 0));
        let load = deck.preload_load().expect("pedida");
        assert!(!deck.note_preload_failed(load + 1, "a.mp3"), "outra carga não é com ela");
        assert!(deck.note_preload_failed(load, "a.mp3"));
        assert_eq!(deck.preload_target(), None);
        assert!(deck.preload_is_blocked("a.mp3", "b.mp3"));
        assert!(!deck.preload_is_blocked("a.mp3", "c.mp3"));
    }

    #[test]
    fn a_preload_that_just_started_has_not_expired() {
        let mut deck = deck();
        assert!(deck.preload(Media::new("b.mp3"), 0));
        assert!(!deck.expire_preload("a.mp3"));
        assert!(deck.preload_target().is_some());
    }

    #[test]
    fn volume_change_while_pending_keeps_the_prepared_track() {
        let mut deck = deck();
        let load = deck.prepare_crossfade(Media::new("b.mp3"), 0, Duration::from_secs(5));
        deck.set_volume(60.0);
        deck.set_gain(0.5);
        deck.set_gain(1.0);
        assert_eq!(deck.pending_load(), Some(load));
    }
}
