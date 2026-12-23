//! Os sons curtos que avisam o que aconteceu: listas, abas, fila, curtidas e avisos.
//!
//! São os mesmos arquivos da versão em Python. Tocam pelo Windows, fora do MPV,
//! para não mexer na mídia; quando algo falha, simplesmente não há som.

use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::app::App;

macro_rules! sounds {
    ($($name:literal),* $(,)?) => {
        /// Os sons que esta versão já toca, com o arquivo de cada um.
        const FILES: &[(&str, &[u8])] = &[$((
            $name,
            include_bytes!(concat!("../../../../src/player/interface_sounds/sounds/", $name, ".wav")),
        )),*];
    };
}

sounds![
    "app_opened", "app_closed", "like", "unlike", "failure", "list_edge", "open", "back", "loading", "tab_opened",
    "tab_closed", "queue_added", "queue_removed", "download_done", "timer_warning", "question",
];

/// Todo som é levado a esta intensidade média: nenhum sai mais alto que o outro.
const TARGET_LEVEL: f64 = 0.1;
/// Abaixo desta fração do pico é silêncio ou cauda, e não entra na média.
const LEVEL_GATE: f64 = 0.05;
const PEAK_LIMIT: f64 = 29_000.0;
/// O mesmo som pedido de novo antes disto só tocaria em dobro.
const REPEAT_GUARD: Duration = Duration::from_millis(80);
/// O tempo que a saída leva para abrir, somado à espera pelo fim do som.
const OUTPUT_LATENCY: Duration = Duration::from_millis(150);
const MAX_WAIT: Duration = Duration::from_secs(4);

/// Um WAV de 16 bits já lido.
#[derive(Debug, Clone, PartialEq)]
struct Sound {
    channels: u16,
    rate: u32,
    samples: Vec<i16>,
}

impl Sound {
    fn duration(&self) -> Duration {
        let frames = self.samples.len() as f64 / f64::from(self.channels.max(1));
        Duration::from_secs_f64(frames / f64::from(self.rate.max(1)))
    }
}

fn read_wav(bytes: &[u8]) -> Option<Sound> {
    let number = |at: usize, size: usize| {
        let bytes = bytes.get(at..at + size)?;
        Some(bytes.iter().rev().fold(0u32, |total, byte| total << 8 | u32::from(*byte)))
    };
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut format) = (12, None);
    loop {
        let (id, length) = (bytes.get(at..at + 4)?, number(at + 4, 4)? as usize);
        let start = at + 8;
        if id == b"fmt " {
            // Só o PCM de 16 bits, como o que vem com o KeyTune.
            let plain = matches!(number(start, 2)?, 1 | 0xFFFE) && number(start + 14, 2)? == 16;
            format = plain.then_some((number(start + 2, 2)? as u16, number(start + 4, 4)?));
        } else if id == b"data" {
            let (channels, rate) = format?;
            let data = &bytes[start..bytes.len().min(start + length)];
            let samples = data.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
            return Some(Sound { channels, rate, samples });
        }
        at = start + length + length % 2;
    }
}

/// O ganho que leva o som à intensidade comum, sem estourar o pico.
fn level_gain(samples: &[i16]) -> f64 {
    let peak = samples.iter().map(|sample| f64::from(*sample).abs()).fold(0.0, f64::max);
    if peak == 0.0 {
        return 1.0;
    }
    let loud = samples.iter().map(|sample| f64::from(*sample)).filter(|sample| sample.abs() >= peak * LEVEL_GATE);
    let (total, count) = loud.fold((0.0, 0.0), |(total, count), sample| (total + sample * sample, count + 1.0));
    (TARGET_LEVEL * 32_768.0 / f64::sqrt(total / count)).min(PEAK_LIMIT / peak)
}

/// O som no volume pedido, de 0 a 100: ao quadrado, como o ouvido percebe.
fn at_volume(mut sound: Sound, volume: i64) -> Sound {
    let gain = level_gain(&sound.samples) * (volume.clamp(0, 100) as f64 / 100.0).powi(2);
    for sample in &mut sound.samples {
        *sample = (f64::from(*sample) * gain).round().clamp(-32_768.0, 32_767.0) as i16;
    }
    sound
}

#[derive(Default)]
struct Played {
    last: HashMap<String, Instant>,
    /// Quando o último som pedido acaba.
    ends: Option<Instant>,
}

fn played() -> &'static Mutex<Played> {
    static PLAYED: OnceLock<Mutex<Played>> = OnceLock::new();
    PLAYED.get_or_init(Mutex::default)
}

fn output() -> &'static Sender<Sound> {
    static OUTPUT: OnceLock<Sender<Sound>> = OnceLock::new();
    OUTPUT.get_or_init(|| {
        let (sender, inbox) = channel::<Sound>();
        // Sem a thread não há som, e o player segue funcionando.
        let _ = thread::Builder::new().name("keytune-sons".into()).spawn(move || platform::run(&inbox));
        sender
    })
}

pub fn exists(name: &str) -> bool {
    FILES.iter().any(|(known, _)| *known == name)
}

/// Toca `name` sem esperar. Um arquivo escolhido que sumiu dá lugar ao do KeyTune.
pub fn play(name: &str, volume: i64, custom: &str) {
    let chosen = (!custom.is_empty()).then(|| std::fs::read(custom).ok().and_then(|bytes| read_wav(&bytes))).flatten();
    let known = || FILES.iter().find(|(known, _)| *known == name).and_then(|(_, bytes)| read_wav(bytes));
    let Some(sound) = chosen.or_else(known).filter(|_| volume > 0) else { return };
    let now = Instant::now();
    {
        let mut played = played().lock().unwrap_or_else(PoisonError::into_inner);
        if played.last.get(name).is_some_and(|last| now - *last < REPEAT_GUARD) {
            return;
        }
        played.last.insert(name.to_owned(), now);
        played.ends = Some(now + sound.duration() + OUTPUT_LATENCY);
    }
    // Para os testes automáticos.
    if std::env::var_os("KEYTUNE_PRINT_SPEECH").is_some() {
        eprintln!("SOM: {name}");
    }
    if std::env::var_os("KEYTUNE_SILENT_INTERFACE_SOUNDS").is_none() {
        let _ = output().send(at_volume(sound, volume));
    }
}

/// Espera o último som acabar: o programa que sai corta o som.
pub fn wait_until_played() {
    let ends = played().lock().unwrap_or_else(PoisonError::into_inner).ends;
    let left = ends.map(|ends| ends.saturating_duration_since(Instant::now())).unwrap_or_default();
    if std::env::var_os("KEYTUNE_SILENT_INTERFACE_SOUNDS").is_none() {
        thread::sleep(left.min(MAX_WAIT));
    }
}

impl App {
    /// Toca um som de aviso, se a pessoa não o desligou.
    pub fn sound(&self, name: &str) {
        let Ok(state) = self.state.try_borrow() else { return };
        let settings = &state.settings;
        if settings.bool("interface_sounds_enabled")
            && !settings.list("interface_sounds_disabled").iter().any(|disabled| disabled == name)
        {
            let custom = settings.object("interface_sounds_custom");
            let custom = custom.get(name).and_then(serde_json::Value::as_str).unwrap_or_default();
            play(name, settings.int("interface_sounds_volume"), custom);
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::collections::VecDeque;
    use std::ptr::{null_mut, from_mut};
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Duration;

    use windows_sys::Win32::Media::Audio::{
        HWAVEOUT, WAVEFORMATEX, WAVEHDR, waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset,
        waveOutUnprepareHeader, waveOutWrite,
    };

    use super::Sound;

    const WAVE_MAPPER: u32 = u32::MAX;
    const WAVE_FORMAT_PCM: u16 = 1;
    const WHDR_DONE: u32 = 1;
    /// Sons demais ao mesmo tempo viram barulho: o mais antigo dá lugar ao novo.
    const MAX_VOICES: usize = 6;
    const REAP_EVERY: Duration = Duration::from_millis(250);
    const HEADER_SIZE: u32 = size_of::<WAVEHDR>() as u32;

    /// Um som tocando: a saída aberta para ele e a memória que o Windows lê.
    struct Voice {
        handle: HWAVEOUT,
        header: Box<WAVEHDR>,
        _samples: Vec<i16>,
    }

    impl Voice {
        fn start(sound: Sound) -> Option<Self> {
            let Sound { channels, rate, mut samples } = sound;
            let block = channels * 2;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM,
                nChannels: channels,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * u32::from(block),
                nBlockAlign: block,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let mut handle: HWAVEOUT = null_mut();
            // SAFETY: os ponteiros valem durante a chamada; sem função de retorno.
            if samples.is_empty() || unsafe { waveOutOpen(&mut handle, WAVE_MAPPER, &format, 0, 0, 0) } != 0 {
                return None;
            }
            let header = WAVEHDR {
                lpData: samples.as_mut_ptr().cast(),
                dwBufferLength: (samples.len() * 2) as u32,
                dwBytesRecorded: 0,
                dwUser: 0,
                dwFlags: 0,
                dwLoops: 0,
                lpNext: null_mut(),
                reserved: 0,
            };
            // Na pilha de `Voice` o cabeçalho mudaria de lugar; o Windows guarda o endereço.
            let mut voice = Self { handle, header: Box::new(header), _samples: samples };
            let header = from_mut(voice.header.as_mut());
            // SAFETY: o cabeçalho e as amostras vivem até `drop`, que antes para a saída.
            let started = unsafe {
                waveOutPrepareHeader(handle, header, HEADER_SIZE) == 0 && waveOutWrite(handle, header, HEADER_SIZE) == 0
            };
            started.then_some(voice)
        }

        fn is_done(&self) -> bool {
            // SAFETY: o Windows muda este campo de outra thread, por isso a leitura volátil.
            unsafe { (&raw const self.header.dwFlags).read_volatile() & WHDR_DONE != 0 }
        }
    }

    impl Drop for Voice {
        fn drop(&mut self) {
            // SAFETY: a saída foi aberta por `start`; depois de parada, o Windows larga a memória.
            unsafe {
                waveOutReset(self.handle);
                waveOutUnprepareHeader(self.handle, from_mut(self.header.as_mut()), HEADER_SIZE);
                waveOutClose(self.handle);
            }
        }
    }

    pub fn run(inbox: &Receiver<Sound>) {
        let mut voices: VecDeque<Voice> = VecDeque::new();
        loop {
            let next = if voices.is_empty() {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                inbox.recv_timeout(REAP_EVERY)
            };
            voices.retain(|voice| !voice.is_done());
            match next {
                Ok(sound) => {
                    while voices.len() >= MAX_VOICES {
                        voices.pop_front();
                    }
                    voices.extend(Voice::start(sound));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn run(inbox: &std::sync::mpsc::Receiver<super::Sound>) {
        inbox.iter().for_each(drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_opens_at_the_same_level() {
        for (name, bytes) in FILES {
            let sound = read_wav(bytes).unwrap_or_else(|| panic!("{name}"));
            assert!(!sound.duration().is_zero() && sound.duration() < Duration::from_secs(5), "{name}");
            let loudest = at_volume(sound.clone(), 100).samples.iter().map(|s| i32::from(*s).abs()).max();
            assert!(loudest.is_some_and(|peak| (1000..=29_001).contains(&peak)), "{name}: {loudest:?}");
            assert!(at_volume(sound, 0).samples.iter().all(|sample| *sample == 0));
            assert!(keytune_core::settings::INTERFACE_SOUNDS.contains(name), "{name}");
        }
        assert_eq!(read_wav(b"RIFF"), None);
    }
}
