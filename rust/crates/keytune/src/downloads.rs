//! Baixar do YouTube e de podcasts, um item de cada vez.

use std::rc::Rc;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::{podcasts, youtube};

use crate::app::{App, Notice, post, selected_rows};
use crate::dialogs;

/// O endereço a baixar, se a mídia puder ser baixada.
fn source(path: &str) -> Option<String> {
    if let Some(position) = path.find(podcasts::MARK) {
        return Some(path[..position].to_owned());
    }
    youtube_video_id(path).map(|id| format!("https://www.youtube.com/watch?v={id}"))
}

impl App {
    pub fn download_current(self: &Rc<Self>) {
        let player = self.state.borrow().player();
        match player.path {
            None => self.announce(tr("Nenhuma mídia está tocando no momento."), Notice::Errors),
            Some(_) if player.live => {
                self.announce(tr("Não é possível baixar uma transmissão ao vivo."), Notice::Errors);
            }
            Some(path) if !keytune_core::media::is_remote(&path) => {
                self.announce(tr("Esta mídia já está no seu computador."), Notice::Errors);
            }
            Some(path) => self.download(vec![path]),
        }
    }

    pub fn download_items(self: &Rc<Self>, only_selection: bool) {
        let tab = self.playlist_tab();
        let Some(page) = self.page(tab) else { return };
        let paths: Vec<String> = {
            let state = self.state.borrow();
            let items = state.tabs[tab].playlist.items();
            if only_selection {
                selected_rows(&page.list).into_iter().filter_map(|row| items.get(row).cloned()).collect()
            } else {
                items.to_vec()
            }
        };
        if paths.is_empty() {
            let text = if only_selection {
                "Nenhum item selecionado para baixar."
            } else {
                "Esta aba não tem uma playlist para baixar."
            };
            self.announce(tr(text), Notice::Errors);
            return;
        }
        self.download(paths);
    }

    fn download(self: &Rc<Self>, paths: Vec<String>) {
        if let Some(stop) = &*self.downloading.borrow() {
            let question = format!("{}\n\n{}", tr("Download em andamento."), tr("Deseja cancelar o download?"));
            if dialogs::confirm(&self.ui.frame, &tr("Baixar mídia"), &question) {
                stop.cancel();
            }
            return;
        }
        let links: Vec<String> = paths.iter().filter_map(|path| source(path)).collect();
        if links.is_empty() {
            let text = "Nada para baixar: a seleção só tem arquivos do computador, rádios ou endereços de playlists.";
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let (known, video) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            (settings.text("download_directory").to_owned(), settings.text("download_kind") == "video")
        };
        let Some(folder) = dialogs::choose_folder(&self.ui.frame, &tr("Escolha a pasta de download"), &known) else {
            return;
        };
        self.set_setting("download_directory", folder.clone());
        let total = links.len();
        let text = if total == 1 {
            tr("Iniciando o download.")
        } else {
            tr!("Iniciando o download de {count} itens.", count = total)
        };
        self.announce(text, Notice::Progress);
        self.status(&tr("Baixando..."));
        let stop = youtube::Stop::default();
        self.downloading.replace(Some(stop.clone()));
        let target = folder.clone();
        let work = move || {
            let mut done = Vec::new();
            let mut error = String::new();
            for (index, link) in links.iter().enumerate() {
                let mut last = -1;
                let progress = |percent: i64| {
                    if percent != last {
                        last = percent;
                        post(move |app| {
                            app.status(&if total == 1 {
                                tr!("Baixando... {percent}%", percent = percent)
                            } else {
                                tr!(
                                    "Baixando {index} de {total}... {percent}%",
                                    index = index + 1,
                                    total = total,
                                    percent = percent
                                )
                            });
                        });
                    }
                };
                match youtube::download(link, &target, video, &stop, progress) {
                    Ok(name) => done.push(name),
                    Err(_) if stop.is_cancelled() => break,
                    Err(detail) => error = detail.to_string(),
                }
            }
            (done, error, stop.is_cancelled())
        };
        self.in_background("download", work, move |app, (done, error, cancelled)| {
            app.downloading.replace(None);
            let count = done.len();
            let (text, notice) = match (count, total) {
                _ if cancelled => (tr("Download cancelado."), Notice::Confirmations),
                (0, 1) => (tr!("Não foi possível baixar a mídia: {reason}", reason = error), Notice::Errors),
                (0, _) => {
                    let text = "Não foi possível baixar nenhum dos {total} itens: {reason}";
                    let text = tr(text).replace("{total}", &total.to_string()).replace("{reason}", &error);
                    (text, Notice::Errors)
                }
                (_, 1) => (tr!("Download concluído: {name}.", name = done[0]), Notice::Downloads),
                _ if count < total => {
                    let text = tr!(
                        "Download concluído: {done} de {total} itens em {folder}. {failed} falharam.",
                        done = count,
                        total = total,
                        folder = folder,
                        failed = total - count
                    );
                    (text, Notice::Downloads)
                }
                _ => {
                    let text = tr!("Download concluído: {done} itens em {folder}.", done = count, folder = folder);
                    (text, Notice::Downloads)
                }
            };
            app.status(&text);
            app.announce(text, notice);
        });
    }
}
