//! O que pedir ao yt-dlp e como chamar cada arquivo baixado.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::{podcasts, radio, youtube};

use crate::ffmpeg::Ffmpeg;
use crate::names::{self, Naming, Rules};

pub const AUDIO_QUALITIES: [&str; 7] = ["original", "m4a", "mp3_320", "mp3_256", "mp3_192", "mp3_128", "flac"];
pub const VIDEO_QUALITIES: [&str; 9] = ["best", "2160", "1440", "1080", "720", "480", "360", "240", "144"];

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub video: bool,
    pub audio_quality: String,
    pub video_quality: String,
    /// 0 mantém a original.
    pub sample_rate: i64,
}

impl Choice {
    /// O formato para onde o áudio é convertido, com a taxa em kbps.
    fn codec(&self) -> Option<(&str, Option<&str>)> {
        match self.audio_quality.split_once('_') {
            Some((codec, rate)) => Some((codec, Some(rate))),
            None if self.audio_quality == "original" => None,
            None => Some((&self.audio_quality, None)),
        }
    }

    /// A extensão do arquivo final, ou `None` quando o áudio mantém a do original.
    pub fn extension(&self) -> Option<&str> {
        if self.video { Some("mp4") } else { self.codec().map(|(codec, _)| codec) }
    }

    /// Se a taxa de amostragem faz diferença: só quando o áudio é refeito.
    pub fn resamples(quality: &str) -> bool {
        !["original", "m4a"].contains(&quality)
    }

    /// Se sem o FFmpeg o pedido não sai por inteiro.
    pub fn needs_ffmpeg(&self) -> bool {
        self.video || Self::resamples(&self.audio_quality)
    }

    pub fn arguments(&self, ffmpeg: Option<&Ffmpeg>) -> Vec<String> {
        let limit = match self.video_quality.as_str() {
            "best" => String::new(),
            height => format!("[height<={height}]"),
        };
        let format = match (self.video, ffmpeg.is_some(), limit.is_empty()) {
            // Sem o FFmpeg, só o que já traz imagem e som juntos.
            (true, false, true) => "b".to_owned(),
            (true, false, false) => format!("b{limit}/b"),
            (true, true, true) => "bv*+ba/b".to_owned(),
            (true, true, false) => format!("bv*{limit}+ba/b{limit}/bv*+ba/b"),
            (false, ..) if self.audio_quality == "m4a" => "bestaudio[ext=m4a]/bestaudio/best".to_owned(),
            (false, ..) => "bestaudio/best".to_owned(),
        };
        let mut list = vec!["-f".to_owned(), format];
        let Some(ffmpeg) = ffmpeg else { return list };
        let mut add = |arguments: &[&str]| list.extend(arguments.iter().map(|argument| (*argument).to_owned()));
        add(&["--ffmpeg-location", &ffmpeg.folder().to_string_lossy(), "--embed-metadata"]);
        if self.video {
            add(&["--merge-output-format", "mp4"]);
        } else if let Some((codec, rate)) = self.codec() {
            add(&["-x", "--audio-format", codec]);
            if let Some(rate) = rate {
                add(&["--audio-quality", &format!("{rate}K")]);
            }
            if self.sample_rate != 0 && Self::resamples(&self.audio_quality) {
                add(&["--postprocessor-args", &format!("ExtractAudio:-ar {}", self.sample_rate)]);
            }
        }
        list
    }
}

const INVALID: &str = "<>:\"/\\|?*";

/// Um nome que o Windows aceita. Vazio quando não sobra nada.
fn clean(text: &str, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().map(|c| if INVALID.contains(c) || c.is_control() { '_' } else { c }).collect();
    let text: String = text.trim_end_matches(['.', ' ']).chars().take(limit).collect();
    let text = text.trim_end_matches(['.', ' ']);
    let base = text.split('.').next().unwrap_or_default().trim().to_uppercase();
    let numbered = |name: &str| {
        base.strip_prefix(name)
            .is_some_and(|rest| rest.len() == 1 && rest != "0" && rest.bytes().all(|b| b.is_ascii_digit()))
    };
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || numbered("COM") || numbered("LPT");
    if reserved { format!("_{text}") } else { text.to_owned() }
}

/// A pasta de uma playlist inteira.
pub fn folder_name(title: &str) -> String {
    folder_name_or(title, "Playlist")
}

/// O nome de uma pasta feito do título, ou `fallback` se o título não deixa nada aproveitável.
pub fn folder_name_or(title: &str, fallback: &str) -> String {
    let name = clean(title, 100);
    if name.is_empty() { fallback.to_owned() } else { name }
}

/// A pasta dos episódios de um podcast.
pub fn podcast_folder(podcast_title: &str) -> String {
    folder_name_or(podcast_title, &tr("Podcasts"))
}

/// Um item a baixar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    /// A mídia e, depois de [`select`], o endereço que o yt-dlp baixa.
    pub url: String,
    /// O nome que o KeyTune mostra para ele.
    pub title: String,
    /// A subpasta, dentro da pasta de destino, para onde ele vai (a playlist ou o álbum dele).
    pub folder: String,
    /// O lugar na playlist, a partir de 1. 0 para um item solto.
    pub position: usize,
    pub playlist_size: usize,
    pub playlist: String,
    pub artist: String,
    /// O título que vale para o nome do arquivo, quando se sabe qual é.
    pub name_title: String,
}

impl Item {
    fn naming(&self) -> Naming {
        Naming {
            position: self.position,
            playlist_size: self.playlist_size,
            playlist: self.playlist.clone(),
            artist: self.artist.clone(),
            title: self.name_title.clone(),
        }
    }
}

/// O que sobra de um pedido de download.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    pub items: Vec<Item>,
    /// Os que não são baixáveis (arquivos do computador, rádios, listas) e ficaram de fora.
    pub skipped: usize,
}

/// Deixa só o que o yt-dlp baixa. `source` diz o endereço a baixar de cada mídia, ou `None`.
///
/// Repetições contam uma vez só por pasta: a mesma faixa duas vezes na lista não
/// é baixada duas vezes, mas cada playlist fica completa na pasta dela.
pub fn select(items: Vec<Item>, source: impl Fn(&str) -> Option<String>) -> Selection {
    let mut seen = HashSet::new();
    let mut selection = Selection::default();
    for item in items {
        let Some(url) = source(&item.url) else {
            selection.skipped += 1;
            continue;
        };
        if seen.insert((url.clone(), item.folder.clone())) {
            selection.items.push(Item { url, ..item });
        }
    }
    selection
}

/// Onde e com que nome um item é gravado.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub directory: PathBuf,
    /// Sem a extensão. Vazio quando não há título: vale o do yt-dlp.
    pub stem: String,
}

/// A pasta e o nome de cada item, antes de a fila começar: assim dois downloads
/// ao mesmo tempo nunca disputam o mesmo arquivo, nem um deles grava por cima
/// do que já está na pasta. `taken` diz os nomes já usados numa pasta.
pub fn plan(
    items: &[Item],
    base: &Path,
    rules: &Rules,
    taken: impl Fn(&Path) -> HashSet<String>,
) -> Result<Vec<Job>, String> {
    let mut used: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut jobs = Vec::with_capacity(items.len());
    for item in items {
        let directory = if item.folder.is_empty() { base.to_owned() } else { base.join(&item.folder) };
        let names = used.entry(directory.clone()).or_insert_with(|| taken(&directory));
        let stem = names::preferred_stem(&item.naming(), rules, &names::file_stem(&item.title))?;
        jobs.push(Job { stem: names::unique_stem(&stem, names), directory });
    }
    Ok(jobs)
}

/// O endereço que o yt-dlp baixa de uma mídia, ou `None` se ela não pode ser baixada.
///
/// Do YouTube só vale um vídeo: listas, buscas e referências internas nunca
/// puxam uma playlist inteira sem a pessoa pedir. De outros sites vale o
/// endereço, menos o de uma rádio (um stream que não termina) ou de uma playlist.
pub fn source_url(media_path: &str) -> Option<String> {
    let path = media_path.trim();
    if path.to_lowercase().contains(radio::MARK) {
        return None;
    }
    // O arquivo do episódio, sem a marca de podcast que só o KeyTune entende.
    let path = path.find(podcasts::MARK).map_or(path, |at| &path[..at]);
    let lower = path.to_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    if youtube::is_youtube_link(path) {
        return keytune_core::bookmarks::youtube_video_id(path).map(|id| format!("https://www.youtube.com/watch?v={id}"));
    }
    (!keytune_core::media::is_playlist(path)).then(|| path.to_owned())
}

/// Dá a cada pasta da fila um nome que ainda não foi usado: "nome", "nome (2)"...
pub fn unique_folder_name(name: &str, used: &mut HashSet<String>) -> String {
    names::unique_stem(name, used)
}

/// A pasta que contém todos os arquivos, ou a do primeiro se não têm nada em comum.
pub fn common_folder(files: &[String]) -> String {
    let folders: Vec<PathBuf> = files.iter().filter_map(|file| Some(Path::new(file).parent()?.to_owned())).collect();
    let Some(first) = folders.first() else { return String::new() };
    let mut common: Vec<_> = first.components().collect();
    for folder in &folders[1..] {
        let shared = common.iter().zip(folder.components()).take_while(|(known, other)| *known == other).count();
        common.truncate(shared);
    }
    if common.is_empty() {
        return first.to_string_lossy().into_owned();
    }
    common.iter().collect::<PathBuf>().to_string_lossy().into_owned()
}

/// O nome que o arquivo vai ter, para a pessoa conferir antes de baixar.
pub fn preview(sample: &Item, choice: &Choice, rules: &Rules) -> String {
    let stem = match names::preferred_stem(&sample.naming(), rules, &names::file_stem(&sample.title)) {
        Ok(stem) if stem.is_empty() => tr("Título da mídia"),
        Ok(stem) => stem,
        Err(reason) => return reason,
    };
    match choice.extension() {
        Some(extension) => format!("{stem}.{extension}"),
        None => tr!("{name} (extensão do original)", name = stem),
    }
}

/// O aviso de que o vídeo baixado não tem a altura pedida. Vazio se tem.
pub fn describe_quality_difference(choice: &Choice, height: Option<i64>) -> String {
    let Ok(requested) = choice.video_quality.parse::<i64>() else { return String::new() };
    match height {
        Some(actual) if choice.video && actual > 0 && actual != requested => tr!(
            "A qualidade {requested}p não estava disponível; o vídeo foi baixado em {actual}p.",
            requested = requested,
            actual = actual
        ),
        _ => String::new(),
    }
}

/// O aviso de que o site não tinha o formato nativo pedido e, sem o FFmpeg para
/// converter, o áudio veio em outro. Vazio se todos vieram no formato.
pub fn describe_format_difference(choice: &Choice, paths: &[String]) -> String {
    const NATIVE: &str = "m4a";
    if choice.video || choice.audio_quality != NATIVE {
        return String::new();
    }
    let mut others: Vec<String> = paths
        .iter()
        .filter_map(|path| Some(Path::new(path).extension()?.to_string_lossy().to_uppercase()))
        .filter(|extension| !extension.is_empty() && *extension != NATIVE.to_uppercase())
        .collect();
    others.sort();
    others.dedup();
    if others.is_empty() {
        return String::new();
    }
    tr!(
        "O site não tinha o áudio em {wanted} e, sem o FFmpeg para converter, ele veio em {formats}.",
        wanted = NATIVE.to_uppercase(),
        formats = others.join(", ")
    )
}

/// Os nomes que já existem na pasta, para não gravar por cima.
pub fn existing_stems(folder: &std::path::Path) -> HashSet<String> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    files
        .filter_map(|file| Some(PathBuf::from(file.file_name()).file_stem()?.to_string_lossy().to_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(video: bool, audio: &str, height: &str) -> Choice {
        Choice { video, audio_quality: audio.into(), video_quality: height.into(), sample_rate: 44_100 }
    }

    #[test]
    fn asks_for_what_was_chosen() {
        assert_eq!(choice(false, "mp3_320", "best").arguments(None), ["-f", "bestaudio/best"]);
        assert_eq!(choice(true, "original", "720").arguments(None), ["-f", "b[height<=720]/b"]);
        let folder = tempfile::tempdir().unwrap();
        let Some(ffmpeg) = Ffmpeg::find(folder.path()) else { return };
        let text = |choice: Choice| choice.arguments(Some(&ffmpeg)).join(" ");
        assert!(
            text(choice(false, "mp3_320", "best"))
                .ends_with("-x --audio-format mp3 --audio-quality 320K --postprocessor-args ExtractAudio:-ar 44100")
        );
        assert!(text(choice(false, "m4a", "best")).ends_with("--embed-metadata -x --audio-format m4a"));
        assert!(text(choice(false, "original", "best")).ends_with("--embed-metadata"));
        assert!(text(choice(true, "original", "1080")).starts_with("-f bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b"));
        assert!(choice(false, "flac", "best").needs_ffmpeg() && !choice(false, "m4a", "best").needs_ffmpeg());
    }

    fn item(title: &str, position: usize) -> Item {
        Item { url: format!("https://x/{position}"), title: title.into(), position, ..Item::default() }
    }

    #[test]
    fn names_are_valid_and_unique() {
        let items = [
            item("A/B: c?", 1),
            item("a/b: c?", 2),
            item("https://x/watch?v=1", 3),
            item("con.txt", 4),
            item("Fim...", 5),
        ];
        let stems = |items: &[Item], rules: &Rules, used: &[&str]| -> Vec<String> {
            let taken = |_: &Path| used.iter().map(|name| name.to_string()).collect();
            plan(items, Path::new("pasta"), rules, taken).unwrap().into_iter().map(|job| job.stem).collect()
        };
        let plain = Rules::default();
        assert_eq!(stems(&items, &plain, &[]), ["A_B_ c_", "a_b_ c_ (2)", "", "con.txt", "Fim"]);
        assert_eq!(stems(&items[4..], &plain, &["fim"]), ["Fim (2)"]);
        let sized: Vec<Item> = items[..3].iter().map(|item| Item { playlist_size: 120, ..item.clone() }).collect();
        let numbered = Rules { number: true, pattern: String::new() };
        assert_eq!(stems(&sized, &numbered, &[]), ["001 - A_B_ c_", "002 - a_b_ c_", "003 - KeyTune"]);
        assert_eq!(
            (folder_name(" .. "), folder_name("Com1"), folder_name("Rock/Pop")),
            ("Playlist".into(), "_Com1".into(), "Rock_Pop".into())
        );
    }

    #[test]
    fn each_folder_keeps_its_own_names() {
        let entry = |title: &str, folder: &str| Item { folder: folder.into(), ..item(title, 0) };
        let items = [entry("Faixa", "Rock"), entry("Faixa", "Pop"), entry("Faixa", "Rock"), entry("Faixa", "")];
        let jobs = plan(&items, Path::new("base"), &Rules::default(), |_| HashSet::new()).unwrap();
        let shown: Vec<_> = jobs.iter().map(|job| (job.directory.to_string_lossy().replace('\\', "/"), job.stem.clone())).collect();
        assert_eq!(
            shown,
            [
                ("base/Rock".to_owned(), "Faixa".to_owned()),
                ("base/Pop".to_owned(), "Faixa".to_owned()),
                ("base/Rock".to_owned(), "Faixa (2)".to_owned()),
                ("base".to_owned(), "Faixa".to_owned()),
            ]
        );
    }

    #[test]
    fn the_template_decides_the_names_and_a_bad_one_stops_the_queue() {
        let song = Item {
            artist: "Artista".into(),
            name_title: "Canção".into(),
            playlist: "Lista".into(),
            playlist_size: 12,
            ..item("Artista — Canção", 3)
        };
        let rules = Rules { number: true, pattern: "{número} - {título}".into() };
        let jobs = plan(std::slice::from_ref(&song), Path::new("base"), &rules, |_| HashSet::new()).unwrap();
        assert_eq!(jobs[0].stem, "03 - Canção");
        let wrong = Rules { number: false, pattern: "{ano}".into() };
        assert!(plan(&[song], Path::new("base"), &wrong, |_| HashSet::new()).is_err());
    }

    #[test]
    fn keeps_what_can_be_downloaded_once_per_folder() {
        let source = |path: &str| path.starts_with("https://").then(|| path.to_owned());
        let entry = |url: &str, folder: &str| Item { url: url.into(), folder: folder.into(), ..Item::default() };
        let picked = vec![
            entry("https://a", "Rock"),
            entry("https://a", "Rock"),
            entry("https://a", "Pop"),
            entry("C:\\musica\\a.mp3", ""),
            entry("http://radio#keytune-radio=1", ""),
        ];
        let selection = select(picked, |path| source(path).filter(|url| !url.contains("keytune-radio")));
        assert_eq!(selection.items.len(), 2);
        assert_eq!(selection.skipped, 2);
    }

    #[test]
    fn tells_what_can_be_downloaded() {
        let youtube = |id: &str| Some(format!("https://www.youtube.com/watch?v={id}"));
        assert_eq!(source_url("https://youtu.be/dQw4w9WgXcQ"), youtube("dQw4w9WgXcQ"));
        assert_eq!(source_url("https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=x"), youtube("dQw4w9WgXcQ"));
        assert_eq!(source_url("https://www.youtube.com/playlist?list=PL1"), None);
        assert_eq!(source_url("https://example.com/x.mp3"), Some("https://example.com/x.mp3".to_owned()));
        assert_eq!(source_url("C:\\musicas\\local.mp3"), None);
        assert_eq!(source_url("https://radio.example.com/stream#keytune-radio=abc"), None);
        assert_eq!(source_url("https://example.com/lista.m3u"), None);
        assert_eq!(source_url("ytmusic://playlist/PL1"), None);
        let episode = "https://exemplo.com/ep.mp3#keytune-podcast=feed";
        assert_eq!(source_url(episode), Some("https://exemplo.com/ep.mp3".to_owned()));
    }

    #[test]
    fn folders_are_unique_and_the_common_one_is_found() {
        let mut used = HashSet::new();
        let names: Vec<_> = ["Mix", "mix", "Mix", "Outra"].iter().map(|name| unique_folder_name(name, &mut used)).collect();
        assert_eq!(names, ["Mix", "mix (2)", "Mix (3)", "Outra"]);
        let files = |paths: &[&str]| paths.iter().map(|path| path.to_string()).collect::<Vec<_>>();
        let found = common_folder(&files(&["D:\\Musicas\\Rock\\a.webm", "D:\\Musicas\\Pop\\b.webm", "D:\\Musicas\\c.webm"]));
        assert_eq!(found, "D:\\Musicas");
        assert_eq!(common_folder(&files(&["D:\\Musicas\\a.webm"])), "D:\\Musicas");
        assert_eq!(common_folder(&[]), "");
    }

    #[test]
    fn previews_the_name_with_the_final_extension() {
        let song = Item { artist: "Artista".into(), name_title: "Canção".into(), ..item("Artista — Canção", 0) };
        let audio = |quality: &str| Choice { video: false, audio_quality: quality.into(), video_quality: "best".into(), sample_rate: 0 };
        let rules = Rules { number: false, pattern: "{artista} - {título}".into() };
        assert_eq!(preview(&song, &audio("mp3_320"), &rules), "Artista - Canção.mp3");
        assert_eq!(preview(&song, &audio("original"), &Rules::default()), "Artista — Canção (extensão do original)");
        let video = Choice { video: true, ..audio("original") };
        assert_eq!(preview(&Item::default(), &video, &Rules::default()), "Título da mídia.mp4");
        let wrong = Rules { number: false, pattern: "{ano}".into() };
        assert_eq!(preview(&song, &audio("flac"), &wrong), "O modelo tem um campo desconhecido.");
    }

    #[test]
    fn says_when_the_quality_or_format_was_not_the_one_asked() {
        let video = Choice { video: true, audio_quality: "original".into(), video_quality: "1080".into(), sample_rate: 0 };
        assert_eq!(describe_quality_difference(&video, Some(1080)), "");
        assert_eq!(describe_quality_difference(&video, None), "");
        assert_eq!(
            describe_quality_difference(&video, Some(720)),
            "A qualidade 1080p não estava disponível; o vídeo foi baixado em 720p."
        );
        let best = Choice { video_quality: "best".into(), ..video.clone() };
        assert_eq!(describe_quality_difference(&best, Some(720)), "");
        let audio = Choice { video: false, audio_quality: "m4a".into(), ..video };
        let files = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(describe_format_difference(&audio, &files(&["a.m4a", "b.M4A"])), "");
        assert_eq!(
            describe_format_difference(&audio, &files(&["a.m4a", "b.webm", "c.opus", "d.webm"])),
            "O site não tinha o áudio em M4A e, sem o FFmpeg para converter, ele veio em OPUS, WEBM."
        );
        let mp3 = Choice { audio_quality: "mp3_320".into(), ..audio };
        assert_eq!(describe_format_difference(&mp3, &files(&["a.webm"])), "");
    }
}
