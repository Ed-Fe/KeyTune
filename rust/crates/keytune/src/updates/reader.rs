//! A árvore de tópicos e o campo de leitura das notas da versão (`TopicReader`
//! do `changelog_reader.py`).

use std::cell::RefCell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_update::notes::{Topic, release_notes_to_plain_text};
use wxdragon::prelude::*;

use super::MARGIN;

/// Um tópico já pronto para a árvore: o título, o texto e a posição do pai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub text: String,
    pub parent: Option<usize>,
}

/// O texto a mostrar quando um tópico é escolhido.
pub fn topic_text(topic: &Topic, empty_text: &str) -> String {
    let text = release_notes_to_plain_text(&topic.body());
    let text = if text.is_empty() && !topic.children.is_empty() {
        tr("Abra este item na árvore e escolha um tópico para ler as mudanças.")
    } else {
        text
    };
    if text.is_empty() { empty_text.to_owned() } else { text }
}

/// Os tópicos em ordem de leitura (o pai antes dos filhos).
pub fn flatten(topics: &[Topic], empty_text: &str) -> Vec<Entry> {
    fn add(topic: &Topic, parent: Option<usize>, empty_text: &str, entries: &mut Vec<Entry>) {
        let title = release_notes_to_plain_text(&topic.title);
        let title = if title.is_empty() { topic.title.clone() } else { title };
        entries.push(Entry { title, text: topic_text(topic, empty_text), parent });
        let position = entries.len() - 1;
        for child in &topic.children {
            add(child, Some(position), empty_text, entries);
        }
    }
    let mut entries = Vec::new();
    for topic in topics {
        add(topic, None, empty_text, &mut entries);
    }
    entries
}

/// Os dois controles: o índice à esquerda e o texto à direita.
#[derive(Clone)]
pub struct TopicReader {
    pub tree: TreeCtrl,
    pub text: TextCtrl,
    empty_text: String,
    entries: Rc<RefCell<Vec<Entry>>>,
}

impl TopicReader {
    /// Cria os controles dentro de `sizer`. Cada campo nasce logo depois do rótulo
    /// dele: é essa ordem que dá o nome ao controle no Windows.
    pub fn build<W: WxWidget>(parent: &W, sizer: &BoxSizer, empty_text: &str) -> Self {
        let body = BoxSizer::builder(Orientation::Horizontal).build();
        let index = BoxSizer::builder(Orientation::Vertical).build();
        let label = StaticText::builder(parent).with_label(&tr("&Conteúdo:")).build();
        let style =
            TreeCtrlStyle::HasButtons | TreeCtrlStyle::LinesAtRoot | TreeCtrlStyle::HideRoot | TreeCtrlStyle::Single;
        let tree = TreeCtrl::builder(parent).with_style(style).with_size(Size::new(240, 230)).build();
        let tree_name = tr("Conteúdo");
        tree.set_name(&tree_name);
        tree.set_accessibility_label(&tree_name);
        index.add(&label, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);
        index.add(&tree, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);
        body.add_sizer(&index, 1, SizerFlag::Expand, 0);

        let reading = BoxSizer::builder(Orientation::Vertical).build();
        let label = tr("&Texto");
        let caption = StaticText::builder(parent).with_label(&format!("{label}:")).build();
        let style = TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap;
        let text =
            TextCtrl::builder(parent).with_value(empty_text).with_style(style).with_size(Size::new(380, 230)).build();
        // O nome do campo é o do rótulo, sem o atalho.
        let text_name = label.replace('&', "");
        text.set_name(&text_name);
        text.set_accessibility_label(&text_name);
        text.set_insertion_point(0);
        reading.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, MARGIN);
        reading.add(&text, 1, SizerFlag::All | SizerFlag::Expand, MARGIN);
        body.add_sizer(&reading, 2, SizerFlag::Expand, 0);
        sizer.add_sizer(&body, 1, SizerFlag::Expand, 0);

        let reader = Self { tree, text, empty_text: empty_text.to_owned(), entries: Rc::default() };
        let this = reader.clone();
        tree.on_selection_changed(move |event| {
            if let Some(item) = event.get_item() {
                this.show_item(&item);
            }
        });
        // Enter num tópico leva ao texto, para ler com as setas.
        tree.on_item_activated(move |_| text.set_focus());
        reader
    }

    /// Põe os tópicos na árvore, seleciona o primeiro e mostra o texto dele.
    pub fn set_topics(&self, topics: &[Topic]) {
        let entries = flatten(topics, &self.empty_text);
        self.tree.delete_all_items();
        let Some(root) = self.tree.add_root("", None, None) else { return };
        let mut items = Vec::with_capacity(entries.len());
        for (position, entry) in entries.iter().enumerate() {
            let parent = entry.parent.map_or(&root, |parent| &items[parent]);
            items.push(match self.tree.append_item_with_data(parent, &entry.title, position, None, None) {
                Some(item) => item,
                None => return,
            });
        }
        self.entries.replace(entries);
        match items.first() {
            Some(first) => {
                self.tree.select_item(first);
                self.show_entry(0);
            }
            None => self.show_text(&self.empty_text),
        }
    }

    /// Abre o primeiro tópico, que costuma trazer os subtópicos da versão.
    pub fn expand_first(&self) {
        let Some(root) = self.tree.get_root_item() else { return };
        if let Some((first, _)) = self.tree.get_first_child(&root) {
            self.tree.expand(&first);
        }
    }

    fn show_item(&self, item: &TreeItemId) {
        let position = self.tree.get_custom_data_direct(item).and_then(|data| data.downcast_ref::<usize>().copied());
        if let Some(position) = position {
            self.show_entry(position);
        }
    }

    fn show_entry(&self, position: usize) {
        let text = self.entries.borrow().get(position).map(|entry| entry.text.clone());
        self.show_text(&text.unwrap_or_else(|| self.empty_text.clone()));
    }

    fn show_text(&self, text: &str) {
        self.text.change_value(text);
        self.text.set_insertion_point(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keytune_update::notes::parse_topics;

    const EMPTY: &str = "sem notas";

    fn notes() -> Topic {
        let mut notes =
            parse_topics("### Novidades\n\nUm texto.\n\n#### Player\n\n- Mais rápido\n\n### Correções\n\nOutro texto.");
        notes.title = "O que mudou nesta versão".to_owned();
        notes
    }

    #[test]
    fn topics_come_in_reading_order_with_their_parents() {
        let entries = flatten(&[notes()], EMPTY);
        let titles: Vec<&str> = entries.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, ["O que mudou nesta versão", "Novidades", "Player", "Correções"]);
        let parents: Vec<Option<usize>> = entries.iter().map(|entry| entry.parent).collect();
        assert_eq!(parents, [None, Some(0), Some(1), Some(0)]);
    }

    #[test]
    fn a_topic_with_only_children_asks_to_open_one_of_them() {
        let entries = flatten(&[notes()], EMPTY);
        assert_eq!(entries[0].text, "Abra este item na árvore e escolha um tópico para ler as mudanças.");
        assert_eq!(entries[1].text, "Um texto.");
        assert_eq!(entries[2].text, "- Mais rápido");
    }

    #[test]
    fn an_empty_topic_shows_the_empty_text() {
        let topic = Topic { title: "Vazio".into(), ..Topic::default() };
        assert_eq!(topic_text(&topic, EMPTY), EMPTY);
    }

    #[test]
    fn no_notes_means_no_topics() {
        assert!(flatten(&[], EMPTY).is_empty());
    }
}
