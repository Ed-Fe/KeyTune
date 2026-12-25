//! A saída de monitoração: copia o que sai no dispositivo de áudio principal para
//! um fone ou caixas em outro dispositivo, com volume próprio.
//!
//! Com ela ligada, as setas mudam o volume da monitoração, e a saída principal (a
//! da transmissão) fica no volume das preferências. Só existe no Windows.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::Value;

use crate::app::{App, Notice, State};

#[derive(Default)]
pub struct Monitor(RefCell<Option<Copying>>);

/// Uma cópia em andamento. Para ao ser descartada.
struct Copying {
    source: String,
    target: String,
    volume: Arc<AtomicI64>,
    stop: Arc<AtomicBool>,
}

impl Drop for Copying {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// O id do dispositivo sem o que cada programa põe em volta.
pub(crate) fn endpoint(id: &str) -> Option<String> {
    let id = id.trim().to_lowercase();
    let endpoint = id.strip_prefix("wasapi/")?;
    let endpoint = endpoint.strip_prefix("{0.0.0.00000000}.").unwrap_or(endpoint);
    (!endpoint.is_empty()).then(|| endpoint.to_owned())
}

/// O dispositivo padrão do sistema, do mesmo jeito que `endpoint` mostra os outros;
/// `None` se não der para saber qual é.
pub(crate) fn default_endpoint() -> Option<String> {
    platform::default_id().and_then(|id| endpoint(&format!("wasapi/{id}")))
}

pub fn is_on(state: &State) -> bool {
    cfg!(windows) && state.settings.bool("monitor_output_enabled")
}

/// O volume da saída principal, sem o locutor.
pub fn output_volume(state: &State) -> f64 {
    if is_on(state) { state.settings.int("broadcast_volume") as f64 } else { state.volume as f64 }
}

pub fn volume_text(state: &State) -> Option<String> {
    let broadcast = state.settings.int("broadcast_volume");
    let text = || {
        tr!("Monitoração {monitor}%. Transmissão {broadcast}%.", monitor = state.monitor_volume, broadcast = broadcast)
    };
    is_on(state).then(text)
}

/// Os dispositivos que podem servir, para as preferências.
pub fn devices() -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(""), tr("Escolha um dispositivo"))];
    let Some(app) = crate::app::current() else { return found };
    let state = app.state.borrow();
    let devices = state.player().devices;
    found.extend(devices.iter().filter(|d| endpoint(&d.id).is_some()).map(|d| (d.id.clone().into(), d.name.clone())));
    let saved = state.settings.text("monitor_output_device_id");
    if !saved.is_empty() && !found.iter().any(|(id, _)| id == saved) {
        found.push((saved.into(), tr!("Dispositivo salvo indisponível — {device}", device = saved)));
    }
    found
}

impl App {
    /// Põe a cópia de acordo com as preferências.
    pub fn refresh_monitor(&self) {
        let (on, source, target, volume) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            (
                is_on(&state),
                state.output_device(),
                settings.text("monitor_output_device_id").to_owned(),
                state.monitor_volume,
            )
        };
        let mut slot = self.monitor.0.borrow_mut();
        if !on {
            slot.take();
            return;
        }
        if let Some(copying) = &*slot
            && (copying.source == source && copying.target == target)
        {
            copying.volume.store(volume, Ordering::Relaxed);
            return;
        }
        let copying = Copying {
            source: source.clone(),
            target: target.clone(),
            volume: Arc::new(AtomicI64::new(volume)),
            stop: Arc::default(),
        };
        // A antiga para antes de a nova abrir os dispositivos.
        slot.take();
        platform::start(source, target, copying.volume.clone(), copying.stop.clone());
        *slot = Some(copying);
    }

    pub fn stop_monitor(&self) {
        self.monitor.0.take();
    }

    pub fn change_broadcast_volume(&self, delta: i64) {
        let volume = {
            let state = self.state.borrow();
            if !is_on(&state) {
                return;
            }
            (state.settings.int("broadcast_volume") + delta).clamp(0, 100)
        };
        self.set_setting("broadcast_volume", volume);
        self.apply_volume();
        self.announce(tr!("Volume da transmissão: {volume}%.", volume = volume), Notice::Playback);
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn tell(stop: &AtomicBool, text: String) {
    if !stop.load(Ordering::SeqCst) {
        crate::app::post(move |app| {
            app.status(&text);
            app.announce(text, Notice::Playback);
        });
    }
}

/// Multiplica amostras de ponto flutuante de 32 bits pelo volume, 0 a 100.
#[cfg_attr(not(windows), allow(dead_code))]
fn with_volume(data: &mut [u8], volume: i64) {
    if volume >= 100 {
        return;
    }
    let gain = volume.max(0) as f32 / 100.0;
    for bytes in data.as_chunks_mut::<4>().0 {
        *bytes = (f32::from_le_bytes(*bytes) * gain).to_le_bytes();
    }
}

#[cfg(windows)]
mod platform {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use keytune_core::i18n::tr;
    use wasapi::{DeviceEnumerator, Direction, Role, SampleType, StreamMode, WasapiError, WaveFormat};

    use super::{endpoint, tell, with_volume};

    const RATE: usize = 48_000;
    /// Quanto som espera antes de tocar: cobre as falhas de tempo do Windows.
    const CUSHION_MS: usize = 40;
    /// Acima disto a cópia ficou para trás, e o excesso é descartado.
    const MOST_MS: usize = 150;
    const RETRY: Duration = Duration::from_secs(2);

    /// O que falhou, como a pessoa ouve.
    struct Problem(&'static str);

    const SOURCE_MISSING: &str =
        "Saída de transmissão indisponível para a monitoração. Confira o dispositivo de áudio.";
    const TARGET_MISSING: &str = "Saída de monitoração indisponível. Confira a conexão do fone ou das caixas.";
    const NOT_CAPTURED: &str = "Não foi possível capturar o áudio da saída de transmissão.";
    const SAME_DEVICE: &str = "A monitoração e a transmissão precisam usar dispositivos diferentes.";

    /// O id do dispositivo padrão de reprodução, o mesmo papel que o MPV usa.
    pub fn default_id() -> Option<String> {
        let devices = DeviceEnumerator::new().ok()?;
        let device = devices.get_default_device_for_role(Direction::Render, Role::Multimedia).ok()?;
        device.get_id().ok()
    }

    pub fn start(source: String, target: String, volume: Arc<AtomicI64>, stop: Arc<AtomicBool>) {
        let work = move || {
            let mut failing = false;
            while !stop.load(Ordering::SeqCst) {
                let _ = wasapi::initialize_mta();
                let recovered = || tell(&stop, tr("Monitoração retomada."));
                let result = copy(&source, &target, &volume, &stop, || {
                    if std::mem::take(&mut failing) {
                        recovered();
                    }
                });
                // SAFETY: `copy` já soltou tudo o que abriu nesta thread.
                unsafe { wasapi::deinitialize() };
                if let Err(Problem(text)) = result {
                    // Um aviso por queda; as tentativas seguintes são em silêncio.
                    if !std::mem::replace(&mut failing, true) {
                        tell(&stop, tr(text));
                    }
                    let wait = Instant::now();
                    while wait.elapsed() < RETRY && !stop.load(Ordering::SeqCst) {
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        };
        let _ = thread::Builder::new().name("keytune-monitor".into()).spawn(work);
    }

    /// Copia até parar, falhar ou o dispositivo padrão mudar.
    fn copy(
        source: &str,
        target: &str,
        volume: &AtomicI64,
        stop: &AtomicBool,
        mut started: impl FnMut(),
    ) -> Result<(), Problem> {
        let missing_source = |_: WasapiError| Problem(SOURCE_MISSING);
        let missing_target = |_: WasapiError| Problem(TARGET_MISSING);
        let not_captured = |_: WasapiError| Problem(NOT_CAPTURED);
        let devices = DeviceEnumerator::new().map_err(missing_source)?;
        // O mesmo papel de "dispositivo padrão" que o MPV usa.
        let default_id = || {
            let device = devices.get_default_device_for_role(Direction::Render, Role::Multimedia)?;
            device.get_id()
        };
        let follows_default = source.is_empty();
        let source_id = if follows_default {
            default_id().map_err(missing_source)?
        } else {
            source.trim_start_matches("wasapi/").to_owned()
        };
        let full = |id: &str| if id.starts_with("{0.0.") { id.to_owned() } else { format!("{{0.0.0.00000000}}.{id}") };
        let target_endpoint = endpoint(target).ok_or(Problem(TARGET_MISSING))?;
        if endpoint(&format!("wasapi/{source_id}")).as_deref() == Some(target_endpoint.as_str()) {
            return Err(Problem(SAME_DEVICE));
        }
        let format = WaveFormat::new(32, 32, SampleType::Float, RATE, 2, None);
        let frame = format.get_blockalign() as usize;
        let mode = |ms: i64| StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: ms * 10_000 };

        let device = devices.get_device(&full(&source_id)).map_err(missing_source)?;
        let mut capture = device.get_iaudioclient().map_err(not_captured)?;
        capture.initialize_client(&format, Direction::Capture, mode(200), None).map_err(not_captured)?;
        let captured = capture.get_audiocaptureclient().map_err(not_captured)?;

        let device = devices.get_device(&full(&target_endpoint)).map_err(missing_target)?;
        let mut render = device.get_iaudioclient().map_err(missing_target)?;
        render.initialize_client(&format, Direction::Render, mode(200), None).map_err(missing_target)?;
        let rendered = render.get_audiorenderclient().map_err(missing_target)?;

        capture.start_stream().map_err(not_captured)?;
        render.start_stream().map_err(missing_target)?;
        started();
        let bytes = |ms: usize| RATE * ms / 1000 * frame;
        let mut queue: VecDeque<u8> = VecDeque::new();
        // Junta um pouco antes de tocar, e de novo sempre que o som acabar.
        let mut filling = true;
        let mut checked = Instant::now();
        while !stop.load(Ordering::SeqCst) {
            while captured.get_next_packet_size().map_err(not_captured)?.unwrap_or(0) > 0 {
                captured.read_from_device_to_deque(&mut queue).map_err(not_captured)?;
            }
            let waiting = render.get_current_padding().map_err(missing_target)? as usize * frame;
            if waiting + queue.len() > bytes(MOST_MS) {
                let extra = (waiting + queue.len() - bytes(CUSHION_MS)).min(queue.len());
                queue.drain(..extra / frame * frame);
            }
            if waiting == 0 && queue.len() < bytes(CUSHION_MS) {
                filling = true;
            }
            if filling && queue.len() >= bytes(CUSHION_MS) {
                filling = false;
            }
            if !filling {
                let space = render.get_available_space_in_frames().map_err(missing_target)? as usize * frame;
                let count = space.min(queue.len()) / frame * frame;
                let mut block: Vec<u8> = queue.drain(..count).collect();
                with_volume(&mut block, volume.load(Ordering::Relaxed));
                rendered.write_to_device(&block, None).map_err(missing_target)?;
            }
            if follows_default && checked.elapsed() > Duration::from_millis(500) {
                checked = Instant::now();
                if default_id().is_ok_and(|id| id != source_id) {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        let _ = (capture.stop_stream(), render.stop_stream());
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicI64};

    pub fn default_id() -> Option<String> {
        None
    }

    pub fn start(_source: String, _target: String, _volume: Arc<AtomicI64>, _stop: Arc<AtomicBool>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_devices_and_scales_samples() {
        assert_eq!(endpoint("wasapi/{0.0.0.00000000}.{AB}"), endpoint("wasapi/{ab}"));
        assert_eq!((endpoint("auto"), endpoint("wasapi/")), (None, None));
        let mut data: Vec<u8> = [0.5f32, -1.0].iter().flat_map(|sample| sample.to_le_bytes()).collect();
        with_volume(&mut data, 50);
        assert_eq!(data[..4], 0.25f32.to_le_bytes());
        assert_eq!(data[4..], (-0.5f32).to_le_bytes());
        let same = data.clone();
        with_volume(&mut data, 100);
        assert_eq!(data, same);
    }
}
