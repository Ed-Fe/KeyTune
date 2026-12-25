//! A lista de caixas de marcar, como a `CheckList` do Python: uma lista nativa do
//! Windows com `LVS_EX_CHECKBOXES`.
//!
//! É uma parada só do Tab; as setas andam pelos itens e o Espaço marca ou desmarca.
//! O leitor de tela fala "marcado" ou "não marcado" sozinho, porque o Windows expõe o
//! estado da caixa, o que a `CheckListBox` do wxWidgets (que desenha a caixa por conta
//! própria) não faz.

use std::cell::RefCell;
use std::rc::Rc;

use wxdragon::event::{Event, EventType, WxEvtHandler};
use wxdragon::prelude::*;
use wxdragon::timer::Timer;

/// Os itens que mudaram de estado, na ordem da lista. `known` passa a valer `now`.
fn changes(known: &mut Vec<bool>, now: &[bool]) -> Vec<(usize, bool)> {
    // Um item que ainda não se conhecia vale como desmarcado.
    let was = |index: usize| known.get(index).copied().unwrap_or(false);
    let found: Vec<(usize, bool)> =
        now.iter().enumerate().filter(|(i, on)| was(*i) != **on).map(|(i, on)| (i, *on)).collect();
    known.clear();
    known.extend_from_slice(now);
    found
}

/// Uma lista de caixas de marcar.
#[derive(Clone)]
pub struct CheckList {
    list: ListCtrl,
    count: usize,
    /// Como cada caixa estava da última vez que se olhou: a lista nativa não avisa quando
    /// a pessoa marca, então a mudança é achada comparando com isto.
    known: Rc<RefCell<Vec<bool>>>,
}

impl CheckList {
    /// Cria a lista com um item por texto de `labels`. `name` é o que o leitor de tela fala
    /// como nome dela; `checked` diz como cada caixa começa; `height` é em pixels
    /// independentes de escala.
    pub fn new(parent: &dyn WxWidget, name: &str, labels: &[String], checked: &[bool], height: i32) -> Self {
        let list = ListCtrl::builder(parent)
            .with_style(ListCtrlStyle::Report | ListCtrlStyle::NoHeader | ListCtrlStyle::SingleSel)
            .build();
        list.set_accessibility_label(name);
        list.set_min_size(list.from_dip(Size::new(-1, height)));
        // As caixas valem antes de entrar os itens: cada um já nasce com a dele.
        platform::enable_boxes(&list);
        list.insert_column(0, "", ListColumnFormat::Left, 300);
        for (index, label) in labels.iter().enumerate() {
            list.insert_item(index as i64, label, None);
            platform::set_checked(&list, index, checked.get(index).copied().unwrap_or(false));
        }
        // A coluna única ocupa a largura toda: não sobra faixa vazia nem barra para o lado.
        list.bind_internal(EventType::SIZE, move |event: Event| {
            let width = list.get_client_size().width;
            if width > 0 {
                list.set_column_width(0, width);
            }
            event.skip(true);
        });
        let known: Vec<bool> = (0..labels.len()).map(|index| platform::checked(&list, index)).collect();
        let this = Self { list, count: labels.len(), known: Rc::new(RefCell::new(known)) };
        this.select(0);
        this
    }

    /// O controle, para pôr no sizer.
    pub fn control(&self) -> &ListCtrl {
        &self.list
    }

    pub fn is_checked(&self, index: usize) -> bool {
        index < self.count && platform::checked(&self.list, index)
    }

    pub fn set_label(&self, index: usize, text: &str) {
        if index < self.count {
            self.list.set_item_text(index as i64, text);
        }
    }

    /// O item em foco, se há um.
    pub fn selected(&self) -> Option<usize> {
        usize::try_from(self.list.get_first_selected_item()).ok().filter(|index| *index < self.count)
    }

    /// Seleciona o item e leva o foco da lista a ele, como o Python faz com o primeiro.
    pub fn select(&self, index: usize) {
        if index < self.count {
            let both = ListItemState::Selected | ListItemState::Focused;
            self.list.set_item_state(index as i64, both, both);
        }
    }

    pub fn enable(&self, enabled: bool) {
        self.list.enable(enabled);
    }

    pub fn focus(&self) {
        self.list.set_focus();
    }

    /// Chama `action` com o item e o estado novo quando a pessoa marca ou desmarca.
    pub fn on_toggled(&self, action: Rc<dyn Fn(usize, bool)>) {
        let this = self.clone();
        let check: Rc<dyn Fn()> = Rc::new(move || {
            let now: Vec<bool> = (0..this.count).map(|index| platform::checked(&this.list, index)).collect();
            let found = changes(&mut this.known.borrow_mut(), &now);
            for (index, on) in found {
                action(index, on);
            }
        });
        // O Espaço muda a caixa no tratamento da tecla, depois deste aviso: um instante depois,
        // já se pode olhar. A tecla solta e o botão do mouse solto olham de novo, por garantia.
        let timer = Rc::new(Timer::new(&self.list));
        let later = check.clone();
        timer.on_tick(move |_| later());
        self.list.bind_internal(EventType::KEY_DOWN, move |event: Event| {
            timer.start(1, true);
            event.skip(true);
        });
        let up = check.clone();
        self.list.bind_internal(EventType::KEY_UP, move |event: Event| {
            up();
            event.skip(true);
        });
        let release = check.clone();
        self.list.bind_internal(EventType::LEFT_UP, move |event: Event| {
            release();
            event.skip(true);
        });
    }

    /// Chama `action` quando o item em foco muda.
    pub fn on_selected(&self, action: Rc<dyn Fn()>) {
        let selected = action.clone();
        // Cada aviso deixa o evento seguir: outros ouvintes da mesma lista também o recebem.
        self.list.bind_internal(EventType::LIST_ITEM_SELECTED, move |event: Event| {
            selected();
            event.skip(true);
        });
        self.list.bind_internal(EventType::LIST_ITEM_DESELECTED, move |event: Event| {
            action();
            event.skip(true);
        });
    }
}

/// As caixas de marcar da lista nativa do Windows, por mensagens do `commctrl.h`.
#[cfg(windows)]
mod platform {
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    use wxdragon::prelude::*;

    const LVM_SETITEMSTATE: u32 = 0x1000 + 43;
    const LVM_GETITEMSTATE: u32 = 0x1000 + 44;
    const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = 0x1000 + 54;
    const LVS_EX_CHECKBOXES: isize = 0x4;
    const LVIS_STATEIMAGEMASK: u32 = 0xF000;

    /// O `LVITEMW` do `commctrl.h`: só `state` e `stateMask` valem para `LVM_SETITEMSTATE`.
    #[repr(C)]
    struct Item {
        mask: u32,
        item: i32,
        sub_item: i32,
        state: u32,
        state_mask: u32,
        text: *mut u16,
        text_max: i32,
        image: i32,
        param: isize,
        indent: i32,
        group_id: i32,
        columns: u32,
        column_list: *mut u32,
        column_formats: *mut i32,
        group: i32,
    }

    /// A imagem de estado de uma caixa: 1 é desmarcada, 2 é marcada.
    fn state_image(on: bool) -> u32 {
        (if on { 2 } else { 1 }) << 12
    }

    pub fn enable_boxes(list: &ListCtrl) {
        let window = list.get_handle() as HWND;
        if !window.is_null() {
            // SAFETY: a janela é da lista, criada e usada só nesta thread; a mensagem só liga
            // o estilo estendido das caixas.
            unsafe {
                SendMessageW(window, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_CHECKBOXES as usize, LVS_EX_CHECKBOXES)
            };
        }
    }

    pub fn checked(list: &ListCtrl, index: usize) -> bool {
        let window = list.get_handle() as HWND;
        if window.is_null() {
            return false;
        }
        // SAFETY: só lê o estado do item; nenhum ponteiro vai na mensagem.
        let state = unsafe { SendMessageW(window, LVM_GETITEMSTATE, index, LVIS_STATEIMAGEMASK as isize) };
        (state as u32 & LVIS_STATEIMAGEMASK) == state_image(true)
    }

    pub fn set_checked(list: &ListCtrl, index: usize, on: bool) {
        let window = list.get_handle() as HWND;
        if window.is_null() {
            return;
        }
        let mut item = Item {
            mask: 0,
            item: 0,
            sub_item: 0,
            state: state_image(on),
            state_mask: LVIS_STATEIMAGEMASK,
            text: null_mut(),
            text_max: 0,
            image: 0,
            param: 0,
            indent: 0,
            group_id: 0,
            columns: 0,
            column_list: null_mut(),
            column_formats: null_mut(),
            group: 0,
        };
        // SAFETY: `item` vive até a mensagem voltar, que é síncrona; o Windows só lê `state`
        // e `stateMask` dela.
        unsafe { SendMessageW(window, LVM_SETITEMSTATE, index, (&raw mut item) as isize) };
    }
}

/// Fora do Windows não há lista com caixas: as chamadas não fazem nada.
#[cfg(not(windows))]
mod platform {
    use wxdragon::prelude::*;

    pub fn enable_boxes(_list: &ListCtrl) {}

    pub fn checked(_list: &ListCtrl, _index: usize) -> bool {
        false
    }

    pub fn set_checked(_list: &ListCtrl, _index: usize, _on: bool) {}
}

#[cfg(test)]
mod tests {
    use super::changes;

    #[test]
    fn only_the_boxes_that_changed_are_reported() {
        let mut known = vec![true, false, true];
        assert_eq!(changes(&mut known, &[true, true, false]), [(1, true), (2, false)]);
        assert_eq!(known, [true, true, false]);
        // Olhar de novo sem mudança não avisa nada.
        assert!(changes(&mut known, &[true, true, false]).is_empty());
    }

    #[test]
    fn a_list_that_grew_reports_its_new_checked_items() {
        let mut known = vec![true];
        assert_eq!(changes(&mut known, &[true, true, false]), [(1, true)]);
    }
}
