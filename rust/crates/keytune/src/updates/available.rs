//! A janela "Atualização disponível" (`UpdateAvailableDialog` do `dialog.py`).

use keytune_core::i18n::tr;
use keytune_update::notes::{Topic, parse_topics};
use keytune_update::release::UpdateInfo;
use wxdragon::prelude::*;

use super::reader::TopicReader;
use super::{MARGIN, texts};
use crate::dialogs::{add_buttons, new_dialog};

/// O que mostrar além do resumo e das notas.
pub struct Offer<'a> {
    pub info: &'a UpdateInfo,
    /// O aviso sobre como a instalação acontece; vazio se não há o que dizer.
    pub install_message: &'a str,
    /// O rótulo do botão que aceita; vazio usa "Baixar e instalar".
    pub confirm_label: &'a str,
}

/// As notas da versão como o leitor as mostra: um tópico com o título fixo.
pub fn notes_topics(release_notes: &str) -> Vec<Topic> {
    let mut notes = parse_topics(release_notes);
    notes.title = tr("O que mudou nesta versão");
    if notes.body().is_empty() && notes.children.is_empty() { Vec::new() } else { vec![notes] }
}

/// O rótulo do botão que aceita.
pub fn confirm_label(custom: &str) -> String {
    if custom.is_empty() { tr("&Baixar e instalar") } else { custom.to_owned() }
}

/// Mostra a oferta e devolve `true` se a pessoa quer baixar.
pub fn ask(parent: &dyn WxWidget, offer: &Offer) -> bool {
    let dialog = new_dialog(parent, &tr("Atualização disponível"), 700, 640);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();

    let summary = StaticText::builder(&dialog).with_label(&texts::summary(offer.info)).build();
    summary.wrap(560);
    summary.set_accessibility_label(&tr("Resumo da atualização"));
    sizer.add(&summary, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    let empty = tr("As notas desta versão ainda não foram publicadas na release do GitHub.");
    let reader = TopicReader::build(&dialog, &sizer, &empty);
    let topics = notes_topics(&offer.info.release_notes);
    reader.set_topics(&topics);
    if topics.first().is_some_and(|notes| !notes.children.is_empty()) {
        reader.expand_first();
    }

    if !offer.install_message.is_empty() {
        let warning = StaticText::builder(&dialog).with_label(offer.install_message).build();
        warning.wrap(560);
        warning.set_accessibility_label(&tr("Aviso sobre instalação"));
        sizer.add(&warning, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, MARGIN);
    }

    add_buttons(&dialog, &sizer, &[(ID_OK, &confirm_label(offer.confirm_label)), (ID_CANCEL, &tr("A&gora não"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    dialog.centre();
    let answer = dialog.show_modal();
    dialog.destroy();
    answer == ID_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_get_the_fixed_title_and_keep_their_topics() {
        let topics = notes_topics("### Novidades\n\nTexto.\n");
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].title, "O que mudou nesta versão");
        assert_eq!(topics[0].children.len(), 1);
    }

    #[test]
    fn notes_without_anything_to_read_make_no_topic() {
        assert!(notes_topics("").is_empty());
        assert!(notes_topics("   \n\n").is_empty());
    }

    #[test]
    fn plain_notes_without_headings_stay_in_the_root_topic() {
        let topics = notes_topics("Só um texto solto.");
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].body(), "Só um texto solto.");
    }

    #[test]
    fn the_confirm_button_defaults_to_download_and_install() {
        assert_eq!(confirm_label(""), "&Baixar e instalar");
        assert_eq!(confirm_label("&Baixar e atualizar"), "&Baixar e atualizar");
    }
}
