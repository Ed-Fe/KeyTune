//! AutoDJ: o DJ automático e a passagem entre faixas escolhida por ele (`autodj/` do Python).

use std::rc::Rc;

mod prepare;
mod session;
mod settings;
mod text;

use crate::app::App;

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(_app: &Rc<App>, _command: &str) -> bool {
    false
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(_app: &Rc<App>) {}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {}
