//! «Selecionar dispositivo de áudio» (Alt+D): trocar a saída sem abrir as preferências.

use std::rc::Rc;

use keytune_audio::OutputDevice;
use keytune_core::i18n::tr;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;

/// Só os dispositivos de verdade têm uma barra no id; «auto» e vazio não são escolhas.
fn is_selectable(id: &str) -> bool {
    id.contains('/') || id.contains('\\')
}

/// O padrão do sistema e os dispositivos que dá para escolher, sem repetir: id e nome.
fn options(devices: &[OutputDevice]) -> Vec<(String, String)> {
    let mut found = vec![(String::new(), tr("Padrão do sistema"))];
    for device in devices {
        if is_selectable(&device.id) && !found.iter().any(|(id, _)| *id == device.id) {
            found.push((device.id.clone(), device.name.clone()));
        }
    }
    found
}

/// Se a saída escolhida é a mesma que a monitoração usa: as duas precisam ser diferentes.
/// O padrão do sistema (`wanted` vazio) é o dispositivo que `default` diz ser o padrão.
fn clashes_with_monitor(
    wanted: &str,
    monitoring: bool,
    monitor: &str,
    default: impl FnOnce() -> Option<String>,
) -> bool {
    if !monitoring {
        return false;
    }
    let endpoint = if wanted.is_empty() { default() } else { crate::monitor::endpoint(wanted) };
    endpoint.is_some() && endpoint == crate::monitor::endpoint(monitor)
}

impl App {
    /// Pergunta qual dispositivo usar e troca. Nada muda se a pessoa desistir.
    pub fn choose_audio_output(self: &Rc<Self>) {
        let (devices, current, monitoring, monitor) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            let monitoring = crate::monitor::is_on(&state);
            (
                state.player().devices,
                settings.text("audio_output_device_id").to_owned(),
                monitoring,
                settings.text("monitor_output_device_id").to_owned(),
            )
        };
        let options = options(&devices);
        let selected = options.iter().position(|(id, _)| *id == current).unwrap_or(0);
        let Some(index) = self.ask_audio_output(&options, selected) else { return };
        let id = &options[index].0;
        if clashes_with_monitor(id, monitoring, &monitor, crate::monitor::default_endpoint) {
            let message = tr("A monitoração e a transmissão precisam usar dispositivos diferentes.");
            self.status(&message);
            return self.announce(message, Notice::Playback);
        }
        self.set_setting("audio_output_device_id", id.clone());
        self.use_audio_output(id);
        if monitoring {
            self.refresh_monitor();
        }
    }

    /// A janela com a lista de dispositivos. `None` se a pessoa desistir.
    fn ask_audio_output(&self, options: &[(String, String)], selected: usize) -> Option<usize> {
        let dialog = dialogs::new_dialog(&self.ui.frame, &tr("Selecionar dispositivo de áudio"), 460, 190);
        dialog.set_accessibility_description(&tr("Escolha a saída de áudio usada na reprodução."));
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let caption = StaticText::builder(&dialog).with_label(&tr("&Dispositivo de áudio:")).build();
        let labels: Vec<String> = options.iter().map(|(_, label)| label.clone()).collect();
        let choice = Choice::builder(&dialog).with_choices(labels).build();
        choice.set_selection(selected as u32);
        choice.set_accessibility_label(&tr("Selecione o dispositivo de áudio"));
        choice.set_accessibility_description(&tr("Use as setas para escolher a saída de áudio."));
        let apply = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&Aplicar")).build();
        apply.set_accessibility_label(&tr("Aplicar dispositivo de áudio"));
        apply.set_accessibility_description(&tr("Aplica o dispositivo de áudio selecionado."));
        apply.set_default();
        let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Cancelar")).build();
        cancel.set_accessibility_label(&tr("Cancelar seleção de dispositivo de áudio"));
        cancel.set_accessibility_description(&tr("Fecha a janela sem alterar o dispositivo de áudio."));
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        row.add_stretch_spacer(1);
        row.add(&apply, 0, SizerFlag::Left, 8);
        row.add(&cancel, 0, SizerFlag::Left, 8);
        let flags = SizerFlag::All | SizerFlag::Expand;
        sizer.add(&caption, 0, flags, 12);
        sizer.add(&choice, 0, flags, 12);
        sizer.add_sizer(&row, 0, flags, 12);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);
        apply.on_click(move |_| dialog.end_modal(ID_OK));
        cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));
        choice.set_focus();
        dialog.centre();
        let applied = dialog.show_modal() == ID_OK;
        let index = choice.get_selection().and_then(|index| usize::try_from(index).ok());
        dialog.destroy();
        index.filter(|_| applied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> OutputDevice {
        OutputDevice { id: id.to_owned(), name: name.to_owned() }
    }

    #[test]
    fn only_real_devices_are_offered_once() {
        let devices = [
            device("auto", "Automático"),
            device("wasapi/{0.0.0.00000000}.abc", "Fones"),
            device("wasapi/{0.0.0.00000000}.abc", "Fones de novo"),
            device("wasapi/{0.0.0.00000000}.def", "Caixas"),
        ];
        let found = options(&devices);
        let names: Vec<&str> = found.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, ["Padrão do sistema", "Fones", "Caixas"]);
        assert_eq!(found[0].0, "");
    }

    #[test]
    fn the_monitor_cannot_share_the_main_output() {
        let monitor = "wasapi/{0.0.0.00000000}.ABC";
        let unknown = || None;
        assert!(clashes_with_monitor("wasapi/abc", true, monitor, unknown));
        assert!(!clashes_with_monitor("wasapi/abc", false, monitor, unknown));
        assert!(!clashes_with_monitor("wasapi/def", true, monitor, unknown));
        assert!(!clashes_with_monitor("", true, monitor, unknown), "sem saber o padrão, nada a conferir");
        // O padrão do sistema vale como a saída escolhida quando nenhuma foi escolhida.
        assert!(clashes_with_monitor("", true, monitor, || Some("abc".to_owned())));
        assert!(!clashes_with_monitor("", false, monitor, || Some("abc".to_owned())));
        assert!(!clashes_with_monitor("", true, monitor, || Some("def".to_owned())));
    }
}
