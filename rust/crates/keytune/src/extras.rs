//! Os pontos onde cada parte se liga ao resto do programa.
//!
//! Cada parte tem o próprio módulo e responde só pelos comandos dela. A janela
//! principal não precisa saber o que há dentro de cada uma.

use std::rc::Rc;

use crate::app::App;

impl App {
    /// Passa o comando a cada parte, até uma tratar. `false` se nenhuma o conhece.
    pub fn run_extra(self: &Rc<Self>, command: &str) -> bool {
        crate::autodj::run(self, command)
            || crate::plugins::run(self, command)
            || crate::yt_details::run(self, command)
            || crate::yt_live::run(self, command)
            || crate::yt_sponsor::run(self, command)
            || crate::help::run(self, command)
            || crate::updates::run(self, command)
    }

    /// Liga cada parte. Roda depois que a janela já responde às teclas.
    pub fn start_extras(self: &Rc<Self>) {
        crate::autodj::start(self);
        crate::menu_state::start(self);
        self.start_subtitle_watch();
        crate::plugins::start(self);
        crate::yt_details::start(self);
        crate::yt_live::start(self);
        crate::yt_sponsor::start(self);
        crate::help::start(self);
        crate::updates::start(self);
        self.update_components_if_due();
    }

    /// Desliga cada parte, antes de o som ser solto.
    pub fn stop_extras(&self) {
        crate::autodj::stop(self);
        crate::plugins::stop(self);
        crate::yt_details::stop(self);
        crate::yt_live::stop(self);
        crate::yt_sponsor::stop(self);
        crate::help::stop(self);
        crate::updates::stop(self);
    }
}
