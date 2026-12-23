//! Salvar uma cópia do arquivo com o som que está tocando: tom, velocidade e
//! efeitos. O formato e a qualidade ficam os da origem, e o original não muda.
//!
//! Só a primeira faixa de áudio vai para a cópia: é a que recebe os efeitos.

use std::fs;
use std::path::{Path, PathBuf};

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::youtube::{Stop, command};

use crate::Result;
use crate::convert::{reserve, run};
use crate::ffmpeg::{Ffmpeg, Info, Stream, probe};
use crate::tags::copy_pictures;

/// As taxas comuns, em kbps, iguais às da versão para Android.
const COMMON_BITRATES: [i64; 18] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640];
const LOSSLESS_ENCODERS: [&str; 4] = ["flac", "alac", "wavpack", "tta"];
/// Sem perdas que o FFmpeg lê mas não grava.
const LOSSLESS_SOURCES: [&str; 7] = ["ape", "wmalossless", "truehd", "mlp", "shorten", "tak", "mp4als"];
const MAX_NAME_BYTES: usize = 220;
/// Uma tag esvaziada sai do arquivo. Estas deixam de valer quando o tom muda...
const KEY_TAGS: [&str; 3] = ["TKEY", "initialkey", "key"];
/// ...e estas quando o volume ou o timbre mudam.
const GAIN_TAGS: [&str; 6] = [
    "REPLAYGAIN_TRACK_GAIN",
    "REPLAYGAIN_TRACK_PEAK",
    "REPLAYGAIN_ALBUM_GAIN",
    "REPLAYGAIN_ALBUM_PEAK",
    "R128_TRACK_GAIN",
    "R128_ALBUM_GAIN",
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Request {
    pub source: String,
    /// `None` salva ao lado do original.
    pub folder: Option<PathBuf>,
    pub pitch: i64,
    pub speed: f64,
    /// Os efeitos escolhidos, como filtros do FFmpeg, na ordem do player.
    pub filters: Vec<String>,
    /// `track` ou `album`, se o ReplayGain entra na cópia.
    pub replaygain: Option<String>,
}

impl Request {
    fn changes_speed(&self) -> bool {
        (self.speed - 1.0).abs() > 1e-6
    }

    /// "tom +2, 1,25x, efeitos".
    fn suffix(&self, has_gain: bool) -> String {
        let mut parts = Vec::new();
        if self.pitch != 0 {
            parts.push(tr("tom {semitones:+d}").replace("{semitones:+d}", &format!("{:+}", self.pitch)));
        }
        if self.changes_speed() {
            parts.push(speed_text(self.speed));
        }
        if has_gain || !self.filters.is_empty() {
            parts.push(tr("efeitos"));
        }
        parts.join(", ")
    }
}

/// "1,25x", com a vírgula do idioma.
pub fn speed_text(speed: f64) -> String {
    let number = format!("{speed:.4}");
    let number = number.trim_end_matches('0').trim_end_matches('.');
    let number = match number.split_once('.') {
        Some((whole, fraction)) => tr!("{whole},{fraction}", whole = whole, fraction = fraction),
        None => number.to_owned(),
    };
    tr!("{rate}x", rate = number)
}

/// Até 6 casas, sem zeros sobrando.
fn filter_number(value: f64) -> String {
    format!("{value:.6}").trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// O ganho que o player daria a este arquivo, em dB. `None` se ele não tem.
fn replaygain_db(info: &Info, mode: &str) -> Option<f64> {
    let number = |text: &str| {
        let text = text.trim().replace(',', ".");
        let end = text.find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c))).unwrap_or(text.len());
        text[..end].parse::<f64>().ok().filter(|number| number.is_finite())
    };
    let read = |name: &str| {
        if let Some(gain) = info.tag(&format!("REPLAYGAIN_{name}_GAIN")).and_then(number) {
            let peak = info.tag(&format!("REPLAYGAIN_{name}_PEAK")).and_then(number).filter(|peak| *peak > 0.0);
            // O pico gravado limita o ganho, para não estourar.
            return Some(peak.map_or(gain, |peak| gain.min(-20.0 * peak.log10())));
        }
        // O R128 do Opus mede contra -23 LUFS, e o ReplayGain contra -18.
        info.tag(&format!("R128_{name}_GAIN")).and_then(|text| text.trim().parse::<f64>().ok()).map(|q| q / 256.0 + 5.0)
    };
    let track = read("TRACK")?;
    let gain = if mode == "album" { read("ALBUM").unwrap_or(track) } else { track };
    // O que arredonda para zero não muda o som.
    (gain.abs() >= 0.005).then(|| (gain * 100.0).round() / 100.0)
}

fn filter_text(request: &Request, gain: Option<f64>) -> String {
    let mut parts = request.filters.clone();
    if request.pitch != 0 || request.changes_speed() {
        let pitch = 2f64.powf(request.pitch as f64 / 12.0);
        parts.push(format!(
            "rubberband=tempo={}:pitch={}:pitchq=quality:channels=together",
            filter_number(request.speed),
            filter_number(pitch)
        ));
    }
    // No player, este ganho vem depois de todos os filtros.
    parts.extend(gain.map(|gain| format!("volume={gain:.2}dB")));
    parts.join(",")
}

fn is_lossless_encoder(encoder: &str) -> bool {
    LOSSLESS_ENCODERS.contains(&encoder) || encoder.starts_with("pcm_")
}

fn is_lossless_source(codec: &str) -> bool {
    is_lossless_encoder(codec) || LOSSLESS_SOURCES.contains(&codec)
}

/// O codificador que regrava `codec` num arquivo `extension`.
fn encoder_for<'a>(codec: &'a str, extension: &str) -> &'a str {
    match codec {
        "mp3" => "libmp3lame",
        "opus" => "libopus",
        "vorbis" => "libvorbis",
        "aac" | "flac" | "alac" | "ac3" | "eac3" | "mp2" | "wmav1" | "wmav2" | "wavpack" | "tta" => codec,
        _ if codec.starts_with("pcm_") => codec,
        _ if is_lossless_source(codec) && ["m4a", "mp4", "m4v", "mov"].contains(&extension) => "alac",
        _ if is_lossless_source(codec) && ["mkv", "mka", "flac", "ogg", "oga"].contains(&extension) => "flac",
        _ => match extension {
            "mp3" | "avi" => "libmp3lame",
            "ogg" | "oga" | "ogv" => "libvorbis",
            "opus" | "webm" => "libopus",
            "wma" | "wmv" => "wmav2",
            "ac3" => "ac3",
            "mpg" | "mpeg" => "mp2",
            _ => "aac",
        },
    }
}

/// A extensão da cópia: a da origem, salvo quando nela não cabe a mesma qualidade.
fn output_extension(source: &Path, info: &Info, audio: &Stream) -> String {
    let has_video = info.of("video").next().is_some();
    let extension = source.extension().map(|text| text.to_string_lossy().to_lowercase()).unwrap_or_default();
    let extension = match extension.as_str() {
        "" if has_video => "mkv".to_owned(),
        "" => "mka".to_owned(),
        "ape" => "flac".to_owned(),
        _ => extension,
    };
    if is_lossless_source(&audio.codec) && !is_lossless_encoder(encoder_for(&audio.codec, &extension)) {
        return if has_video { "mkv" } else { "flac" }.to_owned();
    }
    extension
}

/// A taxa comum que não passa de `kbps`, com 3% de folga.
fn snap(kbps: f64) -> i64 {
    let fits = |rate: &&i64| **rate as f64 <= kbps * 1.03;
    COMMON_BITRATES.iter().rfind(fits).copied().unwrap_or(kbps.round() as i64)
}

fn bitrate(audio: &Stream, info: &Info, encoder: &str, measured: i64) -> i64 {
    let has_video = info.of("video").next().is_some();
    let fallback = if measured > 0 { measured } else { info.bit_rate };
    let kbps = match audio.bit_rate {
        0 if has_video || fallback == 0 => 192,
        0 => snap(fallback as f64 / 1000.0),
        rate => (rate as f64 / 1000.0).round() as i64,
    };
    let highest = match encoder {
        "libmp3lame" | "wmav1" | "wmav2" => 320,
        "mp2" => 384,
        "ac3" => 640,
        _ => 512,
    };
    kbps.clamp(32, highest)
}

/// A taxa de verdade, somando os pacotes. O Opus não a diz no cabeçalho.
fn measure(ffmpeg: &Ffmpeg, source: &str, audio: &Stream, seconds: f64) -> i64 {
    if seconds <= 0.0 {
        return 0;
    }
    let output = command(&ffmpeg.ffprobe())
        .args(["-v", "error", "-select_streams", &audio.index.to_string()])
        .args(["-show_entries", "packet=size", "-of", "csv=p=0", "-i", source])
        .output();
    let Ok(output) = output else { return 0 };
    let text = String::from_utf8_lossy(&output.stdout);
    let bytes: f64 = text.lines().filter_map(|line| line.trim_matches([' ', ',']).parse::<f64>().ok()).sum();
    (bytes * 8.0 / seconds) as i64
}

struct Cover {
    path: PathBuf,
    mime: &'static str,
    name: &'static str,
}

/// No Matroska a capa é um anexo, que o FFmpeg leria como vídeo: sai e volta.
fn matroska_cover(ffmpeg: &Ffmpeg, source: &str, info: &Info, part: &Path) -> Option<Cover> {
    let stream = info.cover()?;
    let (mime, name) = match stream.codec.as_str() {
        "mjpeg" => ("image/jpeg", "cover.jpg"),
        "png" => ("image/png", "cover.png"),
        "webp" => ("image/webp", "cover.webp"),
        _ => return None,
    };
    let path = part.with_extension("capa");
    let done = command(&ffmpeg.ffmpeg())
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-i", source])
        .args(["-map", &format!("0:{}", stream.index), "-c", "copy", "-f", "data"])
        .arg(&path)
        .output();
    let found = done.is_ok_and(|done| done.status.success()) && fs::metadata(&path).is_ok_and(|file| file.len() > 0);
    if found {
        return Some(Cover { path, mime, name });
    }
    let _ = fs::remove_file(path);
    None
}

struct Plan<'a> {
    request: &'a Request,
    info: &'a Info,
    audio: &'a Stream,
    extension: &'a str,
    filter: &'a str,
    has_gain: bool,
    measured: i64,
    cover: Option<&'a Cover>,
}

impl Plan<'_> {
    fn arguments(&self) -> Vec<String> {
        let Self { request, info, audio, extension, .. } = *self;
        let mut list: Vec<String> = Vec::new();
        let mut add = |arguments: &[&str]| list.extend(arguments.iter().map(|argument| (*argument).to_owned()));
        let is_video = info.of("video").next().is_some();
        let speed = request.changes_speed();
        let matroska = ["mkv", "mka"].contains(&extension);
        let mp4 = ["mp4", "m4a", "m4v", "mov"].contains(&extension);
        // De qual faixa da origem vem cada faixa da cópia, para levar as tags dela.
        let mut origins: Vec<(String, i64)> = Vec::new();

        add(&["-i", &request.source]);
        // Os efeitos com partes ligadas entre si precisam do grafo completo.
        let complex = self.filter.contains([';', '[']);
        if complex {
            add(&["-filter_complex", &format!("[0:{}]{}[keytune_out]", audio.index, self.filter)]);
        }
        for (index, stream) in info.of("video").enumerate() {
            add(&["-map", &format!("0:{}", stream.index)]);
            origins.push((format!("v:{index}"), stream.index));
        }
        if complex {
            add(&["-map", "[keytune_out]"]);
        } else {
            add(&["-map", &format!("0:{}", audio.index), "-af", self.filter]);
        }
        let holds_cover = ["mp3", "m4a", "m4b", "mp4", "flac"].contains(&extension) && !is_video;
        let cover = info.cover().filter(|_| holds_cover);
        if let Some(cover) = cover {
            add(&["-map", &format!("0:{}", cover.index)]);
            origins.push(("v:0".into(), cover.index));
        }
        // Com outra velocidade, os tempos das legendas deixam de bater.
        let keeps = |stream: &&Stream| match extension {
            "mkv" | "mka" => true,
            "mp4" | "m4v" | "mov" => stream.codec == "mov_text",
            "webm" => stream.codec == "webvtt",
            _ => false,
        };
        let subtitles: Vec<&Stream> = info.of("subtitle").filter(|_| !speed).filter(keeps).collect();
        for (index, stream) in subtitles.iter().enumerate() {
            add(&["-map", &format!("0:{}", stream.index)]);
            origins.push((format!("s:{index}"), stream.index));
        }
        if matroska {
            let attachments: Vec<i64> = info.of("attachment").map(|stream| stream.index).collect();
            add(&["-map", "0:t?", "-c:t", "copy"]);
            origins.extend(attachments.iter().enumerate().map(|(index, origin)| (format!("t:{index}"), *origin)));
            if let Some(cover) = self.cover {
                let tag = format!("-metadata:s:t:{}", attachments.len());
                add(&["-attach", &cover.path.to_string_lossy()]);
                add(&[&tag, &format!("mimetype={}", cover.mime), &tag, &format!("filename={}", cover.name)]);
            }
        }

        if is_video && speed {
            add(&["-filter:v", &format!("setpts=PTS/{}", filter_number(request.speed))]);
            let encoder = match extension {
                "webm" => "-c:v libvpx-vp9 -crf 32 -b:v 0 -row-mt 1",
                "ogv" => "-c:v libvpx -crf 10 -b:v 4M",
                "mpg" | "mpeg" => "-c:v mpeg2video -q:v 2",
                "wmv" => "-c:v wmv2 -q:v 2",
                _ => "-c:v libx264 -crf 20 -preset medium -pix_fmt yuv420p",
            };
            add(&encoder.split(' ').collect::<Vec<_>>());
        } else if is_video {
            add(&["-c:v", "copy"]);
            if mp4 && info.of("video").any(|stream| stream.codec == "hevc") {
                add(&["-tag:v", "hvc1"]);
            }
        } else if let Some(cover) = cover {
            // O que não é JPEG nem PNG vira JPEG.
            let copied = ["mjpeg", "png"].contains(&cover.codec.as_str());
            add(if copied { &["-c:v", "copy"] } else { &["-c:v", "mjpeg", "-q:v", "2"] });
            add(&["-disposition:v:0", "attached_pic"]);
        }

        let encoder = encoder_for(&audio.codec, extension);
        add(&["-c:a", encoder]);
        if !is_lossless_encoder(encoder) {
            add(&["-b:a", &format!("{}k", bitrate(audio, info, encoder, self.measured))]);
        } else if !encoder.starts_with("pcm_") && encoder == audio.codec && !audio.sample_format.is_empty() {
            // As mesmas amostras da origem, de 16 ou 24 bits.
            add(&["-sample_fmt", &audio.sample_format]);
            if audio.bits > 0 {
                add(&["-bits_per_raw_sample", &audio.bits.to_string()]);
            }
        }
        if audio.sample_rate > 0 && encoder != "libopus" {
            add(&["-ar", &audio.sample_rate.to_string()]);
        }
        if !subtitles.is_empty() {
            add(&["-c:s", "copy"]);
        }

        add(&["-map_metadata", "0", "-map_metadata:s:a:0", &format!("0:s:{}", audio.index)]);
        for (output, origin) in &origins {
            add(&[&format!("-map_metadata:s:{output}"), &format!("0:s:{origin}")]);
        }
        if speed {
            // Os capítulos marcam tempos da origem.
            add(&["-map_chapters", "-1"]);
        }
        let on_stream = ["ogg", "oga", "opus"].contains(&extension);
        let mut tag = |name: &str, value: &str| {
            let text = format!("{name}={value}");
            add(&["-metadata", &text]);
            if value.is_empty() || on_stream {
                add(&["-metadata:s:a:0", &text]);
            }
        };
        if let Some(title) = info.tag("title").map(str::trim).filter(|title| !title.is_empty()) {
            tag("title", &with_suffix(title, &request.suffix(self.has_gain)));
        }
        if request.pitch != 0 {
            KEY_TAGS.iter().for_each(|name| tag(name, ""));
        }
        if self.has_gain || !request.filters.is_empty() {
            GAIN_TAGS.iter().for_each(|name| tag(name, ""));
        }
        if extension == "mp3" {
            add(&["-id3v2_version", "3"]);
        }
        if mp4 {
            add(&["-movflags", "+faststart"]);
        }
        if extension == "m4v" {
            // Com esta extensão o FFmpeg gravaria vídeo cru.
            add(&["-f", "mp4"]);
        }
        list
    }
}

fn with_suffix(name: &str, suffix: &str) -> String {
    if suffix.is_empty() { name.to_owned() } else { tr!("{name} ({details})", name = name, details = suffix) }
}

/// O nome da cópia. O da origem encolhe para caber; o sufixo fica inteiro.
fn output_stem(source: &Path, suffix: &str) -> String {
    let stem = source.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_else(|| tr("cópia"));
    let room = MAX_NAME_BYTES.saturating_sub(suffix.len() + 20);
    let mut end = stem.len().min(room);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let short = if end < stem.len() { stem[..end].trim_end_matches([' ', '.']) } else { &stem };
    with_suffix(short, suffix)
}

/// Se o FFmpeg tem o que os efeitos pedem. Só falta num que não é o do KeyTune.
fn check_filters(ffmpeg: &Ffmpeg, filter: &str) -> Result<()> {
    let answers = |arguments: &[&str], word: &str| {
        let output = command(&ffmpeg.ffmpeg()).arg("-hide_banner").args(arguments).output();
        output.is_ok_and(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.split_whitespace().take(2).any(|w| w == word))
        })
    };
    let folder = ffmpeg.folder().to_string_lossy().into_owned();
    if filter.contains("rubberband=") && !answers(&["-filters"], "rubberband") {
        return Err(tr!(
            "O FFmpeg encontrado em {folder} não tem o filtro rubberband, que muda o tom e a velocidade. Troque-o por uma versão completa do FFmpeg e tente outra vez.",
            folder = folder
        ));
    }
    if filter.contains("irnorm=") && !answers(&["-h", "filter=afir"], "irnorm") {
        let effect = tr("Efeito especial: {effect}").replace(": {effect}", "").to_lowercase();
        return Err(tr!(
            "O FFmpeg encontrado em {folder} é antigo demais para o efeito {effect}, que precisa do FFmpeg 7 ou mais novo. Atualize-o e tente outra vez.",
            folder = folder,
            effect = effect
        ));
    }
    Ok(())
}

/// Grava a cópia e devolve o caminho dela. Nada fica pela metade.
pub fn save(ffmpeg: &Ffmpeg, request: &Request, stop: &Stop, progress: impl FnMut(i64)) -> Result<PathBuf> {
    let source = Path::new(&request.source);
    if !source.is_file() {
        return Err(tr("O arquivo de origem não foi encontrado."));
    }
    let info = probe(ffmpeg, source)?;
    let audio = info.of("audio").next();
    let audio = audio.ok_or_else(|| tr("Este arquivo não tem faixa de áudio para aplicar os efeitos."))?;
    let gain = request.replaygain.as_deref().and_then(|mode| replaygain_db(&info, mode));
    let filter = filter_text(request, gain);
    if filter.is_empty() {
        return Err(tr("Os efeitos escolhidos não mudam o som deste arquivo."));
    }
    check_filters(ffmpeg, &filter)?;
    let folder = request.folder.clone().or_else(|| source.parent().map(Path::to_owned)).unwrap_or_default();
    fs::create_dir_all(&folder).map_err(|_| tr("Não foi possível usar a pasta de destino escolhida."))?;
    let extension = output_extension(source, &info, audio);
    let lossy = !is_lossless_encoder(encoder_for(&audio.codec, &extension));
    let needs_measure = lossy && audio.bit_rate == 0 && info.of("video").next().is_none();
    let measured = if needs_measure { measure(ffmpeg, &request.source, audio, info.seconds) } else { 0 };

    // Um nome provisório: o definitivo só aparece com a cópia pronta.
    let part = reserve(&folder, &format!(".keytune-copy-{}.part", std::process::id()), &extension)
        .map_err(|_| tr("Não foi possível usar a pasta de destino escolhida."))?;
    let matroska = ["mkv", "mka"].contains(&extension.as_str());
    let cover = if matroska { matroska_cover(ffmpeg, &request.source, &info, &part) } else { None };
    let plan = Plan {
        request,
        info: &info,
        audio,
        extension: &extension,
        filter: &filter,
        has_gain: gain.is_some(),
        measured,
        cover: cover.as_ref(),
    };
    let result = run(ffmpeg, &plan.arguments(), &part, info.seconds / request.speed, stop, progress);
    if let Some(cover) = &cover {
        let _ = fs::remove_file(&cover.path);
    }
    let finish = || {
        if ["ogg", "oga", "opus"].contains(&extension.as_str()) && info.cover().is_some() {
            // O FFmpeg não grava a capa no Ogg. Sem ela a cópia ainda serve.
            let _ = copy_pictures(&request.source, &part.to_string_lossy());
        }
        let stem = output_stem(source, &request.suffix(gain.is_some()));
        let target = reserve(&folder, &stem, &extension)?;
        // O nome já é nosso: o arquivo vazio dá lugar à cópia.
        fs::rename(&part, &target).inspect_err(|_| {
            let _ = fs::remove_file(&target);
        })?;
        Ok(target)
    };
    result.and_then(|()| finish().map_err(|error: std::io::Error| error.to_string())).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use keytune_core::settings::Settings;

    #[test]
    fn names_rates_and_gains() {
        let request = Request { pitch: -3, speed: 1.25, filters: vec!["x".into()], ..Request::default() };
        assert_eq!(request.suffix(false), "tom -3, 1,25x, efeitos");
        assert_eq!(output_stem(Path::new("/a/Música.mp3"), "tom +2"), "Música (tom +2)");
        assert!(output_stem(Path::new(&"ç".repeat(300)), "tom +2").len() < MAX_NAME_BYTES);
        assert_eq!((snap(131.0), snap(193.0), snap(20.0)), (128, 192, 20));
        let tags = |tags: &[(&str, &str)]| Info {
            tags: tags.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
            ..Info::default()
        };
        let both = tags(&[
            ("replaygain_track_gain", "-6.50 dB"),
            ("REPLAYGAIN_ALBUM_GAIN", "+3 dB"),
            ("REPLAYGAIN_ALBUM_PEAK", "1.0"),
        ]);
        assert_eq!((replaygain_db(&both, "track"), replaygain_db(&both, "album")), (Some(-6.5), None));
        assert_eq!(replaygain_db(&tags(&[("R128_TRACK_GAIN", "-512")]), "track"), Some(3.0));
        assert_eq!(replaygain_db(&tags(&[]), "track"), None);
    }

    #[test]
    fn saves_real_copies() {
        let folder = tempfile::tempdir().unwrap();
        let Some(ffmpeg) = Ffmpeg::find(folder.path()) else { return };
        let path = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
        let make = |arguments: &[&str]| {
            let done = command(&ffmpeg.ffmpeg()).args(["-loglevel", "error", "-y"]).args(arguments).output().unwrap();
            assert!(done.status.success(), "{arguments:?}: {}", String::from_utf8_lossy(&done.stderr));
        };
        let image = path("capa.png");
        make(&["-f", "lavfi", "-i", "color=c=red:s=64x64", "-frames:v", "1", &image]);
        let sine = ["-f", "lavfi", "-i", "sine=d=4:r=44100"];
        let cover = ["-i", &image, "-map", "0", "-map", "1", "-c:v", "copy", "-disposition:v:0", "attached_pic"];
        let title = ["-metadata", "title=Canção", "-metadata", "REPLAYGAIN_TRACK_GAIN=-6 dB"];
        for name in ["a.mp3", "a.flac", "a.m4a"] {
            make(&[&sine[..], &cover[..], &title[..], &[&path(name)]].concat());
        }
        for name in ["a.wav", "a.opus", "a.ogg", "a.mka"] {
            let codec = if name == "a.ogg" { ["-c:a", "libvorbis"] } else { ["-map", "0"] };
            make(&[&sine[..], &codec, &title[..], &[&path(name)]].concat());
        }
        let video =
            ["-f", "lavfi", "-i", "testsrc=d=4:s=64x64", "-c:a", "aac", "-c:v", "libx264", "-pix_fmt", "yuv420p"];
        make(&[&sine[..], &video[..], &[&path("v.mp4")]].concat());
        make(
            &[
                &sine[..],
                &video[..],
                &["-attach", &image, "-metadata:s:t:0", "mimetype=image/png", "-metadata:s:t:0", "filename=cover.png"],
                &[&path("v.mkv")],
            ]
            .concat(),
        );

        let settings = Settings::default();
        let equalizer = keytune_core::sound::filter_for_copy(&settings, "builtin:classical");
        let stop = Stop::default();
        for name in ["a.mp3", "a.flac", "a.m4a", "a.wav", "a.opus", "a.ogg", "a.mka", "v.mp4", "v.mkv"] {
            let request = Request {
                source: path(name),
                pitch: 2,
                speed: 1.25,
                filters: vec![equalizer.clone()],
                replaygain: Some("track".into()),
                folder: None,
            };
            let mut last = 0;
            let output =
                save(&ffmpeg, &request, &stop, |percent| last = percent).unwrap_or_else(|e| panic!("{name}: {e}"));
            let extension = name.rsplit('.').next().unwrap();
            let expected = format!("{} (tom +2, 1,25x, efeitos).{extension}", &name[..1]);
            let before = probe(&ffmpeg, Path::new(&path(name))).unwrap();
            let after = probe(&ffmpeg, &output).unwrap();
            assert!(output.to_string_lossy().ends_with(&expected), "{name}: {output:?}");
            assert!((after.seconds - 3.2).abs() < 0.25, "{name}: {}", after.seconds);
            let codec = |info: &Info| info.of("audio").next().map(|s| (s.codec.clone(), s.sample_rate)).unwrap();
            assert_eq!(codec(&before), codec(&after), "{name}");
            assert_eq!(before.cover().is_some(), after.cover().is_some(), "{name}");
            assert_eq!(before.of("video").count(), after.of("video").count(), "{name}");
            if before.tag("title").is_some() {
                assert_eq!(after.tag("title"), Some("Canção (tom +2, 1,25x, efeitos)"), "{name}");
            }
            assert!(after.tag("REPLAYGAIN_TRACK_GAIN").is_none_or(str::is_empty), "{name}");
            assert!(last > 40, "{name}: {last}");
        }
        // Todos os efeitos prontos são aceitos pelo FFmpeg.
        for (id, filter) in keytune_core::sound::copy_filters() {
            let request = Request { source: path("a.wav"), speed: 1.0, filters: vec![filter], ..Request::default() };
            match save(&ffmpeg, &request, &stop, |_| {}) {
                Ok(_) => {}
                Err(error) => assert!(error.contains("FFmpeg 7"), "{id}: {error}"),
            }
        }
        let count = |start: &str| {
            fs::read_dir(folder.path())
                .unwrap()
                .flatten()
                .filter(|f| f.file_name().to_string_lossy().starts_with(start))
                .count()
        };
        assert_eq!(count(".keytune"), 0);
        let empty =
            Request { source: path("a.wav"), speed: 1.0, replaygain: Some("track".into()), ..Request::default() };
        let without_tag = path("sem.wav");
        make(&[&sine[..], &[&without_tag]].concat());
        assert!(save(&ffmpeg, &Request { source: without_tag, ..empty }, &stop, |_| {}).is_err());
    }
}
