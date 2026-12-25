//! Os sons curtos de aviso, os mesmos arquivos da versão em Python.
//!
//! Tocam pelo Windows, fora do MPV, para não mexer na mídia. Em outros sistemas
//! simplesmente não há som.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_tasks::ffmpeg::Ffmpeg;

use crate::app::{App, Notice, focused_row};
use crate::dialogs::{self, ListAnswer};
use crate::form::Field;
use wxdragon::prelude::{ListCtrl, WxWidget};

macro_rules! sounds {
    ($($id:ident, $file:literal, $label:literal;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Sound { $($id),+ }

        impl Sound {
            pub const fn id(self) -> &'static str {
                match self { $(Self::$id => $file),+ }
            }

            fn label(self) -> &'static str {
                match self { $(Self::$id => $label),+ }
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

        /// Os que esta versão toca, para a pessoa ligar e desligar.
        pub const FIELDS: &[Field<'static>] = &[$(Field::Switch {
            list: "interface_sounds_disabled",
            id: $file,
            label: $label,
        }),+];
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
    SegmentSkipped, "segment_skipped", "Trecho do SponsorBlock pulado";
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
}

impl App {
    /// Toca um aviso, conforme as preferências, sem esperar ele acabar.
    /// Devolve quanto ele dura, ou zero se não vai tocar.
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

    /// Toca o som `id` no volume dado, sem olhar se os sons estão ligados: é o exemplo
    /// que as preferências dão ao ligar um deles.
    pub fn preview_sound(&self, id: &str, volume: i64) {
        let Some(sound) = ALL.iter().copied().find(|sound| sound.id() == id) else { return };
        let custom = self.state.borrow().settings.object("interface_sounds_custom");
        let custom = custom.get(id).and_then(|path| path.as_str()).unwrap_or_default().to_owned();
        play(sound, volume, custom);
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

/// A pasta dos sons que a pessoa escolheu.
fn custom_folder(storage: &Path) -> PathBuf {
    storage.join("interface_sounds")
}

/// Guarda o arquivo como WAV de 16 bits: vale mesmo se o original for movido.
fn import(storage: &Path, sound: Sound, source: &Path) -> Result<PathBuf, String> {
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

impl App {
    /// Ouvir cada som e trocar por um arquivo da pessoa.
    pub fn customize_sounds(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Sons de aviso");
        let mut row = 0;
        loop {
            let custom = self.state.borrow().settings.object("interface_sounds_custom");
            let names: Vec<String> = ALL
                .iter()
                .map(|sound| {
                    let name = tr(sound.label());
                    if custom.contains_key(sound.id()) {
                        tr!("{sound} (arquivo escolhido)", sound = name)
                    } else {
                        name
                    }
                })
                .collect();
            let actions = ["O&uvir o som", "Escolher um a&rquivo para o som...", "&Voltar ao som original"].map(tr);
            let answer = dialogs::list(parent, &title, &tr("Sons que &tocam:"), &names, row, &actions);
            let (action, chosen) = match answer {
                ListAnswer::Cancelled => return,
                ListAnswer::Chosen(chosen) => (0, chosen),
                ListAnswer::Action(action, chosen) => (action, chosen.unwrap_or(row)),
            };
            row = chosen;
            let sound = ALL[row];
            match action {
                0 => {
                    let volume = self.state.borrow().settings.int("interface_sounds_volume");
                    let path = custom.get(sound.id()).and_then(|path| path.as_str()).unwrap_or_default();
                    play(sound, volume, path.to_owned());
                }
                1 => {
                    let kinds = "*.wav;*.mp3;*.ogg;*.oga;*.opus;*.flac;*.m4a;*.aac;*.wma";
                    let (audio, all) = (tr("Arquivos de áudio"), tr("Todos os arquivos"));
                    let wildcard = format!("{audio}|{kinds}|{all}|*.*");
                    let choose = tr!("Escolher o som de: {sound}", sound = tr(sound.label()));
                    let Some(source) = dialogs::open_file(parent, &choose, &wildcard) else { continue };
                    let storage = self.storage.clone();
                    let work = move || import(&storage, sound, Path::new(&source));
                    self.in_background("som", work, move |app, result: Result<PathBuf, String>| match result {
                        Ok(path) => {
                            app.change_custom_sound(sound, Some(path));
                            app.play_sound(sound);
                            app.announce(tr("Arquivo escolhido para o som."), Notice::Confirmations);
                        }
                        Err(problem) => app.announce(problem, Notice::Errors),
                    });
                    return;
                }
                _ => {
                    self.change_custom_sound(sound, None);
                    self.play_sound(sound);
                    self.announce(tr("O som voltou ao original."), Notice::Confirmations);
                }
            }
        }
    }

    fn change_custom_sound(&self, sound: Sound, path: Option<PathBuf>) {
        let mut custom = self.state.borrow().settings.object("interface_sounds_custom");
        let before = match path {
            Some(path) => custom.insert(sound.id().to_owned(), path.to_string_lossy().into_owned().into()),
            None => custom.remove(sound.id()),
        };
        self.set_setting("interface_sounds_custom", custom);
        // Só apaga o que está na pasta do KeyTune, nunca um arquivo da pessoa.
        if let Some(old) = before.as_ref().and_then(|path| path.as_str()).map(Path::new)
            && old.parent() == Some(custom_folder(&self.storage).as_path())
        {
            let _ = std::fs::remove_file(old);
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
    let length = Wave::parse(sound.data()).map(|wave| wave.duration()).unwrap_or_default();
    if PLAYING.fetch_add(1, Ordering::SeqCst) >= MAX_PLAYING {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
        return Duration::ZERO;
    }
    let started = std::thread::Builder::new().name("keytune-aviso".into()).spawn(move || {
        // Um arquivo da pessoa que sumiu ou não abre dá lugar ao som original.
        let own = if custom.is_empty() { None } else { std::fs::read(custom).ok() };
        let wave = own.and_then(|data| Wave::parse(&data)).or_else(|| Wave::parse(sound.data()));
        if let Some(wave) = wave {
            platform::play(&wave.at_volume(volume));
        }
        PLAYING.fetch_sub(1, Ordering::SeqCst);
    });
    if started.is_err() {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
        return Duration::ZERO;
    }
    if cfg!(windows) { length } else { Duration::ZERO }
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
        for field in FIELDS {
            let Field::Switch { id, .. } = field else { panic!("campo inesperado") };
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
}
