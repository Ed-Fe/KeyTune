//! O locutor da KeyTune FM: fala o nome da faixa por cima do começo da música.
//!
//! A música entra, abaixa aos poucos enquanto a voz fala e volta. O volume
//! escolhido pela pessoa não muda. As vozes são as do Windows.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use keytune_audio::{Event, Media, Player, PlayerOptions};
use keytune_core::i18n::{self, tr};
use serde_json::Value;

use crate::app::{App, post};

/// O volume do MPV é cúbico: isto dá cerca de -11 dB, e a música segue audível.
const LOW: f64 = 0.65;
const LOWER: Duration = Duration::from_millis(900);
const RESTORE: Duration = Duration::from_millis(1800);
const STEP: Duration = Duration::from_millis(30);
/// A música entra primeiro.
const DELAY: Duration = Duration::from_millis(1200);
/// Uma fala que não termina não pode deixar a música abaixada.
const LONGEST: Duration = Duration::from_secs(60);

const WITH_ARTIST: [&str; 4] = [
    "Você está ouvindo {title}, de {artist}, na KeyTune FM.",
    "Na KeyTune FM: {title}, de {artist}.",
    "É {title}, de {artist}, aqui na KeyTune FM.",
    "{artist} apresenta {title}, na KeyTune FM.",
];
const TITLE_ONLY: [&str; 4] = [
    "Você está ouvindo {title}, na KeyTune FM.",
    "Na KeyTune FM: {title}.",
    "É {title}, aqui na KeyTune FM.",
    "Agora, {title}, na KeyTune FM.",
];

#[derive(Default)]
pub struct Announcer {
    /// Cada faixa nova, pausa ou parada invalida a fala anterior.
    turn: Arc<AtomicU64>,
    /// Quanto da música se ouve agora, de 0 a 1.
    gain: Cell<Gain>,
    variant: Cell<usize>,
}

#[derive(Clone, Copy)]
struct Gain(f64);

impl Default for Gain {
    fn default() -> Self {
        Self(1.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub id: String,
    pub name: String,
    /// O número do idioma principal no Windows: 0x16 é português.
    pub language: u16,
}

/// Como falar, conforme as preferências.
#[derive(Clone)]
pub struct Speech {
    engine: String,
    voice: String,
    rate: i64,
    volume: i64,
    device: String,
}

/// "Artista - Faixa" vira ("Faixa", "Artista"); outro nome fica só como título.
fn title_and_artist(label: &str) -> (String, String) {
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    for separator in [" — ", " – ", " - "] {
        if let Some((artist, title)) = label.split_once(separator)
            && !artist.trim().is_empty()
            && !title.trim().is_empty()
        {
            return (title.trim().to_owned(), artist.trim().to_owned());
        }
    }
    (label, String::new())
}

fn phrase(label: &str, variant: usize) -> String {
    let (title, artist) = title_and_artist(label);
    let phrases = if artist.is_empty() { TITLE_ONLY } else { WITH_ARTIST };
    i18n::fill(&tr(phrases[variant % phrases.len()]), &[("title", &title), ("artist", &artist)])
}

/// Os degraus de uma rampa, que começa e termina devagar.
fn ramp(start: f64, end: f64, duration: Duration) -> Vec<f64> {
    let steps = (duration.as_millis() / STEP.as_millis()).max(1) as u32;
    let level = |step: u32| {
        let progress = f64::from(step) / f64::from(steps);
        start + (end - start) * progress * progress * (3.0 - 2.0 * progress)
    };
    (1..=steps).map(level).collect()
}

const PEAK: f64 = 23_000.0;
const RATE: u32 = 22_050;

/// Corta o silêncio das pontas, iguala o pico e suaviza o começo e o fim.
fn polish(samples: &[i16], volume: i64) -> Option<Vec<i16>> {
    let loud = |sample: &i16| i32::from(*sample).abs() > 200;
    let (first, last) = (samples.iter().position(loud)?, samples.iter().rposition(loud)?);
    let margin = RATE as usize / 20;
    let samples = &samples[first.saturating_sub(margin)..(last + margin).min(samples.len())];
    let peak = samples.iter().map(|sample| f64::from(*sample).abs()).fold(1.0, f64::max);
    // O ouvido percebe volume em escala logarítmica; ao quadrado, 50 soa como metade.
    let gain = PEAK / peak * (volume.clamp(10, 100) as f64 / 100.0).powi(2);
    let (fade_in, fade_out) = (f64::from(RATE) * 0.03, f64::from(RATE) * 0.15);
    let total = samples.len();
    let shape = |(index, sample): (usize, &i16)| {
        let edge = ((index + 1) as f64 / fade_in).min((total - index) as f64 / fade_out).min(1.0);
        (f64::from(*sample) * gain * edge).clamp(-32768.0, 32767.0) as i16
    };
    Some(samples.iter().enumerate().map(shape).collect())
}

fn wav(samples: &[i16]) -> Vec<u8> {
    let size = (samples.len() * 2) as u32;
    let mut data = Vec::with_capacity(44 + samples.len() * 2);
    data.extend(b"RIFF");
    data.extend((36 + size).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16u32.to_le_bytes());
    data.extend([1u16, 1].iter().flat_map(|value| value.to_le_bytes()));
    data.extend(RATE.to_le_bytes());
    data.extend((RATE * 2).to_le_bytes());
    data.extend([2u16, 16].iter().flat_map(|value| value.to_le_bytes()));
    data.extend(b"data");
    data.extend(size.to_le_bytes());
    data.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    data
}

#[cfg_attr(not(windows), allow(dead_code))]
fn language() -> u16 {
    match i18n::language().split(['_', '-']).next() {
        Some("en") => 0x09,
        Some("es") => 0x0A,
        _ => 0x16,
    }
}

/// A voz automática: a melhor do idioma. A Maria só entra se for a única.
#[cfg_attr(not(windows), allow(dead_code))]
fn pick(voices: &[Voice], language: u16) -> Option<&Voice> {
    let same = || voices.iter().filter(|voice| voice.language == language);
    same().find(|voice| !voice.name.to_lowercase().contains("maria")).or_else(|| same().next()).or(voices.first())
}

/// O arquivo temporário da fala. Some ao fim dela.
struct SpeechFile(PathBuf);

impl Drop for SpeechFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn synthesize(text: &str, speech: &Speech) -> Option<SpeechFile> {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let samples = platform::speak(text, &speech.engine, &speech.voice, speech.rate)?;
    let samples = polish(&samples, speech.volume)?;
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("keytune-locutor-{}-{number}.wav", std::process::id()));
    std::fs::write(&path, wav(&samples)).ok()?;
    Some(SpeechFile(path))
}

/// Toca até o fim, ou até `cancelled`.
fn play(path: &Path, device: &str, cancelled: impl Fn() -> bool) {
    let (done, finished) = channel();
    let options = PlayerOptions { video: false, output_device: device.to_owned(), window: None };
    let failed = done.clone();
    let player = Player::spawn(
        crate::playback::open_mpv,
        options,
        move |ready| {
            if ready.is_err() {
                let _ = failed.send(());
            }
        },
        move |event| {
            if matches!(event, Event::Ended { .. } | Event::Failed { .. }) {
                let _ = done.send(());
            }
        },
    );
    player.load(Media::new(path.to_string_lossy()), 0, false);
    let start = std::time::Instant::now();
    while !cancelled() && start.elapsed() < LONGEST {
        if finished.recv_timeout(Duration::from_millis(50)).is_ok() {
            // O fim do arquivo chega antes do fim do som que já está na saída.
            thread::sleep(Duration::from_millis(300));
            break;
        }
    }
}

pub fn engines() -> Vec<(Value, String)> {
    crate::preferences::options(&[("onecore", "Vozes do Windows 10 e 11 (OneCore)"), ("sapi5", "Vozes SAPI 5")])
}

static VOICES: OnceLock<Vec<Voice>> = OnceLock::new();
/// Se a lista de vozes já começou a ser feita.
static LISTING: AtomicBool = AtomicBool::new(false);

/// O Windows demora a listar as vozes. A lista é feita uma vez, e fora da tela.
fn list_voices() -> Vec<Voice> {
    ["onecore", "sapi5"].into_iter().flat_map(platform::voices).collect()
}

/// As vozes, se a lista já ficou pronta. Nunca espera por ela: quem está na tela não pode
/// esperar pelo Windows, nem por outra thread que esteja fazendo a lista. Se ninguém a pediu
/// ainda, o pedido sai agora.
fn known_voices() -> Option<&'static [Voice]> {
    let ready = VOICES.get().map(Vec::as_slice);
    if ready.is_none() {
        warm_up();
    }
    ready
}

pub fn warm_up() {
    if VOICES.get().is_some() || LISTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = thread::Builder::new().name("keytune-vozes".into()).spawn(|| {
        VOICES.get_or_init(list_voices);
    });
    if started.is_err() {
        LISTING.store(false, Ordering::SeqCst);
    }
}

/// A automática e as vozes dos dois motores. Com a lista ainda por fazer, só a voz que já está
/// escolhida entra além da automática: abrir as preferências agora e salvar não pode apagá-la.
fn voice_options(known: Option<&[Voice]>, saved: &str) -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(""), tr("Automática"))];
    match known {
        Some(known) => found.extend(known.iter().map(|voice| (Value::from(voice.id.as_str()), voice.name.clone()))),
        None if !saved.is_empty() => found.push((Value::from(saved), saved.to_owned())),
        None => {}
    }
    found
}

/// Todas as vozes, dos dois motores: a escolhida manda no motor.
pub fn voices() -> Vec<(Value, String)> {
    let saved = crate::app::current()
        .and_then(|app| app.state.try_borrow().ok().map(|state| state.settings.text("announcer_voice_id").to_owned()))
        .unwrap_or_default();
    voice_options(known_voices(), &saved)
}

impl App {
    fn speech(&self) -> Speech {
        let state = self.state.borrow();
        let settings = &state.settings;
        Speech {
            engine: settings.text("announcer_engine").to_owned(),
            voice: settings.text("announcer_voice_id").to_owned(),
            rate: settings.int("announcer_rate"),
            volume: settings.int("announcer_volume"),
            device: state.output_device(),
        }
    }

    /// O volume que sai de verdade: o da pessoa, mais baixo enquanto o locutor fala.
    pub fn apply_volume(&self) {
        let mut state = self.state.borrow_mut();
        let volume = crate::monitor::output_volume(&state);
        if let Some(deck) = &mut state.deck {
            deck.set_volume(volume);
        }
    }

    fn set_announcer_gain(&self, gain: f64) {
        self.announcer.gain.set(Gain(gain));
        if let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.set_gain(gain);
        }
    }

    /// Uma faixa começou. `wait` é o que falta para ela tocar sozinha.
    pub fn announce_track(self: &Rc<Self>, wait: Duration) {
        self.silence_announcer();
        self.restore_after_announcer();
        let label = {
            let state = self.state.borrow();
            let player = state.player();
            if !state.settings.bool("announcer_mode_enabled") || player.paused {
                return;
            }
            state.playing().current_label().unwrap_or_default().to_owned()
        };
        if label.trim().is_empty() {
            return;
        }
        let variant = self.announcer.variant.get();
        self.announcer.variant.set(variant.wrapping_add(1));
        let text = phrase(&label, variant);
        let speech = self.speech();
        let (turn, mine) = (self.announcer.turn.clone(), self.announcer.turn.load(Ordering::SeqCst));
        let work = move || {
            let stale = || turn.load(Ordering::SeqCst) != mine;
            let Some(file) = synthesize(&text, &speech) else { return };
            thread::sleep(wait + DELAY);
            let go = |start: f64, end: f64, duration: Duration| {
                for gain in ramp(start, end, duration) {
                    if stale() {
                        return;
                    }
                    let turn = turn.clone();
                    // Um degrau atrasado, de antes da faixa nova, não vale mais.
                    post(move |app| {
                        if turn.load(Ordering::SeqCst) == mine {
                            app.set_announcer_gain(gain);
                        }
                    });
                    thread::sleep(STEP);
                }
            };
            go(1.0, LOW, LOWER);
            if !stale() {
                play(&file.0, &speech.device, stale);
            }
            go(LOW, 1.0, RESTORE);
        };
        let _ = thread::Builder::new().name("keytune-locutor".into()).spawn(work);
    }

    /// Corta a fala. A música fica como está até a próxima faixa ou retomada.
    pub fn silence_announcer(&self) {
        self.announcer.turn.fetch_add(1, Ordering::SeqCst);
    }

    /// Depois de uma pausa no meio da fala, a música volta no volume cheio.
    pub fn restore_after_announcer(&self) {
        if self.announcer.gain.get().0 < 1.0 {
            self.silence_announcer();
            self.set_announcer_gain(1.0);
        }
    }

    /// O exemplo das preferências, com o que está gravado.
    pub fn preview_announcer(&self) {
        self.silence_announcer();
        self.restore_after_announcer();
        let speech = self.speech();
        let (turn, mine) = (self.announcer.turn.clone(), self.announcer.turn.load(Ordering::SeqCst));
        let text = tr("Você está ouvindo um exemplo, na KeyTune FM.");
        let work = move || {
            if let Some(file) = synthesize(&text, &speech) {
                play(&file.0, &speech.device, || turn.load(Ordering::SeqCst) != mine);
            }
        };
        let _ = thread::Builder::new().name("keytune-locutor".into()).spawn(work);
    }
}

#[cfg(windows)]
mod platform {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::Media::Audio::{WAVE_FORMAT_PCM, WAVEFORMATEX};
    use windows::Win32::Media::Speech::{
        ISpObjectToken, ISpObjectTokenCategory, ISpStream, ISpVoice, SPF_IS_NOT_XML, SpObjectTokenCategory, SpStream,
        SpVoice,
    };
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
        STREAM_SEEK_END, STREAM_SEEK_SET,
    };
    use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, Result, w};

    use super::{RATE, Voice, language, pick};

    /// Diz ao SAPI que o formato vem num `WAVEFORMATEX` (`SPDFID_WaveFormatEx`).
    const WAVE_FORMAT: GUID = GUID::from_u128(0xC31A_DBAE_527F_4FF5_A230_F62B_B61F_F70C);

    /// O COM desta thread, enquanto existir.
    struct Com(bool);

    impl Com {
        fn start() -> Self {
            // SAFETY: cada início que deu certo tem um fim, no `drop`.
            Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: os objetos desta thread já foram soltos.
                unsafe { CoUninitialize() };
            }
        }
    }

    fn owned(text: PWSTR) -> String {
        if text.is_null() {
            return String::new();
        }
        // SAFETY: o Windows devolve um texto terminado em zero, que é nosso para soltar.
        unsafe {
            let result = text.to_string().unwrap_or_default();
            CoTaskMemFree(Some(text.0.cast()));
            result
        }
    }

    fn tokens(engine: &str) -> Result<Vec<ISpObjectToken>> {
        let folder = if engine == "sapi5" { "Speech" } else { "Speech_OneCore" };
        let id = HSTRING::from(format!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\{folder}\\Voices"));
        // SAFETY: só chamadas do SAPI com argumentos que vivem até elas voltarem.
        unsafe {
            let category: ISpObjectTokenCategory = CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
            category.SetId(&id, false)?;
            let found = category.EnumTokens(PCWSTR::null(), PCWSTR::null())?;
            let mut count = 0;
            found.GetCount(&mut count)?;
            (0..count).map(|index| found.Item(index)).collect()
        }
    }

    fn describe(token: &ISpObjectToken) -> Result<Voice> {
        // SAFETY: como em `tokens`.
        unsafe {
            let language = token
                .OpenKey(w!("Attributes"))
                .and_then(|key| key.GetStringValue(w!("Language")))
                .map(owned)
                .unwrap_or_default();
            let language = u16::from_str_radix(language.split(';').next().unwrap_or_default().trim(), 16).unwrap_or(0);
            Ok(Voice {
                id: owned(token.GetId()?),
                name: owned(token.GetStringValue(PCWSTR::null())?),
                // Os dez bits de baixo são o idioma; o resto é o país.
                language: language & 0x3FF,
            })
        }
    }

    pub fn voices(engine: &str) -> Vec<Voice> {
        let _com = Com::start();
        tokens(engine).unwrap_or_default().iter().filter_map(|token| describe(token).ok()).collect()
    }

    /// As amostras da fala, de 16 bits, um canal.
    pub fn speak(text: &str, engine: &str, voice: &str, rate: i64) -> Option<Vec<i16>> {
        let _com = Com::start();
        let other = if engine == "sapi5" { "onecore" } else { "sapi5" };
        let engines = [engine, other].map(|engine| {
            let tokens = tokens(engine).unwrap_or_default();
            tokens.into_iter().filter_map(|token| Some((describe(&token).ok()?, token))).collect::<Vec<_>>()
        });
        let chosen = engines.iter().flatten().find(|(found, _)| found.id == voice);
        let token = match chosen {
            Some((_, token)) => token,
            None => {
                // Sem vozes no motor escolhido, vale o outro.
                let found = engines.iter().find(|found| !found.is_empty())?;
                let voices: Vec<Voice> = found.iter().map(|(voice, _)| voice.clone()).collect();
                let picked = pick(&voices, language())?;
                &found.iter().find(|(voice, _)| voice.id == picked.id)?.1
            }
        };
        record(text, token, rate).ok()
    }

    fn record(text: &str, token: &ISpObjectToken, rate: i64) -> Result<Vec<i16>> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: tudo o que é passado por ponteiro vive até a chamada voltar, e
        // `Speak` só volta com a fala inteira gravada.
        unsafe {
            let memory = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
            stream.SetBaseStream(&memory, &WAVE_FORMAT, &format)?;
            let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
            voice.SetVoice(token)?;
            voice.SetRate(rate.clamp(-10, 10) as i32)?;
            voice.SetOutput(&stream, false)?;
            // O nome da faixa é texto, nunca marcação.
            voice.Speak(&HSTRING::from(text), SPF_IS_NOT_XML.0 as u32, None)?;
            let mut size = 0;
            memory.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
            memory.Seek(0, STREAM_SEEK_SET, None)?;
            let mut data = vec![0u8; size as usize];
            let mut read = 0;
            memory.Read(data.as_mut_ptr().cast(), data.len() as u32, Some(&mut read)).ok()?;
            data.truncate(read as usize);
            Ok(data.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect())
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn voices(_engine: &str) -> Vec<super::Voice> {
        Vec::new()
    }

    /// Um tom no lugar da voz, para testar o resto fora do Windows.
    pub fn speak(_text: &str, _engine: &str, _voice: &str, _rate: i64) -> Option<Vec<i16>> {
        std::env::var_os("KEYTUNE_FAKE_VOICE")?;
        Some((0..22_050).map(|index| ((f64::from(index) * 0.1).sin() * 9000.0) as i16).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_ramps_and_voices() {
        assert_eq!(phrase("Ana  - Canção", 1), "Na KeyTune FM: Canção, de Ana.");
        assert_eq!(phrase("Canção", 5), "Na KeyTune FM: Canção.");
        // Chaves no nome da faixa não são preenchidas de novo.
        assert_eq!(phrase("{artist} - {title}", 1), "Na KeyTune FM: {title}, de {artist}.");
        let down = ramp(1.0, LOW, LOWER);
        assert!(down.len() == 30 && down.is_sorted_by(|a, b| a >= b) && (down[29] - LOW).abs() < 1e-9);
        let voice = |name: &str, language| Voice { id: name.into(), name: name.into(), language };
        let voices = [voice("David", 9), voice("Maria", 0x16), voice("Daniel", 0x16)];
        assert_eq!(pick(&voices, 0x16).unwrap().name, "Daniel");
        assert_eq!(pick(&voices[..2], 0x16).unwrap().name, "Maria");
        assert_eq!(pick(&voices, 0x0A).unwrap().name, "David");
    }

    #[test]
    fn the_voice_list_never_waits_and_never_loses_the_chosen_voice() {
        let ids = |options: Vec<(Value, String)>| -> Vec<String> {
            options.into_iter().map(|(id, _)| id.as_str().unwrap_or_default().to_owned()).collect()
        };
        // A lista ainda não ficou pronta: a automática e a voz escolhida, sem esperar por ninguém.
        assert_eq!(ids(voice_options(None, "")), [""]);
        assert_eq!(ids(voice_options(None, "Speech_OneCore\\Daniel")), ["", "Speech_OneCore\\Daniel"]);
        let known = [Voice { id: "a".into(), name: "A".into(), language: 0x16 }];
        assert_eq!(ids(voice_options(Some(&known), "outra")), ["", "a"]);
    }

    #[test]
    fn polishes_the_voice() {
        let mut samples = vec![0i16; 30_000];
        samples[10_000..20_000].fill(4000);
        let done = polish(&samples, 100).unwrap();
        assert!(done.len() < 13_000 && (i32::from(*done.iter().max().unwrap()) - 23_000).abs() < 10);
        assert!(polish(&[0; 100], 100).is_none());
        assert_eq!(wav(&done).len(), 44 + done.len() * 2);
    }
}
