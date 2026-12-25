//! O menu de ações da lista (Shift+F10 ou a tecla Aplicativos), igual ao do Python
//! (`on_playlist_browser_show_context_menu`).
//!
//! Como lá, só entram as ações que valem agora: um item desligado some, e um traço ou um submenu sem
//! nenhuma ação some junto. A ordem, os traços e as regras de cada item estão em [`rows`] e [`prune`],
//! que não dependem da janela e têm testes.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::media::is_remote;
use keytune_net::music::Rating;
use keytune_tasks::convert::kind_of;
use keytune_tasks::download::source_url;
use keytune_tasks::tags::is_taggable;
use wxdragon::prelude::*;

use crate::app::{App, selected_rows};
use crate::autodj::MenuEntry;
use crate::youtube_selection::{editable_playlist_id, video_ids};

/// O primeiro id dos itens do menu. O AutoDJ usa os próprios, a partir de 7800.
const FIRST: i32 = 7500;

/// O que um item do menu faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Um comando do programa, como o do menu Arquivo.
    Command(&'static str),
    Like,
    Dislike,
    AddToYoutubePlaylist,
    RemoveFromYoutubePlaylist,
    Details,
    Comments,
    /// Um item do AutoDJ, com o id que o módulo dele entende.
    Autodj(i32),
}

/// Uma linha do menu.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Item { action: Action, text: String, enabled: bool },
    Separator,
    Submenu { text: String, enabled: bool, rows: Vec<Row> },
}

/// O que decide cada item: a seleção, a aba e o que o YouTube e a biblioteca têm a dizer.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub selected: usize,
    /// A aba é uma pasta do explorador, não uma playlist.
    pub folder_tab: bool,
    pub downloadable_selection: bool,
    /// A aba não é uma pasta e algum item dela pode ser baixado.
    pub downloadable_playlist: bool,
    pub convertible_selection: bool,
    pub taggable_selection: bool,
    pub library_ready: bool,
    /// Algum item selecionado é um endereço do YouTube.
    pub youtube_links: bool,
    pub like_rateable: bool,
    pub dislike_rateable: bool,
    /// Quantos vídeos do YouTube há na seleção.
    pub youtube_tracks: usize,
    /// A seleção é um vídeo do YouTube só.
    pub single_youtube: bool,
    /// A aba é uma playlist da conta que aceita tirar faixas.
    pub editable_youtube_playlist: bool,
}

fn autodj_row(entry: &MenuEntry) -> Row {
    Row::Item { action: Action::Autodj(entry.id), text: entry.text.clone(), enabled: entry.enabled }
}

/// Todas as linhas, na ordem do Python, com o que está ligado. `start` e `session` são os itens do
/// AutoDJ, que ele mesmo decide.
pub fn rows(facts: &Facts, start: &[MenuEntry], session: &[MenuEntry]) -> Vec<Row> {
    let item = |action: Action, text: String, enabled: bool| Row::Item { action, text, enabled };
    let selected = facts.selected > 0;
    let marks = selected && facts.library_ready;
    let rating = |number: u8, text: String| {
        let command = ["rate_0", "rate_1", "rate_2", "rate_3", "rate_4", "rate_5"][usize::from(number)];
        item(Action::Command(command), text, marks)
    };
    let mut rows = vec![
        item(Action::Command("copy_selection"), tr("Copiar seleção\tCtrl+C"), selected),
        item(Action::Command("copy_selection_path"), tr("Copiar caminho da seleção"), selected),
        item(Action::Command("paste"), tr("Colar\tCtrl+V"), true),
        item(Action::Command("paste_without_playing"), tr("Colar sem tocar\tCtrl+Shift+V"), true),
        Row::Separator,
        item(Action::Command("enqueue_item"), tr("Adicionar à &Fila\tCtrl+Shift+F"), selected),
        item(
            Action::Command("download_selection"),
            tr("Baixar seleção...\tCtrl+Shift+B"),
            facts.downloadable_selection,
        ),
        item(Action::Command("download_playlist"), tr("Baixar playlist inteira..."), facts.downloadable_playlist),
        item(
            Action::Command("convert_selection"),
            tr("Converter seleção...\tCtrl+Shift+K"),
            facts.convertible_selection,
        ),
        item(Action::Command("edit_tags"), tr("Editar tags...\tCtrl+I"), facts.taggable_selection),
    ];
    rows.extend(start.iter().map(autodj_row));
    rows.extend([
        Row::Separator,
        item(Action::Command("remove_selected"), tr("Remover seleção"), selected && !facts.folder_tab),
        Row::Separator,
        item(Action::Command("toggle_favorite"), tr("Favoritar ou desfavoritar (Ctrl+D)"), marks),
        Row::Submenu {
            text: tr("Avaliação"),
            enabled: marks,
            rows: vec![
                rating(0, tr("Sem avaliação")),
                rating(1, tr("1 estrela")),
                rating(2, tr("2 estrelas")),
                rating(3, tr("3 estrelas")),
                rating(4, tr("4 estrelas")),
                rating(5, tr("5 estrelas")),
            ],
        },
        Row::Separator,
        item(Action::Like, tr("Curtir no YouTube Music"), facts.youtube_links && facts.like_rateable),
        item(Action::Dislike, tr("Não gostei no YouTube Music"), facts.youtube_links && facts.dislike_rateable),
        item(Action::AddToYoutubePlaylist, tr("Adicionar à playlist do YouTube Music..."), facts.youtube_tracks > 0),
        item(
            Action::RemoveFromYoutubePlaylist,
            tr("Remover da playlist do YouTube Music"),
            facts.youtube_tracks > 0 && facts.editable_youtube_playlist,
        ),
        item(Action::Details, tr("Ver detalhes"), facts.single_youtube),
        item(Action::Comments, tr("Ver comentários"), facts.single_youtube),
    ]);
    if !session.is_empty() {
        rows.push(Row::Separator);
        rows.push(Row::Submenu {
            text: tr("Ações do AutoDJ"),
            enabled: true,
            rows: session.iter().map(autodj_row).collect(),
        });
    }
    rows
}

/// Tira o que não vale agora (`show_context_menu`): itens desligados, submenus sem nenhuma ação e os
/// traços que ficariam no começo, no fim ou dois a dois. Devolve as linhas e se sobrou alguma ação.
pub fn prune(rows: Vec<Row>) -> (Vec<Row>, bool) {
    let mut kept: Vec<Row> = Vec::new();
    let mut has_action = false;
    // Onde está o último traço, que só fica se vier uma ação depois dele.
    let mut separator: Option<usize> = None;
    for row in rows {
        match row {
            Row::Separator => {
                if has_action && separator.is_none() {
                    separator = Some(kept.len());
                    kept.push(Row::Separator);
                }
            }
            Row::Item { enabled: false, .. } => {}
            Row::Submenu { enabled: false, .. } => {}
            Row::Submenu { text, enabled, rows } => {
                let (rows, any) = prune(rows);
                if any {
                    kept.push(Row::Submenu { text, enabled, rows });
                    has_action = true;
                    separator = None;
                }
            }
            item @ Row::Item { .. } => {
                kept.push(item);
                has_action = true;
                separator = None;
            }
        }
    }
    if let Some(index) = separator {
        kept.remove(index);
    }
    (kept, has_action)
}

/// Põe as linhas num menu do wx. Cada item de `Action` ganha um id, guardado em `actions`.
fn build(rows: &[Row], actions: &mut Vec<(i32, Action)>, handler: &Rc<dyn Fn(i32)>) -> Menu {
    let menu = Menu::builder().build();
    for row in rows {
        match row {
            Row::Separator => menu.append_separator(),
            Row::Item { action, text, .. } => {
                let id = match action {
                    Action::Autodj(id) => *id,
                    _ => FIRST + actions.len() as i32,
                };
                actions.push((id, *action));
                menu.append(id, text, "", ItemKind::Normal);
            }
            Row::Submenu { text, rows, .. } => {
                let submenu = build(rows, actions, handler);
                menu.append_submenu(submenu, text, "");
            }
        }
    }
    // O Windows entrega a escolha ao menu de cima, e outros sistemas ao do submenu: os dois ouvem.
    let handler = handler.clone();
    menu.on_selected(move |event| handler(event.get_id()));
    menu
}

impl App {
    /// O que a seleção da lista de `tab` e a aba dizem a cada item do menu.
    fn item_menu_facts(&self, tab: usize, paths: &[String]) -> Facts {
        let state = self.state.borrow();
        let Some(found) = state.tabs.get(tab) else { return Facts::default() };
        let playlist = &found.playlist;
        let folder_tab = playlist.is_folder_tab();
        let ids = video_ids(paths);
        let rateable = |rating| ids.iter().any(|id| self.known_rating(id).map(|(known, _)| known) != Some(rating));
        Facts {
            selected: paths.len(),
            folder_tab,
            downloadable_selection: paths.iter().any(|path| source_url(path).is_some()),
            downloadable_playlist: !folder_tab && playlist.items().iter().any(|path| source_url(path).is_some()),
            convertible_selection: paths.iter().any(|path| !is_remote(path) && kind_of(path).is_some()),
            taggable_selection: paths.iter().any(|path| is_taggable(path)),
            library_ready: self.library_ready(),
            youtube_links: paths.iter().any(|path| is_remote(path) && path.to_lowercase().contains("youtube")),
            like_rateable: rateable(Rating::Like),
            dislike_rateable: rateable(Rating::Dislike),
            youtube_tracks: ids.len(),
            single_youtube: paths.len() == 1 && !ids.is_empty(),
            editable_youtube_playlist: !folder_tab && editable_playlist_id(playlist.source_path.as_deref()).is_some(),
        }
    }

    /// Abre o menu de ações da lista de `tab`, no item em foco. Não fala nem muda o foco; o que não vale
    /// agora nem aparece.
    pub(crate) fn show_item_menu(self: &Rc<Self>, tab: usize) {
        let Some(page) = self.page(tab) else { return };
        let paths: Vec<String> = {
            let state = self.state.borrow();
            let items = state.tabs[tab].playlist.items();
            selected_rows(&page.list).iter().filter_map(|row| items.get(*row).cloned()).collect()
        };
        let facts = self.item_menu_facts(tab, &paths);
        let start = crate::autodj::item_menu_start(self, tab);
        let session = crate::autodj::item_menu_session(self, tab);
        let (rows, any) = prune(rows(&facts, &start, &session));
        if !any {
            return;
        }
        let actions = Rc::new(std::cell::RefCell::new(Vec::<(i32, Action)>::new()));
        let app = self.clone();
        let table = actions.clone();
        let handler: Rc<dyn Fn(i32)> = Rc::new(move |id| {
            let action = table.borrow().iter().find(|(other, _)| *other == id).map(|(_, action)| *action);
            if let Some(action) = action {
                app.run_item_action(tab, action, &paths);
            }
        });
        let mut found = Vec::new();
        let mut menu = build(&rows, &mut found, &handler);
        actions.replace(found);
        page.list.popup_menu(&mut menu, None);
    }

    fn run_item_action(self: &Rc<Self>, tab: usize, action: Action, paths: &[String]) {
        match action {
            Action::Command(command) => self.run(command),
            Action::Like => self.rate_selection_on_youtube(paths, Rating::Like),
            Action::Dislike => self.rate_selection_on_youtube(paths, Rating::Dislike),
            Action::AddToYoutubePlaylist => self.add_to_youtube_playlist(paths),
            Action::RemoveFromYoutubePlaylist => self.remove_from_youtube_playlist(tab, paths),
            // Os do KeyTube vêm na ordem "comentários", "detalhes".
            Action::Comments => self.open_video_action(paths, 0),
            Action::Details => self.open_video_action(paths, 1),
            Action::Autodj(id) => {
                crate::autodj::on_item_menu(self, id);
            }
        }
    }

    /// Abre a janela do vídeo do YouTube selecionado: o item `which` de `playlist_actions`.
    fn open_video_action(self: &Rc<Self>, paths: &[String], which: usize) {
        let [path] = paths else { return };
        let actions = crate::yt_details::playlist_actions(self, path);
        if let Some((_, open)) = actions.get(which) {
            open(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: i32, text: &str, enabled: bool) -> MenuEntry {
        MenuEntry { id, text: text.to_owned(), enabled }
    }

    fn start(enabled: bool) -> Vec<MenuEntry> {
        vec![entry(7800, "Reproduzir playlist com AutoDJ", enabled), entry(7801, "AutoDJ desta playlist...", true)]
    }

    fn session() -> Vec<MenuEntry> {
        vec![
            entry(7802, "Trocar próxima faixa", true),
            entry(7803, "Recalcular sequência", false),
            entry(7804, "Adicionar músicas à sessão", true),
            entry(7805, "Pausar preparação", true),
            entry(7806, "Encerrar AutoDJ e manter sequência", true),
        ]
    }

    /// O menu como se lê de cima para baixo: o texto de cada item, "---" nos traços e os submenus com
    /// os itens recuados.
    fn outline(rows: &[Row]) -> Vec<String> {
        let mut lines = Vec::new();
        for row in rows {
            match row {
                Row::Separator => lines.push("---".to_owned()),
                Row::Item { text, .. } => lines.push(text.clone()),
                Row::Submenu { text, rows, .. } => {
                    lines.push(format!("{text} >"));
                    lines.extend(outline(rows).into_iter().map(|line| format!("  {line}")));
                }
            }
        }
        lines
    }

    fn shown(facts: &Facts, start: &[MenuEntry], session: &[MenuEntry]) -> Vec<String> {
        outline(&prune(rows(facts, start, session)).0)
    }

    fn everything() -> Facts {
        Facts {
            selected: 1,
            downloadable_selection: true,
            downloadable_playlist: true,
            convertible_selection: true,
            taggable_selection: true,
            library_ready: true,
            youtube_links: true,
            like_rateable: true,
            dislike_rateable: true,
            youtube_tracks: 1,
            single_youtube: true,
            editable_youtube_playlist: true,
            ..Facts::default()
        }
    }

    #[test]
    fn the_whole_menu_has_the_order_and_the_dashes_of_the_python_one() {
        let expected = [
            "Copiar seleção\tCtrl+C",
            "Copiar caminho da seleção",
            "Colar\tCtrl+V",
            "Colar sem tocar\tCtrl+Shift+V",
            "---",
            "Adicionar à &Fila\tCtrl+Shift+F",
            "Baixar seleção...\tCtrl+Shift+B",
            "Baixar playlist inteira...",
            "Converter seleção...\tCtrl+Shift+K",
            "Editar tags...\tCtrl+I",
            "Reproduzir playlist com AutoDJ",
            "AutoDJ desta playlist...",
            "---",
            "Remover seleção",
            "---",
            "Favoritar ou desfavoritar (Ctrl+D)",
            "Avaliação >",
            "  Sem avaliação",
            "  1 estrela",
            "  2 estrelas",
            "  3 estrelas",
            "  4 estrelas",
            "  5 estrelas",
            "---",
            "Curtir no YouTube Music",
            "Não gostei no YouTube Music",
            "Adicionar à playlist do YouTube Music...",
            "Remover da playlist do YouTube Music",
            "Ver detalhes",
            "Ver comentários",
            "---",
            "Ações do AutoDJ >",
            "  Trocar próxima faixa",
            "  Adicionar músicas à sessão",
            "  Pausar preparação",
            "  Encerrar AutoDJ e manter sequência",
        ];
        // Numa sessão o "Reproduzir playlist com AutoDJ" não vale, e "Recalcular" ainda não tem o que fazer.
        let mut now = expected.map(str::to_owned).to_vec();
        now.retain(|line| line != "Reproduzir playlist com AutoDJ");
        assert_eq!(shown(&everything(), &start(false), &session()), now);
        // Sem sessão, com o AutoDJ ligado, é o menu inteiro menos as ações da sessão.
        let without_session: Vec<String> = expected[..30].iter().map(|line| (*line).to_owned()).collect();
        assert_eq!(shown(&everything(), &start(true), &[]), without_session);
    }

    #[test]
    fn with_nothing_selected_only_pasting_and_the_playlist_settings_remain() {
        let facts = Facts { downloadable_playlist: false, ..Facts::default() };
        assert_eq!(
            shown(&facts, &start(false), &[]),
            ["Colar\tCtrl+V", "Colar sem tocar\tCtrl+Shift+V", "---", "AutoDJ desta playlist..."]
        );
    }

    #[test]
    fn a_folder_has_no_playlist_settings_and_cannot_lose_items() {
        let folder = Facts { selected: 2, folder_tab: true, ..Facts::default() };
        let settings = vec![entry(7801, "AutoDJ desta playlist...", false)];
        assert_eq!(
            shown(&folder, &settings, &[]),
            [
                "Copiar seleção\tCtrl+C",
                "Copiar caminho da seleção",
                "Colar\tCtrl+V",
                "Colar sem tocar\tCtrl+Shift+V",
                "---",
                "Adicionar à &Fila\tCtrl+Shift+F",
            ]
        );
    }

    #[test]
    fn marks_need_the_library_and_a_selection() {
        let ready = Facts { selected: 3, library_ready: true, ..Facts::default() };
        let lines = shown(&ready, &[], &[]);
        assert!(lines.contains(&"Favoritar ou desfavoritar (Ctrl+D)".to_owned()));
        assert!(lines.contains(&"Avaliação >".to_owned()) && lines.contains(&"  5 estrelas".to_owned()));
        let without_library = Facts { selected: 3, ..Facts::default() };
        let lines = shown(&without_library, &[], &[]);
        assert!(!lines.iter().any(|line| line.contains("Favoritar") || line.contains("Avaliação")));
        let without_selection = Facts { library_ready: true, ..Facts::default() };
        assert!(!shown(&without_selection, &[], &[]).iter().any(|line| line.contains("Avaliação")));
    }

    #[test]
    fn youtube_items_follow_what_is_selected_and_the_tab() {
        let one =
            Facts { selected: 1, youtube_links: true, like_rateable: true, youtube_tracks: 1, ..Facts::default() };
        let one = Facts { single_youtube: true, ..one };
        let lines = shown(&one, &[], &[]);
        for text in
            ["Curtir no YouTube Music", "Adicionar à playlist do YouTube Music...", "Ver detalhes", "Ver comentários"]
        {
            assert!(lines.contains(&text.to_owned()), "{text}");
        }
        // Já estava marcado como não gostei, e a aba não é uma playlist da conta.
        assert!(!lines.contains(&"Não gostei no YouTube Music".to_owned()));
        assert!(!lines.contains(&"Remover da playlist do YouTube Music".to_owned()));
        // Vários vídeos: detalhes e comentários são de um só.
        let several = Facts { selected: 2, youtube_tracks: 2, single_youtube: false, ..one };
        let lines = shown(&several, &[], &[]);
        assert!(lines.contains(&"Adicionar à playlist do YouTube Music...".to_owned()));
        assert!(!lines.contains(&"Ver detalhes".to_owned()) && !lines.contains(&"Ver comentários".to_owned()));
    }

    fn item(text: &str, enabled: bool) -> Row {
        Row::Item { action: Action::Command("x"), text: text.to_owned(), enabled }
    }

    #[test]
    fn dashes_only_stay_between_two_actions() {
        let rows = vec![
            Row::Separator,
            item("a", true),
            Row::Separator,
            Row::Separator,
            item("b", false),
            Row::Separator,
            item("c", true),
            Row::Separator,
            item("d", false),
            Row::Separator,
        ];
        let (kept, any) = prune(rows);
        assert!(any);
        assert_eq!(outline(&kept), ["a", "---", "c"]);
    }

    #[test]
    fn a_submenu_without_actions_goes_away_with_its_dash() {
        let submenu = |enabled| Row::Submenu {
            text: "Sub".to_owned(),
            enabled: true,
            rows: vec![item("um", enabled), Row::Separator, item("dois", enabled)],
        };
        let (kept, any) = prune(vec![item("a", true), Row::Separator, submenu(false)]);
        assert!(any);
        assert_eq!(outline(&kept), ["a"]);
        let (kept, _) = prune(vec![item("a", true), Row::Separator, submenu(true)]);
        assert_eq!(outline(&kept), ["a", "---", "Sub >", "  um", "  ---", "  dois"]);
        // Um submenu desligado some mesmo com itens ligados dentro.
        let off = Row::Submenu { text: "Sub".to_owned(), enabled: false, rows: vec![item("um", true)] };
        assert_eq!(prune(vec![off]), (Vec::new(), false));
    }

    #[test]
    fn nothing_available_shows_no_menu() {
        let (kept, any) = prune(vec![item("a", false), Row::Separator, item("b", false)]);
        assert!(kept.is_empty() && !any);
    }
}
