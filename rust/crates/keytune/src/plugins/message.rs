//! Avisos e perguntas curtas do gerenciador, sempre com o título "Plugins".

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

fn show(parent: &dyn WxWidget, title: &str, message: &str, icon: MessageDialogStyle) {
    MessageDialog::builder(parent, message, title).with_style(MessageDialogStyle::OK | icon).build().show_modal();
}

pub fn title() -> String {
    tr("Plugins")
}

pub fn info(parent: &dyn WxWidget, message: &str) {
    show(parent, &title(), message, MessageDialogStyle::IconInformation);
}

pub fn error(parent: &dyn WxWidget, message: &str) {
    show(parent, &title(), message, MessageDialogStyle::IconError);
}

pub fn error_titled(parent: &dyn WxWidget, title: &str, message: &str) {
    show(parent, title, message, MessageDialogStyle::IconError);
}

pub fn warning(parent: &dyn WxWidget, message: &str) {
    show(parent, &title(), message, MessageDialogStyle::IconWarning);
}

pub fn warning_titled(parent: &dyn WxWidget, title: &str, message: &str) {
    show(parent, title, message, MessageDialogStyle::IconWarning);
}

pub fn info_titled(parent: &dyn WxWidget, title: &str, message: &str) {
    show(parent, title, message, MessageDialogStyle::IconInformation);
}

/// Sim ou não, com "não" como botão padrão: apertar Enter sem ler não faz nada.
pub fn ask_no_default(parent: &dyn WxWidget, title: &str, message: &str, icon: MessageDialogStyle) -> bool {
    if let Some(app) = crate::app::current() {
        app.play_sound(crate::sounds::Sound::Question);
    }
    let style = MessageDialogStyle::YesNo | MessageDialogStyle::NoDefault | icon;
    MessageDialog::builder(parent, message, title).with_style(style).build().show_modal() == ID_YES
}
