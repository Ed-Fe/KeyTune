//! Reabrir o KeyTune sozinho, depois de uma mudança que só vale com o player aberto de novo.

use std::process::Command;
use std::rc::Rc;

use keytune_core::i18n::tr;

use crate::app::{App, Notice};
use crate::dialogs;

/// Com isto no ambiente, o processo novo espera o antigo terminar em vez de
/// entregar-lhe o pedido de abrir: quem pediu o reinício já está fechando.
pub const RESTART_VARIABLE: &str = "KEYTUNE_RESTARTED";

/// Abre outro KeyTune, sem arquivos para tocar. Devolve se conseguiu.
fn relaunch() -> bool {
    let Ok(program) = std::env::current_exe() else { return false };
    Command::new(program).env(RESTART_VARIABLE, "1").spawn().is_ok()
}

impl App {
    /// O idioma da interface só muda com o player aberto de novo: oferece reabri-lo já.
    pub fn offer_restart_for_language(self: &Rc<Self>) {
        let question =
            tr("O idioma da interface muda quando o KeyTune é aberto de novo. Deseja reiniciar o KeyTune agora?");
        if !dialogs::confirm(&self.ui.frame, &tr("Idioma da interface"), &question) {
            return;
        }
        if !relaunch() {
            let text = tr("Não foi possível reiniciar o KeyTune. Feche e abra o programa de novo.");
            self.announce(text, Notice::Errors);
            return;
        }
        // O reinício não pede confirmação de saída: quem o pediu já respondeu.
        self.ending_session.set(true);
        self.tray.exiting.set(true);
        self.ui.frame.close(false);
    }
}
