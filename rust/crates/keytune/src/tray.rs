//! O ícone na bandeja do sistema: esconder a janela e controlar o player por ele.
//!
//! O ícone fica visível com a janela escondida ou com uma das preferências da
//! bandeja ligada. Fora do Windows não há bandeja: esconder só minimiza.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

use crate::app::{App, Notice, current, post};

#[derive(Default)]
pub struct Tray {
    icon: RefCell<Option<TaskBarIcon>>,
    /// O ícone só aponta para ele, então vive aqui.
    menu: RefCell<Option<Menu>>,
    pub hidden: Cell<bool>,
    /// Sair de verdade, mesmo com "ao fechar, ocultar na bandeja".
    pub exiting: Cell<bool>,
    focus: Cell<Focus>,
}

/// Onde o foco estava, para voltar ao mesmo lugar.
#[derive(Clone, Copy, Default)]
enum Focus {
    #[default]
    Player,
    List,
    Explorer,
}

const FIRST: i32 = 7700;
const ENTRIES: [(&str, &str); 7] = [
    ("toggle_tray", "&Mostrar KeyTune"),
    ("play_pause", "&Reproduzir ou pausar"),
    ("previous_track", "Faixa &anterior"),
    ("next_track", "&Próxima faixa"),
    ("stop", "P&arar"),
    ("announce_status", "Anunciar &status"),
    ("exit", "&Sair do KeyTune"),
];

impl App {
    /// Mostra ou tira o ícone conforme a janela e as preferências.
    pub fn refresh_tray(&self) {
        if !cfg!(windows) {
            return;
        }
        let hidden = self.tray.hidden.get();
        let wanted = {
            let state = self.state.borrow();
            hidden || state.settings.bool("minimize_to_tray") || state.settings.bool("close_to_tray")
        };
        let mut slot = self.tray.icon.borrow_mut();
        if !wanted {
            if let Some(icon) = slot.take() {
                icon.remove_icon();
                icon.destroy();
            }
            return;
        }
        let icon = slot.get_or_insert_with(|| {
            let icon = TaskBarIcon::builder().build();
            let size = Some(Size::new(16, 16));
            if let Some(picture) = ArtProvider::get_bitmap(ArtId::ExecutableFile, ArtClient::Other, size) {
                icon.set_icon(&picture, "KeyTune");
            }
            #[cfg(any(windows, target_os = "linux"))]
            icon.on_left_down(|_| post(|app| app.toggle_tray()));
            icon.on_menu(|event| {
                let entry = usize::try_from(event.get_id() - FIRST).ok().and_then(|index| ENTRIES.get(index));
                if let Some((command, _)) = entry {
                    // O menu precisa fechar antes de a ação abrir uma janela.
                    post(move |app| app.run(command));
                }
            });
            icon
        });
        let mut menu = Menu::builder().build();
        for (index, (command, label)) in ENTRIES.iter().enumerate() {
            let label = if *command == "toggle_tray" && !hidden { "&Ocultar KeyTune" } else { label };
            menu.append(FIRST + index as i32, &tr(label), "", ItemKind::Normal);
            if [0, ENTRIES.len() - 2].contains(&index) {
                menu.append_separator();
            }
        }
        icon.set_popup_menu(&mut menu);
        self.tray.menu.replace(Some(menu));
    }

    pub fn hide_to_tray(&self) {
        if !cfg!(windows) {
            // Sem bandeja, a janela escondida ficaria inalcançável.
            return self.ui.frame.iconize(true);
        }
        if self.tray.hidden.replace(true) {
            return;
        }
        let focus = if self.is_explorer_focused() {
            Focus::Explorer
        } else if self.is_list_focused() {
            Focus::List
        } else {
            Focus::Player
        };
        self.tray.focus.set(focus);
        self.refresh_tray();
        self.announce(tr("KeyTune na bandeja do sistema."), Notice::Confirmations);
        self.ui.frame.show(false);
    }

    /// Mostra a janela na frente, esteja escondida, minimizada ou atrás.
    pub fn bring_to_front(&self) {
        let was_hidden = self.tray.hidden.replace(false);
        self.ui.frame.show(true);
        if self.ui.frame.is_iconized() {
            self.ui.frame.iconize(false);
        }
        self.ui.frame.raise();
        self.refresh_tray();
        let Some(page) = self.page(self.visible_tab()).filter(|_| was_hidden) else { return };
        match self.tray.focus.take() {
            Focus::Explorer => self.ui.explorer.list.set_focus(),
            Focus::List => page.list.set_focus(),
            Focus::Player => page.surface.set_focus(),
        }
    }

    pub fn toggle_tray(&self) {
        if self.tray.hidden.get() { self.bring_to_front() } else { self.hide_to_tray() }
    }

    /// O atalho global de minimizar segue a preferência da bandeja.
    pub fn toggle_minimized(&self) {
        if self.tray.hidden.get() || self.ui.frame.is_iconized() {
            self.bring_to_front();
        } else if self.state.borrow().settings.bool("minimize_to_tray") {
            self.hide_to_tray();
        } else {
            self.ui.frame.iconize(true);
        }
    }

    /// Se fechar a janela deve só escondê-la.
    pub fn closes_to_tray(&self) -> bool {
        cfg!(windows) && !self.tray.exiting.get() && self.state.borrow().settings.bool("close_to_tray")
    }

    pub fn exit(self: &Rc<Self>) {
        self.tray.exiting.set(true);
        if self.tray.hidden.get() {
            // A confirmação precisa de uma janela visível como dona.
            self.bring_to_front();
        }
        self.ui.frame.close(false);
    }

    pub fn close_tray(&self) {
        if let Some(icon) = self.tray.icon.take() {
            icon.remove_icon();
            icon.destroy();
        }
    }

    /// Passa a ver quando a pessoa minimiza a janela e quando o Windows desliga.
    pub fn watch_window(&self) {
        platform::watch(self.ui.frame.get_handle() as _);
    }
}

/// `true` se a janela foi para a bandeja em vez de minimizar.
#[cfg_attr(not(windows), allow(dead_code))]
fn minimizing() -> bool {
    let wanted = current().is_some_and(|app| app.state.try_borrow().is_ok_and(|s| s.settings.bool("minimize_to_tray")));
    if wanted {
        post(|app| app.hide_to_tray());
    }
    wanted
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SC_MINIMIZE, WM_QUERYENDSESSION, WM_SYSCOMMAND};

    pub fn watch(window: isize) {
        // SAFETY: chamada na thread da janela, que é a dona dela; a função vive
        // o programa todo e o Windows a solta junto com a janela.
        unsafe { SetWindowSubclass(window as HWND, Some(procedure), 1, 0) };
    }

    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        match message {
            // Só o pedido feito nesta janela passa por aqui. Win+D minimiza todas
            // por outro caminho, e aí o KeyTune só minimiza, para voltar com Win+D.
            // Os quatro bits de baixo são do Windows.
            WM_SYSCOMMAND if (wparam & 0xFFF0) as u32 == SC_MINIMIZE && super::minimizing() => return 0,
            // O Windows está desligando: nada de perguntar nem de se esconder.
            WM_QUERYENDSESSION => {
                if let Some(app) = crate::app::current() {
                    app.tray.exiting.set(true);
                    app.ending_session.set(true);
                }
            }
            _ => {}
        }
        // SAFETY: repassa ao tratamento normal exatamente o que chegou.
        unsafe { DefSubclassProc(window, message, wparam, lparam) }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn watch(_window: isize) {}
}
