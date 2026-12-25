//! A janela da fila de reprodução (`playlists/queue_dialog.py` do Python): fica aberta enquanto a
//! pessoa sobe, desce, remove e limpa, e a lista se atualiza no lugar.

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::playlist::{Direction, Playlist};
use keytune_core::tr;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;

/// O rótulo da lista da fila e os botões dela, na ordem do Python.
pub(crate) const QUEUE_LABEL: &str = "&Itens na fila:";
pub(crate) const QUEUE_ACTIONS: [&str; 4] = ["&Subir", "&Descer", "&Remover", "&Limpar tudo"];

const UP: usize = 0;
const DOWN: usize = 1;
const REMOVE: usize = 2;
const CLEAR: usize = 3;

/// A janela da fila só tem os botões das ações e o Fechar; Delete e Alt+setas valem por eles, como lá.
pub(crate) fn queue_extras() -> dialogs::Extras {
    dialogs::Extras {
        intro: tr("Itens abaixo tocam antes da ordem normal, de cima para baixo."),
        only_close: true,
        keys: vec![(WXK_DELETE, REMOVE)],
        alt_keys: vec![(WXK_UP, UP), (WXK_DOWN, DOWN)],
        ..dialogs::Extras::default()
    }
}

/// Os itens da fila e o nome de cada um na lista. Os que já não estão na playlist ficam de fora.
fn entries(playlist: &Playlist) -> Vec<(String, String)> {
    let named = |path: &str| Some((path.to_owned(), playlist.labels()[playlist.index_of(path)?].clone()));
    playlist.queue().filter_map(named).collect()
}

/// A posição que vale depois de mexer na lista: dentro dos itens que sobraram.
fn bounded(select: usize, len: usize) -> Option<usize> {
    len.checked_sub(1).map(|last| select.min(last))
}

/// O que dizer depois de tirar um item: sobrou algo na fila ou não.
fn removed_text(name: &str, left: usize) -> String {
    if left > 0 {
        tr!("{item} removido da fila.", item = name)
    } else {
        tr!("{item} removido. A fila está vazia.", item = name)
    }
}

/// O que acontece ao mover o item que a janela mostrava.
#[derive(Debug, PartialEq, Eq)]
enum Moved {
    /// A nova posição dele na fila.
    To(usize),
    /// Já estava no limite.
    AtEdge,
    /// Ele já não está na fila.
    Gone,
}

fn move_entry(playlist: &mut Playlist, path: &str, up: bool) -> Moved {
    let Some(position) = playlist.queue().position(|queued| queued == path) else { return Moved::Gone };
    match playlist.move_queued(position, if up { Direction::Previous } else { Direction::Next }) {
        Some(target) => Moved::To(target),
        None => Moved::AtEdge,
    }
}

/// A janela aberta: a lista, os botões e o que ela mostra agora.
#[derive(Clone)]
struct Window {
    app: Rc<App>,
    tab: usize,
    list: ListBox,
    buttons: [Button; 4],
    shown: Rc<RefCell<Vec<(String, String)>>>,
}

impl Window {
    /// Lê a fila de novo e mostra, com `select` em foco quando sobra algum item.
    fn reload(&self, select: Option<usize>) {
        let found = entries(&self.app.state.borrow().tabs[self.tab].playlist);
        let names: Vec<&str> = found.iter().map(|(_, name)| name.as_str()).collect();
        self.list.set_items(&names);
        for button in &self.buttons {
            button.enable(!found.is_empty());
        }
        if let Some(row) = select.and_then(|select| bounded(select, found.len())) {
            self.list.set_selection(row as u32, true);
        }
        self.shown.replace(found);
    }

    fn row(&self) -> Option<usize> {
        self.list.get_selection().map(|row| row as usize)
    }

    fn say(&self, text: String) {
        self.app.announce(text, Notice::Answer);
    }

    fn act(&self, action: usize, dialog: &Dialog) {
        match action {
            UP | DOWN => self.move_selected(action == UP),
            REMOVE => self.remove_selected(),
            CLEAR => self.clear_all(dialog),
            _ => {}
        }
    }

    /// O item da linha em foco, como a janela o mostrou.
    fn selected(&self) -> Option<(usize, String, String)> {
        let row = self.row()?;
        let (path, name) = self.shown.borrow().get(row)?.clone();
        Some((row, path, name))
    }

    fn remove_selected(&self) {
        let Some((row, path, name)) = self.selected() else { return };
        // Se o item já saiu da fila (começou a tocar), não há o que tirar: a lista só se atualiza.
        self.app.state.borrow_mut().tabs[self.tab].playlist.dequeue(&path);
        self.reload(Some(row));
        let left = self.shown.borrow().len();
        self.say(removed_text(&name, left));
        if left == 0 {
            self.list.set_focus();
        }
    }

    fn move_selected(&self, up: bool) {
        let Some((row, path, name)) = self.selected() else { return };
        let moved = move_entry(&mut self.app.state.borrow_mut().tabs[self.tab].playlist, &path, up);
        match moved {
            Moved::AtEdge => {
                let text = if up { "O item já está no topo da fila." } else { "O item já está no fim da fila." };
                self.say(tr(text));
            }
            // Começou a tocar enquanto a janela estava aberta: só mostra a fila como está.
            Moved::Gone => self.reload(Some(row)),
            Moved::To(target) => {
                self.reload(Some(target));
                self.list.set_focus();
                let total = self.shown.borrow().len();
                self.say(tr!(
                    "{item} movido para a posição {pos} de {total}.",
                    item = name,
                    pos = target + 1,
                    total = total
                ));
            }
        }
    }

    fn clear_all(&self, dialog: &Dialog) {
        let count = self.shown.borrow().len();
        if count == 0 {
            return;
        }
        // Esvaziar a fila não tem volta e o botão fica a um Alt+L de distância.
        let text = tr!("Deseja remover todos os {count} itens da fila de reprodução?", count = count);
        if !dialogs::confirm_no(dialog, &tr("Limpar a fila de reprodução"), &text) {
            return;
        }
        self.app.state.borrow_mut().tabs[self.tab].playlist.clear_queue();
        self.reload(None);
        self.say(tr("Fila de reprodução esvaziada."));
        self.list.set_focus();
    }
}

impl App {
    /// Ctrl+Shift+Q: a fila da playlist que toca, numa janela que fica aberta até a pessoa fechar.
    pub fn manage_queue(self: &Rc<Self>) {
        // A fila pertence à playlist que está tocando, como a de Ctrl+Shift+F.
        let tab = self.state.borrow().playing_tab;
        if entries(&self.state.borrow().tabs[tab].playlist).is_empty() {
            let text = "A fila de reprodução está vazia. Use Ctrl+Shift+F para adicionar itens.";
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let title = tr("Gerenciar fila de reprodução");
        let dialog = dialogs::new_dialog(&self.ui.frame, &title, 560, 460);
        let (label, actions) = (tr(QUEUE_LABEL), QUEUE_ACTIONS.map(tr));
        let (buttons, _) = dialogs::list_buttons(&queue_extras(), &actions, &label);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let side = SizerFlag::Left | SizerFlag::Right;
        let intro = StaticText::builder(&dialog).with_label(&queue_extras().intro).build();
        intro.wrap(520);
        sizer.add(&intro, 0, side | SizerFlag::Top, 10);
        let caption = StaticText::builder(&dialog).with_label(&label).build();
        sizer.add(&caption, 0, side | SizerFlag::Top, 10);
        // Criada logo depois do rótulo: é por essa ordem que o leitor de tela lhe dá o nome.
        let list = ListBox::builder(&dialog).build();
        list.set_tooltip(&tr("Delete remove o item. Alt+Seta para cima ou para baixo reordena."));
        sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, 10);

        let tips = [
            tr("Move o item selecionado uma posição para cima (Alt+Seta para cima)."),
            tr("Move o item selecionado uma posição para baixo (Alt+Seta para baixo)."),
            tr("Remove o item selecionado da fila (Delete)."),
            tr("Esvazia a fila de reprodução inteira."),
        ];
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        let made: Vec<Button> = buttons[..QUEUE_ACTIONS.len()]
            .iter()
            .zip(&tips)
            .map(|((_, text), tip)| {
                let button = Button::builder(&dialog).with_label(text).build();
                button.set_tooltip(tip);
                row.add(&button, 0, SizerFlag::Right, 6);
                button
            })
            .collect();
        sizer.add_sizer(&row, 0, side | SizerFlag::Bottom, 10);
        let Ok(made) = <[Button; 4]>::try_from(made) else { return };

        // O Fechar é o do Enter e o do Esc.
        let footer = BoxSizer::builder(Orientation::Horizontal).build();
        footer.add_stretch_spacer(1);
        let close_text = buttons.last().map_or(tr("&Fechar"), |(_, text)| text.clone());
        let close = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&close_text).build();
        close.set_default();
        footer.add(&close, 0, SizerFlag::All, 0);
        sizer.add_sizer(&footer, 0, SizerFlag::Expand | SizerFlag::All, 10);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);
        dialog.set_affirmative_id(ID_CANCEL);
        close.on_click(move |_| dialog.end_modal(ID_CANCEL));

        let window = Window { app: self.clone(), tab, list, buttons: made, shown: Rc::default() };
        window.reload(Some(0));
        for (action, button) in made.iter().enumerate() {
            let window = window.clone();
            button.on_click(move |_| window.act(action, &dialog));
        }
        let extras = queue_extras();
        let (keys, alt_keys) = (extras.keys, extras.alt_keys);
        let handler = window.clone();
        dialog.on_char_hook(move |event| {
            let key = crate::keys::Key::from_event(&event).filter(|_| list.has_focus());
            let is_enter = key.is_some_and(|key| key.is_plain() && [WXK_RETURN, WXK_NUMPAD_ENTER].contains(&key.code));
            if is_enter {
                dialog.end_modal(ID_CANCEL);
            } else if let Some(action) = key.and_then(|key| dialogs::key_action(key, &keys, &alt_keys)) {
                handler.act(action, &dialog);
            } else {
                event.skip(true);
            }
        });
        list.set_focus();
        dialog.centre();
        dialog.show_modal();
        dialog.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(names: &[&str], queued: &[&str]) -> Playlist {
        let mut playlist = Playlist::new("Teste");
        playlist.set_items(names.iter().map(|name| (*name).to_owned()).collect(), None, Some(0));
        for name in queued {
            assert!(playlist.enqueue(name, None));
        }
        playlist
    }

    fn names(playlist: &Playlist) -> Vec<String> {
        entries(playlist).into_iter().map(|(path, _)| path).collect()
    }

    #[test]
    fn the_window_lists_the_queue_in_order() {
        let playlist = playlist(&["a.mp3", "b.mp3", "c.mp3"], &["c.mp3", "a.mp3"]);
        assert_eq!(names(&playlist), ["c.mp3", "a.mp3"]);
        assert_eq!(entries(&playlist)[0].1, playlist.labels()[2]);
    }

    #[test]
    fn the_selection_stays_inside_what_is_left() {
        assert_eq!(bounded(5, 3), Some(2));
        assert_eq!(bounded(1, 3), Some(1));
        assert_eq!(bounded(0, 0), None);
    }

    #[test]
    fn removing_says_whether_the_queue_is_now_empty() {
        let mut playlist = playlist(&["a.mp3", "b.mp3"], &["a.mp3", "b.mp3"]);
        assert!(playlist.dequeue("a.mp3"));
        assert_eq!(removed_text("A", 1), "A removido da fila.");
        assert!(playlist.dequeue("b.mp3"));
        assert_eq!(removed_text("B", 0), "B removido. A fila está vazia.");
        // Um item que já saiu da fila (começou a tocar) não é um erro.
        assert!(!playlist.dequeue("b.mp3"));
        assert!(entries(&playlist).is_empty());
    }

    #[test]
    fn moving_follows_the_item_and_tells_the_edges() {
        let mut playlist = playlist(&["a.mp3", "b.mp3", "c.mp3"], &["a.mp3", "b.mp3", "c.mp3"]);
        assert_eq!(move_entry(&mut playlist, "a.mp3", true), Moved::AtEdge);
        assert_eq!(move_entry(&mut playlist, "a.mp3", false), Moved::To(1));
        assert_eq!(names(&playlist), ["b.mp3", "a.mp3", "c.mp3"]);
        assert_eq!(move_entry(&mut playlist, "c.mp3", false), Moved::AtEdge);
        assert_eq!(move_entry(&mut playlist, "c.mp3", true), Moved::To(1));
        assert_eq!(names(&playlist), ["b.mp3", "c.mp3", "a.mp3"]);
        // O item tocou enquanto a janela estava aberta.
        playlist.dequeue("b.mp3");
        assert_eq!(move_entry(&mut playlist, "b.mp3", false), Moved::Gone);
    }

    #[test]
    fn the_keys_of_the_list_press_the_buttons() {
        let extras = queue_extras();
        assert_eq!(extras.keys, [(WXK_DELETE, REMOVE)]);
        assert_eq!(extras.alt_keys, [(WXK_UP, UP), (WXK_DOWN, DOWN)]);
    }
}
