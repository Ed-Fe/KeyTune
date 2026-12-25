//! Ajuda: boas-vindas, manual, histórico de mudanças, atalhos, sobre, diagnóstico
//! e configuração dos logs.
//!
//! O que se testa sem tela está em `keytune-help`; aqui ficam só as janelas.

mod about;
mod changelog;
mod crash;
mod diagnostics;
mod keyboard;
mod logs;
mod manual;
mod reading;
mod welcome;

use std::path::Path;
use std::rc::Rc;

use keytune_core::settings::Settings;

use crate::app::App;

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    match command {
        "welcome_screen" => welcome::show_from_menu(app),
        "open_manual" => manual::open(app),
        "changelog" => changelog::show(app),
        "keyboard_help" => keyboard::show(app),
        "about" => about::show(app),
        "run_diagnostics" => diagnostics::run(app),
        "diagnostic_logs" => logs::configure(app),
        _ => return false,
    }
    true
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(app: &Rc<App>) {
    welcome::start(app);
    diagnostics::start(app);
    manual::start(app);
}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {
    manual::stop();
}

/// Liga o registro de logs e o aviso de erro inesperado, o mais cedo possível.
pub fn prepare(storage: &Path, settings: &Settings) {
    let level = settings.text("logging_level");
    if let Err(error) = keytune_help::logging::setup(storage, settings.bool("logging_enabled"), level) {
        eprintln!("registro de logs: {error}");
    }
    crash::install();
    log::info!("KeyTune {} started (pid {})", keytune_core::constants::APP_VERSION, std::process::id());
}
