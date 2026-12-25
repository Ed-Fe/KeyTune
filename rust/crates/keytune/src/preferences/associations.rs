//! O KeyTune como programa para abrir arquivos de mídia e links no Windows.
//!
//! Aqui ficam só as perguntas e os avisos da janela de Preferências. As chaves do
//! registro (os mesmos nomes da versão em Python, só para a pessoa, e outro nome
//! no modo portátil) são gravadas por `keytune_update::associations`.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_update::associations::{
    Identity, is_link_handler_registered, register_file_associations, register_link_handler,
    unregister_file_associations, unregister_link_handler,
};
use keytune_update::install::read_install_info;
use keytune_update::links::{default_apps_uri, registered_browsers as installed_browsers};
use keytune_update::registry;
use wxdragon::prelude::*;

use crate::app::App;
use crate::dialogs;

/// Quem está registrando, ou nada se o Windows não diz onde o programa está.
fn identity() -> Option<Identity> {
    Some(Identity::current()).filter(|identity| !identity.executable.is_empty())
}

/// Os navegadores instalados: o nome que a pessoa vê, sem o KeyTune nem o Internet Explorer.
pub fn registered_browsers() -> Vec<String> {
    let own = Identity::current().executable;
    installed_browsers(&registry::system(), &own).into_iter().map(|(name, _)| name).collect()
}

/// Abre um endereço do Windows, como as configurações de aplicativos padrão.
#[cfg(windows)]
fn open_uri(uri: &str) -> bool {
    std::process::Command::new("cmd").args(["/c", "start", "", uri]).spawn().is_ok()
}

#[cfg(not(windows))]
fn open_uri(_: &str) -> bool {
    false
}

impl App {
    fn registry_message(&self, parent: &dyn WxWidget, title: &str, text: &str) {
        dialogs::warn(parent, title, text);
    }

    /// No modo portátil, avisa que a associação grava no Windows deste computador.
    fn confirm_registry_change(&self, parent: &dyn WxWidget) -> bool {
        if !Identity::current().portable {
            return true;
        }
        let text = tr(
            "No modo portátil, esta opção grava no Windows deste computador, não só na pasta do KeyTune. Deseja continuar?",
        );
        dialogs::confirm(parent, &tr("Associação de arquivos"), &text)
    }

    fn open_default_apps(&self, parent: &dyn WxWidget, uri: &str) {
        if open_uri(uri) {
            return;
        }
        let text = format!(
            "{}\n\n{}",
            tr("Não foi possível abrir as configurações do Windows."),
            tr("Abra manualmente: Configurações > Aplicativos > Aplicativos padrão.")
        );
        dialogs::warn(parent, &tr("Aplicativos padrão"), &text);
    }

    pub fn register_associations(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Associação de arquivos");
        if !self.confirm_registry_change(parent) {
            return;
        }
        let done = identity().is_some_and(|identity| register_file_associations(&registry::system(), &identity));
        if !done {
            self.registry_message(parent, &title, &tr("Não foi possível registrar as associações de arquivo."));
            return;
        }
        let text = format!(
            "{}\n\n{}",
            tr("Associações registradas com sucesso."),
            tr(
                "Para definir o KeyTune como player padrão, abra as configurações de Aplicativos padrão do Windows. Deseja abri-las agora?"
            )
        );
        if dialogs::confirm(parent, &title, &text) {
            self.open_default_apps(parent, "ms-settings:defaultapps");
        }
    }

    pub fn unregister_associations(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Associação de arquivos");
        if !self.confirm_registry_change(parent) {
            return;
        }
        let done = identity().is_some_and(|identity| unregister_file_associations(&registry::system(), &identity));
        let text = if done {
            tr("Associações removidas.")
        } else {
            tr("Não foi possível remover as associações de arquivo.")
        };
        dialogs::warn(parent, &title, &text);
    }

    pub fn set_default_browser(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Links do YouTube");
        let system = registry::system();
        let owned = identity().is_some_and(|identity| is_link_handler_registered(&system, &identity));
        if !owned {
            if !self.confirm_registry_change(parent) {
                return;
            }
            if !identity().is_some_and(|identity| register_link_handler(&system, &identity)) {
                self.registry_message(parent, &title, &tr("Não foi possível registrar o KeyTune como navegador."));
                return;
            }
        }
        let text = format!(
            "{}\n\n{}",
            tr(
                "O Windows não deixa um programa abrir só os links de um site. Por isso o KeyTune entra como navegador: ele toca os links do YouTube e do YouTube Music e manda todos os outros para o navegador escolhido acima."
            ),
            tr("Nas configurações que vão abrir, escolha o KeyTune para HTTP e HTTPS. Abrir agora?")
        );
        if dialogs::confirm(parent, &title, &text) {
            let mode = read_install_info().map(|info| info.mode);
            self.open_default_apps(parent, &default_apps_uri(Identity::current().portable, mode.as_deref()));
        }
    }

    pub fn unregister_link_handler(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Links do YouTube");
        if !self.confirm_registry_change(parent) {
            return;
        }
        if identity().is_some_and(|identity| unregister_link_handler(&registry::system(), &identity)) {
            let text = format!(
                "{}\n\n{}",
                tr("O KeyTune saiu da lista de navegadores."),
                tr("Se ele era o navegador padrão, escolha outro em Configurações > Aplicativos > Aplicativos padrão.")
            );
            dialogs::warn(parent, &title, &text);
        } else {
            self.registry_message(parent, &title, &tr("Não foi possível remover o registro de navegador."));
        }
    }
}
