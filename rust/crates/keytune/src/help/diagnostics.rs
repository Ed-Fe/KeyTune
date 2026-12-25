//! "Executar diagnóstico...", o relatório e o aviso de quando o player não inicia.
//!
//! Igual a `frames/diagnostics.py` e a `diagnostics/dialog.py` do Python.

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_help::logging::log_dir;
use keytune_help::probe::{self, Context};
use keytune_help::report::{format_report, startup_failure_intro, summarize};
use keytune_help::results::CheckResult;
use wxdragon::prelude::*;

use super::reading;
use crate::app::{App, Notice};

thread_local! {
    /// Se uma verificação já está rodando.
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    /// Se o aviso de que o player não iniciou já foi tratado.
    static STARTUP_HANDLED: Cell<bool> = const { Cell::new(false) };
}

/// O que as verificações precisam saber, tirado das preferências.
fn context(app: &App) -> Context {
    Context {
        storage: app.storage.clone(),
        youtubejs_enabled: app.state.borrow().settings.bool("youtube_music_use_youtubejs"),
        app_version: keytune_core::constants::APP_VERSION.to_owned(),
    }
}

/// O item do menu: roda tudo fora da tela e mostra o relatório.
pub fn run(app: &Rc<App>) {
    if RUNNING.with(|running| running.replace(true)) {
        app.announce(tr("O diagnóstico já está em andamento."), Notice::Errors);
        return;
    }
    app.announce(tr("Executando o diagnóstico..."), Notice::Progress);
    let context = context(app);
    app.in_background(
        "diagnostics",
        move || probe::run_diagnostics(&context, true),
        |app, results| {
            RUNNING.with(|running| running.set(false));
            app.announce(summarize(&results), Notice::Confirmations);
            show_report(app, &results, &tr("Diagnóstico do KeyTune"), "");
        },
    );
}

/// O relatório numa caixa de leitura; os botões copiam o texto ou abrem a pasta dos logs.
fn show_report(app: &Rc<App>, results: &[CheckResult], title: &str, intro: &str) {
    let text = format_report(results, intro, &log_dir(&app.storage));
    let actions = [tr("&Copiar relatório"), tr("Abrir pasta de &logs")];
    match reading::show_dialog(&app.ui.frame, title, &tr("Relatório do diagnóstico"), &text, &actions) {
        Some(0) => copy(app, &text),
        Some(_) => open_log_folder(app),
        None => {}
    }
}

fn copy(app: &App, text: &str) {
    if Clipboard::get().set_text(text) {
        app.announce(tr("Item copiado."), Notice::Confirmations);
    } else {
        app.announce(tr("Não foi possível acessar a área de transferência."), Notice::Errors);
    }
}

/// Abre a pasta dos logs, se ela já existe.
fn open_log_folder(app: &App) {
    let folder = log_dir(&app.storage);
    if folder.is_dir() {
        launch_default_application(&folder.to_string_lossy());
    }
}

/// Fica de olho no que diz que o player não iniciou: o MPV não abriu.
pub fn start(app: &Rc<App>) {
    app.every(500, |app| {
        if STARTUP_HANDLED.with(Cell::get) {
            return;
        }
        let error = app.state.borrow().audio_error.clone();
        if let Some(error) = error {
            STARTUP_HANDLED.with(|handled| handled.set(true));
            player_did_not_start(app, error);
        }
    });
}

/// O MPV não iniciou: diz por quê e fecha, porque nada na janela funciona sem ele.
fn player_did_not_start(app: &Rc<App>, error: String) {
    log::error!("Playback backend could not be created: {error}");
    app.announce(tr("O player não iniciou."), Notice::Errors);
    let context = context(app);
    app.in_background(
        "startup-diagnostics",
        move || probe::run_startup_diagnostics(&context),
        move |app, results| {
            let intro = startup_failure_intro(&results, &error);
            show_report(app, &results, &tr("O player não iniciou"), &intro);
            close(app);
        },
    );
}

fn close(app: &Rc<App>) {
    app.shut_down();
    app.ui.frame.close(true);
}
