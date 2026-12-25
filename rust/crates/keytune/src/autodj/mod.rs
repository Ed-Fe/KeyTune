//! AutoDJ: o DJ automático e a passagem entre faixas escolhida por ele (`autodj/` do Python).
//!
//! * `settings`: o que a playlist muda em relação às preferências.
//! * `session`: a sessão AutoDJ vista como dados da playlist.
//! * `text`: o que a sessão diz de si (resumo, próxima transição, estado de cada faixa).
//! * `prepare`: a análise e a escolha das faixas, que rodam fora da tela.
//! * `jobs`: pede essas análises e entrega o resultado à tela.
//! * `mix`: a passagem entre duas faixas, com batidas casadas.
//! * `panel`, `dialog`, `view`, `actions`: a tela e os comandos.

use std::cell::RefCell;
use std::rc::Rc;

use keytune_autodj::{AnalysisCache, Service};
use wxdragon::prelude::*;

use crate::app::{App, Attempt, Rows, focused_row, select_row};

mod actions;
mod dialog;
mod failed;
mod hold;
mod jobs;
mod menu;
mod mix;
mod panel;
mod prepare;
mod session;
mod settings;
mod state;
mod text;
mod view;

pub use failed::{is_failed as next_failed, remember as remember_failed_next};
/// Um item do AutoDJ no menu de ações da lista.
pub use menu::Item as MenuEntry;
pub use mix::Prepared;
/// Para a ponte dos plugins (`media.analyze`): a mesma análise do AutoDJ, com o mesmo cache.
pub use prepare::{Youtube, analyze_media};
pub use state::service as analysis_service;

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    match command {
        "toggle_autodj" => actions::toggle(app),
        "start_autodj" => actions::start_session(app),
        "stop_autodj" => actions::stop_session(app),
        "playlist_autodj" => actions::open_dialog(app),
        _ => return false,
    }
    update_menu(app);
    true
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(app: &Rc<App>) {
    mix::make_watch(app);
    // O cache fica no disco: abrir não pode atrasar a janela.
    let path = app.storage.join("autodj-analysis.db");
    app.in_background(
        "autodj-cache",
        move || AnalysisCache::open(path).ok(),
        |app, cache| {
            state::with(|shared| shared.service = Some(Service::new(cache)));
            view::refresh_all(app);
        },
    );
    app.every(500, tick);
    update_menu(app);
}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {
    state::discard_transitions(None);
    state::with(|shared| {
        for (_, fill) in shared.fills.drain() {
            fill.cancel.cancel();
        }
        if let Some(stop) = shared.installing.take() {
            stop.cancel();
        }
        if let Some(timer) = shared.timer.take() {
            timer.stop();
        }
    });
}

/// Cria o painel da sessão no alto da coluna da lista de uma aba nova.
pub fn attach(side: &Panel, sizer: &BoxSizer, rows: &Rc<RefCell<Rows>>) {
    panel::attach(side, sizer, rows);
}

/// Duas vezes por segundo: prepara a transição ou a fila, e mantém a tela em dia.
fn tick(app: &Rc<App>) {
    if app.is_closing() {
        return;
    }
    mix::forget_stale(app);
    hold::update(app);
    forget_closed_tabs(app);
    remember_played(app);
    jobs::maybe_prepare(app);
    view::refresh_all(app);
    update_menu(app);
}

/// Uma aba fechada não tem mais quem espere a escolha das faixas dela.
fn forget_closed_tabs(app: &App) {
    let open: Vec<usize> = app.state.borrow().tabs.iter().map(|tab| panel::key(&tab.rows)).collect();
    state::with(|shared| {
        shared.fills.retain(|key, fill| {
            let keep = open.contains(key);
            if !keep {
                fill.cancel.cancel();
            }
            keep
        });
        shared.last_current.retain(|key, _| open.contains(key));
    });
}

/// A sessão guarda as últimas faixas que tocaram.
fn remember_played(app: &App) {
    let mut state = app.state.borrow_mut();
    for tab in &mut state.tabs {
        if tab.screen.is_some() || !session::is_session(&tab.playlist) {
            continue;
        }
        let key = panel::key(&tab.rows);
        let now = tab.playlist.current_path().map(str::to_owned);
        let before = state::with(|shared| shared.last_current.insert(key, now.clone()));
        if let Some(Some(previous)) = before.filter(|before| *before != now) {
            session::remember_played(&mut tab.playlist, &previous);
        }
    }
}

/// "Encerrar sessão AutoDJ" só vale numa aba que é uma sessão.
pub fn update_menu(app: &App) {
    let visible = app.visible_tab();
    let is_session = {
        let state = app.state.borrow();
        state.tabs.get(visible).is_some_and(|tab| tab.screen.is_none() && session::is_session(&tab.playlist))
    };
    if let (Some(bar), Some(id)) = (app.ui.frame.get_menu_bar(), crate::menu::id_for("stop_autodj")) {
        bar.enable_item(id, is_session);
    }
}

/// O Tab entre a lista, o painel da sessão e o player. `None` quando não é com o AutoDJ.
pub fn on_key(app: &Rc<App>, tab: usize, shortcut: &str) -> Option<bool> {
    if !matches!(shortcut, "Tab" | "Shift+Tab") {
        return None;
    }
    let backward = shortcut == "Shift+Tab";
    let (page, panel) = {
        let state = app.state.borrow();
        let found =
            state.tabs.get(tab).filter(|found| found.screen.is_none() && session::is_session(&found.playlist))?;
        (found.page, panel::of(&found.rows).filter(|panel| panel.is_shown())?)
    };
    if panel.contains_focus() {
        if !panel.focus_adjacent(backward) {
            if backward {
                if focused_row(&page.list).is_none() {
                    select_row(&page.list, 0);
                }
                page.list.set_focus();
            } else {
                page.surface.set_focus();
            }
        }
        return Some(true);
    }
    // Da lista o Tab entra no painel; do player, o Shift+Tab chega ao último controle dele.
    let wanted = (page.list.has_focus() && !backward) || (page.surface.has_focus() && backward);
    (wanted && if backward { panel.focus_last() } else { panel.focus_first() }).then_some(true)
}

/// A playlist é uma sessão AutoDJ.
pub fn is_session(playlist: &keytune_core::playlist::Playlist) -> bool {
    session::is_session(playlist)
}

/// A reprodução segue sozinha para a próxima faixa. A sessão AutoDJ foi pedida de propósito e
/// segue mesmo com a reprodução automática desligada.
pub fn autoplays(state: &crate::app::State) -> bool {
    state.settings.bool("autoplay_next") || session::is_session(state.playing())
}

/// Música aberta ou colada numa sessão AutoDJ vira candidata dela, em vez de abrir. `true` se
/// a aba da playlist é uma sessão e cuidou dos itens.
pub fn absorb(app: &Rc<App>, items: &[(String, Option<String>)]) -> bool {
    let tab = app.playlist_tab();
    let is_session = app.state.borrow().tabs.get(tab).is_some_and(|found| session::is_session(&found.playlist));
    if is_session {
        let paths: Vec<String> = items.iter().map(|(path, _)| path.clone()).collect();
        actions::add_paths(app, tab, &paths);
    }
    is_session
}

/// A frase do anúncio da aba, só quando a playlist tem AutoDJ próprio.
pub fn tab_note(state: &crate::app::State, tab: usize) -> Option<String> {
    let found = state.tabs.get(tab).filter(|found| !found.playlist.is_folder_tab())?;
    let effective = settings::resolve(&state.settings, &found.playlist.autodj);
    effective.own.then(|| settings::describe(&effective))
}

// Passagem entre faixas: onde o player consulta o AutoDJ.

/// No lugar do crossfade comum, perto do fim da faixa. `true` se o AutoDJ cuida da passagem.
pub fn maybe_mix(app: &App) -> bool {
    mix::maybe_mix(app)
}

/// A faixa que entra abriu. `true` enquanto a passagem espera o ponto marcado.
pub fn hold_mix(app: &Rc<App>) -> bool {
    mix::hold_mix(app)
}

/// A duração da mistura que começou, em milissegundos, se ela era do AutoDJ.
pub fn mix_wait_ms() -> Option<i64> {
    mix::take_wait_ms()
}

/// A passagem para um pulo manual, se há uma transição preparada.
pub fn manual_mix(app: &App) -> Option<Prepared> {
    mix::manual_mix(app)
}

/// Pede ao player a faixa que a playlist já aponta, com a mistura do AutoDJ.
pub fn start_mix(app: &App, prepared: Prepared, attempt: Attempt) -> bool {
    mix::start_mix(app, prepared, attempt)
}

/// A sessão acabou a fila mas ainda tem faixas: segue com a próxima da origem.
pub fn defer_advance(app: &Rc<App>) -> bool {
    jobs::defer_advance(app)
}

// O menu de ações da lista.

/// "Reproduzir playlist com AutoDJ" e "AutoDJ desta playlist..." no menu de ações da lista da aba `tab`.
pub fn item_menu_start(app: &App, tab: usize) -> Vec<MenuEntry> {
    menu::start_items(app, tab)
}

/// Os itens de "Ações do AutoDJ" no menu de ações da lista da aba `tab`; vazio sem sessão.
pub fn item_menu_session(app: &App, tab: usize) -> Vec<MenuEntry> {
    menu::session_items(app, tab)
}

/// Trata a escolha de um item que `item_menu_start` ou `item_menu_session` deu. `false` se não é do AutoDJ.
pub fn on_item_menu(app: &Rc<App>, id: i32) -> bool {
    menu::selected(app, id)
}
