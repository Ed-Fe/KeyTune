//! Plugins e marketplace (`plugins/` e `frames/plugins.py` do Python).
//!
//! A parte sem tela está em `keytune-plugins`. Aqui ficam os diálogos, o submenu
//! "Ações de plugins", a ponte com o player e os eventos.

mod consent;
mod events;
mod host;
mod items;
mod manager;
mod market;
mod message;
mod view;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use keytune_plugins::python::PythonLauncher;
use keytune_plugins::service::{PluginService, unsupported_isolation};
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
    let host = Arc::new(host::UiHost::new(storage.join("plugin-data")));
    let launcher = Arc::new(PythonLauncher::new(storage.join("plugin-runtime")));
    let service = PluginService::new(&storage, host, launcher);
    with_state(|state| state.service = Some(service.clone()));
    // Iniciar processos e procurar o Python é lento: nada disso roda na thread da tela.
    app.in_background(
        "plugins-start",
        move || service.start_enabled(),
        |app, started| {
            // Um plugin que só roda na versão em Python é esperado; o que falta nesta máquina (o
            // Python) a pessoa precisa saber, uma vez só.
            let missing =
                started.iter().find(|(_, status)| status.unsupported() && status.error != unsupported_isolation());
            if let Some((_, status)) = missing {
                app.announce(status.error.clone(), Notice::Errors);
            }
        },
    );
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
    let Some(service) = service() else { return };
    // Cada plugin tem até 2 segundos para terminar; o programa não espera mais que 3 no total.
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        service.stop_all();
        let _ = done.send(());
    });
    let _ = finished.recv_timeout(Duration::from_secs(3));
}
