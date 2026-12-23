//! O que pedir ao yt-dlp e como chamar cada arquivo baixado.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::ffmpeg::Ffmpeg;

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
    let name = clean(title, 100);
    if name.is_empty() { "Playlist".to_owned() } else { name }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub url: String,
    pub title: String,
    /// O lugar na playlist, a partir de 1.
    pub position: usize,
}

/// O nome de cada arquivo, sem a extensão e sem repetir nenhum, nem os de
/// `used`. Vazio quando não há título: aí vale o do yt-dlp. `numbered` é o
/// tamanho da playlist, para numerar.
pub fn stems(items: &[Item], numbered: Option<usize>, mut used: HashSet<String>) -> Vec<String> {
    let name = |item: &Item| {
        let title = if item.title.contains("://") || item.title.contains("watch?v=") { "" } else { &item.title };
        let title = clean(title, 150);
        match numbered {
            Some(size) => {
                let width = size.to_string().len().max(2);
                let title = if title.is_empty() { "KeyTune" } else { &title };
                format!("{:0width$} - {title}", item.position)
            }
            None => title,
        }
    };
    let mut unique = |stem: String| {
        if stem.is_empty() {
            return stem;
        }
        let names = std::iter::once(stem.clone()).chain((2..).map(|number| format!("{stem} ({number})")));
        names.into_iter().find(|name| used.insert(name.to_lowercase())).unwrap_or(stem)
    };
    items.iter().map(|item| unique(name(item))).collect()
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

    #[test]
    fn names_are_valid_and_unique() {
        let item = |title: &str, position| Item { url: String::new(), title: title.into(), position };
        let items = [
            item("A/B: c?", 1),
            item("a/b: c?", 2),
            item("https://x/watch?v=1", 3),
            item("con.txt", 4),
            item("Fim...", 5),
        ];
        assert_eq!(stems(&items, None, HashSet::new()), ["A_B_ c_", "a_b_ c_ (2)", "", "_con.txt", "Fim"]);
        assert_eq!(stems(&items[..3], Some(120), HashSet::new()), ["001 - A_B_ c_", "002 - a_b_ c_", "003 - KeyTune"]);
        assert_eq!(stems(&items[4..], None, HashSet::from(["fim".to_owned()])), ["Fim (2)"]);
        assert_eq!(
            (folder_name(" .. "), folder_name("Com1"), folder_name("Rock/Pop")),
            ("Playlist".into(), "_Com1".into(), "Rock_Pop".into())
        );
    }
}
