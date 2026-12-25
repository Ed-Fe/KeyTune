//! KeyTube: SponsorBlock, gerenciar playlists da conta, histórico e busca de canais e playlists.

use std::rc::Rc;

use crate::app::App;

pub(crate) mod channel;
mod history;
mod machine;
pub(crate) mod playlists;
mod skip;

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    skip::run(app, command)
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(app: &Rc<App>) {
    skip::start(app);
    history::start(app);
}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(app: &App) {
    skip::stop(app);
    history::stop(app);
}
