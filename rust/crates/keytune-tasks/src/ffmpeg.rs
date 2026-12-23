//! Onde está o FFmpeg, como instalá-lo e o que ele diz de um arquivo.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::http;
use keytune_net::youtube::{Stop, command};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Result;

const FFMPEG: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
const FFPROBE: &str = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
const BUILDS: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download";
const MAX_ARCHIVE_BYTES: u64 = 600 * 1024 * 1024;
/// O tamanho aproximado do que é baixado, para a pessoa saber antes.
pub const DOWNLOAD_MB: u32 = 90;

/// A pasta com o ffmpeg e o ffprobe.
#[derive(Debug, Clone, PartialEq)]
pub struct Ffmpeg(PathBuf);

fn managed(storage: &Path) -> PathBuf {
    storage.join("resources").join("ffmpeg").join("bin")
}

impl Ffmpeg {
    fn at(folder: PathBuf) -> Option<Self> {
        (folder.join(FFMPEG).is_file() && folder.join(FFPROBE).is_file()).then_some(Self(folder))
    }

    /// Procura na variável de ambiente, nos recursos do KeyTune, ao lado do
    /// programa e no sistema.
    pub fn find(storage: &Path) -> Option<Self> {
        let chosen = std::env::var_os("KEYTUNE_FFMPEG_PATH").map(PathBuf::from);
        let chosen = chosen.and_then(|path| if path.is_dir() { Some(path) } else { path.parent().map(Path::to_owned) });
        let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_owned()));
        let system = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect::<Vec<_>>());
        let folders = chosen.into_iter().chain([managed(storage)]).chain(beside).chain(system.unwrap_or_default());
        // Uma pasta vazia no PATH seria a pasta atual, que pode ser qualquer uma.
        folders.filter(|folder| folder.is_absolute()).find_map(Self::at)
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    pub fn ffmpeg(&self) -> PathBuf {
        self.0.join(FFMPEG)
    }

    pub(crate) fn ffprobe(&self) -> PathBuf {
        self.0.join(FFPROBE)
    }
}

/// Se o KeyTune sabe instalar o FFmpeg neste sistema.
pub fn can_install() -> bool {
    cfg!(windows)
}

/// Baixa, confere e instala. `progress` recebe a porcentagem.
pub fn install(storage: &Path, stop: &Stop, progress: impl FnMut(i64)) -> Result<Ffmpeg> {
    let target = managed(storage);
    if let Some(found) = Ffmpeg::at(target.clone()) {
        return Ok(found);
    }
    let work = target.with_file_name("bin.baixando");
    let _ = fs::remove_dir_all(&work);
    let result = install_in(&work, &target, stop, progress);
    let _ = fs::remove_dir_all(&work);
    result
}

fn install_in(work: &Path, target: &Path, stop: &Stop, progress: impl FnMut(i64)) -> Result<Ffmpeg> {
    let failed = || tr("Não foi possível baixar o FFmpeg. Verifique a conexão e tente novamente.");
    fs::create_dir_all(work).map_err(|error| error.to_string())?;
    let platform = if cfg!(target_arch = "aarch64") { "winarm64" } else { "win64" };
    let name = format!("ffmpeg-master-latest-{platform}-gpl-shared.zip");
    let archive = work.join("pacote.zip");
    http::download(&format!("{BUILDS}/{name}"), &archive, MAX_ARCHIVE_BYTES, || stop.is_cancelled(), progress)
        .map_err(|_| failed())?;
    let sums = http::get_bytes(&format!("{BUILDS}/checksums.sha256"), "*/*", 1024 * 1024).map_err(|_| failed())?;
    let expected = checksum(&String::from_utf8_lossy(&sums), &name)
        .ok_or_else(|| tr("Não foi possível localizar o checksum oficial do FFmpeg baixado."))?;
    if !sha256(&archive).map_err(|error| error.to_string())?.eq_ignore_ascii_case(&expected) {
        return Err(tr("O FFmpeg baixado não passou na validação de integridade."));
    }
    let staging = work.join("bin");
    extract(&archive, &staging).map_err(|error| error.to_string())?;
    if Ffmpeg::at(staging.clone()).is_none() {
        return Err(tr("O pacote do FFmpeg veio sem os executáveis esperados."));
    }
    let _ = fs::remove_dir_all(target);
    fs::rename(&staging, target).map_err(|error| error.to_string())?;
    Ok(Ffmpeg(target.to_owned()))
}

/// A soma de `name` numa lista de linhas `soma  arquivo`.
fn checksum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name && sum.len() == 64).then(|| sum.to_owned())
    })
}

fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            length => digest.update(&buffer[..length]),
        }
    }
    Ok(digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Tira só os dois programas e as bibliotecas da pasta `bin`. Vale apenas o nome
/// de cada arquivo: nada do pacote escreve fora de `target`.
fn extract(archive: &Path, target: &Path) -> std::io::Result<()> {
    fs::create_dir_all(target)?;
    let mut archive = zip::ZipArchive::new(fs::File::open(archive)?).map_err(std::io::Error::other)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(std::io::Error::other)?;
        let path = entry.name().map_err(std::io::Error::other)?.replace('\\', "/");
        let mut parts = path.rsplit('/');
        let (name, folder) = (parts.next().unwrap_or_default().to_owned(), parts.next());
        let lower = name.to_lowercase();
        let wanted = lower == FFMPEG || lower == FFPROBE || lower.ends_with(".dll");
        if folder == Some("bin") && wanted && !name.contains(':') {
            std::io::copy(&mut entry, &mut fs::File::create(target.join(name))?)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stream {
    pub index: i64,
    /// `audio`, `video`, `subtitle` ou `attachment`.
    pub kind: String,
    pub codec: String,
    /// Uma capa presa ao áudio, que não é vídeo de verdade.
    pub is_cover: bool,
    /// Em Hz e em bits por segundo. 0 quando o arquivo não diz.
    pub sample_rate: i64,
    pub bit_rate: i64,
    pub sample_format: String,
    pub bits: i64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    pub seconds: f64,
    pub bit_rate: i64,
    /// As tags do arquivo e depois as das faixas de áudio.
    pub tags: Vec<(String, String)>,
    pub streams: Vec<Stream>,
}

impl Info {
    fn parse(answer: &Value) -> Self {
        let read = |stream: &Value| {
            let text = |key: &str| stream.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
            let number = |key: &str| text(key).parse().unwrap_or(0);
            Some(Stream {
                sample_rate: number("sample_rate"),
                bit_rate: number("bit_rate"),
                sample_format: text("sample_fmt"),
                bits: number("bits_per_raw_sample"),
                index: stream.get("index")?.as_i64()?,
                kind: text("codec_type"),
                codec: text("codec_name"),
                is_cover: stream.pointer("/disposition/attached_pic").and_then(Value::as_i64) == Some(1),
            })
        };
        let seconds = answer.pointer("/format/duration").and_then(Value::as_str).and_then(|text| text.parse().ok());
        let streams: Vec<&Value> = answer.get("streams").and_then(Value::as_array).into_iter().flatten().collect();
        let audio = streams.iter().filter(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("audio"));
        let tags = audio.map(|stream| stream.get("tags")).collect::<Vec<_>>();
        let tags = std::iter::once(answer.pointer("/format/tags")).chain(tags).flatten().filter_map(Value::as_object);
        let tags = tags.flatten().map(|(name, value)| (name.clone(), value.as_str().unwrap_or_default().to_owned()));
        let bit_rate = answer.pointer("/format/bit_rate").and_then(Value::as_str).and_then(|text| text.parse().ok());
        Self {
            bit_rate: bit_rate.unwrap_or(0),
            tags: tags.collect(),
            seconds: seconds.unwrap_or(0.0),
            streams: streams.into_iter().filter_map(read).collect(),
        }
    }

    pub fn of(&self, kind: &str) -> impl Iterator<Item = &Stream> {
        self.streams.iter().filter(move |stream| stream.kind == kind && !stream.is_cover)
    }

    /// Uma tag, sem ligar para maiúsculas.
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    pub fn cover(&self) -> Option<&Stream> {
        self.streams.iter().find(|stream| stream.kind == "video" && stream.is_cover)
    }
}

/// As faixas de um arquivo.
pub fn probe(ffmpeg: &Ffmpeg, path: &Path) -> Result<Info> {
    let output = command(&ffmpeg.ffprobe())
        .args(["-v", "error", "-show_streams", "-show_format", "-of", "json", "-i"])
        .arg(path)
        .output()
        .map_err(|_| tr("Não foi possível ler as informações do arquivo."))?;
    if !output.status.success() {
        return Err(tr("O arquivo não pôde ser lido. Ele pode estar corrompido ou em um formato sem suporte."));
    }
    let answer = serde_json::from_slice(&output.stdout);
    answer.map(|answer| Info::parse(&answer)).map_err(|_| tr("Não foi possível ler as informações do arquivo."))
}

/// A pergunta feita antes de instalar, para converter.
pub fn install_question() -> String {
    tr!(
        "Para converter, o KeyTune precisa do FFmpeg, que não foi encontrado. Ele será baixado das versões oficiais (cerca de {size} MB) e guardado na pasta de recursos do KeyTune.\n\nDeseja instalar o FFmpeg e converter agora?",
        size = DOWNLOAD_MB
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn extracts_only_the_programs() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for name in [
            format!("p/bin/{FFMPEG}"),
            format!("p/bin/{FFPROBE}"),
            "p/bin/avcodec.dll".into(),
            "p/LICENSE.txt".into(),
            "p/doc/x.dll".into(),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.finish().unwrap();
        let target = folder.path().join("bin");
        extract(&archive, &target).unwrap();
        assert_eq!(fs::read_dir(&target).unwrap().count(), 3);
        assert!(Ffmpeg::at(target).is_some());
    }

    #[test]
    fn finds_the_right_checksum() {
        let sum = "a".repeat(64);
        let sums = format!("{}  outro.zip\n{sum} *ffmpeg.zip\ncurta ffmpeg.zip\n", "b".repeat(64));
        assert_eq!(checksum(&sums, "ffmpeg.zip"), Some(sum));
        assert_eq!(checksum(&sums, "nada.zip"), None);
    }
}
