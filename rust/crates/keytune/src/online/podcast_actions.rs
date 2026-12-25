//! O que só os podcasts fazem na lista: baixar, recomeçar do início, assinar pelo
//! episódio e abrir o podcast do episódio que toca (`frames/podcasts/actions.py`
//! do Python).

use std::rc::Rc;

use keytune_core::i18n::{tr, trn};
use keytune_core::tr;
use keytune_library::Library;
use keytune_net::podcasts::{self, Episode, Show};
use keytune_net::radio_directory;
use wxdragon::prelude::*;
use wxdragon::utils::{BrowserLaunchFlags, launch_default_browser};

use super::{Folder, Item, Kind, Local, Screen};
use crate::app::{App, Notice, clock};
use crate::radio_dialogs;

/// Um item do menu de ações da lista: o texto, se vale agora e o que faz.
type Command = super::radio_actions::Command;

/// O que se diz depois de importar um OPML: quantas assinaturas entraram, quantas já
/// existiam e quantas não deu para gravar.
pub(super) fn import_message(added: i64, already: i64, failed: i64) -> String {
    let count = |text: String, number: i64| text.replace("{count}", &number.to_string());
    let mut text = count(trn("{count} podcast assinado.", "{count} podcasts assinados.", added), added);
    if already > 0 {
        let known = count(trn("{count} já era assinado.", "{count} já eram assinados.", already), already);
        text = format!("{text} {known}");
    }
    if failed > 0 {
        let lost = count(trn("{count} não pôde ser gravado.", "{count} não puderam ser gravados.", failed), failed);
        text = format!("{text} {lost}");
    }
    text
}

/// Os botões de importar e exportar as assinaturas, logo depois dos campos de busca.
pub(super) fn add_buttons(panel: &Panel, sizer: &BoxSizer) -> (Button, Button) {
    let button = |label: &str, name: &str, help: &str| {
        let button = Button::builder(panel).with_label(&tr(label)).build();
        button.set_accessibility_label(&tr(name));
        button.set_accessibility_description(&tr(help));
        button.set_tooltip(&tr(help));
        button
    };
    let import = button(
        "&Importar assinaturas (OPML)...",
        "Importar assinaturas de um arquivo OPML",
        "Assina os podcasts de um arquivo OPML exportado por outro aplicativo.",
    );
    let export = button(
        "E&xportar assinaturas (OPML)...",
        "Exportar assinaturas para um arquivo OPML",
        "Grava as suas assinaturas num arquivo OPML, que outros aplicativos de podcast importam.",
    );
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add(&import, 0, SizerFlag::Right, 8);
    row.add(&export, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&row, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);
    (import, export)
}

/// A dica de teclas, no fim da aba.
pub(super) fn add_help(panel: &Panel, sizer: &BoxSizer) {
    let text = tr(
        "Enter abre o podcast ou toca o episódio; Shift+Enter adiciona sem tocar. Ctrl+D assina ou cancela a assinatura. Seta para a direita mostra os episódios e Backspace volta. F5 atualiza a lista e Ctrl+Shift+B baixa o episódio. Shift+F10 abre as ações.",
    );
    let help = StaticText::builder(panel).with_label(&text).build();
    help.wrap(620);
    sizer.add(&help, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 10);
}

pub(super) fn wire_buttons(app: &Rc<App>, screen: &Rc<Screen>, (import, export): (Button, Button)) {
    let (this, shown) = (app.clone(), screen.clone());
    import.on_click(move |_| this.import_opml(&shown));
    let (this, shown) = (app.clone(), screen.clone());
    export.on_click(move |_| this.export_opml(&shown));
}

/// Os episódios da seleção.
fn episodes(items: &[Item]) -> Vec<&Episode> {
    items.iter().filter_map(|item| if let Item::Episode(episode) = item { Some(&**episode) } else { None }).collect()
}

/// O podcast de que se fala agora: o selecionado, o do episódio selecionado ou, sem
/// seleção, o que está aberto (`_podcast_show_in_focus` do Python).
pub(super) fn focus_show(screen: &Screen, items: &[Item]) -> Option<Show> {
    match items {
        [Item::Show(show)] => Some(podcasts::known_show(show)),
        [Item::Episode(episode)] => show_of(episode, &screen.local.borrow()),
        [] => match screen.levels.borrow().last()?.folder.as_ref()? {
            Folder::Show(show) => Some(podcasts::known_show(show)),
            _ => None,
        },
        _ => None,
    }
}

/// "Assinar {podcast}" ou "Cancelar a assinatura de {podcast}", no podcast em foco.
pub(super) fn subscription_entry(items: &[Item], screen: &Screen) -> (String, bool, Command) {
    let show = focus_show(screen, items);
    let subscribed = show.as_ref().is_some_and(|show| screen.local.borrow().subscribed_keys.contains(&show.key()));
    let name = show.as_ref().map(|show| show.title.clone()).filter(|title| !title.is_empty());
    let name = name.unwrap_or_else(|| tr("podcast"));
    let text = if subscribed {
        tr!("Cancelar a assinatura de {name} (Ctrl+D)", name = name)
    } else {
        tr!("Assinar {name} (Ctrl+D)", name = name)
    };
    (text.replace('&', "&&"), show.is_some(), Box::new(|app, screen| app.toggle_saved(screen)))
}

/// Ctrl+D: assina o podcast em foco, ou cancela a assinatura. `false` se não há um.
pub(super) fn toggle_subscription(app: &Rc<App>, screen: &Rc<Screen>) -> bool {
    let Some(show) = focus_show(screen, &app.selected_items(screen)) else { return false };
    let subscribed = screen.local.borrow().subscribed_keys.contains(&show.key());
    app.set_subscribed(screen, &show, !subscribed);
    true
}

/// "Ver detalhes": vale com um episódio ou um podcast em foco.
pub(super) fn details_entry(items: &[Item], screen: &Screen) -> (String, bool, Command) {
    let enabled = matches!(items, [Item::Episode(_)]) || focus_show(screen, items).is_some();
    (tr("Ver detalhes"), enabled, Box::new(|app, screen| show_details(app, screen)))
}

/// A caixa de leitura dos detalhes do episódio ou do podcast em foco.
fn show_details(app: &Rc<App>, screen: &Rc<Screen>) {
    let items = app.selected_items(screen);
    if let [Item::Episode(episode)] = items.as_slice() {
        let (title, text) = (tr!("Detalhes de {title}", title = episode.title), episode_text(episode));
        let page = (!episode.link.is_empty()).then(|| (tr("Abrir a &página do episódio"), episode.link.clone()));
        return read(app, &title, &text, page, &episode.title);
    }
    let Some(show) = focus_show(screen, &items) else {
        return app.announce(tr("Selecione um podcast ou um episódio para ver os detalhes."), Notice::Errors);
    };
    let subscribed = screen.local.borrow().subscribed_keys.contains(&show.key());
    let title = tr!("Detalhes de {title}", title = show.title);
    let page = (!show.website.is_empty()).then(|| (tr("Abrir o &site"), show.website.clone()));
    read(app, &title, &show_text(&show, subscribed), page, &show.title);
}

/// Mostra o texto, com o botão que abre a página, se houver uma.
fn read(app: &Rc<App>, title: &str, text: &str, page: Option<(String, String)>, name: &str) {
    let actions: Vec<String> = page.iter().map(|(label, _)| label.clone()).collect();
    let chosen = radio_dialogs::read_with_actions(&app.ui.frame, title, &tr("Detalhes"), text, &actions);
    if let (Some(_), Some((_, address))) = (chosen, page) {
        open_page(app, &address, name);
    }
}

/// O endereço vem do feed ou do diretório: só um site http(s) vai para o navegador.
fn open_page(app: &App, address: &str, name: &str) {
    let opened = radio_directory::web_address(address)
        .is_some_and(|address| launch_default_browser(&address, BrowserLaunchFlags::Default));
    if opened {
        app.announce(tr!("Abrindo a página de {name} no navegador.", name = name), Notice::Navigation);
    } else {
        app.announce(tr("Não foi possível abrir esta página."), Notice::Errors);
    }
}

/// Uma linha por dado que existe.
fn line(template: &str, value: &str) -> Option<String> {
    (!value.is_empty()).then(|| tr(template).replace("{value}", value))
}

/// "12,3 MB"; vazio sem tamanho.
fn size_text(bytes: i64) -> String {
    if bytes <= 0 {
        return String::new();
    }
    let size = format!("{:.1}", bytes as f64 / (1024.0 * 1024.0)).replace('.', ",");
    tr("{size} MB").replace("{size}", &size)
}

fn show_text(show: &Show, subscribed: bool) -> String {
    let episodes = if show.episode_count > 0 { show.episode_count.to_string() } else { String::new() };
    let mut lines: Vec<String> = [
        line("Nome: {value}", &show.title),
        line("Autor: {value}", &show.author),
        line("Gênero: {value}", &show.genre),
        line("Episódios: {value}", &episodes),
        line("Site: {value}", &show.website),
        line("Feed: {value}", &show.feed_url),
    ]
    .into_iter()
    .flatten()
    .collect();
    if subscribed {
        lines.push(tr("Você assina este podcast."));
    }
    if !show.description.is_empty() {
        lines.extend([String::new(), show.description.clone()]);
    }
    lines.join("\n")
}

fn episode_text(episode: &Episode) -> String {
    let date = if episode.published_epoch > 0 { super::date_text(episode.published_epoch) } else { String::new() };
    let duration = if episode.duration_ms > 0 { clock(episode.duration_ms) } else { String::new() };
    let kind = tr(if episode.is_video() { "vídeo" } else { "áudio" });
    let mut lines: Vec<String> = [
        line("Episódio: {value}", &episode.title),
        line("Podcast: {value}", &episode.podcast_title),
        line("Publicado em: {value}", &date),
        line("Duração: {value}", &duration),
        line("Tipo: {value}", &kind),
        line("Tamanho: {value}", &size_text(episode.size_bytes)),
        line("Página do episódio: {value}", &episode.link),
        line("Arquivo: {value}", &episode.enclosure_url),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !episode.description.is_empty() {
        lines.extend([String::new(), episode.description.clone()]);
    }
    lines.join("\n")
}

/// Acrescenta ao menu da lista o que é dos podcasts, depois de "Copiar o endereço".
pub(super) fn extend_menu(app: &Rc<App>, commands: &mut Vec<(String, bool, Command)>, items: &[Item]) {
    let selected = !episodes(items).is_empty();
    commands.push((
        tr("Baixar os episódios selecionados (Ctrl+Shift+B)"),
        selected,
        Box::new(|app, _| app.download_selection()),
    ));
    commands.push((
        tr("Recomeçar do início os episódios selecionados"),
        selected,
        Box::new(|app, screen| forget_positions(app, screen)),
    ));
    commands.push((tr("Importar assinaturas (OPML)..."), true, Box::new(|app, screen| app.import_opml(screen))));
    commands.push((tr("Exportar assinaturas (OPML)..."), true, Box::new(|app, screen| app.export_opml(screen))));
    commands.push((
        tr("Abrir o podcast do episódio que está tocando"),
        playing_episode_path(app).is_some(),
        Box::new(|app, _| open_playing_show(app)),
    ));
}

/// O caminho do que toca agora, se é um episódio de podcast.
fn playing_episode_path(app: &App) -> Option<String> {
    let state = app.state.borrow();
    let path = state.playing().current_path()?.to_owned();
    path.contains(podcasts::MARK).then_some(path)
}

/// "Recomeçar do início": apaga o ponto em que os episódios selecionados pararam.
fn forget_positions(app: &Rc<App>, screen: &Rc<Screen>) {
    let paths: Vec<String> = episodes(&app.selected_items(screen)).iter().map(|episode| episode.media_path()).collect();
    if paths.is_empty() {
        return app.announce(tr("Selecione ao menos um episódio."), Notice::Errors);
    }
    if !app.has_library() {
        return app.announce(tr("A biblioteca inteligente não está disponível agora."), Notice::Errors);
    }
    app.forget_cached_positions(&paths);
    let count = paths.len() as i64;
    let work = move |library: &mut Library| paths.iter().try_for_each(|path| library.forget_position(path));
    app.change_saved(screen.clone(), work, move || {
        trn("{count} episódio vai recomeçar do início.", "{count} episódios vão recomeçar do início.", count)
            .replace("{count}", &count.to_string())
    });
}

/// O podcast de um episódio: o assinado, ou um só com o nome e o feed, completado com o
/// que já se leu dele. `None` se o episódio não diz de que feed veio.
fn show_of(episode: &Episode, local: &Local) -> Option<Show> {
    let key = podcasts::feed_key(&episode.feed_url);
    if key.is_empty() {
        return None;
    }
    let known = local.subscriptions.iter().find(|show| show.key() == key);
    let show = known.cloned().unwrap_or_else(|| {
        let title =
            if episode.podcast_title.is_empty() { episode.feed_url.clone() } else { episode.podcast_title.clone() };
        Show { title, feed_url: episode.feed_url.clone(), ..Show::default() }
    });
    Some(podcasts::known_show(&show))
}

/// O episódio que toca, entre os que a biblioteca guardou.
fn playing_episode(local: &Local, path: &str) -> Option<Episode> {
    let wanted = path.to_lowercase();
    local.recent_episodes.iter().chain(&local.unfinished).find(|episode| episode.key() == wanted).cloned()
}

/// Abre na aba de podcasts o podcast do episódio que está tocando.
fn open_playing_show(app: &Rc<App>) {
    let Some(path) = playing_episode_path(app) else {
        return app.announce(tr("Nenhum episódio de podcast tocando agora."), Notice::Errors);
    };
    app.open_screen(Kind::Podcasts);
    let screen = app.state.borrow().tabs.iter().find_map(|tab| tab.screen.clone().filter(|s| s.kind == Kind::Podcasts));
    let Some(screen) = screen else { return };
    let show = {
        let local = screen.local.borrow();
        playing_episode(&local, &path).and_then(|episode| show_of(&episode, &local))
    };
    match show {
        Some(show) => {
            let title = show.title.clone();
            app.announce(tr!("Abrindo {title}.", title = title), Notice::Navigation);
            app.open_level(&screen, Folder::Show(Box::new(show)), title, false);
        }
        None => app.announce(tr("Nenhum episódio de podcast tocando agora."), Notice::Errors),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_import_says_what_was_saved_known_and_lost() {
        assert_eq!(import_message(1, 0, 0), "1 podcast assinado.");
        assert_eq!(import_message(3, 2, 0), "3 podcasts assinados. 2 já eram assinados.");
        assert_eq!(import_message(2, 1, 1), "2 podcasts assinados. 1 já era assinado. 1 não pôde ser gravado.");
        assert_eq!(import_message(0, 4, 3), "0 podcasts assinados. 4 já eram assinados. 3 não puderam ser gravados.");
    }

    fn episode(feed: &str, title: &str) -> Episode {
        Episode {
            title: "Capítulo 1".into(),
            enclosure_url: "https://exemplo.com/1.mp3".into(),
            feed_url: feed.into(),
            podcast_title: title.into(),
            ..Episode::default()
        }
    }

    #[test]
    fn the_playing_episode_is_found_by_its_path_and_gives_its_podcast() {
        let known = episode("https://exemplo.com/feed", "Meu podcast");
        let mut local = Local::default();
        local.recent_episodes.push(known.clone());
        let path = known.media_path().to_uppercase();
        let found = playing_episode(&local, &path).expect("episódio guardado");
        assert_eq!(found.title, "Capítulo 1");
        // Sem assinatura, o podcast leva o nome que o episódio guardou.
        let show = show_of(&found, &local).unwrap();
        assert_eq!((show.title.as_str(), show.feed_url.as_str()), ("Meu podcast", "https://exemplo.com/feed"));
        assert!(playing_episode(&local, "https://exemplo.com/outro.mp3#keytune-podcast=abc").is_none());
    }

    #[test]
    fn the_podcast_details_have_one_line_per_known_value_and_say_when_it_is_subscribed() {
        let show = Show {
            title: "Prosa".into(),
            author: "Ana".into(),
            episode_count: 12,
            feed_url: "https://exemplo.com/feed".into(),
            description: "Conversas.".into(),
            ..Show::default()
        };
        assert_eq!(
            show_text(&show, true),
            "Nome: Prosa\nAutor: Ana\nEpisódios: 12\nFeed: https://exemplo.com/feed\nVocê assina este podcast.\n\nConversas."
        );
        assert_eq!(show_text(&Show::default(), false), "");
    }

    #[test]
    fn the_episode_details_show_size_with_a_comma_and_the_page_of_the_episode() {
        let episode = Episode {
            // Meio-dia em UTC: o dia é o mesmo em quase todos os fusos.
            published_epoch: 86_400 * 365 + 43_200,
            duration_ms: 3_723_000,
            size_bytes: 5 * 1024 * 1024 + 512 * 1024,
            link: "https://exemplo.com/1".into(),
            description: "Texto.".into(),
            ..episode("https://exemplo.com/feed", "Meu podcast")
        };
        assert_eq!(
            episode_text(&episode),
            "Episódio: Capítulo 1\nPodcast: Meu podcast\nPublicado em: 01/01/1971\nDuração: 1:02:03\nTipo: áudio\n\
             Tamanho: 5,5 MB\nPágina do episódio: https://exemplo.com/1\nArquivo: https://exemplo.com/1.mp3\n\nTexto."
        );
        assert_eq!(size_text(0), "");
    }

    #[test]
    fn a_subscription_keeps_its_own_details_and_a_missing_feed_gives_no_podcast() {
        let mut local = Local::default();
        local.subscriptions.push(Show {
            title: "Nome assinado".into(),
            feed_url: "https://exemplo.com/feed/".into(),
            author: "Ana".into(),
            ..Show::default()
        });
        let show = show_of(&episode("http://EXEMPLO.com/feed", "Outro nome"), &local).unwrap();
        assert_eq!((show.title.as_str(), show.author.as_str()), ("Nome assinado", "Ana"));
        assert!(show_of(&episode("", "Sem feed"), &local).is_none());
    }
}
