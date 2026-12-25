//! Plugins e marketplace (`plugins/` e `frames/plugins.py` do Python).
//!
//! A parte sem tela está em `keytune-plugins`. Aqui ficam os diálogos, o submenu
//! "Ações de plugins", a ponte com o player e os eventos.

mod bridge;
mod consent;
mod events;
mod host;
mod items;
mod manager;
mod market;
mod media;
mod message;
mod music;
mod view;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use keytune_plugins::python::PythonLauncher;
use keytune_plugins::service::{PluginService, RuntimeStatus, runs_only_in_python, unsupported_isolation_many};
use std::sync::Arc;

use crate::app::{App, Notice};

/// O estado dos plugins na thread da tela.
#[derive(Default)]
pub(crate) struct State {
    service: Option<PluginService>,
    /// As ações de menu que os plugins registraram.
    entries: Vec<items::Entry>,
    /// Qual `entries` cada item de menu aciona, na ordem dos ids.
    actions: Vec<usize>,
    /// O gerenciador está aberto e avisa sozinho quando um plugin falha ao ligar.
    manager_open: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub(crate) fn with_state<R>(action: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|state| action(&mut state.borrow_mut()))
}

/// O serviço dos plugins. `None` antes de `start`.
pub(crate) fn service() -> Option<PluginService> {
    with_state(|state| state.service.clone())
}

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    if command != "manage_plugins" {
        return false;
    }
    manager::show(app);
    true
}

/// O clique num item do menu de ações de plugins. `false` se o id não é de um plugin.
pub fn menu_selected(app: &App, id: i32) -> bool {
    items::selected(app, id)
}

/// Depois de a barra de menus ser refeita: devolve as ações dos plugins ao submenu.
pub fn menu_rebuilt(app: &App) {
    items::sync(app);
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(app: &Rc<App>) {
    let storage = app.storage.clone();
    let host = Arc::new(host::UiHost::new(storage.clone()));
    let launcher = Arc::new(PythonLauncher::new(storage.join("plugin-runtime")));
    let service = PluginService::new(&storage, host, launcher);
    with_state(|state| state.service = Some(service.clone()));
    // Iniciar processos e procurar o Python é lento: nada disso roda na thread da tela.
    app.in_background(
        "plugins-start",
        move || {
            let python_only = enabled_python_only(&service);
            (service.start_enabled(), python_only)
        },
        |app, (started, python_only)| {
            for text in startup_notices(&started, &python_only) {
                app.announce(text, Notice::Errors);
            }
        },
    );
}

/// O número e o nome dos plugins ativados que só rodam na versão em Python.
fn enabled_python_only(service: &PluginService) -> Vec<(String, String)> {
    service
        .discover()
        .into_iter()
        .filter(|plugin| plugin.enabled && runs_only_in_python(&plugin.manifest))
        .map(|plugin| (plugin.manifest.id, plugin.manifest.name))
        .collect()
}

/// O que se fala depois de ligar os plugins ativados: o que falta nesta máquina (o Python),
/// uma vez só, e quais plugins ativados só rodam na versão em Python, com o nome de cada um.
fn startup_notices(started: &[(String, RuntimeStatus)], python_only: &[(String, String)]) -> Vec<String> {
    let mut notices = Vec::new();
    let missing =
        started.iter().find(|(id, status)| status.unsupported() && !python_only.iter().any(|(only, _)| only == id));
    if let Some((_, status)) = missing {
        notices.push(status.error.clone());
    }
    let names: Vec<String> = python_only.iter().map(|(_, name)| name.clone()).collect();
    if !names.is_empty() {
        notices.push(unsupported_isolation_many(&names));
    }
    notices
}

/// Uma mídia acabou de abrir (ou a passagem para ela começou): conta aos plugins.
pub fn media_changed(app: &App) {
    events::media_changed(app);
}

/// A pessoa trocou de aba: conta aos plugins.
pub fn tab_changed(index: usize) {
    events::tab_changed(index);
}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {
    // Um yt-dlp ou uma análise de plugin em andamento não pode segurar o fechamento.
    bridge::cancel_all();
    let Some(service) = service() else { return };
    // Cada plugin tem até 2 segundos para terminar; o programa não espera mais que 3 no total.
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        service.stop_all();
        let _ = done.send(());
    });
    let _ = finished.recv_timeout(Duration::from_secs(3));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unavailable(error: &str) -> RuntimeStatus {
        RuntimeStatus { error: error.to_owned(), unavailable: true, ..RuntimeStatus::default() }
    }

    #[test]
    fn a_python_only_plugin_is_announced_with_its_name() {
        let started = [("a".to_owned(), unavailable("x"))];
        let only = [("a".to_owned(), "Letras ao vivo".to_owned())];
        let notices = startup_notices(&started, &only);
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains("Letras ao vivo") && notices[0].contains("só funciona na versão em Python"));
    }

    #[test]
    fn several_python_only_plugins_are_named_in_one_phrase() {
        let only = [("a".to_owned(), "Um".to_owned()), ("b".to_owned(), "Dois".to_owned())];
        let notices = startup_notices(&[], &only);
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains("Um, Dois"), "{}", notices[0]);
    }

    #[test]
    fn a_missing_python_is_told_once_apart_from_the_python_only_plugins() {
        let started = [
            ("a".to_owned(), unavailable("o texto do plugin que só roda no Python")),
            ("b".to_owned(), unavailable("sem Python")),
            ("c".to_owned(), unavailable("sem Python de novo")),
        ];
        let only = [("a".to_owned(), "Um".to_owned())];
        let notices = startup_notices(&started, &only);
        assert_eq!(notices.len(), 2);
        assert_eq!(notices[0], "sem Python");
        assert!(notices[1].contains("Um"));
        assert!(startup_notices(&[("d".to_owned(), RuntimeStatus::default())], &[]).is_empty());
    }
}
