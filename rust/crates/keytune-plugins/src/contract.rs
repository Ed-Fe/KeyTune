//! O contrato entre o programa e os plugins: versões e quem pode chamar o quê.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::manifest::{HostInfo, Permission, Permissions};

pub const API_VERSION: &str = "3.0";
/// Os tempos de execução que este programa sabe abrir. O JavaScript existe como
/// pacote guardado, não como plugin ativo.
pub const RUNTIMES: [&str; 1] = ["python"];

/// O que o programa oferece aos plugins.
pub fn windows_host() -> HostInfo<'static> {
    HostInfo {
        platform: "windows",
        api_version: API_VERSION,
        keytune_version: keytune_core::constants::APP_VERSION,
        runtimes: &RUNTIMES,
    }
}

/// Cada chamada que um plugin pode fazer e as permissões que ela pede.
pub fn method_permissions(method: &str) -> Option<&'static [Permission]> {
    use Permission::*;
    Some(match method {
        "playback.state" => &[PlaybackRead],
        "playback.control" => &[PlaybackControl],
        "library.search" | "library.playlists" | "library.active_playlist" => &[LibraryRead],
        "library.add_to_playlist" => &[LibraryWrite],
        "youtube_music.account" | "youtube_music.search" | "youtube_music.playlists" | "youtube_music.playlist" => {
            &[YoutubeMusicRead]
        }
        "youtube_music.rate" | "youtube_music.create_playlist" | "youtube_music.add_tracks" => &[YoutubeMusicWrite],
        "media.resolve" | "media.info" => &[YtDlp],
        "media.download" => &[YtDlp, FilesystemWrite],
        "media.analyze" => &[AutodjAnalyze],
        "notifications.show" => &[Notifications],
        "http.request" => &[Network],
        "files.read_text" => &[FilesystemRead],
        "files.write_text" => &[FilesystemWrite],
        "clipboard.read_text" | "clipboard.write_text" => &[Clipboard],
        "storage.get" | "storage.set" => &[Settings],
        "ui.register_menu" => &[UiMenu],
        _ => return None,
    })
}

/// Todos os métodos, na ordem do contrato.
pub const METHODS: [&str; 26] = [
    "playback.state",
    "playback.control",
    "library.search",
    "library.playlists",
    "library.active_playlist",
    "library.add_to_playlist",
    "youtube_music.account",
    "youtube_music.search",
    "youtube_music.playlists",
    "youtube_music.playlist",
    "youtube_music.rate",
    "youtube_music.create_playlist",
    "youtube_music.add_tracks",
    "media.resolve",
    "media.info",
    "media.download",
    "media.analyze",
    "notifications.show",
    "http.request",
    "files.read_text",
    "files.write_text",
    "clipboard.read_text",
    "clipboard.write_text",
    "storage.get",
    "storage.set",
    "ui.register_menu",
];

const ACCOUNT_METHODS: [&str; 4] = ["media.resolve", "media.info", "media.download", "media.analyze"];

/// Os tipos de erro que o plugin vê. O nome é o da classe Python do SDK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    PermissionDenied,
    NotImplemented,
    Value,
    FileNotFound,
    Timeout,
    Runtime,
}

impl ErrorKind {
    pub fn python_name(self) -> &'static str {
        match self {
            Self::PermissionDenied => "PermissionDeniedError",
            Self::NotImplemented => "NotImplementedError",
            Self::Value => "ValueError",
            Self::FileNotFound => "FileNotFoundError",
            Self::Timeout => "TimeoutError",
            Self::Runtime => "RuntimeError",
        }
    }
}

/// O erro de uma chamada de plugin, como o plugin o recebe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostError {
    pub kind: ErrorKind,
    pub message: String,
}

impl HostError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }

    pub fn value(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Value, message)
    }

    pub fn runtime(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Runtime, message)
    }
}

impl std::fmt::Display for HostError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for HostError {}

/// As permissões que a chamada pede; `use_account_auth` pede também a conta do YouTube Music.
pub fn required_permissions(method: &str, arguments: Option<&Value>) -> Result<Permissions, HostError> {
    let Some(base) = method_permissions(method) else {
        return Err(HostError::new(ErrorKind::NotImplemented, format!("Método de plugin desconhecido: {method}")));
    };
    let mut required: Permissions = base.iter().copied().collect();
    let wants_account =
        arguments.and_then(|value| value.get("use_account_auth")).is_some_and(keytune_core::pyvalue::truthy);
    if ACCOUNT_METHODS.contains(&method) && wants_account {
        required.insert(Permission::YoutubeMusicRead);
    }
    Ok(required)
}

/// Recusa a chamada se faltar permissão.
pub fn authorize(method: &str, arguments: &Value, permissions: &Permissions) -> Result<(), HostError> {
    if !arguments.is_object() {
        return Err(HostError::value("Os argumentos da operação devem ser um objeto."));
    }
    let required = required_permissions(method, Some(arguments))?;
    let missing: BTreeSet<_> = required.difference(permissions).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let names: Vec<&str> = missing.iter().map(|permission| permission.as_str()).collect();
    Err(HostError::new(ErrorKind::PermissionDenied, format!("O plugin não recebeu: {}.", names.join(", "))))
}

/// Os métodos que as permissões dadas liberam, em ordem alfabética.
pub fn available_methods(permissions: &Permissions) -> Vec<&'static str> {
    let mut methods: Vec<&'static str> = METHODS
        .iter()
        .copied()
        .filter(|method| required_permissions(method, None).is_ok_and(|required| required.is_subset(permissions)))
        .collect();
    methods.sort_unstable();
    methods
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(items: &[Permission]) -> Permissions {
        items.iter().copied().collect()
    }

    #[test]
    fn unknown_method_and_bad_arguments() {
        let error = authorize("unknown.call", &json!({}), &Permissions::new()).unwrap_err();
        assert_eq!(error.kind, ErrorKind::NotImplemented);
        let error = authorize("playback.state", &json!([]), &Permissions::new()).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Value);
    }

    #[test]
    fn optional_account_permission_is_checked() {
        let yt_dlp = set(&[Permission::YtDlp]);
        assert!(authorize("media.info", &json!({}), &yt_dlp).is_ok());
        let error = authorize("media.info", &json!({"use_account_auth": true}), &yt_dlp).unwrap_err();
        assert_eq!(error.kind, ErrorKind::PermissionDenied);
        assert_eq!(error.message, "O plugin não recebeu: youtube_music.read.");
        assert!(authorize("media.info", &json!({"use_account_auth": false}), &yt_dlp).is_ok());
    }

    #[test]
    fn download_needs_both_permissions() {
        let only = set(&[Permission::YtDlp]);
        let error = authorize("media.download", &json!({}), &only).unwrap_err();
        assert_eq!(error.message, "O plugin não recebeu: filesystem.write.");
        assert!(
            authorize("media.download", &json!({}), &set(&[Permission::YtDlp, Permission::FilesystemWrite])).is_ok()
        );
    }

    #[test]
    fn methods_follow_the_granted_permissions() {
        assert_eq!(available_methods(&set(&[Permission::Settings])), ["storage.get", "storage.set"]);
        assert!(available_methods(&Permissions::new()).is_empty());
        assert!(available_methods(&set(&[Permission::UiMenu])).contains(&"ui.register_menu"));
    }

    #[test]
    fn every_method_has_a_permission() {
        assert!(METHODS.iter().all(|method| method_permissions(method).is_some()));
    }
}
