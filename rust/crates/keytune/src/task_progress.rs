//! A barra de progresso na barra de status, para downloads e conversões
//! (`frames/task_progress.py` do Python).
//!
//! A barra só aparece enquanto há uma tarefa em andamento; sem a porcentagem
//! ela fica em modo indeterminado. Se duas tarefas rodarem juntas, mostra a que
//! mudou por último. Sem a barra criada, tudo aqui é inofensivo.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use wxdragon::prelude::*;

/// As tarefas que usam a barra.
pub const DOWNLOAD: &str = "download";
pub const CONVERT: &str = "convert";
pub const SAVE_COPY: &str = "save_copy";

/// O segundo campo da barra de status é o da barra de progresso.
const FIELD: usize = 1;
const WIDTH: i32 = 180;

/// O que a barra mostra.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown {
    Hidden,
    /// Sem porcentagem conhecida.
    Indeterminate,
    /// De 0 a 100.
    Percent(i32),
}

/// A porcentagem de cada tarefa em andamento, na ordem em que apareceram.
#[derive(Debug, Default)]
pub struct Tasks {
    values: Vec<(&'static str, Option<f64>)>,
    latest: Option<&'static str>,
}

impl Tasks {
    pub fn set(&mut self, source: &'static str, percent: Option<f64>) {
        match self.values.iter_mut().find(|(known, _)| *known == source) {
            Some(entry) => entry.1 = percent,
            None => self.values.push((source, percent)),
        }
        self.latest = Some(source);
    }

    pub fn clear(&mut self, source: &'static str) {
        self.values.retain(|(known, _)| *known != source);
        if self.latest == Some(source) {
            self.latest = self.values.last().map(|(known, _)| *known);
        }
    }

    pub fn shown(&self) -> Shown {
        if self.values.is_empty() {
            return Shown::Hidden;
        }
        let percent = self.values.iter().find(|(known, _)| Some(*known) == self.latest).and_then(|(_, value)| *value);
        percent.map_or(Shown::Indeterminate, |percent| Shown::Percent((percent as i32).clamp(0, 100)))
    }
}

/// O andamento de uma fila de itens (downloads, conversões): qual item está
/// em curso e quanto dele já foi feito.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queue {
    /// O item em andamento, a partir de 1.
    pub index: usize,
    pub total: usize,
    pub percent: Option<i64>,
    /// Quando o texto da barra de status foi atualizado pela última vez.
    pub last_status: Option<Instant>,
}

/// Intervalo mínimo entre as atualizações da barra de status, para o andamento
/// não pedir um redesenho a cada bloco processado.
pub const STATUS_INTERVAL: Duration = Duration::from_millis(500);

impl Queue {
    pub fn new(total: usize) -> Self {
        Queue { index: 1, total, ..Queue::default() }
    }

    /// Numa fila, cada item vale uma fatia igual da barra.
    pub fn overall(&self, item_percent: i64) -> f64 {
        let total = self.total.max(1) as f64;
        (self.index.saturating_sub(1) as f64 * 100.0 + item_percent as f64) / total
    }

    /// O item `position` começou. A porcentagem do primeiro é desconhecida;
    /// os seguintes já valem a fatia dos que acabaram.
    pub fn start_item(&mut self, position: usize) -> Option<f64> {
        self.index = position;
        self.percent = None;
        (position > 1).then(|| self.overall(0))
    }

    /// Guarda a porcentagem e diz se o texto da barra de status deve mudar agora.
    pub fn advance(&mut self, percent: i64, now: Instant) -> bool {
        self.percent = Some(percent);
        if self.last_status.is_some_and(|last| now.duration_since(last) < STATUS_INTERVAL) {
            return false;
        }
        self.last_status = Some(now);
        true
    }
}

struct Bar {
    status_bar: StatusBar,
    gauge: Gauge,
    tasks: Tasks,
}

thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
}

/// Cria a barra, escondida, no segundo campo da barra de status.
pub fn install(status_bar: StatusBar) {
    status_bar.set_fields_count(2);
    status_bar.set_status_widths(&[-1, 0]);
    let gauge = Gauge::builder(&status_bar).with_range(100).build();
    gauge.set_accessibility_label(&tr("Progresso da tarefa"));
    gauge.hide();
    status_bar.on_size(move |event| {
        place();
        event.skip(true);
    });
    BAR.with(|bar| *bar.borrow_mut() = Some(Bar { status_bar, gauge, tasks: Tasks::default() }));
}

/// Põe a barra sobre o segundo campo.
fn place() {
    // A janela pode redimensionar no meio de uma atualização: nesse caso a próxima refaz.
    let _ = BAR.try_with(|bar| {
        let Ok(bar) = bar.try_borrow() else { return };
        if let Some(Bar { status_bar, gauge, .. }) = bar.as_ref() {
            let rect = status_bar.get_field_rect(FIELD);
            gauge.set_size_with_pos(rect.x + 2, rect.y + 2, (rect.width - 4).max(0), (rect.height - 4).max(0));
        }
    });
}

/// Atualiza a tarefa `source`; `None` deixa em modo indeterminado.
pub fn set(source: &'static str, percent: Option<f64>) {
    update(|tasks| tasks.set(source, percent));
}

/// A tarefa acabou.
pub fn clear(source: &'static str) {
    update(|tasks| tasks.clear(source));
}

fn update(change: impl FnOnce(&mut Tasks)) {
    let shown = BAR.with(|bar| {
        let mut bar = bar.borrow_mut();
        let bar = bar.as_mut()?;
        change(&mut bar.tasks);
        Some((bar.status_bar, bar.gauge, bar.tasks.shown()))
    });
    let Some((status_bar, gauge, shown)) = shown else { return };
    match shown {
        Shown::Hidden => {
            gauge.hide();
            status_bar.set_status_widths(&[-1, 0]);
        }
        Shown::Indeterminate | Shown::Percent(_) => {
            status_bar.set_status_widths(&[-1, WIDTH]);
            place();
            gauge.show(true);
            match shown {
                Shown::Percent(value) => {
                    platform::indeterminate(&gauge, false);
                    gauge.set_value(value);
                }
                _ => platform::indeterminate(&gauge, true),
            }
        }
    }
}

/// O modo indeterminado do Windows: a barra anda sozinha, sem porcentagem.
#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SendMessageW, SetWindowLongPtrW, SetWindowPos,
    };
    use wxdragon::prelude::*;

    /// `PBS_MARQUEE` e `PBM_SETMARQUEE` do `commctrl.h`.
    const PBS_MARQUEE: isize = 0x08;
    const PBM_SETMARQUEE: u32 = 0x0400 + 10;
    /// Milissegundos entre um passo e outro da barra.
    const STEP_MS: isize = 30;

    pub fn indeterminate(gauge: &Gauge, on: bool) {
        let window = gauge.get_handle() as HWND;
        if window.is_null() {
            return;
        }
        // SAFETY: a janela é da barra de progresso, criada e usada só nesta thread;
        // as chamadas só leem e mudam o estilo dela e mandam uma mensagem.
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_STYLE);
            if on == (style & PBS_MARQUEE != 0) {
                return;
            }
            if on {
                SetWindowLongPtrW(window, GWL_STYLE, style | PBS_MARQUEE);
                SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, FRAME_FLAGS);
                SendMessageW(window, PBM_SETMARQUEE, 1, STEP_MS);
            } else {
                SendMessageW(window, PBM_SETMARQUEE, 0, 0);
                SetWindowLongPtrW(window, GWL_STYLE, style & !PBS_MARQUEE);
                SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, FRAME_FLAGS);
            }
        }
    }

    const FRAME_FLAGS: u32 = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
}

#[cfg(not(windows))]
mod platform {
    use wxdragon::prelude::*;

    pub fn indeterminate(gauge: &Gauge, _on: bool) {
        gauge.set_value(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_appears_with_a_value_and_hides_when_the_task_ends() {
        let mut tasks = Tasks::default();
        assert_eq!(tasks.shown(), Shown::Hidden);
        tasks.set(DOWNLOAD, Some(42.7));
        assert_eq!(tasks.shown(), Shown::Percent(42));
        tasks.clear(DOWNLOAD);
        assert_eq!(tasks.shown(), Shown::Hidden);
    }

    #[test]
    fn an_unknown_percentage_is_not_guessed() {
        let mut tasks = Tasks::default();
        tasks.set(DOWNLOAD, None);
        assert_eq!(tasks.shown(), Shown::Indeterminate);
    }

    #[test]
    fn values_stay_between_zero_and_one_hundred() {
        let mut tasks = Tasks::default();
        tasks.set(DOWNLOAD, Some(250.0));
        assert_eq!(tasks.shown(), Shown::Percent(100));
        tasks.set(DOWNLOAD, Some(-5.0));
        assert_eq!(tasks.shown(), Shown::Percent(0));
    }

    #[test]
    fn a_queue_gives_each_item_an_equal_slice_of_the_bar() {
        let mut queue = Queue::new(4);
        assert_eq!(queue.start_item(1), None);
        assert_eq!(queue.start_item(3), Some(50.0));
        assert_eq!(queue.overall(50), 62.5);
        assert_eq!(Queue::new(1).overall(40), 40.0);
        let last = Queue { index: 2, total: 2, ..Queue::default() };
        assert_eq!(last.overall(100), 100.0);
    }

    #[test]
    fn the_status_text_is_not_rewritten_too_often() {
        let mut queue = Queue::new(1);
        let start = Instant::now();
        assert!(queue.advance(1, start));
        assert!(!queue.advance(2, start + Duration::from_millis(100)));
        assert_eq!(queue.percent, Some(2));
        assert!(queue.advance(3, start + STATUS_INTERVAL));
    }

    #[test]
    fn two_tasks_share_the_bar_until_both_finish() {
        let mut tasks = Tasks::default();
        tasks.set(DOWNLOAD, Some(30.0));
        tasks.set(CONVERT, Some(80.0));
        assert_eq!(tasks.shown(), Shown::Percent(80));
        tasks.clear(CONVERT);
        assert_eq!(tasks.shown(), Shown::Percent(30));
        tasks.set(DOWNLOAD, Some(35.0));
        assert_eq!(tasks.shown(), Shown::Percent(35));
        tasks.clear(DOWNLOAD);
        assert_eq!(tasks.shown(), Shown::Hidden);
    }
}
