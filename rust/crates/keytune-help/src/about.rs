//! Os textos da tela "Sobre", iguais a `about/dialog.py`.

use keytune_core::constants::{APP_TITLE, APP_VERSION};
use keytune_core::i18n::tr;
use keytune_core::tr;

pub const APP_LICENSE: &str = "MIT";
const REPOSITORY_OWNER: &str = "ed-fe";
const REPOSITORY_NAME: &str = "KeyTune";

/// Onde está o código-fonte.
pub fn repository_url() -> String {
    format!("https://github.com/{REPOSITORY_OWNER}/{REPOSITORY_NAME}")
}

/// Cada texto da tela, com o nome que o leitor de tela fala quando é diferente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    pub window_title: String,
    pub heading: String,
    pub heading_name: String,
    pub description: String,
    pub description_name: String,
    pub license: String,
    pub license_name: String,
}

pub fn texts() -> Texts {
    Texts {
        window_title: about_title(),
        heading: format!("{APP_TITLE} {APP_VERSION}"),
        heading_name: tr!("{app} versão {version}", app = APP_TITLE, version = APP_VERSION),
        description: tr(
            "Player de áudio e vídeo pensado para ser usado inteiramente pelo teclado e para funcionar bem com leitores de tela.",
        ),
        description_name: tr("Descrição do aplicativo"),
        license: tr!("Licenciado sob a licença {license}.", license = APP_LICENSE),
        license_name: tr("Licença do aplicativo"),
    }
}

/// "Sobre o KeyTune": o título da tela e das mensagens dela.
pub fn about_title() -> String {
    tr!("Sobre o {app}", app = APP_TITLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_name_the_app_and_its_version() {
        let found = texts();
        assert_eq!(found.window_title, "Sobre o KeyTune");
        assert_eq!(found.heading, format!("KeyTune {APP_VERSION}"));
        assert_eq!(found.heading_name, format!("KeyTune versão {APP_VERSION}"));
        assert_eq!(found.license, "Licenciado sob a licença MIT.");
        assert!(found.description.starts_with("Player de áudio e vídeo"));
    }

    #[test]
    fn the_source_code_lives_on_github() {
        assert_eq!(repository_url(), "https://github.com/ed-fe/KeyTune");
    }
}
