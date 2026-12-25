//! A janela do temporizador (`sleep_timer/dialog.py` do Python): uma lista de
//! opções com um campo de minutos para o tempo personalizado.

use std::cell::Cell;
use std::time::{Duration, Instant};

use keytune_core::constants::SLEEP_TIMER_PRESET_MINUTES;
use keytune_core::i18n::tr;
use keytune_core::tr;
use wxdragon::prelude::*;

use crate::app::{App, SleepTimer};
use crate::dialogs;

const MIN_MINUTES: i64 = 1;
const MAX_MINUTES: i64 = 720;
const DEFAULT_MINUTES: i64 = 30;

thread_local! {
    /// A duração da contagem em andamento, para a janela voltar nela.
    static TOTAL_MINUTES: Cell<Option<i64>> = const { Cell::new(None) };
}

/// O que a pessoa escolheu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Countdown(i64),
    EndOfTrack,
    Off,
}

/// O que está valendo quando a janela abre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Current {
    Nothing,
    EndOfTrack,
    Countdown(i64),
}

/// As opções, na ordem da janela: as durações, o fim da faixa, o tempo personalizado e nenhum.
fn labels() -> Vec<String> {
    let mut labels: Vec<String> =
        SLEEP_TIMER_PRESET_MINUTES.iter().map(|minutes| tr!("{minutes} minutos", minutes = minutes)).collect();
    labels.extend(["Ao fim da faixa atual", "Tempo personalizado (minutos)", "Não usar temporizador"].map(tr));
    labels
}

fn end_of_track_index() -> usize {
    SLEEP_TIMER_PRESET_MINUTES.len()
}

fn custom_index() -> usize {
    SLEEP_TIMER_PRESET_MINUTES.len() + 1
}

/// A opção em que a janela abre: a que vale agora ou, sem nada, a de 30 minutos.
fn initial_index(current: Current) -> usize {
    match current {
        Current::EndOfTrack => end_of_track_index(),
        // Uma duração fora das prontas volta como tempo personalizado.
        Current::Countdown(minutes) => {
            SLEEP_TIMER_PRESET_MINUTES.iter().position(|preset| *preset == minutes).unwrap_or(custom_index())
        }
        Current::Nothing => {
            SLEEP_TIMER_PRESET_MINUTES.iter().position(|preset| *preset == DEFAULT_MINUTES).unwrap_or(0)
        }
    }
}

/// A escolha de uma opção; `custom` são os minutos do campo.
fn choice_at(index: usize, custom: i64) -> Choice {
    match index {
        index if index < SLEEP_TIMER_PRESET_MINUTES.len() => Choice::Countdown(SLEEP_TIMER_PRESET_MINUTES[index]),
        index if index == end_of_track_index() => Choice::EndOfTrack,
        index if index == custom_index() => Choice::Countdown(custom.clamp(MIN_MINUTES, MAX_MINUTES)),
        _ => Choice::Off,
    }
}

/// Mostra a janela. `status` é a frase do temporizador em andamento, se houver.
pub fn ask(parent: &dyn WxWidget, current: Current, status: &str) -> Option<Choice> {
    let dialog = dialogs::new_dialog(parent, &tr("Temporizador"), 460, 520);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let description = if status.is_empty() {
        tr("Escolha quando o KeyTune deve pausar a reprodução automaticamente.")
    } else {
        status.to_owned()
    };
    let description = StaticText::builder(&dialog).with_label(&description).build();
    description.wrap(420);
    sizer.add(&description, 0, SizerFlag::All | SizerFlag::Expand, 12);

    let labels = labels();
    let radios = RadioBox::builder(&dialog, &[])
        .with_label(&tr("Encerrar a reprodução"))
        .with_choices(labels)
        .with_major_dimension(1)
        .build();
    radios.set_accessibility_label(&tr("Encerrar a reprodução"));
    radios.set_selection(initial_index(current) as i32);
    sizer.add(&radios, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand, 12);

    let caption = StaticText::builder(&dialog).with_label(&tr("&Minutos personalizados")).build();
    let minutes = match current {
        Current::Countdown(minutes) => minutes.clamp(MIN_MINUTES, MAX_MINUTES),
        _ => DEFAULT_MINUTES,
    };
    let spin = SpinCtrl::builder(&dialog)
        .with_min_value(MIN_MINUTES as i32)
        .with_max_value(MAX_MINUTES as i32)
        .with_initial_value(minutes as i32)
        .build();
    spin.set_accessibility_label(&tr("Minutos personalizados"));
    // O campo só vale com a opção personalizada escolhida.
    spin.enable(initial_index(current) == custom_index());
    radios.on_selected(move |_| {
        spin.enable(usize::try_from(radios.get_selection()).is_ok_and(|index| index == custom_index()))
    });
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 12);
    sizer.add(&spin, 0, SizerFlag::All, 12);

    dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Aplicar")), (ID_CANCEL, &tr("&Cancelar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    radios.set_focus();
    dialog.centre();
    let accepted = dialog.show_modal() == ID_OK;
    let choice = usize::try_from(radios.get_selection()).ok().map(|index| choice_at(index, i64::from(spin.value())));
    dialog.destroy();
    choice.filter(|_| accepted)
}

impl App {
    /// Abre a janela e liga, troca ou desliga o temporizador conforme a escolha.
    pub fn open_sleep_timer_dialog(&self) {
        let timer = self.state.borrow().sleep_timer;
        let current = match timer {
            Some(SleepTimer::EndOfTrack) => Current::EndOfTrack,
            Some(SleepTimer::Until(_)) => TOTAL_MINUTES.get().map_or(Current::Nothing, Current::Countdown),
            None => Current::Nothing,
        };
        let status = timer.map(crate::commands::sleep_timer_text).unwrap_or_default();
        let Some(choice) = ask(&self.ui.frame, current, &status) else { return };
        match choice {
            Choice::Countdown(minutes) => self.start_sleep_countdown(minutes),
            Choice::EndOfTrack => self.set_sleep_timer(SleepTimer::EndOfTrack),
            Choice::Off => self.cancel_sleep_timer(),
        }
    }

    /// Liga a contagem regressiva de `minutes` (entre 1 e 720).
    pub fn start_sleep_countdown(&self, minutes: i64) {
        let minutes = minutes.clamp(MIN_MINUTES, MAX_MINUTES);
        TOTAL_MINUTES.set(Some(minutes));
        self.set_sleep_timer(SleepTimer::Until(Instant::now() + Duration::from_secs(minutes as u64 * 60)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_on_what_is_in_force() {
        let default = initial_index(Current::Nothing);
        assert_eq!(SLEEP_TIMER_PRESET_MINUTES[default], 30);
        assert_eq!(initial_index(Current::EndOfTrack), 8);
        assert_eq!(initial_index(Current::Countdown(45)), 4);
        // Fora das durações prontas, volta como tempo personalizado.
        assert_eq!(initial_index(Current::Countdown(50)), 9);
    }

    #[test]
    fn each_option_gives_its_choice() {
        assert_eq!(choice_at(0, 50), Choice::Countdown(5));
        assert_eq!(choice_at(7, 50), Choice::Countdown(120));
        assert_eq!(choice_at(8, 50), Choice::EndOfTrack);
        assert_eq!(choice_at(9, 50), Choice::Countdown(50));
        assert_eq!(choice_at(9, 5000), Choice::Countdown(720));
        assert_eq!(choice_at(10, 50), Choice::Off);
    }

    #[test]
    fn there_is_one_label_per_option() {
        let labels = labels();
        assert_eq!(labels.len(), 11);
        assert_eq!(labels[0], "5 minutos");
        assert_eq!(labels[8], "Ao fim da faixa atual");
    }
}
