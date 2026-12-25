//! `media.*`: a ponte dos plugins com o yt-dlp e o AutoDJ (`PluginHostAdapter` do Python).
//!
//! `resolve`, `info` e `download` rodam na linha de leitura do plugin. `analyze` pede à tela só o
//! serviço do AutoDJ e os ajustes do YouTube, e analisa fora dela. Nenhuma abre janela.

use std::path::Path;
use std::time::Duration;

use keytune_autodj::Request;
use keytune_core::i18n::tr;
use keytune_net::plugin_ytdlp::{self, DownloadRequest, InfoRequest, MAX_PLAYLIST_ITEMS};
use keytune_net::youtube;
use keytune_plugins::contract::HostError;
use keytune_plugins::host_api::{clamped, text_argument};
use keytune_tasks::ffmpeg::Ffmpeg;
use serde_json::{Value, json};

use super::bridge::{ask_ui, flag, net_error, processes, saved_account, track};
use crate::autodj::{Youtube, analysis_service, analyze_media};

pub const METHODS: [&str; 4] = ["media.resolve", "media.info", "media.download", "media.analyze"];

/// O mais que uma análise pode levar antes de ser abandonada.
const ANALYSIS_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Trata uma chamada `media.*`.
pub fn call(method: &str, arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    match method {
        "media.resolve" => resolve(arguments, storage),
        "media.info" => info(arguments, storage),
        "media.download" => download(arguments, storage),
        "media.analyze" => analyze(arguments, storage),
        other => Err(HostError::value(format!("Método desconhecido: {other}"))),
    }
}

/// A conta do YouTube só entra quando o plugin pede (`use_account_auth`).
fn account_if_asked(arguments: &Value, storage: &Path) -> Option<keytune_net::account::Account> {
    flag(arguments, "use_account_auth").then(|| saved_account(storage)).flatten()
}

/// Se o YouTube Music abre pelo yt-dlp ou pelo YouTube.js, nos ajustes do programa.
fn uses_youtubejs() -> Result<bool, HostError> {
    ask_ui(|app| app.state.borrow().settings.bool("youtube_music_use_youtubejs"))
}

/// O endereço de reprodução. Cabeçalhos de autenticação nunca saem para o plugin.
fn resolve(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let media = text_argument(arguments, "media_path", "");
    let media = media.trim();
    if !youtube::is_youtube_link(media) {
        return Ok(resolved(media, "", ""));
    }
    let youtubejs = uses_youtubejs()?;
    let account = account_if_asked(arguments, storage);
    let stream = youtube::stream(media, youtubejs, account.as_ref()).map_err(net_error)?;
    Ok(resolved(&stream.url, &stream.title, ""))
}

/// `{stream_url, title, artist}`.
fn resolved(url: &str, title: &str, artist: &str) -> Value {
    json!({"stream_url": url, "title": title, "artist": artist})
}

fn info(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let media = text_argument(arguments, "media_path", "");
    let account = account_if_asked(arguments, storage);
    let request = InfoRequest {
        media: &media,
        flat_playlist: flag(arguments, "flat_playlist"),
        playlist_limit: playlist_limit(arguments)?,
        account: account.as_ref(),
    };
    plugin_ytdlp::info(&request, processes()).map_err(HostError::runtime)
}

fn download(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let media = text_argument(arguments, "media_path", "");
    let destination = text_argument(arguments, "destination_directory", "");
    let format = text_argument(arguments, "format_selector", "");
    let template = text_argument(arguments, "filename_template", "");
    let account = account_if_asked(arguments, storage);
    let request = DownloadRequest {
        media: &media,
        destination: &destination,
        format_selector: &format,
        filename_template: &template,
        playlist: flag(arguments, "playlist"),
        playlist_limit: playlist_limit(arguments)?,
        account: account.as_ref(),
    };
    let files = plugin_ytdlp::download(&request, processes()).map_err(HostError::runtime)?;
    Ok(json!(files))
}

/// `playlist_limit`: de 1 a 500, 100 sem valor.
fn playlist_limit(arguments: &Value) -> Result<u32, HostError> {
    Ok(clamped(arguments, "playlist_limit", 100, 1, i64::from(MAX_PLAYLIST_ITEMS))? as u32)
}

/// O que a tela sabe e a análise precisa.
struct Access {
    service: Option<keytune_autodj::Service>,
    youtube: Youtube,
}

fn analyze(arguments: &Value, storage: &Path) -> Result<Value, HostError> {
    let media = text_argument(arguments, "media_path", "");
    let use_account = flag(arguments, "use_account_auth");
    let access = ask_ui(move |app| Access {
        service: analysis_service(),
        youtube: Youtube {
            use_youtubejs: app.state.borrow().settings.bool("youtube_music_use_youtubejs"),
            account: if use_account { app.account() } else { None },
        },
    })?;
    let Some(service) = access.service else {
        return Err(HostError::runtime("O serviço AutoDJ não está disponível."));
    };
    let ffmpeg = Ffmpeg::find(storage)
        .map(|found| found.ffmpeg())
        .ok_or_else(|| HostError::runtime(tr("O FFmpeg não foi encontrado.")))?;
    let request = Request::with_timeout(ANALYSIS_TIMEOUT);
    let _tracked = track(&request);
    let analysis = analyze_media(&service, &ffmpeg, &access.youtube, &media, &request)
        .map_err(|error| HostError::runtime(error.message()))?;
    serde_json::to_value(&analysis).map_err(|error| HostError::runtime(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_that_is_not_from_youtube_comes_back_untouched_without_headers() {
        let folder = tempfile::tempdir().unwrap();
        let path = "C:\\musicas\\a.mp3";
        let value = call("media.resolve", &json!({"media_path": format!("  {path} ")}), folder.path()).unwrap();
        assert_eq!(value, json!({"stream_url": path, "title": "", "artist": ""}));
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 3, "só o endereço, o título e o artista: nada de cabeçalhos");
    }

    #[test]
    fn the_account_only_joins_when_the_plugin_asks_for_it() {
        let folder = tempfile::tempdir().unwrap();
        assert!(account_if_asked(&json!({}), folder.path()).is_none());
        assert!(account_if_asked(&json!({"use_account_auth": true}), folder.path()).is_none());
    }

    #[test]
    fn the_playlist_limit_is_clamped_like_python_does() {
        assert_eq!(playlist_limit(&json!({})).unwrap(), 100);
        assert_eq!(playlist_limit(&json!({"playlist_limit": 0})).unwrap(), 1);
        assert_eq!(playlist_limit(&json!({"playlist_limit": 9999})).unwrap(), 500);
        assert_eq!(playlist_limit(&json!({"playlist_limit": "7"})).unwrap(), 7);
        assert!(playlist_limit(&json!({"playlist_limit": "muitos"})).is_err());
    }

    #[test]
    fn a_download_without_a_destination_says_so_before_anything_runs() {
        let folder = tempfile::tempdir().unwrap();
        // Sem yt-dlp nesta máquina a frase é a do programa; com ele, a da pasta. Nos dois casos
        // o pedido falha sem baixar nada.
        let error = call("media.download", &json!({"media_path": "https://youtu.be/abcdefghijk"}), folder.path())
            .unwrap_err();
        assert!(
            error.message == "Escolha uma pasta de destino para o download."
                || error.message == "O executável yt-dlp não está disponível.",
            "{}",
            error.message
        );
    }
}
