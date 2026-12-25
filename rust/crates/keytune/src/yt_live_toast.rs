//! A notificação do Windows para o aviso das notificações do YouTube.
//!
//! O Windows toca o próprio som em toda notificação do wxWidgets. Aqui o aviso vai pelo
//! `Shell_NotifyIconW` com `NIIF_NOSOUND`: o texto aparece na central de notificações, o leitor de
//! tela o lê de lá, e o único som é o do KeyTune. Igual ao `windows_notification.py`.

use std::rc::Rc;

use keytune_core::constants::APP_TITLE;

use crate::app::App;

/// O que fazer quando a pessoa clica na notificação.
pub type Click = fn(&Rc<App>);

/// Mostra a notificação sem som. `false` fora do Windows ou se o sistema não a aceitar.
pub fn show(title: &str, message: &str, click: Click) -> bool {
    platform::show(title, message, click)
}

/// Tira o ícone temporário da bandeja e solta a janela auxiliar.
pub fn close() {
    platform::close();
}

/// Ajusta `text` ao campo do Windows, em caracteres: um espaço só entre as palavras e "..." no fim
/// do que não cabe.
pub fn fit_text(text: &str, limit: usize) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = normalized.chars().collect();
    if chars.len() <= limit {
        return normalized;
    }
    if limit <= 3 {
        return chars[..limit].iter().collect();
    }
    let head: String = chars[..limit - 3].iter().collect();
    format!("{}...", head.trim_end())
}

/// Copia `text` para um campo de tamanho fixo, sempre terminando em zero.
fn copy_wide(text: &str, field: &mut [u16]) {
    let room = field.len().saturating_sub(1);
    let mut written = 0;
    for unit in text.encode_utf16().take(room) {
        field[written] = unit;
        written += 1;
    }
    field[written..].fill(0);
}

#[cfg(windows)]
mod platform {
    use std::cell::RefCell;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{
        DefSubclassProc, ExtractIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIM_ADD,
        NIM_DELETE, NIM_MODIFY, NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
        RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyIcon, DestroyWindow, HICON, IDI_APPLICATION, LoadIconW, WM_APP,
    };

    use super::{APP_TITLE, Click, copy_wide, fit_text};

    const CALLBACK_MESSAGE: u32 = WM_APP + 0x31;
    const ICON_UID: u32 = 0x4B54;
    const SUBCLASS_ID: usize = 0x4B54;
    const TIP_LIMIT: usize = 127;
    const INFO_LIMIT: usize = 255;
    const TITLE_LIMIT: usize = 63;

    struct State {
        window: HWND,
        icon: HICON,
        owns_icon: bool,
        added: bool,
        click: Option<Click>,
    }

    thread_local! {
        static STATE: RefCell<State> = const {
            RefCell::new(State { window: null_mut(), icon: null_mut(), owns_icon: false, added: false, click: None })
        };
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// Cria a janela auxiliar, que existe só para receber o retorno da notificação.
    fn ensure_window(state: &mut State) -> bool {
        if !state.window.is_null() {
            return true;
        }
        let class = wide("STATIC");
        // SAFETY: a classe é uma das do sistema, o texto termina em zero e os outros ponteiros são nulos.
        let window = unsafe {
            CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, null_mut(), null_mut(), null_mut(), null())
        };
        if window.is_null() {
            return false;
        }
        // SAFETY: a janela acabou de ser criada nesta thread, que a controla; a função vive o programa todo.
        if unsafe { SetWindowSubclass(window, Some(procedure), SUBCLASS_ID, 0) } == 0 {
            // SAFETY: a janela é nossa e não tem mais ninguém usando.
            unsafe { DestroyWindow(window) };
            return false;
        }
        let exe = std::env::current_exe().ok().map(|path| path.as_os_str().encode_wide().chain(Some(0)).collect());
        let exe: Vec<u16> = exe.unwrap_or_else(|| vec![0]);
        // SAFETY: o caminho termina em zero. Um valor até 1 quer dizer que o programa não tem ícone.
        let extracted = unsafe { ExtractIconW(null_mut(), exe.as_ptr(), 0) };
        if extracted as usize > 1 {
            state.icon = extracted;
            state.owns_icon = true;
        } else {
            // SAFETY: o ícone de aplicativo do sistema é compartilhado; não precisa ser solto.
            state.icon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
            state.owns_icon = false;
        }
        state.window = window;
        true
    }

    fn data(state: &State, title: &str, message: &str) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW::default();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = state.window;
        data.uID = ICON_UID;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_INFO;
        data.uCallbackMessage = CALLBACK_MESSAGE;
        data.hIcon = state.icon;
        copy_wide(&fit_text(APP_TITLE, TIP_LIMIT), &mut data.szTip);
        copy_wide(&fit_text(message, INFO_LIMIT), &mut data.szInfo);
        copy_wide(&fit_text(title, TITLE_LIMIT), &mut data.szInfoTitle);
        data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        data
    }

    fn delete_icon(state: &mut State) {
        if !state.added || state.window.is_null() {
            state.added = false;
            return;
        }
        let mut data = NOTIFYICONDATAW::default();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = state.window;
        data.uID = ICON_UID;
        // SAFETY: `data` está inteiro, com o tamanho certo, e a janela é nossa.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        state.added = false;
    }

    pub fn show(title: &str, message: &str, click: Click) -> bool {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            if !ensure_window(&mut state) {
                return false;
            }
            state.click = Some(click);
            let data = data(&state, title, message);
            // SAFETY: `data` está inteiro, com o tamanho certo, e a janela é nossa.
            if state.added && unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } != 0 {
                return true;
            }
            state.added = false;
            // SAFETY: igual à chamada acima.
            if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0 {
                state.added = true;
                return true;
            }
            state.click = None;
            false
        })
    }

    pub fn close() {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.click = None;
            delete_icon(&mut state);
            if !state.window.is_null() {
                // SAFETY: a janela é nossa, criada nesta thread, e nada mais a usa depois daqui.
                unsafe {
                    RemoveWindowSubclass(state.window, Some(procedure), SUBCLASS_ID);
                    DestroyWindow(state.window);
                }
                state.window = null_mut();
            }
            if state.owns_icon && !state.icon.is_null() {
                // SAFETY: o ícone foi extraído por nós e a janela que o usava já se foi.
                unsafe { DestroyIcon(state.icon) };
            }
            state.icon = null_mut();
            state.owns_icon = false;
        });
    }

    /// O clique leva o programa à frente; o balão que some sozinho só tira o ícone.
    ///
    /// Roda dentro da função da janela, onde um pânico derrubaria o programa. Se o aviso chega
    /// no meio de `show` ou `close` (que seguram o estado enquanto falam com o Windows), ele é
    /// descartado: o próximo aviso refaz o ícone.
    fn react(event: u32) {
        match event {
            NIN_BALLOONUSERCLICK => {
                let click = STATE.with(|state| {
                    let mut state = state.try_borrow_mut().ok()?;
                    delete_icon(&mut state);
                    state.click.take()
                });
                if let Some(click) = click {
                    crate::app::post(move |app| click(app));
                }
            }
            NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE => STATE.with(|state| {
                let Ok(mut state) = state.try_borrow_mut() else { return };
                state.click = None;
                delete_icon(&mut state);
            }),
            _ => {}
        }
    }

    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if message == CALLBACK_MESSAGE {
            react(lparam as u32);
            return 0;
        }
        // SAFETY: repassa ao tratamento normal exatamente o que chegou.
        unsafe { DefSubclassProc(window, message, wparam, lparam) }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Click;

    pub fn show(_title: &str, _message: &str, _click: Click) -> bool {
        false
    }

    pub fn close() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_only_cleaned_up() {
        assert_eq!(fit_text("  Nova \n notificação  ", 255), "Nova notificação");
        assert_eq!(fit_text("", 10), "");
    }

    #[test]
    fn long_text_ends_in_three_dots_inside_the_limit() {
        let text = fit_text("abcdefghij klmnop", 10);
        assert_eq!(text, "abcdefg...");
        assert!(text.chars().count() <= 10);
        assert_eq!(fit_text("abcdef ghij", 10), "abcdef...");
        assert_eq!(fit_text("abcdef", 3), "abc");
    }

    #[test]
    fn the_field_always_ends_in_zero() {
        let mut field = [7u16; 6];
        copy_wide("abcdefghij", &mut field);
        assert_eq!(field, [97, 98, 99, 100, 101, 0]);
        copy_wide("ab", &mut field);
        assert_eq!(field, [97, 98, 0, 0, 0, 0]);
    }

    #[test]
    fn nothing_is_shown_without_windows() {
        if !cfg!(windows) {
            assert!(!show("t", "m", |_| {}));
        }
    }
}
