//! Faixas de áudio dos vídeos dublados do YouTube.
//!
//! Um vídeo pode trazer o áudio original e várias dublagens. A preferência vale para
//! tudo o que toca; a escolha feita para uma mídia vale só para ela, nesta sessão. O
//! YouTube.js lista as faixas; quem toca uma faixa que não é a padrão é sempre o
//! yt-dlp, o único que consegue a mídia inteira dela.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::account::Account;
use crate::http::Result;
use crate::stream_cache;
use crate::youtube::{self, Stream};
use crate::yt_request::{Access, Locale, flag, text};

pub const CHOICE_ORIGINAL: &str = "original";
/// Os idiomas oferecidos nas preferências; a escolha por mídia aceita qualquer faixa do vídeo.
pub const LANGUAGES: [&str; 15] =
    ["pt", "en", "es", "fr", "de", "it", "nl", "pl", "tr", "ru", "ar", "hi", "ja", "ko", "zh"];
/// O yt-dlp marca o áudio original com esta preferência de idioma.
const ORIGINAL_LANGUAGE_PREFERENCE: i64 = 10;

/// As faixas escolhidas por mídia, pelo id do vídeo, até o KeyTune fechar.
static CHOICES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioTrack {
    pub id: String,
    pub name: String,
    pub language: String,
    pub default: bool,
    pub original: bool,
    pub descriptive: bool,
}

impl AudioTrack {
    /// Como o yt-dlp reconhece esta faixa entre os formatos: "original" ou o idioma.
    pub fn selector(&self) -> &str {
        if self.original { CHOICE_ORIGINAL } else { &self.language }
    }

    /// O nome na lista; a audiodescrição avisa.
    pub fn label(&self) -> String {
        if self.descriptive { tr!("{name} (audiodescrição)", name = self.name) } else { self.name.clone() }
    }
}

/// A preferência como a janela de preferências a guarda: "original", um idioma ou vazio.
pub fn normalize_preference(preference: &str) -> String {
    let preference = preference.trim();
    if preference == CHOICE_ORIGINAL || LANGUAGES.contains(&preference) { preference.to_owned() } else { String::new() }
}

fn choices<T>(work: impl FnOnce(&mut HashMap<String, String>) -> T) -> T {
    let mut guard = CHOICES.lock().unwrap_or_else(PoisonError::into_inner);
    work(guard.get_or_insert_with(HashMap::new))
}

/// A faixa escolhida para a mídia, que passa na frente da preferência até o KeyTune fechar.
pub fn set_media_choice(media_path: &str, track_id: &str) {
    if let Some(video) = youtube_video_id(media_path) {
        choices(|all| all.insert(video.to_owned(), track_id.trim().to_owned()));
    }
}

/// `(escolha, feita para esta mídia)`: a faixa pedida ou, sem pedido, a preferência.
pub fn choice_for(media_path: &str, preference: &str) -> (String, bool) {
    let asked = youtube_video_id(media_path).and_then(|video| choices(|all| all.get(video).cloned()));
    match asked {
        Some(choice) => (choice, true),
        None => (normalize_preference(preference), false),
    }
}

/// A faixa que atende a `choice`: o id de uma faixa, "original" ou um idioma.
pub fn pick_track<'a>(tracks: &'a [AudioTrack], choice: &str) -> Option<&'a AudioTrack> {
    let choice = choice.trim();
    if choice.is_empty() {
        return None;
    }
    if choice == CHOICE_ORIGINAL {
        return tracks.iter().find(|track| track.original);
    }
    if let Some(track) = tracks.iter().find(|track| track.id == choice) {
        return Some(track);
    }
    let wanted = choice.to_lowercase();
    let base = |language: &str| language.to_lowercase().split('-').next().unwrap_or_default().to_owned();
    let mut matches: Vec<&AudioTrack> = tracks.iter().filter(|track| base(&track.language) == base(&wanted)).collect();
    // Entre as faixas do idioma, a comum vem antes da audiodescrição.
    matches.sort_by_key(|track| (track.descriptive, track.language.to_lowercase() != wanted));
    matches.first().copied()
}

fn youtubejs_tracks(media_path: &str, names: bool, access: &Access) -> std::result::Result<Vec<AudioTrack>, String> {
    let answer = access.call_anonymous("audio_tracks", json!({ "media_url": media_path.trim(), "names": names }))?;
    let entries = answer.get("tracks").and_then(Value::as_array).into_iter().flatten();
    Ok(entries
        .filter(|entry| entry.is_object() && !text(entry, "id").is_empty())
        .map(|entry| {
            let language = text(entry, "language");
            let name = match text(entry, "name") {
                name if name.is_empty() => language.clone(),
                name => name,
            };
            AudioTrack {
                id: text(entry, "id"),
                name,
                language,
                default: flag(entry, "default"),
                original: flag(entry, "original"),
                descriptive: flag(entry, "descriptive"),
            }
        })
        .collect())
}

/// O que o yt-dlp deve tocar em `media_path`, ou vazio quando a faixa padrão já serve.
///
/// Vazio é o caminho de sempre, rápido. Só um vídeo dublado cuja faixa pedida não é a
/// padrão passa pelo yt-dlp com a faixa escolhida.
pub fn selector_for_playback(media_path: &str, preference: &str, access: &Access) -> String {
    let (choice, for_this_media) = choice_for(media_path, preference);
    if choice.is_empty() {
        return String::new();
    }
    let language_only = || choice.split('.').next().unwrap_or_default().to_owned();
    if !access.youtubejs {
        // Sem a lista do YouTube.js, o yt-dlp procura a faixa nos formatos que ele mesmo traz.
        return language_only();
    }
    match youtubejs_tracks(media_path, false, access) {
        Err(error) => {
            eprintln!("O YouTube.js não listou as faixas de áudio: {error}");
            if for_this_media { language_only() } else { String::new() }
        }
        Ok(tracks) => match pick_track(&tracks, &choice) {
            Some(track) if !track.default => track.selector().to_owned(),
            _ => String::new(),
        },
    }
}

/// O áudio do vídeo, na faixa que a pessoa pediu: a escolha dela para a mídia ou a preferência.
pub fn stream(
    link: &str,
    youtubejs: bool,
    account: Option<&Account>,
    preference: &str,
    locale: &Locale,
) -> Result<Stream> {
    let (choice, _) = choice_for(link, preference);
    let selector = if choice.is_empty() {
        String::new()
    } else {
        let access = Access { youtubejs, locale: locale.clone(), account: None };
        selector_for_playback(link, preference, &access)
    };
    youtube::stream_with_audio(link, youtubejs, account, &selector)
}

/// A chave do áudio de `link` no cache de endereços: a mídia e a faixa de áudio pedida,
/// porque outra faixa é outro endereço.
fn stream_key(link: &str, preference: &str) -> String {
    format!("{}\u{1f}{}", link.trim(), choice_for(link, preference).0)
}

/// O áudio de `link` que já foi localizado antes da hora (veja [`Prefetch`]), se ainda vale.
pub fn cached_stream(link: &str, preference: &str) -> Option<Stream> {
    stream_cache::cached(&stream_key(link, preference))
}

/// Guarda o áudio já localizado de `link`. `false` se ele não pode ser guardado: uma
/// transmissão ao vivo, ou um endereço que já está para vencer.
pub fn remember_stream(link: &str, preference: &str, stream: &Stream) -> bool {
    stream_cache::store(&stream_key(link, preference), stream)
}

/// Esquece o endereço guardado de `link`, por exemplo porque o MPV não conseguiu abri-lo.
pub fn forget_stream(link: &str, preference: &str) {
    stream_cache::forget(&stream_key(link, preference));
}

/// A busca antecipada do áudio de `link`, para a passagem entre faixas abrir a seguinte sem
/// esperar a rede (`prefetch_stream_url` do Python). Uma só por mídia de cada vez, e uma que
/// falhou só se repete depois de um minuto. Terminar ou largar o valor encerra a busca.
pub struct Prefetch {
    key: String,
    found: bool,
}

impl Prefetch {
    /// Começa a busca, se vale: o endereço ainda não está guardado, nem sendo buscado, nem falhou há pouco.
    pub fn begin(link: &str, preference: &str) -> Option<Self> {
        let key = stream_key(link, preference);
        stream_cache::begin(&key).then_some(Self { key, found: false })
    }

    /// Localiza o áudio, como [`stream`], e o guarda. `false` se ele não pode ser guardado
    /// (uma transmissão ao vivo, ou um endereço que já vence).
    pub fn run(
        mut self,
        link: &str,
        youtubejs: bool,
        account: Option<&Account>,
        preference: &str,
        locale: &Locale,
    ) -> Result<bool> {
        let found = stream(link, youtubejs, account, preference, locale)?;
        self.found = stream_cache::store(&self.key, &found);
        Ok(self.found)
    }
}

impl Drop for Prefetch {
    fn drop(&mut self) {
        stream_cache::end(&self.key, self.found);
    }
}

/// As faixas de áudio da mídia; só há o que escolher se forem duas ou mais.
pub fn list(media_path: &str, access: &Access) -> std::result::Result<Vec<AudioTrack>, String> {
    if access.youtubejs {
        match youtubejs_tracks(media_path, true, access) {
            Ok(tracks) => return Ok(tracks),
            Err(error) => eprintln!("O YouTube.js não listou as faixas de áudio; usando o yt-dlp: {error}"),
        }
    }
    list_with_yt_dlp(media_path)
}

fn list_with_yt_dlp(media_path: &str) -> std::result::Result<Vec<AudioTrack>, String> {
    let javascript = youtube::javascript();
    let mut arguments: Vec<&str> = javascript.iter().map(String::as_str).collect();
    arguments.extend([
        "--extractor-args",
        "youtube:player_client=visionos",
        "--no-playlist",
        "--ignore-no-formats-error",
        "--socket-timeout",
        "20",
        "--",
        media_path.trim(),
    ]);
    let info = youtube::run(&arguments).map_err(|error| match error.to_string() {
        detail if detail.is_empty() => tr("O yt-dlp não conseguiu listar as faixas de áudio."),
        detail => detail,
    })?;
    Ok(tracks_from_yt_dlp(&info))
}

/// O formato é o do áudio original do vídeo.
pub fn is_original_format(format: &Value) -> bool {
    format.get("language_preference").and_then(Value::as_i64) == Some(ORIGINAL_LANGUAGE_PREFERENCE)
        || text(format, "format_note").to_lowercase().contains(CHOICE_ORIGINAL)
}

/// As faixas distintas entre os formatos do yt-dlp; vazio quando o vídeo só tem uma.
pub fn tracks_from_yt_dlp(info: &Value) -> Vec<AudioTrack> {
    let mut tracks: Vec<AudioTrack> = Vec::new();
    for format in info.get("formats").and_then(Value::as_array).into_iter().flatten() {
        let language = text(format, "language");
        if language.is_empty() || tracks.iter().any(|track| track.id == language) || text(format, "vcodec") != "none" {
            continue;
        }
        let original = is_original_format(format);
        // A nota vem como "Portuguese, low": o nome é o que está antes da qualidade.
        let note = text(format, "format_note");
        let name = note.split(',').next().unwrap_or_default().trim();
        tracks.push(AudioTrack {
            id: language.clone(),
            name: if name.is_empty() { language.clone() } else { name.to_owned() },
            language,
            default: original,
            original,
            descriptive: false,
        });
    }
    if tracks.len() > 1 { tracks } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, language: &str, default: bool, original: bool, descriptive: bool) -> AudioTrack {
        AudioTrack {
            id: id.into(),
            name: format!("Faixa {id}"),
            language: language.into(),
            default,
            original,
            descriptive,
        }
    }

    fn entries() -> Vec<AudioTrack> {
        vec![
            track("en-US.4", "en-US", true, true, false),
            track("pt.3", "pt", false, false, false),
            track("es.9", "es", false, false, true),
            track("es.3", "es", false, false, false),
        ]
    }

    #[test]
    fn the_cached_address_depends_on_the_audio_track_asked_for() {
        let link = "https://www.youtube.com/watch?v=cacheKey001";
        assert_eq!(stream_key(link, ""), stream_key(&format!(" {link} "), ""));
        assert_ne!(stream_key(link, "pt"), stream_key(link, ""));
        assert_ne!(stream_key(link, "pt"), stream_key(link, "original"));
        // Uma preferência que não existe vale como nenhuma.
        assert_eq!(stream_key(link, "klingon"), stream_key(link, ""));
        let found = Stream { url: "https://rr1.example/a".into(), title: "A".into(), headers: Vec::new(), live: false };
        assert!(remember_stream(link, "pt", &found));
        assert_eq!(cached_stream(link, "pt"), Some(found));
        assert_eq!(cached_stream(link, ""), None);
        forget_stream(link, "pt");
        assert_eq!(cached_stream(link, "pt"), None);
    }

    #[test]
    fn a_prefetch_that_ends_without_an_address_is_not_repeated_at_once() {
        let link = "https://www.youtube.com/watch?v=prefetch001";
        let first = Prefetch::begin(link, "").expect("a primeira vale");
        assert!(Prefetch::begin(link, "").is_none(), "já está sendo buscada");
        drop(first);
        assert!(Prefetch::begin(link, "").is_none(), "falhou há pouco");
        // Outra mídia, ou outra faixa de áudio da mesma, é outra busca.
        assert!(Prefetch::begin("https://www.youtube.com/watch?v=prefetch002", "").is_some());
        assert!(Prefetch::begin(link, "pt").is_some());
    }

    #[test]
    fn a_choice_finds_its_track_by_id_original_or_language() {
        let tracks = entries();
        let id = |choice: &str| pick_track(&tracks, choice).map(|track| track.id.as_str());
        assert_eq!(id("pt.3"), Some("pt.3"));
        assert_eq!(id("original"), Some("en-US.4"));
        assert_eq!(id("en"), Some("en-US.4"));
        assert_eq!(id("ja"), None);
        assert_eq!(id(""), None);
        // A comum vem antes da audiodescrição.
        assert_eq!(id("es"), Some("es.3"));
    }

    #[test]
    fn the_preference_is_only_what_the_settings_offer() {
        assert_eq!(normalize_preference(" pt "), "pt");
        assert_eq!(normalize_preference("original"), "original");
        assert_eq!(normalize_preference("klingon"), "");
        assert_eq!(normalize_preference("pt-PT"), "");
    }

    #[test]
    fn the_choice_for_a_media_beats_the_preference() {
        let link = "https://www.youtube.com/watch?v=aaaaaaaaa01";
        assert_eq!(choice_for(link, "pt"), ("pt".to_owned(), false));
        set_media_choice(link, " es.3 ");
        assert_eq!(choice_for(link, "pt"), ("es.3".to_owned(), true));
        assert_eq!(choice_for("https://www.youtube.com/watch?v=aaaaaaaaa02", ""), (String::new(), false));
        // Uma mídia que não é do YouTube não guarda escolha.
        set_media_choice("C:/musica.mp3", "x");
        assert_eq!(choice_for("C:/musica.mp3", "en"), ("en".to_owned(), false));
    }

    #[test]
    fn the_selector_is_original_or_the_language() {
        let tracks = entries();
        assert_eq!(tracks[0].selector(), "original");
        assert_eq!(tracks[1].selector(), "pt");
        assert_eq!(tracks[2].label(), "Faixa es.9 (audiodescrição)");
        assert_eq!(tracks[1].label(), "Faixa pt.3");
    }

    #[test]
    fn without_a_choice_or_the_list_the_selector_comes_from_the_choice_itself() {
        let offline = Access { youtubejs: false, locale: Locale::default(), account: None };
        assert_eq!(selector_for_playback("https://www.youtube.com/watch?v=bbbbbbbbb01", "", &offline), "");
        assert_eq!(selector_for_playback("https://www.youtube.com/watch?v=bbbbbbbbb01", "pt", &offline), "pt");
        set_media_choice("https://www.youtube.com/watch?v=bbbbbbbbb02", "es.3");
        assert_eq!(selector_for_playback("https://www.youtube.com/watch?v=bbbbbbbbb02", "", &offline), "es");
    }

    #[test]
    fn yt_dlp_formats_become_tracks() {
        let info = json!({ "formats": [
            { "language": "en-US", "vcodec": "none", "format_note": "English (US) original, medium", "language_preference": 10 },
            { "language": "en-US", "vcodec": "none", "format_note": "English (US) original, low", "language_preference": 10 },
            { "language": "pt-BR", "vcodec": "none", "format_note": "Portuguese (Brazil), medium", "language_preference": -1 },
            { "language": "pt-BR", "vcodec": "avc1", "format_note": "1080p" },
            { "vcodec": "none" },
        ] });
        let tracks = tracks_from_yt_dlp(&info);
        assert_eq!(tracks.iter().map(|track| track.id.as_str()).collect::<Vec<_>>(), ["en-US", "pt-BR"]);
        assert_eq!(tracks[0].name, "English (US) original");
        assert!(tracks[0].original && tracks[0].default && !tracks[1].original);
        let single = json!({ "formats": [{ "language": "en", "vcodec": "none" }] });
        assert!(tracks_from_yt_dlp(&single).is_empty());
    }

    #[test]
    fn the_original_format_is_recognised_by_preference_or_note() {
        assert!(is_original_format(&json!({ "language_preference": 10 })));
        assert!(is_original_format(&json!({ "format_note": "English (original), low" })));
        assert!(!is_original_format(&json!({ "format_note": "Portuguese, low", "language_preference": -1 })));
    }
}
