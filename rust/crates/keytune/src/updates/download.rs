//! A janela "Baixando atualização" (`UpdateDownloadDialog` do `dialog.py`).
//!
//! O download roda em outra thread e a janela só mostra o andamento. Cancelar é
//! sempre gentil: o botão e o Esc pedem para parar, e a janela fecha quando a outra
//! thread responde.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_update::release::{Context, UpdateInfo};
use keytune_update::service::{self, Github, Progress};
use keytune_update::{Cancel, UpdateError};
use wxdragon::prelude::*;

use super::{MARGIN, texts};
use crate::app::{App, post};
use crate::dialogs::new_dialog;

/// Como o download terminou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done(PathBuf),
    Cancelled,
    /// A mensagem, já pronta para a pessoa ler.
    Failed(String),
}

/// Os controles que o andamento atualiza.
#[derive(Clone, Copy)]
struct Widgets {
    dialog: Dialog,
    status: StaticText,
    gauge: Gauge,
    detail: StaticText,
    cancel: Button,
}

struct Session {
    widgets: Widgets,
    cancel: Cancel,
    requested: bool,
    finished: bool,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

fn with_widgets(action: impl FnOnce(&Widgets)) {
    let widgets = SESSION.with(|session| session.borrow().as_ref().map(|session| session.widgets));
    if let Some(widgets) = widgets {
        action(&widgets);
    }
}

/// Mostra o andamento e só volta quando o download termina, falha ou é cancelado.
pub fn run(app: &Rc<App>, info: UpdateInfo, context: Context) -> Outcome {
    let dialog = new_dialog(&app.ui.frame, &tr("Baixando atualização"), 500, 250);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let version = info.latest_version.clone();
    let status = StaticText::builder(&dialog)
        .with_label(&tr!("Preparando o download da versão {version}...", version = version))
        .build();
    status.wrap(420);
    status.set_accessibility_label(&tr("Status do download"));
    let gauge = Gauge::builder(&dialog).with_range(1000).with_style(GaugeStyle::Smooth).build();
    gauge.set_accessibility_label(&tr("Progresso do download"));
    let detail = StaticText::builder(&dialog).with_label(&tr("Aguardando resposta do servidor...")).build();
    detail.wrap(420);
    detail.set_accessibility_label(&tr("Detalhes do download"));
    let cancel = Button::builder(&dialog).with_label(&tr("&Cancelar")).build();
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&cancel, 0, SizerFlag::Left, 8);
    sizer.add(&status, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    sizer.add(&gauge, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, MARGIN);
    sizer.add(&detail, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, MARGIN);
    sizer.add_sizer(&buttons, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    dialog.set_sizer(sizer, true);
    // O Esc também cancela com calma, esperando a thread do download.
    dialog.set_escape_id(wxdragon::id::ID_NONE);

    let cancelling = Cancel::new();
    let widgets = Widgets { dialog, status, gauge, detail, cancel };
    SESSION.with(|session| {
        *session.borrow_mut() =
            Some(Session { widgets, cancel: cancelling.clone(), requested: false, finished: false });
    });
    cancel.on_click(|_| request_cancel());
    dialog.on_char_hook(|event| {
        let escape = crate::keys::Key::from_event(&event).is_some_and(|key| key.is_plain() && key.code == WXK_ESCAPE);
        if escape { request_cancel() } else { event.skip(true) }
    });
    dialog.on_close(|event| {
        if !is_finished() {
            if let WindowEventData::General(event) = &event {
                event.veto();
            }
            request_cancel();
        } else {
            event.skip(true);
        }
    });

    let outcome = Rc::new(RefCell::new(None));
    let result = outcome.clone();
    app.in_background(
        "update-download",
        move || download(&info, &context, &cancelling),
        move |_, outcome| {
            finish(&outcome);
            *result.borrow_mut() = Some(outcome);
        },
    );
    dialog.centre();
    dialog.show_modal();
    dialog.destroy();
    SESSION.with(|session| session.borrow_mut().take());
    let outcome = outcome.borrow_mut().take();
    // Sem resposta, a janela foi fechada por fora: nada foi baixado.
    outcome.unwrap_or(Outcome::Cancelled)
}

/// O trabalho da outra thread. Nada aqui toca em controle: o andamento volta pela tela.
fn download(info: &UpdateInfo, context: &Context, cancel: &Cancel) -> Outcome {
    let work = std::panic::AssertUnwindSafe(|| {
        let mut report = |progress: Progress| post(move |_| show_progress(&progress));
        service::download_release_archive(info, context, &Github, cancel, &mut report)
    });
    match std::panic::catch_unwind(work) {
        Ok(Ok(path)) => Outcome::Done(path),
        Ok(Err(UpdateError::Cancelled)) => Outcome::Cancelled,
        Ok(Err(UpdateError::Failed(message))) => Outcome::Failed(message),
        Err(_) => Outcome::Failed(tr("Não foi possível baixar a atualização.")),
    }
}

fn is_finished() -> bool {
    SESSION.with(|session| session.borrow().as_ref().is_none_or(|session| session.finished))
}

fn show_progress(progress: &Progress) {
    if is_finished() {
        return;
    }
    with_widgets(|widgets| {
        if !progress.message.is_empty() {
            widgets.status.set_label(&progress.message);
        }
        let detail = texts::download_detail(progress);
        widgets.detail.set_label(&detail);
        widgets.gauge.set_accessibility_value(&detail);
        // Sem o tamanho total a barra fica parada; o texto diz quanto já veio.
        if let Some(value) = texts::gauge_value(progress.downloaded, progress.total) {
            widgets.gauge.set_value(value);
        }
    });
}

/// O pedido de cancelamento: vale uma vez só e avisa que está parando.
fn request_cancel() {
    let cancel = SESSION.with(|session| {
        let mut session = session.borrow_mut();
        let session = session.as_mut().filter(|session| !session.finished && !session.requested)?;
        session.requested = true;
        Some(session.cancel.clone())
    });
    let Some(cancel) = cancel else { return };
    cancel.cancel();
    with_widgets(|widgets| {
        widgets.cancel.enable(false);
        widgets.status.set_label(&tr("Cancelando..."));
        widgets.detail.set_label(&tr("Aguarde um momento."));
    });
}

/// A outra thread terminou: mostra o fim e fecha a janela.
fn finish(outcome: &Outcome) {
    SESSION.with(|session| {
        if let Some(session) = session.borrow_mut().as_mut() {
            session.finished = true;
        }
    });
    with_widgets(|widgets| {
        if matches!(outcome, Outcome::Done(_)) {
            widgets.gauge.set_value(1000);
            widgets.status.set_label(&tr("Download concluído."));
        }
        widgets.dialog.end_modal(if matches!(outcome, Outcome::Done(_)) { ID_OK } else { ID_CANCEL });
    });
}
