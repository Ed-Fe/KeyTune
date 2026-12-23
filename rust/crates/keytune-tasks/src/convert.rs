//! Converter arquivos do computador, com os mesmos comandos do KeyTune em Python.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use keytune_core::constants::{AUDIO_EXTENSIONS, VIDEO_EXTENSIONS};
use keytune_core::i18n::tr;
use keytune_net::youtube::{Stop, command};

use crate::Result;
use crate::ffmpeg::{Ffmpeg, Info, Stream, probe};

pub const AUDIO_FORMATS: [&str; 6] = ["mp3", "m4a", "ogg", "opus", "flac", "wav"];
pub const AUDIO_BITRATES: [i64; 4] = [128, 192, 256, 320];
pub const VIDEO_FROM_AUDIO: [&str; 3] = ["mp4", "mkv", "webm"];
pub const VIDEO_FORMATS: [&str; 5] = ["mp4", "mkv", "webm", "avi", "mov"];
pub const VIDEO_HEIGHTS: [i64; 3] = [1080, 720, 480];
const STILL_RATE: &str = "10";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Video,
}

/// Áudio ou vídeo, pela extensão.
pub fn kind_of(path: &str) -> Option<Kind> {
    let extension = extension(path);
    if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
        Some(Kind::Audio)
    } else {
        VIDEO_EXTENSIONS.contains(&extension.as_str()).then_some(Kind::Video)
    }
}

fn extension(path: &str) -> String {
    Path::new(path).extension().map(|text| text.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// De que tipo para que tipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub from: Kind,
    pub to: Kind,
}

impl Mode {
    pub const ALL: [Self; 4] = [
        Self { from: Kind::Audio, to: Kind::Audio },
        Self { from: Kind::Audio, to: Kind::Video },
        Self { from: Kind::Video, to: Kind::Audio },
        Self { from: Kind::Video, to: Kind::Video },
    ];

    pub fn label(self) -> String {
        tr(match (self.from, self.to) {
            (Kind::Audio, Kind::Audio) => "Áudio para outro formato de áudio",
            (Kind::Audio, Kind::Video) => "Áudio para vídeo",
            (Kind::Video, Kind::Audio) => "Vídeo para áudio",
            (Kind::Video, Kind::Video) => "Vídeo para outro formato de vídeo",
        })
    }

    /// Os que servem a pelo menos um arquivo, com quantos cada um atende.
    pub fn for_paths(paths: &[String]) -> Vec<(Self, usize)> {
        let count = |mode: &Self| paths.iter().filter(|path| kind_of(path) == Some(mode.from)).count();
        Self::ALL.into_iter().map(|mode| (mode, count(&mode))).filter(|(_, count)| *count > 0).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub format: String,
    pub bitrate: i64,
    /// 0 mantém a do arquivo.
    pub sample_rate: i64,
    pub height: i64,
    pub use_cover: bool,
    /// `None` salva ao lado de cada original.
    pub folder: Option<PathBuf>,
}

/// Os arquivos que esta conversão trata. Numa troca de formato de vídeo, o que
/// já está no formato fica de fora.
pub fn wanted(paths: &[String], options: &Options) -> Vec<String> {
    let same = |path: &str| options.mode == Mode::ALL[3] && extension(path) == options.format;
    paths.iter().filter(|path| kind_of(path) == Some(options.mode.from) && !same(path)).cloned().collect()
}

struct Arguments(Vec<String>);

impl Arguments {
    fn add<T: AsRef<str>>(&mut self, arguments: impl IntoIterator<Item = T>) {
        self.0.extend(arguments.into_iter().map(|argument| argument.as_ref().to_owned()));
    }
}

fn audio_codec(options: &Options) -> Vec<String> {
    let (codec, lossy) = match options.format.as_str() {
        "mp3" => ("libmp3lame", true),
        "m4a" => ("aac", true),
        "ogg" => ("libvorbis", true),
        "opus" => ("libopus", true),
        "flac" => ("flac", false),
        _ => ("pcm_s16le", false),
    };
    let mut result = vec!["-c:a".to_owned(), codec.to_owned()];
    if lossy {
        result.extend(["-b:a".to_owned(), format!("{}k", options.bitrate)]);
    }
    // O Opus só trabalha em 48 kHz e recusaria outra taxa.
    if options.sample_rate != 0 && options.format != "opus" {
        result.extend(["-ar".to_owned(), options.sample_rate.to_string()]);
    }
    result
}

/// Se o formato guarda a faixa como está, sem recodificar.
fn can_copy(stream: &Stream, format: &str) -> bool {
    let video = stream.kind == "video";
    let allowed: &[&str] = match (format, video) {
        ("mkv", _) => return true,
        ("mp4", true) => &["h264", "hevc", "av1", "mpeg4", "vp9"],
        ("mov", true) => &["h264", "hevc", "mpeg4", "prores", "mjpeg"],
        ("webm", true) => &["vp8", "vp9", "av1"],
        ("avi", true) => &["h264", "mpeg4", "mjpeg", "msmpeg4v3", "mpeg2video"],
        ("mp4", false) => &["aac", "mp3", "ac3", "eac3", "opus", "alac", "flac"],
        ("mov", false) => &["aac", "mp3", "ac3", "alac", "pcm_s16le", "pcm_s24le"],
        ("webm", false) => &["vorbis", "opus"],
        ("avi", false) => &["mp3", "ac3", "pcm_s16le"],
        _ => &[],
    };
    allowed.contains(&stream.codec.as_str())
}

/// O que vai entre o começo do comando e o arquivo de saída.
fn arguments(source: &str, options: &Options, info: &Info, cover: Option<&str>) -> Result<Vec<String>> {
    let mut list = Arguments(Vec::new());
    let audio = info.of("audio").next();
    let no_audio = || tr("Este arquivo não tem faixa de áudio para converter.");
    match (options.mode.from, options.mode.to) {
        (from, Kind::Audio) => {
            let audio = audio.ok_or_else(no_audio)?;
            list.add(["-i", source, "-map", &format!("0:{}", audio.index)]);
            // Num vídeo, a imagem viraria uma capa gigante e sem sentido.
            let keeps_cover = from == Kind::Audio && ["mp3", "m4a", "flac"].contains(&options.format.as_str());
            if let Some(cover) = info.cover().filter(|_| keeps_cover) {
                list.add(["-map", &format!("0:{}", cover.index), "-c:v", "copy", "-disposition:v:0", "attached_pic"]);
                if options.format == "mp3" {
                    list.add(["-id3v2_version", "3"]);
                }
            }
            list.add(["-map_metadata", "0"]);
            list.add(audio_codec(options));
        }
        (Kind::Audio, Kind::Video) => {
            let audio = audio.ok_or_else(no_audio)?;
            // Em 16:9 e par, como o H.264 exige.
            let (height, width) = (options.height, (options.height * 16 + 9) / 18 * 2);
            match cover {
                Some(cover) => list.add(["-loop", "1", "-framerate", STILL_RATE, "-i", cover]),
                None => list.add(["-f", "lavfi", "-i", &format!("color=c=black:s={width}x{height}:r={STILL_RATE}")]),
            }
            list.add(["-i", source, "-map", "0:v:0", "-map", &format!("1:{}", audio.index), "-map_metadata", "1"]);
            // A imagem cabe inteira, com faixas pretas nas sobras.
            let filter = format!(
                "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black,format=yuv420p"
            );
            list.add(["-vf", &filter, "-r", STILL_RATE]);
            if options.format == "webm" {
                list.add("-c:v libvpx-vp9 -crf 35 -b:v 0 -deadline realtime -cpu-used 8".split(' '));
                list.add(["-g", STILL_RATE, "-c:a", "libopus", "-b:a", "160k"]);
            } else {
                list.add("-c:v libx264 -tune stillimage -preset veryfast -crf 23".split(' '));
                list.add(["-g", STILL_RATE, "-c:a", "aac", "-b:a", "192k"]);
                if options.format == "mp4" {
                    list.add(["-movflags", "+faststart"]);
                }
            }
            // A imagem se repete sem fim: o áudio dita a duração.
            list.add(["-shortest"]);
        }
        (Kind::Video, Kind::Video) => {
            let format = options.format.as_str();
            if info.of("video").next().is_none() {
                return Err(tr("Este arquivo não tem faixa de vídeo para converter."));
            }
            list.add(["-i", source]);
            // O Matroska guarda qualquer legenda como está.
            let subtitles = info.of("subtitle").filter(|_| format == "mkv");
            for (output, stream) in info.of("video").chain(info.of("audio")).chain(subtitles).enumerate() {
                list.add(["-map", &format!("0:{}", stream.index), &format!("-c:{output}")]);
                if stream.kind == "subtitle" || can_copy(stream, format) {
                    list.add(["copy"]);
                    // Os aparelhos da Apple só reconhecem HEVC com esta marca.
                    if stream.codec == "hevc" && ["mp4", "mov"].contains(&format) {
                        list.add([&format!("-tag:{output}"), "hvc1"]);
                    }
                } else {
                    let encoder = match (stream.kind == "video", format) {
                        (true, "webm") => "libvpx-vp9 -crf 32 -b:v 0 -row-mt 1",
                        (true, _) => "libx264 -crf 20 -preset medium -pix_fmt yuv420p",
                        (false, "webm") => "libopus -b:a 128k",
                        (false, "avi") => "libmp3lame -b:a 192k",
                        (false, _) => "aac -b:a 192k",
                    };
                    list.add(encoder.split(' '));
                }
            }
            list.add(["-map_metadata", "0"]);
            if ["mp4", "mov"].contains(&format) {
                list.add(["-movflags", "+faststart"]);
            }
        }
    }
    Ok(list.0)
}

/// `nome.ext`, `nome (1).ext`... o primeiro livre. O arquivo já sai criado, para
/// ninguém mais ficar com o nome.
pub(crate) fn reserve(folder: &Path, stem: &str, extension: &str) -> std::io::Result<PathBuf> {
    let names = std::iter::once(format!("{stem}.{extension}"))
        .chain((1..).map(|number| format!("{stem} ({number}).{extension}")));
    for name in names {
        let path = folder.join(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            result => return result.map(|_| path),
        }
    }
    unreachable!("a contagem não acaba")
}

/// Converte um arquivo e devolve o novo. O original nunca muda.
pub fn convert(
    ffmpeg: &Ffmpeg,
    source: &str,
    options: &Options,
    stop: &Stop,
    progress: impl FnMut(i64),
) -> Result<PathBuf> {
    let path = Path::new(source);
    if !path.is_file() {
        return Err(tr("O arquivo de origem não foi encontrado."));
    }
    let info = probe(ffmpeg, path)?;
    let folder = options.folder.clone().or_else(|| path.parent().map(Path::to_owned)).unwrap_or_default();
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_else(|| "conversao".into());
    let output = fs::create_dir_all(&folder)
        .and_then(|()| reserve(&folder, &stem, &options.format))
        .map_err(|_| tr("Não foi possível usar a pasta de destino escolhida."))?;
    let cover = info.cover().filter(|_| options.use_cover && options.mode == Mode::ALL[1]);
    let cover = cover.and_then(|cover| extract_cover(ffmpeg, source, cover, &output));
    let image = cover.as_ref().map(|path| path.to_string_lossy().into_owned());
    let result = arguments(source, options, &info, image.as_deref())
        .and_then(|arguments| run(ffmpeg, &arguments, &output, info.seconds, stop, progress));
    if let Some(cover) = cover {
        let _ = fs::remove_file(cover);
    }
    match result {
        Ok(()) => Ok(output),
        Err(error) => {
            // Nunca deixa um arquivo pela metade.
            let _ = fs::remove_file(&output);
            Err(error)
        }
    }
}

/// Uma capa ilegível não impede a conversão: o vídeo sai com fundo preto.
fn extract_cover(ffmpeg: &Ffmpeg, source: &str, cover: &Stream, output: &Path) -> Option<PathBuf> {
    let target = output.with_extension("capa.png");
    let done = command(&ffmpeg.ffmpeg())
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-i", source])
        .args(["-map", &format!("0:{}", cover.index), "-frames:v", "1"])
        .arg(&target)
        .output();
    if done.is_ok_and(|done| done.status.success()) && target.is_file() {
        return Some(target);
    }
    let _ = fs::remove_file(target);
    None
}

pub(crate) fn run(
    ffmpeg: &Ffmpeg,
    arguments: &[String],
    output: &Path,
    seconds: f64,
    stop: &Stop,
    mut progress: impl FnMut(i64),
) -> Result<()> {
    let mut child = command(&ffmpeg.ffmpeg())
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-y"])
        .args(arguments)
        .arg(output)
        .spawn()
        .map_err(|_| tr("Não foi possível iniciar o FFmpeg."))?;
    if !stop.watch(child.id()) {
        let _ = child.kill();
    }
    // Os erros são lidos à parte: um cano cheio travaria o programa.
    let errors = child.stderr.take().map(|errors| {
        std::thread::spawn(move || {
            let mut last = String::new();
            for line in BufReader::new(errors).split(b'\n').map_while(std::result::Result::ok) {
                let line = String::from_utf8_lossy(&line).trim().to_owned();
                if !line.is_empty() {
                    last = line;
                }
            }
            last
        })
    });
    for line in child.stdout.take().into_iter().flat_map(|output| BufReader::new(output).lines()) {
        let Ok(line) = line else { break };
        let done = line.strip_prefix("out_time_us=").and_then(|time| time.trim().parse::<f64>().ok());
        if let Some(done) = done.filter(|_| seconds > 0.0) {
            progress(((done / 10_000.0 / seconds) as i64).clamp(0, 100));
        }
    }
    let success = child.wait().is_ok_and(|status| status.success());
    // O processo acabou: o número dele pode ser de outro programa daqui em diante.
    stop.watch(0);
    let reason = errors.and_then(|errors| errors.join().ok()).unwrap_or_default();
    if stop.is_cancelled() {
        Err(tr("Conversão cancelada."))
    } else if success {
        Ok(())
    } else if reason.is_empty() {
        Err(tr("O FFmpeg não conseguiu converter o arquivo."))
    } else {
        Err(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(mode: Mode, format: &str) -> Options {
        Options {
            mode,
            format: format.into(),
            bitrate: 192,
            sample_rate: 0,
            height: 480,
            use_cover: true,
            folder: None,
        }
    }

    #[test]
    fn chooses_modes_and_files() {
        let paths: Vec<String> = ["a.mp3", "b.MP4", "c.mkv", "d.txt"].map(String::from).to_vec();
        let modes: Vec<usize> = Mode::for_paths(&paths).into_iter().map(|(_, count)| count).collect();
        assert_eq!(modes, [1, 1, 2, 2]);
        assert_eq!(wanted(&paths, &options(Mode::ALL[3], "mp4")), ["c.mkv"]);
        assert_eq!(wanted(&paths, &options(Mode::ALL[2], "mp3")), ["b.MP4", "c.mkv"]);
    }

    fn make(ffmpeg: &Ffmpeg, arguments: &str, output: &Path) {
        let done = command(&ffmpeg.ffmpeg())
            .args(["-loglevel", "error", "-y"])
            .args(arguments.split(' '))
            .arg(output)
            .output();
        let done = done.unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }

    /// Com o FFmpeg de verdade, em todos os formatos. Sem ele, só pula.
    #[test]
    fn converts_real_files() {
        let folder = tempfile::tempdir().unwrap();
        let Some(ffmpeg) = Ffmpeg::find(folder.path()) else { return };
        let path = |name: &str| folder.path().join(name);
        make(&ffmpeg, "-f lavfi -i color=c=red:s=64x64 -frames:v 1", &path("capa.png"));
        let cover = path("capa.png");
        let tone = format!(
            "-f lavfi -i sine=d=2 -i {} -map 0:a -map 1:v -c:v copy -disposition:v:0 attached_pic -metadata title=Canção",
            cover.display()
        );
        make(&ffmpeg, &tone, &path("Olá música.mp3"));
        make(&ffmpeg, "-f lavfi -i sine=d=2 -f lavfi -i testsrc=d=2:s=64x64 -c:v mpeg4 -c:a aac", &path("Vídeo.mp4"));
        let stop = Stop::default();
        for (mode, formats, source) in [
            (Mode::ALL[0], &AUDIO_FORMATS[..], "Olá música.mp3"),
            (Mode::ALL[1], &VIDEO_FROM_AUDIO[..], "Olá música.mp3"),
            (Mode::ALL[2], &AUDIO_FORMATS[..], "Vídeo.mp4"),
            (Mode::ALL[3], &VIDEO_FORMATS[1..], "Vídeo.mp4"),
        ] {
            for format in formats {
                let source = path(source).to_string_lossy().into_owned();
                let mut last = 0;
                let result = convert(&ffmpeg, &source, &options(mode, format), &stop, |percent| last = percent);
                let output = result.unwrap_or_else(|error| panic!("{mode:?} {format}: {error}"));
                let info = probe(&ffmpeg, &output).unwrap();
                assert!((info.seconds - 2.0).abs() < 0.4, "{mode:?} {format}: {}", info.seconds);
                assert_eq!(info.of("video").next().is_some(), mode.to == Kind::Video, "{mode:?} {format}");
                assert_eq!(
                    info.cover().is_some(),
                    mode == Mode::ALL[0] && ["mp3", "m4a", "flac"].contains(format),
                    "{format}"
                );
                assert!(last > 50, "{mode:?} {format}: {last}");
            }
        }
        // O nome já existia; e nada sobra de uma conversão que falha.
        assert!(path("Olá música (1).mp3").is_file());
        let before = fs::read_dir(folder.path()).unwrap().count();
        let broken = path("ruim.mp3");
        fs::write(&broken, "não é áudio").unwrap();
        assert!(convert(&ffmpeg, &broken.to_string_lossy(), &options(Mode::ALL[0], "wav"), &stop, |_| {}).is_err());
        stop.cancel();
        let source = path("Olá música.mp3").to_string_lossy().into_owned();
        assert!(convert(&ffmpeg, &source, &options(Mode::ALL[0], "wav"), &stop, |_| {}).is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), before + 1);
    }
}
