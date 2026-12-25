//! A janela pequena que aparece enquanto os arquivos são trocados.
//!
//! O trabalho roda em outra thread; ela só manda o andamento para cá, pela fila da
//! tela. A janela fica no ar até a troca terminar: fechar antes não é possível.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use keytune_core::i18n::tr;
use keytune_update::portable::{ApplyOptions, RealSteps, apply_portable_update};
use wxdragon::prelude::*;

use crate::args::Args;
use crate::speech::Speaker;

const MARGIN: i32 = 10;
const PULSE_MS: i32 = 120;
/// Quanto a janela espera, depois de pronta, antes de fechar sozinha.
const CLOSE_AFTER_MS: u64 = 900;

static FAILED: AtomicBool = AtomicBool::new(false);

struct Window {
    frame: Frame,
    status: StaticText,
    details: TextCtrl,
    gauge: Gauge,
    close: Button,
    /// Só existe para a janela não perdê-lo: ele bate enquanto a troca não termina.
    _pulse: Timer<Frame>,
    finished: bool,
    allow_close: bool,
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}

fn with_window<R>(action: impl FnOnce(&mut Window) -> R) -> Option<R> {
    WINDOW.with(|window| window.borrow_mut().as_mut().map(action))
}

/// Roda algo na thread da tela, a partir da do trabalho.
fn on_screen(action: impl FnOnce() + Send + 'static) {
    call_after(Box::new(action));
    wake_up_idle();
}

/// Mostra a janela, troca os arquivos e só volta quando ela fecha.
/// `Err` se a interface não pôde abrir; `Ok(true)` se a atualização falhou.
pub fn run(args: Args, speaker: Speaker) -> Result<bool, String> {
    wxdragon::main(move |_| {
        build();
        let speaker = speaker.clone();
        let _ = std::thread::Builder::new().name("keytune-atualizacao".into()).spawn(move || work(args, speaker));
    })
    .map_err(|error| error.to_string())?;
    Ok(FAILED.load(Ordering::SeqCst))
}

fn build() {
    let style = FrameStyle::Caption | FrameStyle::SystemMenu | FrameStyle::CloseBox | FrameStyle::ResizeBorder;
    let frame = Frame::builder()
        .with_title(&tr("Atualizando KeyTune"))
        .with_size(Size::new(540, 300))
        .with_style(style)
        .build();
    frame.set_min_size(Size::new(540, 300));
    let panel = Panel::builder(&frame).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();

    let status = StaticText::builder(&panel).with_label(&tr("Preparando a atualização portátil.")).build();
    sizer.add(&status, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);

    // O rótulo vem antes do campo: é dele que o leitor de tela tira o nome do campo.
    let caption = StaticText::builder(&panel).with_label(&format!("{}:", tr("Detalhes da atualização"))).build();
    let style = TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap;
    let details = TextCtrl::builder(&panel)
        .with_value(&tr("Aguarde enquanto a atualização é aplicada."))
        .with_style(style)
        .build();
    details.set_accessibility_label(&tr("Detalhes da atualização"));
    details.set_insertion_point(0);
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);
    sizer.add(&details, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);

    let gauge = Gauge::builder(&panel).with_range(100).with_style(GaugeStyle::Smooth).build();
    gauge.set_accessibility_label(&tr("Progresso da atualização"));
    sizer.add(&gauge, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, MARGIN);

    let close = Button::builder(&panel).with_label(&tr("&Fechar")).build();
    close.enable(false);
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&close, 0, SizerFlag::Left, 8);
    sizer.add_sizer(&buttons, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    panel.set_sizer(sizer, true);

    let pulse = Timer::new(&frame);
    pulse.on_tick(|_| {
        with_window(|window| {
            if !window.finished {
                window.gauge.set_value((window.gauge.get_value() + 4) % 101);
            }
        });
    });
    close.on_click(|_| close_window());
    frame.on_char_hook(|event| {
        let escape = matches!(&event, WindowEventData::Keyboard(key) if key.get_key_code() == Some(WXK_ESCAPE));
        if escape { close_window() } else { event.skip(true) }
    });
    frame.on_close(|event| {
        let allowed = with_window(|window| window.allow_close).unwrap_or(true);
        if !allowed && let WindowEventData::General(event) = &event {
            event.veto();
        } else {
            event.skip(true);
        }
    });
    frame.centre();
    frame.show(true);
    details.set_focus();
    pulse.start(PULSE_MS, false);
    set_top_window(&frame);
    WINDOW.with(|slot| {
        *slot.borrow_mut() =
            Some(Window { frame, status, details, gauge, close, _pulse: pulse, finished: false, allow_close: false });
    });
}

fn close_window() {
    let frame = with_window(|window| window.allow_close.then_some(window.frame)).flatten();
    if let Some(frame) = frame {
        frame.close(false);
    }
}

fn update_status(title: &str, detail: &str) {
    with_window(|window| {
        window.status.set_label(title);
        if !detail.is_empty() && window.details.get_value() != detail {
            window.details.change_value(detail);
            window.details.set_insertion_point(0);
        }
        window.frame.layout();
    });
}

fn finish_successfully(speaker: &Speaker) {
    let (title, detail) = (tr("Atualização concluída."), tr("O KeyTune será aberto em instantes."));
    let first = with_window(|window| !std::mem::replace(&mut window.finished, true)).unwrap_or(false);
    if !first {
        return;
    }
    with_window(|window| {
        window.gauge.set_value(100);
        window.close.enable(true);
    });
    update_status(&title, &detail);
    speaker.speak(format!("{title} {detail}"));
    // Fecha sozinha daqui a pouco; a pessoa pode fechar antes, com o botão.
    let _ = std::thread::Builder::new().name("keytune-fecha".into()).spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(CLOSE_AFTER_MS));
        on_screen(|| {
            with_window(|window| window.allow_close = true);
            close_window();
        });
    });
}

fn finish_with_error(message: &str, speaker: &Speaker) {
    let first = with_window(|window| !std::mem::replace(&mut window.finished, true)).unwrap_or(false);
    if !first {
        return;
    }
    FAILED.store(true, Ordering::SeqCst);
    let title = tr("Não foi possível concluir a atualização.");
    with_window(|window| {
        window.allow_close = true;
        window.close.enable(true);
    });
    update_status(&title, message);
    speaker.speak(format!("{title} {message}"));
}

/// O trabalho de verdade, fora da thread da tela.
fn work(args: Args, speaker: Speaker) {
    let mut options = ApplyOptions::new(&args.restart_executable);
    options.parent_pid = Some(args.parent_pid);
    let mut status = |title: &str, detail: &str| {
        let (title, detail) = (title.to_owned(), detail.to_owned());
        on_screen(move || update_status(&title, &detail));
    };
    let result = apply_portable_update(&args.app_dir, &args.package, &options, &RealSteps, &mut status);
    match result {
        Ok(()) => on_screen(move || finish_successfully(&speaker)),
        Err(error) => {
            let message = error.to_string();
            on_screen(move || finish_with_error(&message, &speaker));
        }
    }
}
