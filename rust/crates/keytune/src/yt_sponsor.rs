//! KeyTube: SponsorBlock, gerenciar playlists da conta, histórico e busca de canais e playlists.

use std::rc::Rc;

use crate::app::App;

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(_app: &Rc<App>, _command: &str) -> bool {
    false
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(_app: &Rc<App>) {}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {}
