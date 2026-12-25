//! A lista dos itens que falharam num download ou numa conversão em lote
//! (`task_failures_dialog.py` do Python).

use keytune_core::i18n::tr;
use keytune_core::tr;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;

const MARGIN: i32 = 10;

/// Uma linha por item, `nome: motivo`, como vai para a área de transferência.
pub fn failures_text(failures: &[(String, String)]) -> String {
    let lines: Vec<String> = failures.iter().map(|(name, reason)| format!("{name}: {reason}")).collect();
    lines.join("\n")
}

/// Pergunta se a pessoa quer ver as falhas do lote e, se quiser, mostra a lista.
pub fn offer(app: &App, title: &str, failures: &[(String, String)]) {
    if failures.is_empty() {
        return;
    }
    let question = tr!("{count} itens falharam. Deseja ver os detalhes?", count = failures.len());
    if dialogs::confirm(&app.ui.frame, title, &question) {
        show(app, title, failures);
    }
}

/// A lista somente leitura de item e motivo, com a opção de copiar tudo.
fn show(app: &App, title: &str, failures: &[(String, String)]) {
    let dialog = dialogs::new_dialog(&app.ui.frame, title, 640, 420);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let intro_text = tr!("{count} itens falharam. Os demais foram concluídos.", count = failures.len());
    let intro = StaticText::builder(&dialog).with_label(&intro_text).build();
    sizer.add(&intro, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    // O rótulo vem logo antes da lista: é dele que o Windows tira o nome dela.
    let list = ListCtrl::builder(&dialog).with_style(ListCtrlStyle::Report | ListCtrlStyle::SingleSel).build();
    list.set_accessibility_label(&tr("Itens que falharam"));
    list.insert_column(0, &tr("Item"), ListColumnFormat::Left, 260);
    list.insert_column(1, &tr("Motivo"), ListColumnFormat::Left, 380);
    for (row, (name, reason)) in failures.iter().enumerate() {
        list.insert_item(row as i64, name, None);
        list.set_item_text_by_column(row as i64, 1, reason);
    }
    let both = ListItemState::Selected | ListItemState::Focused;
    list.set_item_state(0, both, both);
    sizer.add(&list, 1, SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand, MARGIN);

    let copy = Button::builder(&dialog).with_label(&tr("&Copiar lista")).build();
    let close = Button::builder(&dialog).with_id(ID_CLOSE).with_label(&tr("&Fechar")).build();
    close.set_default();
    let text = failures_text(failures);
    copy.on_click(move |_| {
        let message = if Clipboard::get().set_text(&text) {
            tr("A lista foi copiada.")
        } else {
            tr("Não foi possível acessar a área de transferência.")
        };
        if let Some(app) = crate::app::current() {
            app.announce(message, Notice::Confirmations);
        }
    });
    close.on_click(move |_| dialog.end_modal(ID_CLOSE));
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add_stretch_spacer(1);
    row.add(&copy, 0, SizerFlag::Right, 8);
    row.add(&close, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::All, MARGIN);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CLOSE);
    dialog.centre();
    list.set_focus();
    dialog.show_modal();
    dialog.destroy();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copied_list_has_one_line_per_item() {
        let failures = [("Faixa 1".to_owned(), "indisponível".to_owned()), ("Faixa 2".to_owned(), "erro".to_owned())];
        assert_eq!(failures_text(&failures), "Faixa 1: indisponível\nFaixa 2: erro");
        assert_eq!(failures_text(&[]), "");
    }
}
