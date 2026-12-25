//! Os segredos do KeyTune (`easter_eggs.py` do Python): o código das setas, o volume
//! no máximo e as mensagens de datas especiais. Aqui só a detecção; quem fala e toca
//! é o `App`, em `impl App` no fim do arquivo.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use keytune_core::i18n::tr;
use wxdragon::keycode::{WXK_DOWN, WXK_LEFT, WXK_RIGHT, WXK_UP};
use wxdragon::prelude::DateTime;

use crate::app::{App, Notice};
use crate::keys::Key;
use crate::sounds::Sound;

/// Entre uma tecla e outra do código; passou disso, as teclas voltam a ser atalhos.
const CODE_KEY_TIMEOUT_SECONDS: f64 = 2.0;
/// Até aqui (↑ ↑ ↓ ↓ ← →) o código se parece com o uso normal, e o volume e a
/// posição voltam para onde estavam. Dali em diante as teclas são só do código.
const CODE_KEYS_PASSED_THROUGH: usize = 6;
/// A tentativa de subir o volume, já no máximo, que dispara a mensagem.
const MAX_VOLUME_ATTEMPT: u32 = 5;

/// O que uma tecla fez no código.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CodeKey {
    /// A tecla é do código e não deve chegar aos atalhos.
    pub consumed: bool,
    /// Era a última tecla: o código está completo.
    pub completed: bool,
}

/// ↑ ↑ ↓ ↓ ← → ← → B A.
pub struct KonamiDetector {
    sequence: [i32; 10],
    matched: usize,
    last_time: f64,
}

impl KonamiDetector {
    pub fn new(up: i32, down: i32, left: i32, right: i32) -> Self {
        let (b, a) = (i32::from(b'B'), i32::from(b'A'));
        Self { sequence: [up, up, down, down, left, right, left, right, b, a], matched: 0, last_time: 0.0 }
    }

    /// `key` é `None` para uma tecla com Ctrl, Alt ou Shift: o código recomeça.
    pub fn feed(&mut self, key: Option<i32>, now: f64) -> CodeKey {
        if now - self.last_time > CODE_KEY_TIMEOUT_SECONDS {
            self.matched = 0;
        }
        self.last_time = now;
        if key != Some(self.sequence[self.matched]) {
            // Uma seta para cima a mais ainda deixa as duas últimas valendo
            // como começo (↑ ↑ ↑ ↓ ↓ … completa a sequência).
            self.matched = match key {
                Some(code) if code == self.sequence[0] => {
                    if self.matched == 2 {
                        2
                    } else {
                        1
                    }
                }
                _ => 0,
            };
            return CodeKey::default();
        }
        self.matched += 1;
        let consumed = self.matched > CODE_KEYS_PASSED_THROUGH;
        if self.matched == self.sequence.len() {
            self.matched = 0;
            return CodeKey { consumed: true, completed: true };
        }
        CodeKey { consumed, completed: false }
    }
}

/// Conta as tentativas de aumentar o volume que já está no máximo.
#[derive(Default)]
pub struct MaxVolumeCounter {
    attempts: u32,
}

impl MaxVolumeCounter {
    /// `true` só na quinta tentativa seguida.
    pub fn feed(&mut self, volume: i64, delta: i64) -> bool {
        if volume == 100 && delta > 0 {
            self.attempts += 1;
            return self.attempts == MAX_VOLUME_ATTEMPT;
        }
        self.attempts = 0;
        false
    }
}

/// Uma das três frases do volume no máximo; `pick` escolhe qual.
pub fn max_volume_message(pick: usize) -> String {
    let messages =
        ["O vizinho agradece.", "Mais alto que isso, só o carro de som.", "Os alto-falantes pediram arrego."];
    tr(messages[pick % messages.len()])
}

/// A saudação do dia, se ele é especial.
pub fn special_date_message(month: u32, day: u32) -> Option<String> {
    let message = match (month, day) {
        (12, 25) => "Feliz Natal! O KeyTune deseja boas festas.",
        (1, 1) => "Feliz ano novo!",
        (4, 1) => "Hoje é 1º de abril. Cuidado com o que você ouve!",
        _ => return None,
    };
    Some(tr(message))
}

/// Um número qualquer para escolher entre as frases: não precisa ser sorteio de verdade.
fn scramble() -> usize {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.subsec_nanos());
    nanos as usize / 7
}

thread_local! {
    static KONAMI: RefCell<KonamiDetector> = RefCell::new(KonamiDetector::new(WXK_UP, WXK_DOWN, WXK_LEFT, WXK_RIGHT));
    static VOLUME: RefCell<MaxVolumeCounter> = RefCell::new(MaxVolumeCounter::default());
    static START: Instant = Instant::now();
}

impl App {
    /// `true` se a tecla é do código secreto e não deve chegar aos atalhos.
    pub fn on_secret_code_key(self: &Rc<Self>, key: Key) -> bool {
        // Com Ctrl, Alt ou Shift é outro atalho: o código recomeça.
        let code = key.is_plain().then_some(key.code).map(|code| {
            // As letras chegam em maiúsculas; por garantia, aceita as minúsculas.
            if (i32::from(b'a')..=i32::from(b'z')).contains(&code) { code - 32 } else { code }
        });
        let now = START.with(|start| start.elapsed().as_secs_f64());
        let result = KONAMI.with(|detector| detector.borrow_mut().feed(code, now));
        if result.completed {
            self.unlock_secret_presets();
        }
        result.consumed
    }

    /// Libera o preset 8 bits, liga o equalizador nele e conta a descoberta.
    fn unlock_secret_presets(self: &Rc<Self>) {
        let first_time = !self.state.borrow().settings.bool("secret_presets_unlocked");
        self.state.borrow_mut().settings.set("secret_presets_unlocked", true);
        // O `select_preset` já grava as preferências.
        self.select_preset("builtin:8bit");
        let text = if first_time {
            tr(
                "Você achou um segredo! Bem-vindo à KeyTune FM 87.9. O preset 8 bits foi liberado no equalizador e já está tocando.",
            )
        } else {
            tr("KeyTune FM 87.9: preset 8 bits ligado.")
        };
        self.announce(text, Notice::Answer);
        self.play_sound(Sound::Success);
    }

    /// Chamado a cada ajuste de volume (fora da monitoração). `true` na quinta
    /// tentativa seguida de passar de 100%.
    pub fn count_max_volume(&self, volume: i64, delta: i64) -> bool {
        VOLUME.with(|counter| counter.borrow_mut().feed(volume, delta))
    }

    pub fn announce_max_volume(&self) {
        self.announce(max_volume_message(scramble()), Notice::Answer);
    }

    /// A saudação de Natal, ano novo e 1º de abril, ao abrir.
    pub fn greet_on_special_date(&self) {
        let today = DateTime::now();
        let (month, day) = (u32::from(today.month()), u32::try_from(today.day()).unwrap_or(0));
        if let Some(greeting) = special_date_message(month, day) {
            self.announce(greeting, Notice::Answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: i32 = 1;
    const DOWN: i32 = 2;
    const LEFT: i32 = 3;
    const RIGHT: i32 = 4;
    const B: i32 = b'B' as i32;
    const A: i32 = b'A' as i32;
    const SEQUENCE: [i32; 10] = [UP, UP, DOWN, DOWN, LEFT, RIGHT, LEFT, RIGHT, B, A];

    struct Typist {
        detector: KonamiDetector,
        now: f64,
    }

    impl Typist {
        fn new() -> Self {
            Self { detector: KonamiDetector::new(UP, DOWN, LEFT, RIGHT), now: 100.0 }
        }

        fn feed(&mut self, keys: &[Option<i32>], gap: f64) -> Vec<CodeKey> {
            keys.iter()
                .map(|key| {
                    self.now += gap;
                    self.detector.feed(*key, self.now)
                })
                .collect()
        }

        fn type_keys(&mut self, keys: &[i32]) -> Vec<CodeKey> {
            let keys: Vec<Option<i32>> = keys.iter().copied().map(Some).collect();
            self.feed(&keys, 0.2)
        }
    }

    #[test]
    fn completes_only_on_final_key_and_can_repeat() {
        let mut typist = Typist::new();
        for _ in 0..2 {
            let completed: Vec<bool> = typist.type_keys(&SEQUENCE).iter().map(|result| result.completed).collect();
            assert_eq!(completed, [vec![false; 9], vec![true]].concat());
        }
    }

    #[test]
    fn only_the_end_of_the_code_is_kept_from_the_shortcuts() {
        let consumed: Vec<bool> = Typist::new().type_keys(&SEQUENCE).iter().map(|result| result.consumed).collect();
        assert_eq!(consumed, [vec![false; 6], vec![true; 4]].concat());
    }

    #[test]
    fn a_and_b_outside_the_code_reach_the_shortcuts() {
        let keys = [A, B, A, UP, UP, DOWN, DOWN, A, B];
        assert!(Typist::new().type_keys(&keys).iter().all(|result| !result.consumed));
    }

    #[test]
    fn after_the_code_the_a_is_a_shortcut_again() {
        let mut typist = Typist::new();
        typist.type_keys(&SEQUENCE);
        assert!(!typist.type_keys(&[A])[0].consumed);
    }

    #[test]
    fn a_late_key_is_a_shortcut() {
        let mut typist = Typist::new();
        typist.type_keys(&SEQUENCE[..9]);
        let late = typist.feed(&[Some(A)], 2.5)[0];
        assert!(!late.consumed && !late.completed);
    }

    #[test]
    fn a_modifier_restarts_the_code() {
        let mut typist = Typist::new();
        typist.type_keys(&SEQUENCE[..9]);
        typist.feed(&[None], 0.2);
        assert!(!typist.type_keys(&[A])[0].consumed);
    }

    #[test]
    fn an_extra_up_arrow_still_completes_the_sequence() {
        let keys = [&[UP][..], &SEQUENCE[..]].concat();
        assert!(Typist::new().type_keys(&keys).last().unwrap().completed);
    }

    #[test]
    fn only_the_fifth_attempt_at_maximum_triggers() {
        let mut counter = MaxVolumeCounter::default();
        assert!(!counter.feed(95, 5));
        let attempts: Vec<bool> = (0..6).map(|_| counter.feed(100, 5)).collect();
        assert_eq!(attempts, [false, false, false, false, true, false]);
    }

    #[test]
    fn lowering_volume_restarts_the_count() {
        let mut counter = MaxVolumeCounter::default();
        for _ in 0..4 {
            assert!(!counter.feed(100, 5));
        }
        assert!(!counter.feed(100, -5));
        for _ in 0..4 {
            assert!(!counter.feed(100, 5));
        }
        assert!(counter.feed(100, 5));
    }

    #[test]
    fn special_dates_and_an_ordinary_day() {
        let cases = [
            (12, 25, Some("Feliz Natal! O KeyTune deseja boas festas.")),
            (1, 1, Some("Feliz ano novo!")),
            (4, 1, Some("Hoje é 1º de abril. Cuidado com o que você ouve!")),
            (4, 2, None),
        ];
        for (month, day, expected) in cases {
            assert_eq!(special_date_message(month, day).as_deref(), expected, "{day}/{month}");
        }
    }

    #[test]
    fn the_volume_phrase_is_one_of_three() {
        let phrases: Vec<String> = (0..3).map(max_volume_message).collect();
        assert_eq!(phrases[0], "O vizinho agradece.");
        assert_eq!(max_volume_message(3), phrases[0]);
        assert_eq!(phrases.len(), 3);
    }
}
