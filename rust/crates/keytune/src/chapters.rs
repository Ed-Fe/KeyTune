//! Capítulos da mídia que toca: andar entre eles, anunciar e a lista.
//!
//! As contas (em que capítulo está, para onde "próximo" e "anterior" levam e o
//! que o leitor de tela fala) repetem `src/player/chapters/models.py`. Os
//! capítulos do YouTube que o arquivo não traz são da janela de detalhes.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::playlist::Direction;
use keytune_core::tr;
use wxdragon::prelude::*;

use crate::app::{App, Notice, clock};
use crate::dialogs;
use crate::playback::chapter_name;

type Chapter = (i64, String);

/// "Capítulo anterior" depois deste tempo de capítulo volta ao começo dele.
const RESTART_CURRENT_AFTER_MS: i64 = 3000;
/// "Próximo capítulo" não pode cair no mesmo por causa de um arredondamento do tempo.
const NEXT_MARGIN_MS: i64 = 250;

/// O capítulo que contém a posição; `None` antes do primeiro.
pub fn index_at(chapters: &[Chapter], position_ms: i64) -> Option<usize> {
    let position = position_ms.max(0);
    chapters.iter().rposition(|(start, _)| *start <= position)
}

/// Para onde "próximo" leva; `None` no último.
pub fn next_index(chapters: &[Chapter], position_ms: i64) -> Option<usize> {
    let position = position_ms.max(0) + NEXT_MARGIN_MS;
    chapters.iter().position(|(start, _)| *start > position)
}

/// Para onde "anterior" leva. Passados uns segundos do início do capítulo volta
/// ao começo dele; `None` quando não há para onde voltar.
pub fn previous_index(chapters: &[Chapter], position_ms: i64) -> Option<usize> {
    let position = position_ms.max(0);
    let current = index_at(chapters, position)?;
    if position - chapters[current].0 > RESTART_CURRENT_AFTER_MS { Some(current) } else { current.checked_sub(1) }
}

/// O que o leitor de tela fala ao chegar num capítulo: o nome primeiro.
pub fn announcement(chapters: &[Chapter], index: usize) -> String {
    tr!(
        "{title}, capítulo {number} de {total}.",
        title = chapter_name(chapters, index),
        number = index + 1,
        total = chapters.len()
    )
}

/// A linha de um capítulo na lista: o nome e onde ele começa.
pub fn list_label(chapters: &[Chapter], index: usize) -> String {
    tr!("{title}, {position}", title = chapter_name(chapters, index), position = clock(chapters[index].0))
}

impl App {
    /// A mídia atual que pode ter capítulos, com eles, ou o motivo dito em voz alta. Os capítulos são os
    /// do arquivo e, num vídeo do YouTube que não os traz, os do YouTube.
    fn media_with_chapters(&self) -> Option<(keytune_audio::State, Vec<Chapter>)> {
        let player = self.state.borrow().player();
        let chapters = crate::yt_playing_chapters::chapters_for(&player);
        if player.path.is_none() {
            self.announce(tr("Nenhuma mídia carregada."), Notice::Errors);
        } else if player.live {
            self.announce(tr("Transmissões ao vivo não têm capítulos."), Notice::Errors);
        } else if chapters.is_empty() {
            self.announce(tr("Esta mídia não tem capítulos."), Notice::Errors);
        } else {
            return Some((player, chapters));
        }
        None
    }

    pub fn go_to_chapter(self: &Rc<Self>, direction: Direction) {
        // Um vídeo do YouTube cujos capítulos ainda vêm a caminho espera por eles.
        if crate::yt_playing_chapters::request(self, direction) {
            return;
        }
        let Some((player, chapters)) = self.media_with_chapters() else { return };
        let position = player.position_ms.unwrap_or(0);
        let target = match direction {
            Direction::Next => next_index(&chapters, position),
            Direction::Previous => previous_index(&chapters, position),
        };
        match target {
            Some(index) => self.jump_to_chapter(&chapters, index),
            None => {
                let text = if direction == Direction::Next {
                    "Este é o último capítulo."
                } else {
                    "Este é o primeiro capítulo."
                };
                self.announce(tr(text), Notice::Navigation);
            }
        }
    }

    /// Um salto no meio da transição entre faixas a termina antes.
    pub fn settle_before_seek(&self) {
        let mut state = self.state.borrow_mut();
        state.drop_next_track();
        if let Some(deck) = &mut state.deck {
            deck.settle();
        }
    }

    /// Depois de um salto que não é de capítulo (um marcador), o aviso de capítulo
    /// não repete por cima do que acabou de ser dito.
    pub fn mark_chapter_announced_at(&self, position_ms: i64) {
        let mut state = self.state.borrow_mut();
        let chapters = crate::yt_playing_chapters::chapters_for(&state.player());
        if !chapters.is_empty() {
            state.last_chapter = index_at(&chapters, position_ms);
        }
    }

    /// Vai ao começo do capítulo e o anuncia, para o aviso do tempo não repetir.
    pub fn jump_to_chapter(&self, chapters: &[Chapter], index: usize) {
        self.settle_before_seek();
        self.seek_to(chapters[index].0);
        self.state.borrow_mut().last_chapter = Some(index);
        self.announce(announcement(chapters, index), Notice::Playback);
    }

    /// Ctrl+Alt+P: a lista de capítulos, já no que está tocando.
    pub fn choose_chapter(&self) {
        let Some((player, chapters)) = self.media_with_chapters() else { return };
        let rows: Vec<String> = (0..chapters.len()).map(|index| list_label(&chapters, index)).collect();
        let current = index_at(&chapters, player.position_ms.unwrap_or(0)).unwrap_or(0);
        let name = self.state.borrow().playing().current_label().map(str::to_owned).unwrap_or_default();
        let title =
            if name.is_empty() { tr("Capítulos da mídia atual") } else { tr!("Capítulos de {title}", title = name) };
        if let Some(index) = ask_chapter(&self.ui.frame, &title, &rows, current) {
            // A mídia pode ter mudado com a lista aberta.
            if self.state.borrow().player().path == player.path {
                self.jump_to_chapter(&chapters, index);
            }
        }
    }
}

/// A janela da lista: "&Capítulos:" e a lista, "&Ir para o capítulo" (Enter) e "&Fechar".
fn ask_chapter(parent: &dyn WxWidget, title: &str, rows: &[String], current: usize) -> Option<usize> {
    let dialog = dialogs::new_dialog(parent, title, 560, 460);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    // O rótulo vem logo antes da lista: é ele que dá o nome dela ao leitor de tela.
    let caption = StaticText::builder(&dialog).with_label(&tr("&Capítulos:")).build();
    let list = ListBox::builder(&dialog).with_choices(rows.to_vec()).build();
    list.set_selection(current.min(rows.len().saturating_sub(1)) as u32, true);
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 12);
    sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, 12);
    dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Ir para o capítulo")), (ID_CANCEL, &tr("&Fechar"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    list.on_item_double_clicked(move |_| dialog.end_modal(ID_OK));
    dialog.on_char_hook(move |event| {
        let key = crate::keys::Key::from_event(&event);
        let is_enter = key.is_some_and(|key| key.is_plain() && [WXK_RETURN, WXK_NUMPAD_ENTER].contains(&key.code));
        // Num botão, Enter é do botão.
        if is_enter && list.has_focus() { dialog.end_modal(ID_OK) } else { event.skip(true) }
    });
    list.set_focus();
    dialog.centre();
    let result = dialog.show_modal();
    let chosen = list.get_selection().map(|row| row as usize);
    dialog.destroy();
    if result == ID_OK { chosen } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapters() -> Vec<Chapter> {
        [("Abertura", 0), ("Parte um", 60_000), ("", 120_000), ("Final", 3_725_000)]
            .map(|(title, start)| (start, title.to_owned()))
            .to_vec()
    }

    #[test]
    fn the_index_is_the_last_chapter_that_started() {
        let chapters = chapters();
        assert_eq!(index_at(&chapters, 0), Some(0));
        assert_eq!(index_at(&chapters, 59_999), Some(0));
        assert_eq!(index_at(&chapters, 60_000), Some(1));
        assert_eq!(index_at(&chapters, 5_000_000), Some(3));
        assert_eq!(index_at(&[(5_000, "Depois".to_owned())], 1_000), None);
        assert_eq!(index_at(&[], 1_000), None);
    }

    #[test]
    fn next_skips_the_chapter_that_is_about_to_start() {
        let chapters = chapters();
        assert_eq!(next_index(&chapters, 0), Some(1));
        assert_eq!(next_index(&chapters, 70_000), Some(2));
        // Logo antes do início, por arredondamento: não fica parado no mesmo capítulo.
        assert_eq!(next_index(&chapters, 59_900), Some(2));
        assert_eq!(next_index(&chapters, 3_725_000), None);
        assert_eq!(next_index(&[], 0), None);
    }

    #[test]
    fn previous_restarts_the_current_chapter_after_a_few_seconds() {
        let chapters = chapters();
        assert_eq!(previous_index(&chapters, 90_000), Some(1));
        assert_eq!(previous_index(&chapters, 61_000), Some(0));
        assert_eq!(previous_index(&chapters, 1_000), None);
        assert_eq!(previous_index(&chapters, 10_000), Some(0));
        assert_eq!(previous_index(&[(5_000, "Depois".to_owned())], 1_000), None);
        assert_eq!(previous_index(&[], 1_000), None);
    }

    #[test]
    fn titles_announcement_and_list_label() {
        let chapters = chapters();
        assert_eq!(chapter_name(&chapters, 2), "Capítulo 3");
        assert_eq!(announcement(&chapters, 1), "Parte um, capítulo 2 de 4.");
        assert_eq!(list_label(&chapters, 3), "Final, 1:02:05");
        assert_eq!(list_label(&chapters, 1), "Parte um, 1:00");
    }
}
