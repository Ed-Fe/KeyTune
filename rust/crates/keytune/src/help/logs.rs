//! "Configurar logs...": liga e desliga o registro e escolhe o nível de detalhe.
//! Igual a `diagnostics/logging_dialog.py` e a `on_configure_diagnostic_logs` do Python.

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_help::logging::{self, DEFAULT_LEVEL, LEVELS};
use serde_json::{Value, json};
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::form::{self, Field, Form, Group, Question};

thread_local! {
    /// Se o registro estava ligado na última vez que a janela olhou: o aviso só sai quando muda.
    static SHOWN: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn configure(app: &Rc<App>) {
    let (enabled, level) = {
        let state = app.state.borrow();
        (state.settings.bool("logging_enabled"), known_level(state.settings.text("logging_level")).to_owned())
    };
    let Some((new_enabled, new_level)) = ask(app, enabled, &level) else { return };
    if (new_enabled, new_level.as_str()) == (enabled, level.as_str()) {
        return;
    }
    if logging::setup(&app.storage, new_enabled, &new_level).is_err() {
        // Volta ao que estava; se nem isso der, o registro fica desligado.
        if logging::setup(&app.storage, enabled, &level).is_err() {
            let _ = logging::setup(&app.storage, false, &level);
        }
        app.announce(tr("Não foi possível salvar o registro de logs."), Notice::Errors);
        return;
    }
    app.set_setting("logging_enabled", new_enabled);
    app.set_setting("logging_level", new_level);
    app.announce(tr("Preferências salvas."), Notice::Confirmations);
}

/// Um nível que o registro não conhece vale o padrão.
fn known_level(level: &str) -> &str {
    LEVELS.iter().copied().find(|known| *known == level).unwrap_or(DEFAULT_LEVEL)
}

fn level_options() -> Vec<(Value, String)> {
    LEVELS.iter().map(|level| (json!(level), logging::level_label(level))).collect()
}

/// O nível só se escolhe com o registro ligado; ligar ou desligar é dito ao leitor de tela.
fn refresh(form: &Form) {
    let enabled = form.value("logging_enabled").as_bool() == Some(true);
    form.enable("logging_level", enabled);
    let before = SHOWN.with(|shown| shown.replace(Some(enabled)));
    if before.is_none_or(|before| before == enabled) {
        return;
    }
    let text = if enabled {
        tr("Registro de logs ativado. Nível de detalhe disponível.")
    } else {
        tr("Registro de logs desativado. Nível de detalhe indisponível.")
    };
    if let Some(app) = crate::app::current() {
        app.announce(text, Notice::Answer);
    }
}

/// Abre a pasta dos logs, criando-a se ainda não existir.
fn open_folder(app: &Rc<App>, parent: &dyn WxWidget) {
    let folder = logging::log_dir(&app.storage);
    if std::fs::create_dir_all(&folder).is_ok() && launch_default_application(&folder.to_string_lossy()) {
        return;
    }
    dialogs::warn(parent, &tr("Registro de logs"), &tr("Não foi possível abrir a pasta de logs."));
}

/// A janela. `None` se a pessoa desistir; senão, se o registro fica ligado e o nível.
fn ask(app: &Rc<App>, enabled: bool, level: &str) -> Option<(bool, String)> {
    let fields = [
        Field::Check {
            key: "logging_enabled",
            label: "Registrar &logs de diagnóstico",
            help: "Grava um arquivo de log, útil para relatar problemas.",
        },
        Field::Choice {
            key: "logging_level",
            label: "&Nível de detalhe",
            help: "Quanto mais detalhado, maior o arquivo.",
            options: level_options,
        },
        Field::Action { label: "Abrir &pasta de logs", help: "", run: open_folder },
    ];
    let groups = [Group { title: "Registro de logs", fields: &fields }];
    let question = Question {
        title: tr("Registro de logs"),
        intro: String::new(),
        groups: &groups,
        confirm: tr("&Salvar"),
        refresh,
    };
    let read = |key: &str| match key {
        "logging_enabled" => json!(enabled),
        _ => json!(level),
    };
    SHOWN.with(|shown| shown.set(None));
    let answer = form::ask(&app.ui.frame, &question, &read)?;
    let find = |key: &str| answer.iter().find(|(name, _)| *name == key).map(|(_, value)| value.clone());
    let chosen = find("logging_level").and_then(|value| value.as_str().map(str::to_owned));
    Some((find("logging_enabled")?.as_bool()?, chosen.unwrap_or_else(|| level.to_owned())))
}
