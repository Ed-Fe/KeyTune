//! Dois players para a passagem entre faixas.
//!
//! O segundo só é criado na primeira passagem: quem não usa crossfade não paga
//! por ele. O volume sobe e desce numa thread própria, então uma tela ocupada
//! não deixa a passagem aos degraus.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::ffi::{LoadError, Mpv};
use crate::player::{Event, Media, Player, PlayerOptions};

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

type Then =Box<dyn FnOnce(&Player) + Send>;
type AfterFade = Arc<Mutex<Option<Then>>>;
type Notify = Arc<dyn Fn(DeckEvent) + Send + Sync>;

/// A última afinação pedida, repetida no segundo player quando ele nasce.
#[derive(Clone, Default)]
struct Tuning {
    filters: Option<(String, String, String)>,
    rate: Option<f64>,
}

/// Os volumes de um instante da passagem do AutoDJ: de 0 a 1, e o ajuste da faixa
/// que entra em decibéis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixLevels {
    pub incoming: f64,
    pub outgoing: f64,
    pub incoming_gain_db: f64,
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
    volume: f64,
    /// Quanto do volume sai agora: menos de 1 enquanto o locutor fala.
    gain: f64,
    /// Cada mudança de volume invalida a thread de passagem anterior.
    fade: Arc<AtomicU64>,
    /// A senha da passagem do AutoDJ que ainda corre, ou 0.
    live_mix: Arc<AtomicU64>,
    /// Quem mexe no volume segura isto: um passo atrasado não desfaz o último.
    volume_lock: Arc<Mutex<()>>,
    /// O que fazer quando o esmaecer curto acabar (pausar ou parar).
    after_fade: AfterFade,
    options: PlayerOptions,
    tuning: Tuning,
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
            volume: 100.0,
            gain: 1.0,
            fade: Arc::default(),
            live_mix: Arc::default(),
            volume_lock: Arc::default(),
            after_fade: Arc::default(),
            options,
            tuning: Tuning::default(),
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

    fn each(&self, action: impl Fn(&Player)) {
        action(&self.first);
        if let Some(second) = &self.second {
            action(second);
        }
    }

    /// Abre uma mídia sem passagem, encerrando qualquer uma em curso.
    pub fn load(&mut self, media: Media, start_ms: i64, paused: bool) -> u64 {
        self.settle();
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
        self.active().hold_silence_skip(true);
        let Some(incoming) = self.player(self.active.other()) else { return 0 };
        incoming.set_volume(0.0);
        // Pausada até a hora: abrir pode demorar, e o começo não pode se perder.
        let load = incoming.load(media, start_ms, true);
        self.pending = Some(Pending { load, duration, mix });
        load
    }

    /// A carga preparada, se houver uma.
    pub fn pending_load(&self) -> Option<u64> {
        self.pending.as_ref().map(|pending| pending.load)
    }

    /// Se a passagem preparada é a do AutoDJ.
    pub fn has_pending_mix(&self) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.mix.is_some())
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

    /// Começa a passagem. O player novo passa a ser o ativo.
    pub fn begin_crossfade(&mut self) {
        let Some(Pending { duration, mix, .. }) = self.pending.take() else { return };
        let outgoing = self.active;
        self.active = outgoing.other();
        let (Some(incoming), Some(outgoing)) = (self.player(self.active).cloned(), self.player(outgoing).cloned())
        else {
            return;
        };
        self.fading = true;
        let volume = self.level();
        if let Some(mix) = mix {
            self.mixing = true;
            let rate = self.rate.clone();
            incoming.set_volume(0.0);
            incoming.set_rate((f64::from_bits(rate.load(Ordering::SeqCst)) * mix.tempo_ratio).clamp(0.25, 4.0));
            incoming.set_paused(false);
            self.run_mix(duration, mix, incoming, outgoing, volume, rate);
            return;
        }
        incoming.set_paused(false);
        self.run_fade(duration, move |progress| {
            // Potência constante: o volume somado não afunda no meio.
            let angle = progress * std::f64::consts::FRAC_PI_2;
            incoming.set_volume(volume * angle.sin());
            outgoing.set_volume(volume * angle.cos());
            if progress >= 1.0 {
                outgoing.stop();
            }
        });
    }

    /// Desiste da faixa preparada. A atual continua.
    pub fn cancel_pending(&mut self) {
        if self.pending.take().is_some() {
            if let Some(incoming) = self.player(self.active.other()) {
                incoming.stop();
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
            self.fade.fetch_add(1, Ordering::SeqCst);
            if let Some(other) = self.player(self.active.other()) {
                other.stop();
            }
            // O andamento ajustado para a passagem não fica na faixa que continua.
            if std::mem::take(&mut self.mixing) {
                self.active().set_rate(f64::from_bits(self.rate.load(Ordering::SeqCst)));
            }
            self.apply_volume();
        }
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume;
        // Durante a passagem o volume novo encerra a rampa: a faixa que entra
        // já é a que a pessoa ouve.
        self.end_crossfade();
        // Mudar o volume no meio do esmaecer não pode cancelar a pausa pedida.
        if let Some(then) = self.take_after_fade() {
            then(self.active());
        }
        self.apply_volume();
    }

    fn level(&self) -> f64 {
        self.volume * self.gain
    }

    /// Abaixa a música sem mudar o volume da pessoa. Não desfaz uma pausa em curso.
    pub fn set_gain(&mut self, gain: f64) {
        if self.gain == gain {
            return;
        }
        self.gain = gain;
        let pausing = self.after_fade.lock().unwrap_or_else(PoisonError::into_inner).is_some();
        if !pausing {
            self.end_crossfade();
            self.apply_volume();
        }
    }

    fn take_after_fade(&self) -> Option<Then> {
        self.after_fade.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn apply_volume(&self) {
        let _guard = self.volume_lock.lock().unwrap_or_else(PoisonError::into_inner);
        self.fade.fetch_add(1, Ordering::SeqCst);
        self.active().set_volume(self.level());
    }

    /// Abaixa o som e então roda `then`, em outra thread. O volume volta depois.
    pub fn fade_out(&mut self, then: impl FnOnce(&Player) + Send + 'static) {
        self.settle();
        let Some(player) = self.player(self.active).cloned() else { return };
        let volume = self.level();
        *self.after_fade.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(then));
        let after = self.after_fade.clone();
        self.run_fade(SHORT_FADE, move |progress| {
            player.set_volume(volume * (1.0 - progress));
            if progress >= 1.0 {
                if let Some(then) = after.lock().unwrap_or_else(PoisonError::into_inner).take() {
                    then(&player);
                }
                player.set_volume(volume);
            }
        });
    }

    fn run_fade(&self, duration: Duration, mut step: impl FnMut(f64) + Send + 'static) {
        let ticket = self.fade.fetch_add(1, Ordering::SeqCst) + 1;
        let (fade, lock) = (self.fade.clone(), self.volume_lock.clone());
        let ramp = move || {
            let start = Instant::now();
            loop {
                let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64().max(0.001)).min(1.0);
                {
                    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    if fade.load(Ordering::SeqCst) != ticket {
                        return;
                    }
                    step(progress);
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
        volume: f64,
        rate: Arc<AtomicU64>,
    ) {
        let ticket = self.fade.fetch_add(1, Ordering::SeqCst) + 1;
        let (fade, lock) = (self.fade.clone(), self.volume_lock.clone());
        self.live_mix.store(ticket, Ordering::SeqCst);
        let live = LiveMix { live: self.live_mix.clone(), ticket };
        let ramp = move || {
            let _live = live;
            let start = Instant::now();
            let mut last_phase: Option<Instant> = None;
            let mut last_rate: Option<f64> = None;
            loop {
                let leaving = outgoing.state();
                let by_clock = (start.elapsed().as_secs_f64() / duration.as_secs_f64().max(0.001)).min(1.0);
                let span = (mix.outgoing_end_ms - mix.outgoing_start_ms) as f64;
                let progress = match leaving.position_ms {
                    Some(position) if span > 0.0 && !leaving.ended => {
                        ((position - mix.outgoing_start_ms) as f64 / span).clamp(0.0, 1.0)
                    }
                    _ => by_clock,
                };
                {
                    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    if fade.load(Ordering::SeqCst) != ticket {
                        return;
                    }
                    let levels = (mix.curve)(progress);
                    let leveled = mix.replaygain && incoming.state().has_replaygain;
                    let boost = if leveled { 1.0 } else { 10f64.powf(levels.incoming_gain_db / 20.0) };
                    incoming.set_volume((volume * levels.incoming * boost).clamp(0.0, 100.0));
                    outgoing.set_volume(if leaving.ended { 0.0 } else { volume * levels.outgoing });
                    if last_phase.is_none_or(|at| at.elapsed() >= PHASE_STEP) {
                        last_phase = Some(Instant::now());
                        let user_rate = f64::from_bits(rate.load(Ordering::SeqCst));
                        if let (Some(heard), Some(position)) = (incoming.state().position_ms, leaving.position_ms)
                            && mix.beat_ms > 0.0
                        {
                            let expected = mix.incoming_start_ms as f64
                                + (position - mix.outgoing_start_ms).max(0) as f64 * mix.tempo_ratio;
                            let error = expected - heard as f64;
                            let correction = (error / mix.beat_ms * 0.04).clamp(-PHASE_LIMIT, PHASE_LIMIT);
                            let base = (user_rate * mix.tempo_ratio).clamp(0.25, 4.0);
                            let target = (base * (1.0 + correction)).clamp(0.25, 4.0);
                            if last_rate.is_none_or(|before| (before - target).abs() >= 0.0005) {
                                last_rate = Some(target);
                                incoming.set_rate(target);
                            }
                        }
                    }
                    if progress >= 1.0 || by_clock >= 1.0 && leaving.ended {
                        outgoing.stop();
                        incoming.set_rate(f64::from_bits(rate.load(Ordering::SeqCst)));
                        incoming.set_volume(volume);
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
