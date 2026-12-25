//! Os componentes opcionais do KeyTune (FFmpeg, yt-dlp, Node.js e YouTube.js):
//! onde ficam, se estão instalados e como baixar, conferir, atualizar e remover.
//!
//! Tudo vai para a pasta de recursos do KeyTune, nas mesmas pastas da versão em
//! Python, e nenhum arquivo é aceito sem a soma de verificação.

pub mod package;
mod ytdlp;

use std::fs;
use std::path::{Path, PathBuf};

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::youtube::Stop;
use keytune_tasks::ffmpeg::{self, Ffmpeg};

pub type Result<T> = std::result::Result<T, String>;

/// Um componente que o KeyTune sabe baixar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Ffmpeg,
    YtDlp,
    Node,
    YoutubeJs,
}

/// Onde o componente está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Missing,
    /// Na pasta do KeyTune: pode ser atualizado e removido por ele.
    Managed,
    /// Em outro lugar do computador, que o KeyTune usa mas não gerencia.
    Elsewhere,
}

/// O que muda de um download para outro.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// O yt-dlp da versão de teste, que recebe as correções do YouTube antes.
    pub nightly: bool,
}

impl Component {
    pub const ALL: [Component; 4] = [Self::Ffmpeg, Self::YtDlp, Self::Node, Self::YoutubeJs];

    /// O nome do programa, que não se traduz.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ffmpeg => "FFmpeg",
            Self::YtDlp => "yt-dlp",
            Self::Node => "Node.js",
            Self::YoutubeJs => "YouTube.js",
        }
    }

    /// Para que ele serve, em uma frase.
    pub fn purpose(self) -> String {
        tr(match self {
            Self::Ffmpeg => "converte áudio e vídeo e baixa vídeo em alta resolução",
            Self::YtDlp => "lista e baixa o que vem do YouTube",
            Self::Node => "roda o YouTube.js",
            Self::YoutubeJs => "melhora a resolução e a reprodução do YouTube",
        })
    }

    /// O tamanho aproximado do download, em MB, para a pessoa saber antes.
    pub fn download_mb(self) -> u32 {
        match self {
            Self::Ffmpeg => ffmpeg::DOWNLOAD_MB,
            Self::YtDlp => 20,
            Self::Node => 35,
            Self::YoutubeJs => 10,
        }
    }

    fn package(self) -> Option<package::Package> {
        match self {
            Self::Node => Some(package::NODE),
            Self::YoutubeJs => Some(package::YOUTUBE_JS),
            _ => None,
        }
    }
}

fn resources(storage: &Path) -> PathBuf {
    storage.join("resources")
}

/// A pasta (ou o arquivo) onde o KeyTune instala o componente.
pub fn location(storage: &Path, component: Component) -> PathBuf {
    let youtube = resources(storage).join("youtube_music");
    match component {
        Component::Ffmpeg => resources(storage).join("ffmpeg"),
        Component::YtDlp => youtube.join("bin").join(ytdlp::FILE),
        Component::Node => youtube.join("node"),
        Component::YoutubeJs => resources(storage).join("youtubejs"),
    }
}

/// A pasta do programa, onde uma instalação completa traz os componentes.
fn beside_program() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_owned())
}

/// Se há um arquivo com este nome em alguma pasta do PATH.
fn on_path(file: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| folder.is_absolute() && folder.join(file).is_file())
    })
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() }
}

/// Se o componente está instalado, e onde. Só olha arquivos: pode rodar na tela.
pub fn status(storage: &Path, component: Component) -> Status {
    let here = location(storage, component);
    let managed = match component.package() {
        Some(package) => package::is_installed(&here, package),
        None => match component {
            Component::Ffmpeg => {
                here.join("bin").is_dir()
                    && Ffmpeg::find(storage).is_some_and(|found| found.folder() == here.join("bin"))
            }
            _ => here.is_file(),
        },
    };
    if managed {
        return Status::Managed;
    }
    let beside = beside_program();
    let elsewhere = match component {
        Component::Ffmpeg => Ffmpeg::find(storage).is_some(),
        Component::YtDlp => {
            beside.is_some_and(|folder| folder.join(exe("yt-dlp")).is_file()) || on_path(&exe("yt-dlp"))
        }
        Component::Node => beside.is_some_and(|folder| folder.join(exe("node")).is_file()) || on_path(&exe("node")),
        Component::YoutubeJs => beside.is_some_and(|folder| folder.join("youtubejs").is_dir()),
    };
    if elsewhere { Status::Elsewhere } else { Status::Missing }
}

/// A versão instalada, quando dá para saber. Pode demorar: rode fora da tela.
pub fn version(storage: &Path, component: Component) -> Option<String> {
    match component {
        Component::YtDlp => ytdlp::version(&location(storage, component)),
        Component::Node | Component::YoutubeJs => package::versions(&location(storage, component)),
        Component::Ffmpeg => None,
    }
}

/// Baixa, confere e instala. `progress` recebe a porcentagem. Devolve a versão instalada.
pub fn install(
    storage: &Path,
    component: Component,
    options: Options,
    stop: &Stop,
    progress: &mut dyn FnMut(i64),
) -> Result<String> {
    let installed = match component {
        Component::Ffmpeg => {
            // Já instalado nesta pasta, o instalador não baixa de novo: atualizar é tirar e pôr.
            if status(storage, component) == Status::Managed {
                remove(storage, component)?;
            }
            ffmpeg::install(storage, stop, progress).map(|_| String::new())?
        }
        Component::YtDlp => ytdlp::install(&location(storage, component), options.nightly, stop, progress)?,
        Component::Node | Component::YoutubeJs => {
            let package = component.package().ok_or_else(|| tr("Recurso adicional desconhecido."))?;
            package::install(package, &location(storage, component), stop, progress)?
        }
    };
    Ok(installed)
}

/// Tira o componente da pasta do KeyTune. O que está em outro lugar do computador não é tocado.
pub fn remove(storage: &Path, component: Component) -> Result<()> {
    let here = location(storage, component);
    let done = if here.is_dir() { fs::remove_dir_all(&here) } else { fs::remove_file(&here) };
    match done {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(tr!("Não foi possível remover {name}: {error}", name = component.name(), error = error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_live_where_the_python_version_puts_them() {
        let storage = Path::new("dados");
        let path = |component| location(storage, component).to_string_lossy().replace('\\', "/");
        assert!(
            path(Component::YtDlp).ends_with("resources/youtube_music/bin/yt-dlp.exe")
                || path(Component::YtDlp).ends_with("yt-dlp")
        );
        assert_eq!(path(Component::Node), "dados/resources/youtube_music/node");
        assert_eq!(path(Component::YoutubeJs), "dados/resources/youtubejs");
        assert_eq!(path(Component::Ffmpeg), "dados/resources/ffmpeg");
    }

    #[test]
    fn a_missing_component_is_reported_as_missing_and_removing_it_is_fine() {
        let storage = tempfile::tempdir().unwrap();
        assert_eq!(status(storage.path(), Component::YoutubeJs), Status::Missing);
        assert!(remove(storage.path(), Component::YoutubeJs).is_ok());
        assert!(remove(storage.path(), Component::YtDlp).is_ok());
    }

    #[test]
    fn a_package_in_the_folder_is_managed_and_can_be_removed() {
        let storage = tempfile::tempdir().unwrap();
        let folder = location(storage.path(), Component::YoutubeJs);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("resolve.mjs"), b"x").unwrap();
        let manifest = r#"{"resource": "youtubejs", "resource_revision": 8, "required_paths": ["resolve.mjs"]}"#;
        fs::write(folder.join(package::MANIFEST), manifest).unwrap();
        assert_eq!(status(storage.path(), Component::YoutubeJs), Status::Managed);
        remove(storage.path(), Component::YoutubeJs).unwrap();
        assert!(!folder.exists());
        assert_eq!(status(storage.path(), Component::YoutubeJs), Status::Missing);
    }

    #[test]
    fn a_downloaded_program_is_managed() {
        let storage = tempfile::tempdir().unwrap();
        let file = location(storage.path(), Component::YtDlp);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"x").unwrap();
        assert_eq!(status(storage.path(), Component::YtDlp), Status::Managed);
        remove(storage.path(), Component::YtDlp).unwrap();
        assert!(!file.exists());
    }
}
