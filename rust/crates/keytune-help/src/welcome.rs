//! A tela de boas-vindas: o passo a passo das páginas e quando ela aparece sozinha.
//!
//! Igual a `welcome/dialog.py` e a `_show_welcome_screen_if_first_run` de
//! `frames/ui.py`. Os textos das páginas ficam em `keytune/src/help/welcome.rs`.

use std::time::Duration;

use keytune_core::tr;

/// O mais que se espera o som de boas-vindas acabar antes de abrir a tela.
pub const MAX_SOUND_WAIT: Duration = Duration::from_secs(4);

/// A tela aparece sozinha só até a primeira vez ser concluída.
pub fn shows_on_start(completed: bool) -> bool {
    !completed
}

/// Quanto esperar antes de abrir a tela, para o leitor de tela não falar por cima do som.
pub fn wait_after_sound(sound: Duration) -> Duration {
    sound.min(MAX_SOUND_WAIT)
}

/// O que o botão da direita fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Foi para outra página.
    Moved,
    /// Era a última: a tela se fecha.
    Finished,
}

/// Em que página o tutorial está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wizard {
    page: usize,
    total: usize,
}

impl Wizard {
    pub fn new(total: usize) -> Self {
        Self { page: 0, total: total.max(1) }
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn can_go_back(&self) -> bool {
        self.page > 0
    }

    pub fn is_last(&self) -> bool {
        self.page + 1 == self.total
    }

    pub fn back(&mut self) -> Step {
        self.page = self.page.saturating_sub(1);
        Step::Moved
    }

    /// Avança; na última página, conclui.
    pub fn next(&mut self) -> Step {
        if self.is_last() {
            return Step::Finished;
        }
        self.page += 1;
        Step::Moved
    }

    /// "Página 2 de 4: Interface".
    pub fn indicator(&self, title: &str) -> String {
        tr!("Página {current} de {total}: {title}", current = self.page + 1, total = self.total, title = title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_through_the_pages_and_finishes_on_the_last() {
        let mut wizard = Wizard::new(4);
        assert!(!wizard.can_go_back() && !wizard.is_last());
        assert_eq!(wizard.next(), Step::Moved);
        assert_eq!(wizard.next(), Step::Moved);
        assert_eq!(wizard.next(), Step::Moved);
        assert!(wizard.is_last() && wizard.can_go_back());
        assert_eq!(wizard.page(), 3);
        assert_eq!(wizard.next(), Step::Finished);
        assert_eq!(wizard.page(), 3);
        wizard.back();
        assert_eq!(wizard.page(), 2);
    }

    #[test]
    fn going_back_from_the_first_page_stays_there() {
        let mut wizard = Wizard::new(4);
        wizard.back();
        assert_eq!(wizard.page(), 0);
    }

    #[test]
    fn the_indicator_counts_from_one() {
        let mut wizard = Wizard::new(4);
        wizard.next();
        assert_eq!(wizard.indicator("Interface"), "Página 2 de 4: Interface");
    }

    #[test]
    fn a_single_page_is_the_last_one() {
        assert!(Wizard::new(0).is_last());
    }

    #[test]
    fn appears_by_itself_only_until_it_was_completed() {
        assert!(shows_on_start(false));
        assert!(!shows_on_start(true));
    }

    #[test]
    fn a_long_sound_does_not_hold_the_screen_forever() {
        assert_eq!(wait_after_sound(Duration::ZERO), Duration::ZERO);
        assert_eq!(wait_after_sound(Duration::from_millis(1500)), Duration::from_millis(1500));
        assert_eq!(wait_after_sound(Duration::from_secs(30)), MAX_SOUND_WAIT);
    }
}
