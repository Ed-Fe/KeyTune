//! A leitura das legendas em voz alta: o que já foi dito, a limpeza do texto e o
//! pedido de fala depois de um salto (`subtitle_text.py` e `playback/subtitles.py`).

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::media::is_remote;
use keytune_core::paths::same_media;
use keytune_core::settings::Settings;
use keytune_net::radio;
use wxdragon::prelude::*;

use crate::app::{App, Notice};

/// Quanto se espera depois de um salto até olhar a legenda que está na tela.
const POLL_AFTER_SEEK_MS: i32 = 250;

/// O que já foi dito para a mídia que está valendo.
#[derive(Debug, Default, PartialEq)]
pub struct SubtitleSpeech {
    /// A carga da mídia a que o resto pertence; `None` antes da primeira fala.
    load: Option<u64>,
    last_text: String,
    /// `false` depois que a fala saiu da tela: a próxima, mesmo igual, é outra fala.
    showing: bool,
    seek_token: u64,
    spoken_token: u64,
}

impl SubtitleSpeech {
    /// Um salto pede a fala do ponto novo, mesmo que o texto não mude.
    pub fn note_seek(&mut self) {
        self.seek_token += 1;
    }

    /// A fala a anunciar agora, ou `None` quando não há nada novo.
    ///
    /// Trocar de carga da mídia esquece a fala anterior. A mesma fala, enquanto
    /// continua na tela, não volta a ser anunciada: é o que acontece ao pausar e
    /// retomar. Um intervalo (texto vazio) encerra a fala, então a próxima é
    /// anunciada mesmo que o texto seja igual. O vazio não consome um salto.
    pub fn take_line(&mut self, raw: &str, load: u64) -> Option<String> {
        if self.load != Some(load) {
            *self = Self { load: Some(load), ..Self::default() };
        }
        let cleaned = speech_text(raw);
        if cleaned.is_empty() {
            self.showing = false;
            return None;
        }
        let forced = self.seek_token != self.spoken_token;
        if !forced && self.showing && cleaned == self.last_text {
            return None;
        }
        self.last_text.clone_from(&cleaned);
        self.showing = true;
        self.spoken_token = self.seek_token;
        Some(cleaned)
    }
}

/// Tira o que está entre `open` e `close`, deixando `instead` no lugar.
fn cut_between(text: &str, open: char, close: char, instead: &str) -> String {
    let mut found = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        let Some(length) = rest[start..].find(close) else { break };
        found.push_str(&rest[..start]);
        found.push_str(instead);
        rest = &rest[start + length + close.len_utf8()..];
    }
    found.push_str(rest);
    found
}

/// A fala sem tags, quebras de linha nem espaços sobrando.
pub fn speech_text(raw: &str) -> String {
    let text = raw.replace("\\N", " ").replace("\\n", " ").replace("\\h", " ");
    // `{\an8}` e `{\b1}` do ASS; depois `<b>`, `<font color="white">` e `<br/>` do SRT.
    let text = cut_between(&text, '{', '}', "");
    let text = cut_between(&text, '<', '>', " ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// De onde vem a mídia, para dizer por que não há legenda a ler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    None,
    Radio,
    Youtube,
    Stream,
    Local,
}

pub fn source_of(path: &str) -> Source {
    let path = path.trim();
    if path.is_empty() {
        Source::None
    } else if path.contains(radio::MARK) {
        Source::Radio
    } else if keytune_core::bookmarks::youtube_video_id(path).is_some() {
        Source::Youtube
    } else if is_remote(path) || path.contains("://") {
        Source::Stream
    } else {
        Source::Local
    }
}

/// Por que a leitura de legendas não vale para esta mídia.
pub fn unavailable_message(source: Source) -> String {
    match source {
        Source::Youtube => tr("A leitura de legendas vale para um arquivo local. Este item é do YouTube."),
        Source::Radio => tr("A leitura de legendas vale para um arquivo local. Esta é uma rádio."),
        Source::Stream => tr("A leitura de legendas vale para um arquivo local."),
        Source::Local | Source::None => tr("Nenhuma mídia local está em reprodução."),
    }
}

thread_local! {
    static SPEECH: RefCell<SubtitleSpeech> = RefCell::default();
    static POLL: RefCell<Option<Timer<Frame>>> = const { RefCell::new(None) };
}

impl App {
    /// Fala a legenda que apareceu, se a pessoa quiser ouvir e se ainda não foi dita.
    pub fn speak_subtitle(&self, load: u64, text: &str) {
        let (wanted, interrupt) = {
            let state = self.state.borrow();
            let local = state.playing().current_path().is_some_and(|path| !is_remote(path));
            let settings = &state.settings;
            let wanted = local && settings.bool("read_subtitles") && settings.bool("announcements_enabled");
            (wanted, settings.bool("subtitle_speech_interrupt"))
        };
        // A fala é anotada mesmo com a leitura desligada, como no Python: ligar de novo
        // não repete a que já estava na tela.
        let line = SPEECH.with(|speech| speech.borrow_mut().take_line(text, load));
        if let Some(line) = line.filter(|_| wanted) {
            self.speaker.speak(line, interrupt);
        }
    }

    /// Depois de um salto, da troca de legenda ou de ligar a leitura: pede a fala
    /// do ponto novo, olhando a legenda que está na tela um instante depois.
    pub fn note_subtitle_seek(&self) {
        SPEECH.with(|speech| speech.borrow_mut().note_seek());
        let timer = Timer::new(&self.ui.frame);
        timer.on_tick(|_| {
            let Some(app) = crate::app::current() else { return };
            let (load, text) = {
                let state = app.state.borrow();
                let player = state.player();
                (player.load, player.subtitle)
            };
            app.speak_subtitle(load, &text);
        });
        timer.start(POLL_AFTER_SEEK_MS, true);
        // Um salto seguido de outro troca o relógio, e o antigo não dispara.
        POLL.with(|slot| slot.replace(Some(timer)));
    }

    /// Depois de salvar as preferências: ligar a leitura com uma legenda na tela lê essa legenda.
    pub fn follow_subtitle_preferences(&self, previous: &Settings) {
        let (was, reads) = {
            let state = self.state.borrow();
            (
                previous.bool("read_subtitles"),
                state.settings.bool("read_subtitles") && state.settings.bool("announcements_enabled"),
            )
        };
        if reads && !was {
            self.note_subtitle_seek();
        }
    }

    /// Ctrl+Alt+G: liga ou desliga a leitura das legendas. Ao ligar, diz por que
    /// não há o que ler, ou lê a legenda que já está na tela.
    pub fn toggle_read_subtitles(self: &Rc<Self>) {
        let enabled = !self.state.borrow().settings.bool("read_subtitles");
        self.set_setting("read_subtitles", enabled);
        self.check_menu("toggle_read_subtitles", enabled);
        if !enabled {
            return self.announce(tr("Leitura de legendas desligada."), Notice::State);
        }
        self.announce(tr("Leitura de legendas ligada."), Notice::State);
        let (current, tracks) = {
            let state = self.state.borrow();
            let current = state.playing().current_path().unwrap_or_default().to_owned();
            let player = state.player();
            let loaded = player.path.as_deref().is_some_and(|loaded| same_media(loaded, &current));
            let tracks = player.tracks.iter().filter(|track| track.kind == "sub").count();
            (current.clone(), (source_of(&current) == Source::Local && loaded).then_some(tracks))
        };
        match tracks {
            None => self.announce(unavailable_message(source_of(&current)), Notice::Errors),
            Some(0) => self.announce(tr("Esta mídia não tem legendas."), Notice::Errors),
            // Uma legenda de imagem não tem texto: o aviso toma o lugar da fala do ponto atual.
            Some(_) if self.warn_if_selected_subtitle_is_image() => {}
            Some(_) => self.note_subtitle_seek(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speech_loses_tags_breaks_and_extra_spaces() {
        assert_eq!(speech_text("{\\an8}Olá,\\Nmundo"), "Olá, mundo");
        assert_eq!(speech_text("<i>Oi</i>  <font color=\"white\">você</font><br/>aí"), "Oi você aí");
        assert_eq!(speech_text("  um\\h dois \n três "), "um dois três");
        assert_eq!(speech_text("sem fecho {\\b1 nem tag < aberta"), "sem fecho {\\b1 nem tag < aberta");
        assert_eq!(speech_text("{\\an8}"), "");
    }

    #[test]
    fn the_same_line_is_not_said_again_while_it_stays_on_screen() {
        let mut speech = SubtitleSpeech::default();
        assert_eq!(speech.take_line("Olá", 1).as_deref(), Some("Olá"));
        assert_eq!(speech.take_line("Olá", 1), None);
        assert_eq!(speech.take_line("<i>Olá</i>", 1), None);
        assert_eq!(speech.take_line("Tchau", 1).as_deref(), Some("Tchau"));
    }

    #[test]
    fn a_gap_makes_the_next_line_new_even_if_equal() {
        let mut speech = SubtitleSpeech::default();
        speech.take_line("Olá", 1);
        assert_eq!(speech.take_line("", 1), None);
        assert_eq!(speech.take_line("Olá", 1).as_deref(), Some("Olá"));
    }

    #[test]
    fn a_new_media_forgets_the_last_line() {
        let mut speech = SubtitleSpeech::default();
        speech.take_line("Olá", 1);
        assert_eq!(speech.take_line("Olá", 2).as_deref(), Some("Olá"));
    }

    #[test]
    fn a_seek_asks_for_the_line_again_once() {
        let mut speech = SubtitleSpeech::default();
        speech.take_line("Olá", 1);
        speech.note_seek();
        assert_eq!(speech.take_line("Olá", 1).as_deref(), Some("Olá"));
        assert_eq!(speech.take_line("Olá", 1), None);
    }

    #[test]
    fn a_gap_does_not_use_up_a_seek() {
        let mut speech = SubtitleSpeech::default();
        speech.take_line("Olá", 1);
        speech.note_seek();
        assert_eq!(speech.take_line("", 1), None);
        assert_eq!(speech.take_line("Olá", 1).as_deref(), Some("Olá"));
    }

    #[test]
    fn the_source_tells_why_there_is_nothing_to_read() {
        assert_eq!(source_of(""), Source::None);
        assert_eq!(source_of("C:\\Filmes\\a.mkv"), Source::Local);
        assert_eq!(source_of("https://exemplo.com/a.mp3"), Source::Stream);
        assert_eq!(source_of("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), Source::Youtube);
        assert_eq!(source_of("https://x.com/s#keytune-radio=abc"), Source::Radio);
        assert_eq!(
            unavailable_message(Source::Radio),
            "A leitura de legendas vale para um arquivo local. Esta é uma rádio."
        );
        assert_eq!(unavailable_message(Source::None), "Nenhuma mídia local está em reprodução.");
    }
}
