//! Buscar dentro de um canal do YouTube, pelo menu Ações da aba KeyTube.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::yt_discover::Node;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::online::Screen;
use crate::yt_details;
use crate::yt_sponsor::playlists::Selection;

/// O que o menu Ações faz com canais: texto, se está disponível e o que faz.
pub type Command = Box<dyn Fn(&Rc<App>, &Rc<Screen>)>;

/// Ir ao canal do vídeo selecionado e buscar dentro de um canal.
pub fn menu_entries(selection: &Selection) -> Vec<(String, bool, Command)> {
    let mut entries: Vec<(String, bool, Command)> = Vec::new();
    // De qualquer vídeo da lista: o canal já conhecido abre direto; senão é descoberto ao escolher.
    if let [video] = selection.videos.as_slice()
        && !video.channel.trim().is_empty()
    {
        let text = yt_details::menu_text(video.music, &video.channel);
        let (video, known) = (video.clone(), selection.owner.as_ref().map(|(id, _)| id.clone()));
        let open: Command = Box::new(move |app, _| yt_details::go_to_video(app, &video, known.as_deref()));
        entries.push((text, true, open));
    }
    if let Some((id, title)) = selection.channel.clone() {
        let search: Command = Box::new(move |app, screen| search(app, screen, &id, &title));
        entries.push((tr("Buscar neste canal..."), true, search));
    }
    entries
}

/// O texto que a pessoa digitou, sem espaços a mais. Vazio se não digitou nada.
fn clean_query(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Pede o que buscar e abre os vídeos de `channel` que batem com o texto.
pub fn search(app: &Rc<App>, screen: &Rc<Screen>, channel: &str, title: &str) {
    let label = tr!("Buscar nos vídeos de {channel}:", channel = title);
    let Some(text) = dialogs::ask_text(&app.ui.frame, &tr("Buscar neste canal"), &label, "") else { return };
    let query = clean_query(&text);
    if query.is_empty() {
        app.announce(tr("Digite algo para buscar no canal."), Notice::Errors);
        return;
    }
    app.announce(tr!("Pesquisando {query}.", query = query), Notice::Progress);
    let level = tr!("Busca por {query} em {channel}", query = query, channel = title);
    let node = Node::ChannelSearch { channel: channel.to_owned(), title: title.to_owned(), text: query };
    app.open_youtube_node(screen, node, level);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_loses_the_extra_spaces() {
        assert_eq!(clean_query("  jazz   ao  vivo \n"), "jazz ao vivo");
        assert_eq!(clean_query("   "), "");
    }
}
