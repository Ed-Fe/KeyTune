//! O resultado de cada verificação do diagnóstico, montado a partir do que foi achado.
//!
//! Igual a `diagnostics/checks.py` e `youtube_resolution.py`: aqui só ficam os
//! textos e as decisões, sem abrir programa nem rede, para testar sem nada
//! instalado. Quem junta os fatos está em `probe`.

use std::path::{Path, PathBuf};

use keytune_core::i18n::tr;
use keytune_core::tr;

use crate::mpv_library::{MpvLibraryDiagnosis, explain_mpv_library};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warning,
    Problem,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    pub title: String,
    pub status: Status,
    pub detail: String,
    pub advice: String,
}

impl CheckResult {
    pub fn new(title: &str, status: Status, detail: impl Into<String>, advice: impl Into<String>) -> Self {
        Self { title: title.to_owned(), status, detail: detail.into(), advice: advice.into() }
    }

    pub fn ok(title: &str, detail: impl Into<String>) -> Self {
        Self::new(title, Status::Ok, detail, "")
    }
}

/// O que se diz quando uma verificação quebra por conta própria.
pub fn failed_check(title: &str, error: &str) -> CheckResult {
    CheckResult::new(title, Status::Problem, tr!("A verificação falhou: {error}", error = error), "")
}

/// Onde instalar ou atualizar o que falta.
fn install_advice() -> String {
    tr("Instale ou atualize em Preferências > Recursos adicionais.")
}

/// O sistema onde o KeyTune roda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    pub version: String,
    pub name: String,
    pub release: String,
    pub build: String,
    pub bits: String,
}

pub fn system_result(system: &System) -> CheckResult {
    let detail = tr!(
        "KeyTune {version}, {system} {release} ({build}), {bits}.",
        version = system.version,
        system = system.name,
        release = system.release,
        build = system.build,
        bits = system.bits
    );
    CheckResult::ok(&tr("Sistema"), detail)
}

pub fn mpv_library_result(diagnosis: &MpvLibraryDiagnosis) -> CheckResult {
    let title = tr("Biblioteca do MPV");
    if let (true, Some(path)) = (diagnosis.loaded(), &diagnosis.dll_path) {
        return CheckResult::ok(&title, tr!("Carregada de {path}.", path = path.display()));
    }
    let (detail, advice) = explain_mpv_library(diagnosis);
    CheckResult::new(&title, Status::Problem, detail, advice)
}

/// De onde o MPV tira o `vulkan-1.dll`; só no Windows e só se a biblioteca carregou.
pub fn vulkan_results(diagnosis: &MpvLibraryDiagnosis, windows: bool) -> Vec<CheckResult> {
    let Some(path) = diagnosis.dll_path.as_deref().filter(|_| windows && diagnosis.loaded()) else {
        return Vec::new();
    };
    if !diagnosis.imports("vulkan-1.dll") {
        return Vec::new();
    }
    let own = path.parent().is_some_and(|folder| folder.join("vulkan-1.dll").is_file());
    let detail = if own {
        tr("O MPV usa o vulkan-1.dll que vem com o KeyTune.")
    } else {
        tr("O MPV usa o vulkan-1.dll do Windows, instalado pelo driver de vídeo.")
    };
    vec![CheckResult::ok("Vulkan", detail)]
}

/// Como foi abrir o MPV sem vídeo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerOutcome {
    Failed(String),
    Started { devices: usize },
}

pub fn player_results(outcome: &PlayerOutcome) -> Vec<CheckResult> {
    let title = tr("Player");
    let devices = match outcome {
        PlayerOutcome::Failed(error) => {
            let advice = tr("Use Copiar relatório e envie o texto, junto com o arquivo de log, ao relatar o problema.");
            return vec![CheckResult::new(&title, Status::Problem, error.clone(), advice)];
        }
        PlayerOutcome::Started { devices } => *devices,
    };
    let started = CheckResult::ok(&title, tr("O MPV iniciou."));
    let audio_title = tr("Saída de áudio");
    let audio = if devices > 0 {
        CheckResult::ok(&audio_title, tr!("Dispositivos de saída encontrados: {count}.", count = devices))
    } else {
        CheckResult::new(
            &audio_title,
            Status::Warning,
            tr("O MPV não encontrou nenhum dispositivo de saída de áudio."),
            tr("Conecte ou ative um dispositivo de som nas configurações do Windows."),
        )
    };
    vec![started, audio]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YtDlp {
    Missing,
    /// Está no disco, mas não respondeu.
    Silent(PathBuf),
    Version(String),
}

pub fn yt_dlp_results(found: &YtDlp) -> Vec<CheckResult> {
    let result = match found {
        YtDlp::Missing => CheckResult::new(
            "yt-dlp",
            Status::Warning,
            tr("O yt-dlp não está instalado. Sem ele o YouTube não toca e os downloads não funcionam."),
            install_advice(),
        ),
        YtDlp::Silent(path) => CheckResult::new(
            "yt-dlp",
            Status::Problem,
            tr!("O yt-dlp está em {path}, mas não respondeu.", path = path.display()),
            format!("{} {}", tr("Veja se o antivírus bloqueou o arquivo."), install_advice()),
        ),
        YtDlp::Version(version) => CheckResult::ok("yt-dlp", tr!("Versão {version}.", version = version)),
    };
    vec![result]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Missing,
    Unsupported { path: PathBuf, version: String },
    Version(String),
}

pub fn node_results(found: &Node) -> Vec<CheckResult> {
    let result = match found {
        Node::Missing => CheckResult::new(
            "Node.js",
            Status::Warning,
            tr("O Node.js não foi encontrado. O yt-dlp e o YouTube.js precisam dele para resolver vídeos do YouTube."),
            install_advice(),
        ),
        Node::Unsupported { path, version } => {
            let version = if version.is_empty() { "?" } else { version.as_str() };
            let detail = tr!(
                "O Node.js em {path} é da versão {version}, que o KeyTune não aceita.",
                path = path.display(),
                version = version
            );
            CheckResult::new("Node.js", Status::Warning, detail, install_advice())
        }
        Node::Version(version) => CheckResult::ok("Node.js", tr!("Versão {version}.", version = version)),
    };
    vec![result]
}

/// O pacote do YouTube.js e o que a verificação dele respondeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YoutubeJs {
    /// O pacote ou o Node.js não está instalado.
    Unavailable,
    /// Instalado, mas o Node recusou um dos arquivos.
    Invalid(String),
    Ready {
        version: String,
    },
}

pub fn youtubejs_results(found: &YoutubeJs, enabled: bool) -> Vec<CheckResult> {
    let result = match found {
        YoutubeJs::Unavailable if !enabled => {
            CheckResult::ok("YouTube.js", tr("Desativado nas preferências; o KeyTune usa o yt-dlp."))
        }
        YoutubeJs::Unavailable => CheckResult::new(
            "YouTube.js",
            Status::Warning,
            tr(
                "O YouTube.js está ativado, mas o pacote ou o Node.js não está instalado. O KeyTune usa o yt-dlp no lugar.",
            ),
            install_advice(),
        ),
        YoutubeJs::Invalid(error) => CheckResult::new(
            "YouTube.js",
            Status::Problem,
            error.clone(),
            format!("{} {}", tr("Veja se o antivírus bloqueou o arquivo."), install_advice()),
        ),
        YoutubeJs::Ready { version } => {
            let mut detail = if version.is_empty() {
                tr("Instalado e respondendo.")
            } else {
                tr!("Versão {version}.", version = version)
            };
            if !enabled {
                detail = format!("{detail} {}", tr("Está desativado nas preferências."));
            }
            CheckResult::ok("YouTube.js", detail)
        }
    };
    vec![result]
}

pub fn ffmpeg_results(folder: Option<&Path>) -> Vec<CheckResult> {
    let result = match folder {
        None => CheckResult::new(
            "FFmpeg",
            Status::Warning,
            tr("O FFmpeg não foi encontrado. Ele é usado para converter mídias e em alguns downloads."),
            tr("O KeyTune oferece a instalação na primeira conversão ou download que precisar dele."),
        ),
        Some(folder) => CheckResult::ok("FFmpeg", tr!("Encontrado em {path}.", path = folder.display())),
    };
    vec![result]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Account {
    NotConnected,
    Connected(String),
    /// A consulta falhou; `signed_out` quando a sessão deixou de valer.
    Failed {
        message: String,
        signed_out: bool,
    },
}

pub fn account_results(found: &Account) -> Vec<CheckResult> {
    let title = tr("Conta do YouTube");
    let result = match found {
        Account::NotConnected => CheckResult::ok(&title, tr("Nenhuma conta conectada.")),
        Account::Connected(name) => CheckResult::ok(&title, tr!("Conectada como {name}.", name = name)),
        Account::Failed { message, signed_out: true } => CheckResult::new(
            &title,
            Status::Problem,
            message.clone(),
            tr("Use o botão Atualizar acesso, na aba KeyTube, para conectar a conta de novo."),
        ),
        Account::Failed { message, signed_out: false } => CheckResult::new(
            &title,
            Status::Warning,
            message.clone(),
            tr("Verifique a conexão com a internet e tente de novo."),
        ),
    };
    vec![result]
}

/// O resultado de resolver o vídeo de teste por um dos resolvedores.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub title: String,
    pub seconds: f64,
    pub error: Option<String>,
}

/// Um resultado por resolvedor testado. Se um funcionou, a falha do outro é só um aviso.
pub fn resolution_results(outcomes: &[Resolution]) -> Vec<CheckResult> {
    let any_worked = outcomes.iter().any(|outcome| outcome.error.is_none());
    outcomes
        .iter()
        .map(|outcome| match &outcome.error {
            None => {
                let seconds = format!("{:.1}", outcome.seconds);
                CheckResult::ok(&outcome.title, tr!("Resolveu um vídeo público em {seconds} s.", seconds = seconds))
            }
            Some(error) if any_worked => CheckResult::new(
                &outcome.title,
                Status::Warning,
                error.clone(),
                tr("O outro resolvedor funcionou, então o YouTube toca. Atualize em Preferências > Recursos adicionais."),
            ),
            Some(error) => CheckResult::new(
                &outcome.title,
                Status::Problem,
                error.clone(),
                tr("Verifique a conexão com a internet. Se ela estiver normal, atualize os componentes em Preferências > Recursos adicionais; a versão nightly do yt-dlp costuma receber as correções antes."),
            ),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnosis(loaded: bool) -> MpvLibraryDiagnosis {
        MpvLibraryDiagnosis {
            dll_path: Some(PathBuf::from("C:/KeyTune/mpv/libmpv-2.dll")),
            error_code: if loaded { 0 } else { 126 },
            ..Default::default()
        }
    }

    fn statuses(results: &[CheckResult]) -> Vec<Status> {
        results.iter().map(|result| result.status).collect()
    }

    #[test]
    fn system_line_names_the_version_and_the_machine() {
        let system = System {
            version: "3.0.0".into(),
            name: "Windows".into(),
            release: "11".into(),
            build: "10.0.26300".into(),
            bits: "64bit".into(),
        };
        let result = system_result(&system);
        assert_eq!(result.title, "Sistema");
        assert_eq!(result.detail, "KeyTune 3.0.0, Windows 11 (10.0.26300), 64bit.");
        assert_eq!(result.status, Status::Ok);
    }

    #[test]
    fn a_loaded_library_is_in_order_and_a_failed_one_is_a_problem() {
        let loaded = mpv_library_result(&diagnosis(true));
        assert_eq!((loaded.status, loaded.detail.starts_with("Carregada de ")), (Status::Ok, true));
        let failed = mpv_library_result(&diagnosis(false));
        assert_eq!(failed.status, Status::Problem);
        assert!(failed.detail.contains("126"), "{}", failed.detail);
        let absent = mpv_library_result(&MpvLibraryDiagnosis::default());
        assert_eq!(absent.detail, "A biblioteca do MPV não foi encontrada na instalação.");
        assert_eq!(absent.advice, "Reinstale o KeyTune.");
    }

    #[test]
    fn vulkan_only_matters_on_windows_with_a_loaded_library() {
        let mut found = diagnosis(true);
        assert!(vulkan_results(&found, true).is_empty());
        found.imported_libraries = vec!["VULKAN-1.dll".into()];
        assert!(vulkan_results(&found, false).is_empty());
        let windows = vulkan_results(&found, true);
        assert_eq!(windows[0].detail, "O MPV usa o vulkan-1.dll do Windows, instalado pelo driver de vídeo.");
        assert!(vulkan_results(&diagnosis(false), true).is_empty());
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("vulkan-1.dll"), "").unwrap();
        found.dll_path = Some(folder.path().join("libmpv-2.dll"));
        assert_eq!(vulkan_results(&found, true)[0].detail, "O MPV usa o vulkan-1.dll que vem com o KeyTune.");
    }

    #[test]
    fn the_player_check_reports_devices() {
        let results = player_results(&PlayerOutcome::Started { devices: 3 });
        assert_eq!(statuses(&results), [Status::Ok, Status::Ok]);
        assert_eq!(results[1].detail, "Dispositivos de saída encontrados: 3.");
        let silent = player_results(&PlayerOutcome::Started { devices: 0 });
        assert_eq!(silent[1].status, Status::Warning);
        assert_eq!(silent[1].advice, "Conecte ou ative um dispositivo de som nas configurações do Windows.");
        let failed = player_results(&PlayerOutcome::Failed("erro 5".into()));
        assert_eq!((failed.len(), failed[0].status, failed[0].detail.as_str()), (1, Status::Problem, "erro 5"));
    }

    #[test]
    fn yt_dlp_says_what_is_wrong() {
        assert_eq!(yt_dlp_results(&YtDlp::Missing)[0].status, Status::Warning);
        let silent = &yt_dlp_results(&YtDlp::Silent(PathBuf::from("C:/x/yt-dlp.exe")))[0];
        assert_eq!(silent.status, Status::Problem);
        assert!(
            silent.advice.starts_with("Veja se o antivírus bloqueou o arquivo. Instale ou atualize"),
            "{}",
            silent.advice
        );
        assert_eq!(yt_dlp_results(&YtDlp::Version("2026.01.01".into()))[0].detail, "Versão 2026.01.01.");
    }

    #[test]
    fn node_must_be_a_supported_version() {
        assert_eq!(node_results(&Node::Missing)[0].status, Status::Warning);
        let old = &node_results(&Node::Unsupported { path: PathBuf::from("C:/node.exe"), version: String::new() })[0];
        assert!(old.detail.contains("é da versão ?, que o KeyTune não aceita."), "{}", old.detail);
        assert_eq!(node_results(&Node::Version("22.1.0".into()))[0].status, Status::Ok);
    }

    #[test]
    fn youtubejs_follows_the_preference() {
        let off = &youtubejs_results(&YoutubeJs::Unavailable, false)[0];
        assert_eq!(
            (off.status, off.detail.as_str()),
            (Status::Ok, "Desativado nas preferências; o KeyTune usa o yt-dlp.")
        );
        assert_eq!(youtubejs_results(&YoutubeJs::Unavailable, true)[0].status, Status::Warning);
        assert_eq!(youtubejs_results(&YoutubeJs::Invalid("erro".into()), true)[0].status, Status::Problem);
        let ready = YoutubeJs::Ready { version: "17.0.1".into() };
        assert_eq!(youtubejs_results(&ready, true)[0].detail, "Versão 17.0.1.");
        assert_eq!(youtubejs_results(&ready, false)[0].detail, "Versão 17.0.1. Está desativado nas preferências.");
        let unknown = YoutubeJs::Ready { version: String::new() };
        assert_eq!(youtubejs_results(&unknown, true)[0].detail, "Instalado e respondendo.");
    }

    #[test]
    fn ffmpeg_is_optional() {
        assert_eq!(ffmpeg_results(None)[0].status, Status::Warning);
        let found = &ffmpeg_results(Some(Path::new("C:/ffmpeg")))[0];
        assert_eq!(found.status, Status::Ok);
        assert!(found.detail.starts_with("Encontrado em "));
    }

    #[test]
    fn a_signed_out_account_is_a_problem_and_a_network_error_a_warning() {
        assert_eq!(account_results(&Account::NotConnected)[0].detail, "Nenhuma conta conectada.");
        assert_eq!(account_results(&Account::Connected("Ana".into()))[0].detail, "Conectada como Ana.");
        let out = &account_results(&Account::Failed { message: "x".into(), signed_out: true })[0];
        assert_eq!(out.status, Status::Problem);
        let offline = &account_results(&Account::Failed { message: "x".into(), signed_out: false })[0];
        assert_eq!(offline.status, Status::Warning);
        assert_eq!(offline.advice, "Verifique a conexão com a internet e tente de novo.");
    }

    fn outcome(title: &str, error: Option<&str>) -> Resolution {
        Resolution { title: title.into(), seconds: 1.26, error: error.map(str::to_owned) }
    }

    #[test]
    fn a_failed_resolver_is_only_a_warning_when_the_other_worked() {
        let both_fail = resolution_results(&[outcome("A", Some("x")), outcome("B", Some("y"))]);
        assert_eq!(statuses(&both_fail), [Status::Problem, Status::Problem]);
        let one_works = resolution_results(&[outcome("A", Some("x")), outcome("B", None)]);
        assert_eq!(statuses(&one_works), [Status::Warning, Status::Ok]);
        assert_eq!(one_works[1].detail, "Resolveu um vídeo público em 1.3 s.");
        assert!(resolution_results(&[]).is_empty());
    }

    #[test]
    fn a_broken_check_becomes_a_problem() {
        let result = failed_check("Player", "quebrou");
        assert_eq!((result.status, result.detail.as_str()), (Status::Problem, "A verificação falhou: quebrou"));
    }
}
