//! Os sons curtos de aviso, os mesmos arquivos da versão em Python.
//!
//! Tocam pelo Windows, fora do MPV, para não mexer na mídia. Em outros sistemas
//! simplesmente não há som.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_tasks::ffmpeg::Ffmpeg;

use crate::app::{App, focused_row};
use wxdragon::prelude::ListCtrl;

macro_rules! sounds {
    ($($id:ident, $file:literal, $label:literal;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Sound { $($id),+ }

        impl Sound {
            pub const fn id(self) -> &'static str {
                match self { $(Self::$id => $file),+ }
            }

            fn data(self) -> &'static [u8] {
                match self {
                    $(Self::$id => include_bytes!(
                        concat!("../../../../src/player/interface_sounds/sounds/", $file, ".wav")
                    )),+
                }
            }
        }

        const ALL: &[Sound] = &[$(Sound::$id),+];

        /// Os que esta versão toca, para a pessoa ligar e desligar: o nome gravado e o texto.
        pub const ITEMS: &[(&str, &str)] = &[$(($file, $label)),+];
    };
}

sounds! {
    AppOpened, "app_opened", "KeyTune aberto";
    AppClosed, "app_closed", "KeyTune fechado";
    ChatMessage, "chat_message", "Chat ao vivo: mensagem nova";
    ChatMention, "chat_mention", "Chat ao vivo: mensagem que cita o seu nome";
    ChatPaid, "chat_paid", "Chat ao vivo: mensagem paga";
    ChatSent, "chat_sent", "Chat ao vivo: mensagem enviada";
    ChatEnded, "chat_ended", "Chat ao vivo: chat encerrado";
    Notification, "notification", "Notificação nova do YouTube";
    Like, "like", "Curtir";
    Unlike, "unlike", "Remover a curtida ou não gostei";
    Success, "success", "Ação da conta que deu certo";
    Failure, "failure", "Ação que falhou";
    ListEdge, "list_edge", "Fim ou começo da lista";
    Open, "open", "Pasta ou lista aberta";
    Back, "back", "Volta à pasta ou lista anterior";
    Loading, "loading", "Mais itens sendo carregados";
    SegmentSkipped, "segment_skipped", "Trecho do SponsorBlock pulado";
    TabOpened, "tab_opened", "Aba aberta";
    TabClosed, "tab_closed", "Aba fechada";
    QueueAdded, "queue_added", "Item posto na fila";
    QueueRemoved, "queue_removed", "Item tirado da fila";
    DownloadDone, "download_done", "Download concluído";
    TimerWarning, "timer_warning", "Aviso do temporizador";
    Question, "question", "Pergunta de confirmação";
    Welcome, "welcome", "Tela de boas-vindas";
    UpdateAvailable, "update_available", "Atualização nova do KeyTune";
}

/// Acima disto os sons seguintes são esquecidos: segurar uma tecla não os empilha.
const MAX_PLAYING: usize = 4;
/// O mesmo som pedido de novo antes disto só tocaria em dobro.
const REPEAT_GUARD: Duration = Duration::from_millis(80);

/// Um aviso é curto: o que passar disto é cortado.
const MAX_SECONDS: u64 = 5;
/// O que a saída leva para abrir, somado ao fim do som (`_OUTPUT_LATENCY_SECONDS` do Python).
const OUTPUT_LATENCY: Duration = Duration::from_millis(150);
/// Quanto a saída espera pelo som de despedida, no máximo (`wait_until_played(limit_seconds=4.0)`).
pub const GOODBYE_LIMIT: Duration = Duration::from_secs(4);

static PLAYING: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static LAST: RefCell<HashMap<Sound, Instant>> = RefCell::default();
}

/// Um WAV de 16 bits aberto.
#[derive(Debug, Clone, PartialEq)]
struct Wave {
    channels: u16,
    rate: u32,
    samples: Vec<i16>,
}

impl Wave {
    fn parse(data: &[u8]) -> Option<Self> {
        let short = |at: usize| Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?));
        let long = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
        if data.get(..4)? != b"RIFF" || data.get(8..12)? != b"WAVE" {
            return None;
        }
        let (mut at, mut format) = (12, None);
        loop {
            let (name, size) = (data.get(at..at + 4)?, long(at + 4)? as usize);
            let body = at + 8;
            match name {
                b"fmt " if short(body)? == 1 && short(body + 14)? == 16 => {
                    format = Some((short(body + 2)?, long(body + 4)?));
                }
                b"fmt " => return None,
                b"data" => {
                    let (channels, rate) = format.filter(|(channels, rate)| *channels > 0 && *rate > 0)?;
                    // Um tamanho maior que o arquivo vale até o fim dele.
                    let bytes = data.get(body..(body.saturating_add(size)).min(data.len()))?;
                    let samples = bytes.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
                    return Some(Self { channels, rate, samples });
                }
                _ => {}
            }
            // Cada bloco começa num endereço par.
            at = body.checked_add(size)?.checked_add(size % 2)?;
        }
    }

    /// Leva o som à intensidade comum e ao volume, sem estourar.
    fn at_volume(mut self, volume: i64) -> Self {
        let peak = self.samples.iter().map(|sample| f64::from(*sample).abs()).fold(0.0, f64::max);
        if peak == 0.0 {
            return self;
        }
        // O silêncio e a cauda ficam fora da média.
        let loud: Vec<f64> = self.samples.iter().map(|s| f64::from(*s)).filter(|s| s.abs() >= peak * 0.05).collect();
        let level = (loud.iter().map(|sample| sample * sample).sum::<f64>() / loud.len() as f64).sqrt();
        // Ao quadrado, como o ouvido percebe.
        let volume = (volume.clamp(0, 100) as f64 / 100.0).powi(2);
        let gain = (0.1 * 32768.0 / level).min(29_000.0 / peak) * volume;
        for sample in &mut self.samples {
            *sample = (f64::from(*sample) * gain).round().clamp(-32768.0, 32767.0) as i16;
        }
        self
    }

    fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(self.channels) / f64::from(self.rate))
    }

    /// Quanto vale esperar por este som para ele soar inteiro: o que ele dura e a abertura da saída.
    fn time_to_finish(&self) -> Duration {
        self.duration() + OUTPUT_LATENCY
    }
}

/// O som que toca: o arquivo da pessoa, ou o original se ele sumiu ou não abre.
fn wave_to_play(stock: &[u8], custom: Option<&[u8]>) -> Option<Wave> {
    custom.and_then(Wave::parse).or_else(|| Wave::parse(stock))
}

/// Como [`wave_to_play`], lendo o arquivo da pessoa (`custom` vazio é o som original).
fn load_wave(stock: &[u8], custom: &str) -> Option<Wave> {
    let own = if custom.is_empty() { None } else { std::fs::read(custom).ok() };
    wave_to_play(stock, own.as_deref())
}

/// Quanto a saída ainda espera por um som que acaba em `ends_at`, sem passar de `limit`
/// (`seconds_until_played`): o programa que sai corta o som.
pub fn time_left(ends_at: Instant, now: Instant, limit: Duration) -> Duration {
    ends_at.saturating_duration_since(now).min(limit)
}

impl App {
    /// Toca um aviso, conforme as preferências, sem esperar ele acabar.
    /// Devolve quanto vale esperar para ele soar inteiro (a duração do som que vai tocar, o da
    /// pessoa se ela escolheu um, e a abertura da saída), ou zero se não vai tocar.
    pub fn play_sound(&self, sound: Sound) -> Duration {
        let (volume, custom) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            let off = settings.list("interface_sounds_disabled").iter().any(|name| name == sound.id());
            if off || !settings.bool("interface_sounds_enabled") {
                return Duration::ZERO;
            }
            let custom = settings.object("interface_sounds_custom");
            let custom = custom.get(sound.id()).and_then(|path| path.as_str()).unwrap_or_default().to_owned();
            (settings.int("interface_sounds_volume"), custom)
        };
        play(sound, volume, custom)
    }

    /// Avisa que a seta bateu no começo ou no fim. A tecla segue o caminho dela.
    pub fn play_edge_sound(&self, list: &ListCtrl, down: bool) {
        let count = usize::try_from(list.get_item_count()).unwrap_or(0);
        let edge = if down { count.saturating_sub(1) } else { 0 };
        if !self.key_held.get() && (count <= 1 || focused_row(list) == Some(edge)) {
            self.play_sound(Sound::ListEdge);
        }
    }
}

/// Toca o som `id` no volume dado, sem olhar se os sons estão ligados: é o exemplo que as
/// preferências dão ao ligar um deles ou ao apertar Ouvir. `custom` é o arquivo da pessoa
/// para ele, ou vazio para o som original. Devolve quanto vale esperar por ele, ou zero se não tocou.
pub fn preview_sound(id: &str, volume: i64, custom: &str) -> Duration {
    match ALL.iter().copied().find(|sound| sound.id() == id) {
        Some(sound) => play(sound, volume, custom.to_owned()),
        None => Duration::ZERO,
    }
}

/// A pasta dos sons que a pessoa escolheu.
fn custom_folder(storage: &Path) -> PathBuf {
    storage.join("interface_sounds")
}

/// Guarda o arquivo como WAV de 16 bits: vale mesmo se o original for movido.
pub fn import(storage: &Path, id: &str, source: &Path) -> Result<PathBuf, String> {
    let Some(sound) = ALL.iter().copied().find(|sound| sound.id() == id) else {
        return Err(tr("O arquivo escolhido não foi encontrado."));
    };
    if !source.is_file() {
        return Err(tr("O arquivo escolhido não foi encontrado."));
    }
    let folder = custom_folder(storage);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let target = folder.join(format!("{}-{time}.wav", sound.id()));
    let Some(ffmpeg) = Ffmpeg::find(storage) else {
        let wave = std::fs::read(source).ok().and_then(|data| Wave::parse(&data));
        let wave = wave.ok_or_else(|| tr("Sem o FFmpeg, só serve arquivo WAV de 16 bits."))?;
        if wave.duration() > Duration::from_secs(MAX_SECONDS) {
            return Err(tr!("Sem o FFmpeg, o som precisa ter até {seconds} segundos.", seconds = MAX_SECONDS));
        }
        std::fs::copy(source, &target).map_err(|error| error.to_string())?;
        return Ok(target);
    };
    // O silêncio do começo sai: um aviso tem de soar na hora.
    let trim = "silenceremove=start_periods=1:start_threshold=-50dB:start_silence=0.005";
    let mut command = keytune_net::youtube::command(&ffmpeg.ffmpeg());
    command.args(["-v", "error", "-nostdin", "-y", "-i"]).arg(source).args(["-af", trim, "-t"]);
    command.arg(MAX_SECONDS.to_string()).args(["-vn", "-ar", "44100", "-c:a", "pcm_s16le"]).arg(&target);
    let done = command.output().map_err(|_| tr("Não foi possível converter o arquivo escolhido."))?;
    let opens = std::fs::read(&target).is_ok_and(|data| Wave::parse(&data).is_some_and(|w| !w.samples.is_empty()));
    if done.status.success() && opens {
        return Ok(target);
    }
    let _ = std::fs::remove_file(&target);
    Err(tr("O arquivo escolhido não é um áudio que o KeyTune consiga usar."))
}

/// Apaga da pasta os arquivos que não são mais o som de nenhum aviso, como o Python faz ao
/// salvar. `kept` são os arquivos que valem: o que sobra da pasta não serve para nada.
pub fn remove_unused_custom_sounds(storage: &Path, kept: &[String]) {
    // No Windows o mesmo arquivo se escreve com / ou \\ e com letras maiúsculas ou minúsculas.
    let key = |path: &str| path.replace('\\', "/").to_lowercase();
    let kept: Vec<String> = kept.iter().filter(|path| !path.is_empty()).map(|path| key(path)).collect();
    let Ok(files) = std::fs::read_dir(custom_folder(storage)) else { return };
    for file in files.flatten().map(|file| file.path()) {
        let is_wave = file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("wav"));
        if is_wave && !kept.contains(&key(&file.to_string_lossy())) {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn play(sound: Sound, volume: i64, custom: String) -> Duration {
    let now = Instant::now();
    let repeated = LAST.with(|last| {
        let before = last.borrow_mut().insert(sound, now);
        before.is_some_and(|before| now - before < REPEAT_GUARD)
    });
    if repeated || volume <= 0 || std::env::var_os("KEYTUNE_SILENT_INTERFACE_SOUNDS").is_some() {
        return Duration::ZERO;
    }
    // Para os testes automáticos.
    if std::env::var_os("KEYTUNE_PRINT_SPEECH").is_some() {
        eprintln!("SOM: {}", sound.id());
    }
    // Um arquivo da pessoa que sumiu ou não abre dá lugar ao som original. Quanto a saída espera
    // vem do som que de fato toca, como no Python (`sound_seconds(data)`).
    let Some(wave) = load_wave(sound.data(), &custom) else { return Duration::ZERO };
    let wait = wave.time_to_finish();
    if PLAYING.fetch_add(1, Ordering::SeqCst) >= MAX_PLAYING {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
        return Duration::ZERO;
    }
    let started = std::thread::Builder::new().name("keytune-aviso".into()).spawn(move || {
        platform::play(&wave.at_volume(volume));
        PLAYING.fetch_sub(1, Ordering::SeqCst);
    });
    if started.is_err() {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
        return Duration::ZERO;
    }
    if cfg!(windows) { wait } else { Duration::ZERO }
}

#[cfg(windows)]
mod platform {
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use std::time::Duration;

    use windows_sys::Win32::Media::Audio::{
        CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose,
        waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
    };

    use super::Wave;

    /// Toca até o fim, nesta thread.
    pub fn play(wave: &Wave) {
        let align = wave.channels * 2;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: wave.channels,
            nSamplesPerSec: wave.rate,
            nAvgBytesPerSec: wave.rate * u32::from(align),
            nBlockAlign: align,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut samples = wave.samples.clone();
        let limit = wave.duration() + Duration::from_secs(1);
        // SAFETY: o cabeçalho e as amostras vivem até depois de `waveOutReset`,
        // que devolve os dois antes de a saída fechar.
        unsafe {
            let mut output: HWAVEOUT = null_mut();
            if waveOutOpen(&mut output, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) != 0 {
                return;
            }
            let mut header: WAVEHDR = zeroed();
            header.lpData = samples.as_mut_ptr().cast();
            header.dwBufferLength = (samples.len() * 2) as u32;
            let size = size_of::<WAVEHDR>() as u32;
            if waveOutPrepareHeader(output, &mut header, size) == 0 {
                if waveOutWrite(output, &mut header, size) == 0 {
                    let start = std::time::Instant::now();
                    // Quem muda a marca é o Windows, de outra thread.
                    while std::ptr::read_volatile(&raw const header.dwFlags) & WHDR_DONE == 0 && start.elapsed() < limit
                    {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                waveOutReset(output);
                waveOutUnprepareHeader(output, &mut header, size);
            }
            waveOutClose(output);
        }
        drop(samples);
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn play(_wave: &super::Wave) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_opens_and_has_the_common_level() {
        for (id, _) in ITEMS {
            assert!(keytune_core::settings::INTERFACE_SOUNDS.contains(id), "{id}");
        }
        for sound in [Sound::AppOpened, Sound::Question, Sound::ListEdge, Sound::DownloadDone] {
            let wave = Wave::parse(sound.data()).unwrap();
            assert!(wave.duration() > Duration::from_millis(20) && wave.duration() < Duration::from_secs(5));
            let peak = |wave: &Wave| wave.samples.iter().map(|s| i32::from(*s).abs()).max().unwrap();
            let (loud, quiet) = (peak(&wave.clone().at_volume(100)), peak(&wave.clone().at_volume(50)));
            assert!(loud <= 29_001 && (loud / 4 - quiet).abs() <= 1, "{sound:?}: {loud} {quiet}");
            assert!(peak(&wave.at_volume(0)) == 0);
        }
        assert!(Wave::parse(b"RIFF").is_none() && Wave::parse(&[0; 64]).is_none());
        let mut broken = Sound::Open.data().to_vec();
        broken[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Wave::parse(&broken).is_none());
    }

    /// Um WAV mono de 16 bits e 8000 amostras por segundo, em silêncio, com `samples` amostras.
    fn silent_wave(samples: u32) -> Vec<u8> {
        let size = samples * 2;
        let mut data = b"RIFF".to_vec();
        data.extend((36 + size).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes());
        data.extend([1, 0, 1, 0]);
        data.extend(8000u32.to_le_bytes());
        data.extend(16_000u32.to_le_bytes());
        data.extend([2, 0, 16, 0]);
        data.extend(b"data");
        data.extend(size.to_le_bytes());
        data.extend(std::iter::repeat_n(0u8, size as usize));
        data
    }

    #[test]
    fn the_wait_comes_from_the_sound_that_plays_and_includes_the_output_latency() {
        let stock = silent_wave(8000);
        let long = silent_wave(24_000);
        // O som da pessoa, mais longo que o original, é o que a saída espera.
        let own = wave_to_play(&stock, Some(&long)).unwrap();
        assert_eq!(own.duration(), Duration::from_secs(3));
        assert_eq!(own.time_to_finish(), Duration::from_millis(3150));
        // Sem arquivo da pessoa, ou com um que não abre, vale o original.
        for custom in [None, Some(&b"nao e um wav"[..]), Some(&b""[..])] {
            let wave = wave_to_play(&stock, custom).unwrap();
            assert_eq!(wave.time_to_finish(), Duration::from_millis(1150), "{custom:?}");
        }
        assert!(wave_to_play(b"tambem nao", Some(b"nem este")).is_none());
    }

    #[test]
    fn the_custom_file_is_read_from_disk_and_a_missing_one_gives_way_to_the_original() {
        let folder = tempfile::tempdir().unwrap();
        let stock = silent_wave(8000);
        let file = folder.path().join("despedida.wav");
        std::fs::write(&file, silent_wave(16_000)).unwrap();
        let own = load_wave(&stock, &file.to_string_lossy()).unwrap();
        assert_eq!(own.duration(), Duration::from_secs(2));
        let missing = folder.path().join("sumiu.wav");
        assert_eq!(load_wave(&stock, &missing.to_string_lossy()).unwrap().duration(), Duration::from_secs(1));
        assert_eq!(load_wave(&stock, "").unwrap().duration(), Duration::from_secs(1));
        // O som que vem com o programa abre, e o da despedida cabe no limite da saída.
        let closing = load_wave(Sound::AppClosed.data(), "").unwrap();
        assert!(closing.time_to_finish() < GOODBYE_LIMIT);
    }

    #[test]
    fn the_exit_waits_for_the_sound_but_never_more_than_the_limit() {
        let now = Instant::now();
        let after = |seconds: f64| now + Duration::from_secs_f64(seconds);
        assert_eq!(time_left(after(1.5), now, GOODBYE_LIMIT), Duration::from_millis(1500));
        // Um som de 5 segundos espera os mesmos 4 do Python.
        assert_eq!(time_left(after(5.15), now, GOODBYE_LIMIT), Duration::from_secs(4));
        // Se o som já acabou, não espera.
        assert_eq!(time_left(now, after(2.0), GOODBYE_LIMIT), Duration::ZERO);
    }

    #[test]
    fn unused_custom_sound_files_are_removed_and_the_used_ones_stay() {
        let storage = tempfile::tempdir().unwrap();
        let folder = custom_folder(storage.path());
        std::fs::create_dir_all(&folder).unwrap();
        let (used, old, other) = (folder.join("like-1.wav"), folder.join("like-0.wav"), folder.join("nota.txt"));
        for file in [&used, &old, &other] {
            std::fs::write(file, b"x").unwrap();
        }
        // O caminho gravado pode vir com a barra ou as letras de outro jeito.
        let saved = used.to_string_lossy().replace('\\', "/").to_uppercase();
        remove_unused_custom_sounds(storage.path(), &[saved, String::new()]);
        assert!(used.exists() && !old.exists() && other.exists());
        // Sem a pasta, não há o que fazer.
        remove_unused_custom_sounds(&storage.path().join("nada"), &[]);
    }

    #[test]
    fn a_missing_file_cannot_become_a_custom_sound() {
        let storage = tempfile::tempdir().unwrap();
        let found = import(storage.path(), "like", &storage.path().join("nada.wav"));
        assert_eq!(found.unwrap_err(), "O arquivo escolhido não foi encontrado.");
        assert!(import(storage.path(), "desconhecido", storage.path()).is_err());
        assert_eq!(preview_sound("desconhecido", 50, ""), Duration::ZERO);
    }
}
