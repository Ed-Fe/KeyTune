//! Abrir arquivos, pastas e playlists. A leitura do disco é em outra thread.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;

use keytune_core::i18n::{fill, tr, trn};
use keytune_core::media::{M3u, collect_media, is_audio, is_media, is_playlist, is_remote, read_m3u, write_m3u};
use keytune_core::paths::{basename, file_stem};
use keytune_core::playlist::{AutoDjOverrides, build_title};
use keytune_core::tr;

use crate::app::{App, Attempt, Notice, post};
use crate::dialogs;

thread_local! {
    /// Quantas leituras em andamento vão pôr itens na playlist que já está aberta.
    static ADDING: Cell<usize> = const { Cell::new(0) };
}

/// Se ainda estão chegando itens para a playlist à vista: uma sessão AutoDJ feita agora
/// sairia incompleta. Uma leitura que abre aba nova não conta.
pub fn adding_to_playlist() -> bool {
    ADDING.with(|adding| adding.get() > 0)
}

fn count_adding(mode: OpenMode, up: bool) -> bool {
    let counts = mode != OpenMode::Play;
    if counts {
        ADDING.with(|adding| adding.set(if up { adding.get() + 1 } else { adding.get().saturating_sub(1) }));
    }
    counts
}

/// O que a leitura encontrou.
struct Opened {
    items: Vec<(String, Option<String>)>,
    title: Option<String>,
    source: Option<String>,
    autodj: AutoDjOverrides,
    /// Se veio de uma pasta inteira.
    from_folder: bool,
    /// O que dizer quando a aba nova abre, no lugar da descrição de sempre.
    announcement: Option<String>,
}

/// Lê o que a pessoa escolheu: uma playlist, arquivos e pastas inteiras.
fn read_sources(paths: Vec<String>) -> Result<Opened, String> {
    let remote_playlists = paths.iter().filter(|path| is_playlist(path) && is_remote(path)).count();
    if remote_playlists > 0 {
        let [source] = paths.as_slice() else {
            return Err(tr("A área de transferência contém playlists misturadas com múltiplos itens. Use apenas mídias ou links."));
        };
        let M3u { items, autodj } = crate::remote_playlist::read(source)?;
        return Ok(Opened {
            items,
            title: Some(crate::remote_playlist::display_name(source)),
            source: Some(source.trim().to_owned()),
            autodj: autodj.as_deref().map(AutoDjOverrides::from_m3u).unwrap_or_default(),
            from_folder: false,
            announcement: None,
        });
    }
    let playlists: Vec<&String> = paths.iter().filter(|path| is_playlist(path) && !is_remote(path)).collect();
    match playlists.as_slice() {
        [] => {}
        [playlist] if paths.len() == 1 => {
            let M3u { items, autodj } = read_m3u(Path::new(playlist)).map_err(|error| error.to_string())?;
            let title = file_stem(basename(playlist)).to_owned();
            return Ok(Opened {
                items,
                title: Some(title),
                source: Some((*playlist).clone()),
                autodj: autodj.as_deref().map(AutoDjOverrides::from_m3u).unwrap_or_default(),
                from_folder: false,
                announcement: None,
            });
        }
        [_] => return Err(tr("Selecione uma única playlist ou apenas arquivos de mídia.")),
        _ => return Err(tr("Selecione apenas uma playlist por vez.")),
    }
    let mut items = Vec::new();
    let from_folder = paths.iter().any(|path| Path::new(path).is_dir());
    for path in paths {
        if is_remote(&path) || (is_media(&path) && !Path::new(&path).is_dir()) {
            items.push((path, None));
        } else if Path::new(&path).is_dir() {
            let found = collect_media(Path::new(&path)).map_err(|error| error.to_string())?;
            items.extend(found.into_iter().map(|path| (path, None)));
        }
    }
    Ok(Opened {
        items,
        title: None,
        source: None,
        autodj: AutoDjOverrides::default(),
        from_folder,
        announcement: None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// Numa aba vazia ou nova, e toca.
    Play,
    /// No fim da playlist à vista, tocando o primeiro.
    Here,
    /// Na aba Fora da playlist, se a preferência deixar; senão, como `Here`.
    Alone,
    /// No fim da playlist à vista, sem tocar.
    Append,
}

impl App {
    pub fn open_paths(self: &Rc<Self>, paths: Vec<String>, mode: OpenMode) {
        if paths.is_empty() {
            return;
        }
        // O link de uma playlist do YouTube abre as faixas dela numa aba, como na versão em Python.
        if let [path] = paths.as_slice()
            && let Some(id) = crate::yt_playlist_link::wanted_id(path, mode)
        {
            self.open_youtube_playlist(id);
            return;
        }
        if paths.iter().any(|path| Path::new(path).is_dir()) {
            self.announce(tr("Carregando itens da pasta..."), Notice::Progress);
        }
        if let [path] = paths.as_slice()
            && is_playlist(path)
            && (is_remote(path) || Path::new(path).is_file())
        {
            let title = if is_remote(path) {
                crate::remote_playlist::display_name(path)
            } else {
                file_stem(basename(path)).to_owned()
            };
            self.announce(tr!("Carregando playlist: {title}.", title = title), Notice::Navigation);
        }
        count_adding(mode, true);
        let spawned = thread::Builder::new().name("keytune-arquivos".into()).spawn(move || {
            let opened = read_sources(paths);
            post(move |app| {
                count_adding(mode, false);
                app.finish_open(opened, mode);
            });
        });
        if let Err(error) = spawned {
            count_adding(mode, false);
            self.announce(error.to_string(), Notice::Errors);
        }
    }

    /// Abre numa aba nova, e toca, uma playlist que já foi lida: as faixas, o nome e a origem dela.
    pub(crate) fn open_prepared_playlist(
        self: &Rc<Self>,
        items: Vec<(String, Option<String>)>,
        title: String,
        source: String,
        announcement: String,
    ) {
        let opened = Opened {
            items,
            title: Some(title),
            source: Some(source),
            autodj: AutoDjOverrides::default(),
            from_folder: false,
            announcement: Some(announcement),
        };
        self.finish_open(Ok(opened), OpenMode::Play);
    }

    fn finish_open(self: &Rc<Self>, opened: Result<Opened, String>, mode: OpenMode) {
        let opened = match opened {
            Ok(opened) if opened.items.is_empty() => {
                self.announce(tr("Nenhuma mídia compatível para adicionar."), Notice::Errors);
                return;
            }
            Ok(opened) => opened,
            Err(message) => {
                self.announce(message, Notice::Errors);
                return;
            }
        };
        self.remember_recent(&opened);
        let known =
            opened.items.iter().map(|(path, label)| (path.clone(), label.clone().unwrap_or_default())).collect();
        self.register_in_library(known);
        // Numa sessão AutoDJ a música aberta ou colada vira candidata, e não troca o que toca.
        let into_current = matches!(mode, OpenMode::Here | OpenMode::Append);
        if into_current && opened.source.is_none() && crate::autodj::absorb(self, &opened.items) {
            return;
        }
        let has_items = !self.state.borrow().tabs[self.playlist_tab()].playlist.is_empty();
        let is_media = opened.source.is_none();
        // Uma pasta aberta de fora ganha uma playlist dela.
        let loose = is_media && !opened.from_folder;
        match mode {
            OpenMode::Append => self.append_items(opened.items),
            OpenMode::Alone if loose && self.can_play_alone(&opened.items) => self.play_alone(opened.items),
            OpenMode::Alone if loose && has_items => self.play_here(opened.items),
            OpenMode::Here if is_media && has_items => self.play_here(opened.items),
            _ => {
                let tab = self.empty_tab();
                {
                    let mut state = self.state.borrow_mut();
                    let playlist = &mut state.tabs[tab].playlist;
                    let paths: Vec<String> = opened.items.iter().map(|(path, _)| path.clone()).collect();
                    let labels = opened.items.into_iter().map(|(_, label)| label.unwrap_or_default()).collect();
                    playlist.title = opened.title.unwrap_or_else(|| build_title(&paths));
                    playlist.set_items(paths, Some(labels), Some(0));
                    playlist.source_path = opened.source;
                    playlist.autodj = opened.autodj;
                }
                self.refresh_tab_title(tab);
                self.show_tab(tab, false);
                let announcement = opened.announcement.or_else(|| Some(crate::commands::describe_tab(&self.state.borrow(), tab)));
                let start_ms = self.resume_position(tab);
                self.play_current(tab, start_ms, false, Attempt { announcement, ..Attempt::default() });
            }
        }
    }

    /// Com a imagem ligada, um vídeo precisa da aba à vista para aparecer.
    fn can_play_alone(&self, items: &[(String, Option<String>)]) -> bool {
        let state = self.state.borrow();
        let settings = &state.settings;
        settings.bool("play_opened_files_alone")
            && (settings.bool("disable_video_output") || items.iter().all(|(path, _)| is_audio(path)))
    }

    /// Toca numa aba à parte, trocada a cada vez. A aba à vista e o foco ficam onde estão.
    fn play_alone(self: &Rc<Self>, items: Vec<(String, Option<String>)>) {
        let found = self.state.borrow().tabs.iter().position(|tab| tab.playlist.standalone_tab);
        let tab = found.unwrap_or_else(|| self.add_tab());
        {
            let mut state = self.state.borrow_mut();
            let playlist = &mut state.tabs[tab].playlist;
            let (paths, labels): (Vec<_>, Vec<_>) = items.into_iter().unzip();
            let labels = labels.into_iter().map(Option::unwrap_or_default).collect();
            // Toca o que foi aberto e para, seja qual for o padrão das playlists novas.
            playlist.set_shuffle(false);
            playlist.set_repeat_mode("off");
            playlist.set_items(paths, Some(labels), Some(0));
            playlist.title = tr("Fora da playlist");
            playlist.source_path = None;
            playlist.standalone_tab = true;
        }
        self.refresh_tab_title(tab);
        self.refresh_list(tab);
        self.play_item(tab, 0);
    }

    /// Põe no fim da playlist à vista e toca o primeiro.
    fn play_here(self: &Rc<Self>, items: Vec<(String, Option<String>)>) {
        let tab = self.playlist_tab();
        let row = {
            let mut state = self.state.borrow_mut();
            let playlist = &mut state.tabs[tab].playlist;
            let first = items[0].0.clone();
            let added = playlist.append(items);
            playlist.index_of(added.first().unwrap_or(&first))
        };
        self.refresh_list(tab);
        if let Some(row) = row {
            self.play_item(tab, row);
        }
    }

    fn append_items(&self, items: Vec<(String, Option<String>)>) {
        let tab = self.playlist_tab();
        let (added, title) = {
            let mut state = self.state.borrow_mut();
            let playlist = &mut state.tabs[tab].playlist;
            (playlist.append(items).len(), playlist.title.clone())
        };
        self.refresh_list(tab);
        if added == 0 {
            self.announce(tr!("Os itens já estavam em {title}.", title = title), Notice::Errors);
            return;
        }
        let text = trn(
            "{count} item adicionado a {title}, sem tocar.",
            "{count} itens adicionados a {title}, sem tocar.",
            added as i64,
        );
        self.announce(fill(&text, &[("count", &added.to_string()), ("title", &title)]), Notice::Confirmations);
    }

    fn remember_recent(&self, opened: &Opened) {
        {
            let mut state = self.state.borrow_mut();
            if let Some(source) = &opened.source {
                state.settings.push_recent("recent_playlists", source);
            } else if let [(path, _)] = opened.items.as_slice() {
                state.settings.push_recent("recent_media_files", path);
            }
            let first = opened.source.as_ref().or(opened.items.first().map(|(path, _)| path));
            let remember = state.settings.bool("remember_last_folder");
            if let Some(folder) =
                first.filter(|_| remember).filter(|path| !is_remote(path)).and_then(|path| Path::new(path).parent())
            {
                state.settings.set("last_open_dir", folder.to_string_lossy().into_owned());
            }
        }
        self.save_settings();
    }

    pub fn choose_files(self: &Rc<Self>, mode: OpenMode) {
        let folder = self.state.borrow().settings.text("last_open_dir").to_owned();
        let message = match mode {
            OpenMode::Append => tr("Escolha os arquivos para abrir sem tocar"),
            _ => tr("Escolha um ou mais arquivos de mídia ou uma playlist"),
        };
        let paths = dialogs::open_files(&self.ui.frame, &message, &folder);
        self.open_paths(paths, mode);
    }

    pub fn save_playlist(&self) {
        let tab = self.playlist_tab();
        let (title, items, folder, autodj) = {
            let state = self.state.borrow();
            let playlist = &state.tabs[tab].playlist;
            let items: Vec<(String, String)> =
                playlist.items().iter().cloned().zip(playlist.labels().iter().cloned()).collect();
            (playlist.title.clone(), items, state.settings.text("last_open_dir").to_owned(), playlist.autodj.to_m3u())
        };
        if items.is_empty() {
            self.announce(tr("A playlist atual está vazia."), Notice::Errors);
            return;
        }
        let Some(path) = dialogs::save_playlist(&self.ui.frame, &folder, &title) else { return };
        let path = if is_playlist(&path) { path } else { format!("{path}.m3u8") };
        let _ = thread::Builder::new().name("keytune-salvar".into()).spawn(move || {
            let pairs = items.iter().map(|(item, label)| (item.as_str(), label.as_str()));
            let result = write_m3u(&PathBuf::from(&path), pairs, autodj.as_deref());
            post(move |app| match result {
                Ok(()) => {
                    let title = file_stem(basename(&path)).to_owned();
                    {
                        let mut state = app.state.borrow_mut();
                        if let Some(tab) = state.tabs.get_mut(tab) {
                            tab.playlist.title = title.clone();
                            tab.playlist.source_path = Some(path.clone());
                        }
                        state.settings.push_recent("recent_playlists", &path);
                    }
                    app.save_settings();
                    app.refresh_tab_title(tab);
                    app.announce(tr!("Playlist salva: {title}.", title = title), Notice::Confirmations);
                    app.status(&tr!("Playlist salva em {path}", path = path));
                }
                Err(error) => {
                    app.announce(error.to_string(), Notice::Errors);
                }
            });
        });
    }

    /// Escolhe um item recente e abre.
    pub fn open_recent(self: &Rc<Self>, key: &'static str, title: &str) {
        let paths = self.state.borrow().settings.list(key);
        if paths.is_empty() {
            let text = match key {
                "recent_folders" => "Nenhuma pasta recente.",
                "recent_playlists" => "Nenhuma playlist recente.",
                _ => "Nenhum arquivo recente.",
            };
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let names: Vec<String> = paths.iter().map(|path| basename(path).to_owned()).collect();
        let Some(index) = dialogs::choose(&self.ui.frame, &tr(title), &format!("{}:", tr(title)), &names, 0) else {
            return;
        };
        let path = paths[index].clone();
        if !is_remote(&path) && !Path::new(&path).exists() {
            self.announce(tr("O item recente selecionado não está mais disponível."), Notice::Errors);
            return;
        }
        if key == "recent_folders" {
            return self.show_explorer(Some(path), true);
        }
        self.open_paths(vec![path], OpenMode::Here);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_reads_that_fill_the_open_playlist_make_a_session_wait() {
        assert!(!adding_to_playlist());
        // Abrir numa aba nova não mexe na playlist à vista.
        assert!(!count_adding(OpenMode::Play, true));
        assert!(!adding_to_playlist());
        assert!(count_adding(OpenMode::Append, true));
        assert!(count_adding(OpenMode::Here, true));
        assert!(adding_to_playlist());
        count_adding(OpenMode::Append, false);
        assert!(adding_to_playlist());
        count_adding(OpenMode::Here, false);
        assert!(!adding_to_playlist());
        // Uma conta a mais para baixo não passa de zero.
        count_adding(OpenMode::Here, false);
        assert!(!adding_to_playlist());
    }
}
