//! As janelas em que a pessoa lê e aprova o que um plugin pode fazer.

use keytune_core::i18n::tr;
use keytune_plugins::manifest::PluginManifest;
use keytune_plugins::summary;
use wxdragon::prelude::*;

use crate::dialogs;

const MARGIN: i32 = 12;

/// Um texto para ler, com o botão de aprovar primeiro (é o do Enter) e o de desistir.
fn read_and_confirm(
    parent: &dyn WxWidget,
    title: &str,
    label: &str,
    text: &str,
    accept: &str,
    size: (i32, i32),
) -> bool {
    let dialog = dialogs::new_dialog(parent, title, size.0, size.1);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    // O rótulo vem logo antes do campo: é dele que o leitor de tela tira o nome.
    let caption = StaticText::builder(&dialog).with_label(&format!("{label}:")).build();
    let field = TextCtrl::builder(&dialog)
        .with_value(text)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);
    sizer.add(&field, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, accept), (ID_CANCEL, &tr("&Cancelar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    field.set_insertion_point(0);
    field.set_focus();
    dialog.centre();
    let accepted = dialog.show_modal() == ID_OK;
    dialog.destroy();
    accepted
}

/// "Permissões do plugin": o que ele pede e o aviso de segurança. `true` para ativar.
pub fn confirm_permissions(parent: &dyn WxWidget, manifest: &PluginManifest) -> bool {
    read_and_confirm(
        parent,
        &tr("Permissões do plugin"),
        &tr("&Permissões solicitadas e aviso de segurança"),
        &summary::permission_warning(manifest),
        &tr("&Ativar"),
        (620, 420),
    )
}

/// "Confirmar instalação do plugin". Com `activate`, o plugin também é ligado.
pub fn confirm_installation(parent: &dyn WxWidget, manifest: &PluginManifest, source: &str, activate: bool) -> bool {
    let accept = if activate { tr("&Instalar e ativar") } else { tr("&Instalar") };
    read_and_confirm(
        parent,
        &tr("Confirmar instalação do plugin"),
        &tr("&Detalhes do plugin"),
        &summary::installation_summary(manifest, source),
        &accept,
        (660, 460),
    )
}
