//! Baixar do YouTube e de podcasts, um item de cada vez.

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::{podcasts, youtube};
use keytune_tasks::download::{Choice, Item, existing_stems, folder_name, stems};
use keytune_tasks::ffmpeg::{self, Ffmpeg};
use serde_json::Value;

use crate::app::{App, Notice, post};
use crate::dialogs;
use crate::form::{self, Field, Form, Group, Question, check};
use crate::sounds::Sound;
use crate::tasks::{self, Chosen};

pub const OPTIONS: &[Group] = &[Group {
    title: "Opções de download",
    fields: &[
        Field::Choice {
            key: "download_kind",
            label: "&O que baixar",
            help: "Só o áudio ou o vídeo completo.",
            options: tasks::download_kinds,
        },
        tasks::AUDIO_QUALITY,
        tasks::SAMPLE_RATE,
        tasks::VIDEO_QUALITY,
        tasks::DOWNLOAD_FOLDER,
        check("download_number_playlist", "Numerar na ordem da playlist", ""),
        check(
            "download_always_ask",
            "Sempre &mostrar este diálogo ao baixar",
            "Desmarcado, o download começa direto com as opções da guia Download das Preferências, sem perguntar.",
        ),
    ],
}];

fn refresh(form: &Form) {
    let video = form.value("download_kind") == "video";
    let quality = form.value("download_audio_quality");
    form.enable("download_audio_quality", !video);
    form.enable("download_sample_rate", !video && Choice::resamples(quality.as_str().unwrap_or_default()));
    form.enable("download_video_quality", video);
}

/// Como em [`refresh`], numa seleção solta, que não tem ordem para numerar.
fn refresh_loose(form: &Form) {
    refresh(form);
    form.enable("download_number_playlist", false);
}

/// Downloads/KeyTune, enquanto a pessoa não escolher outra.
pub(crate) fn default_folder() -> String {
    let home = std::env::home_dir().unwrap_or_default();
    home.join("Downloads").join("KeyTune").to_string_lossy().into_owned()
}

/// O endereço a baixar, se a mídia puder ser baixada.
fn source(path: &str) -> Option<String> {
    if let Some(position) = path.find(podcasts::MARK) {
        return Some(path[..position].to_owned());
    }
    youtube_video_id(path).map(|id| format!("https://www.youtube.com/watch?v={id}"))
}

impl App {
    /// Ctrl+Shift+B: a seleção, com o foco na lista; senão, o que toca.
    pub fn download_focused(self: &Rc<Self>) {
        if self.is_list_focused() { self.download_selection() } else { self.download_current() }
    }

    pub fn download_current(self: &Rc<Self>) {
        if self.offer_to_cancel_download() {
            return;
        }
        let player = self.state.borrow().player();
        match player.path {
            None => self.announce(tr("Nenhuma mídia está tocando no momento."), Notice::Errors),
            Some(_) if player.live => {
                self.announce(tr("Não é possível baixar uma transmissão ao vivo."), Notice::Errors);
            }
            Some(path) if !keytune_core::media::is_remote(&path) => {
                self.announce(tr("Esta mídia já está no seu computador."), Notice::Errors);
            }
            Some(_) => self.download(self.chosen_in_player(), None),
        }
    }

    pub fn download_selection(self: &Rc<Self>) {
        let chosen = self.chosen_in_list();
        if chosen.is_empty() && self.downloading.borrow().is_none() {
            self.announce(tr("Nenhum item selecionado para baixar."), Notice::Errors);
            return;
        }
        self.download(chosen, None);
    }

    /// A playlist inteira, numa pasta com o nome dela.
    pub fn download_playlist(self: &Rc<Self>) {
        let (title, chosen) = {
            let state = self.state.borrow();
            let playlist = &state.tabs[self.playlist_tab()].playlist;
            let entries = playlist.items().iter().zip(playlist.labels()).enumerate();
            let chosen: Vec<Chosen> = entries
                .map(|(row, (path, label))| Chosen { path: path.clone(), label: label.clone(), position: row + 1 })
                .collect();
            (playlist.title.clone(), chosen)
        };
        if chosen.is_empty() {
            self.announce(tr("Esta aba não tem uma playlist para baixar."), Notice::Errors);
            return;
        }
        self.download(chosen, Some(title));
    }

    /// Com um download em curso, pergunta se é para parar. `true` se havia um.
    fn offer_to_cancel_download(&self) -> bool {
        let Some(stop) = self.downloading.borrow().clone() else { return false };
        let question = format!("{}\n\n{}", tr("Download em andamento."), tr("Deseja cancelar o download?"));
        if dialogs::confirm(&self.ui.frame, &tr("Baixar mídia"), &question) {
            stop.cancel();
        }
        true
    }

    /// Mostra as opções, se a pessoa não as dispensou. `None` se ela desistir.
    fn ask_download_options(&self, intro: String, whole_playlist: bool) -> Option<(Choice, String)> {
        let mut show = self.state.borrow().settings.bool("download_always_ask");
        loop {
            if show {
                let settings = self.state.borrow().settings.clone();
                let read = |key: &str| match settings.value(key) {
                    Value::String(folder) if key == "download_directory" && folder.is_empty() => {
                        default_folder().into()
                    }
                    value => value.clone(),
                };
                let question = Question {
                    title: tr("Baixar mídia"),
                    intro: intro.clone(),
                    groups: OPTIONS,
                    confirm: tr("&Baixar"),
                    refresh: if whole_playlist { refresh } else { refresh_loose },
                };
                for (key, value) in form::ask(&self.ui.frame, &question, &read)? {
                    // A pasta padrão fica vazia no arquivo: vale para outro computador também.
                    let value =
                        if key == "download_directory" && value == default_folder() { "".into() } else { value };
                    self.state.borrow_mut().settings.set(key, value);
                }
                self.save_settings();
            }
            let state = self.state.borrow();
            let settings = &state.settings;
            let folder = match settings.text("download_directory") {
                "" => default_folder(),
                folder => folder.to_owned(),
            };
            if Path::new(&folder).is_absolute() {
                let choice = Choice {
                    video: settings.text("download_kind") == "video",
                    audio_quality: settings.text("download_audio_quality").to_owned(),
                    video_quality: settings.text("download_video_quality").to_owned(),
                    sample_rate: settings.int("download_sample_rate"),
                };
                return Some((choice, folder));
            }
            drop(state);
            let text = tr("Escolha uma pasta de destino para o download.");
            dialogs::warn(&self.ui.frame, &tr("Baixar mídia"), &text);
            show = true;
        }
    }

    /// Se é para instalar o FFmpeg antes. `None` para não baixar.
    fn ask_ffmpeg_for_download(&self, choice: &Choice) -> Option<bool> {
        if !choice.needs_ffmpeg() || Ffmpeg::find(&self.storage).is_some() {
            return Some(false);
        }
        if !ffmpeg::can_install() {
            let text = "O FFmpeg não foi encontrado. O download seguirá na qualidade original, sem conversão.";
            self.announce(tr(text), Notice::Errors);
            return Some(false);
        }
        let what = tr(if choice.video { "unir o vídeo e o áudio" } else { "converter o áudio" });
        let text = "Para {what} o KeyTune precisa do FFmpeg, que não foi encontrado. Ele será baixado das versões oficiais (cerca de {size} MB) e guardado na pasta de recursos do KeyTune.\n\nSim: instalar o FFmpeg e baixar.\nNão: baixar agora na qualidade original, sem conversão.\nCancelar: não baixar.";
        let text = tr!(text, what = what, size = ffmpeg::DOWNLOAD_MB);
        dialogs::confirm_or_cancel(&self.ui.frame, &tr("FFmpeg necessário"), &text)
    }

    /// `playlist`: o nome da playlist inteira que está sendo baixada.
    fn download(self: &Rc<Self>, chosen: Vec<Chosen>, playlist: Option<String>) {
        if self.offer_to_cancel_download() {
            return;
        }
        let size = chosen.len();
        let mut seen = std::collections::HashSet::new();
        let items: Vec<Item> = chosen
            .into_iter()
            .filter_map(|item| Some(Item { url: source(&item.path)?, title: item.label, position: item.position }))
            .filter(|item| seen.insert(item.url.clone()))
            .collect();
        if items.is_empty() {
            let text = "Nada para baixar: a seleção só tem arquivos do computador, rádios ou endereços de playlists.";
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let intro = match items.as_slice() {
            [item] => tr!("Baixar “{title}”", title = item.title),
            items => tr!("Baixar {count} itens", count = items.len()),
        };
        let Some((choice, base)) = self.ask_download_options(intro, playlist.is_some()) else { return };
        let folder = match &playlist {
            Some(title) => Path::new(&base).join(folder_name(title)).to_string_lossy().into_owned(),
            None => base,
        };
        if items.len() > 1 {
            let question = tr!("Baixar {count} itens para a pasta:", count = items.len());
            if !dialogs::confirm(&self.ui.frame, &tr("Baixar mídia"), &format!("{question}\n{folder}")) {
                return;
            }
        }
        let Some(install) = self.ask_ffmpeg_for_download(&choice) else { return };
        let numbered = playlist.is_some() && self.state.borrow().settings.bool("download_number_playlist");
        let numbered = numbered.then_some(size);
        let total = items.len();
        let text = if total == 1 {
            tr("Iniciando o download.")
        } else {
            tr!("Iniciando o download de {count} itens.", count = total)
        };
        self.announce(text, Notice::Progress);
        self.status(&tr("Baixando..."));
        let stop = youtube::Stop::default();
        self.downloading.replace(Some(stop.clone()));
        let (target, storage, account) = (folder.clone(), self.storage.clone(), self.account());
        let work = move || {
            let mut done = Vec::new();
            let mut failures: Vec<(String, String)> = Vec::new();
            let ffmpeg = tasks::prepare_ffmpeg(&storage, install, &stop);
            let names = stems(&items, numbered, existing_stems(Path::new(&target)));
            for (index, (item, stem)) in items.iter().zip(&names).enumerate() {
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
                let result = ffmpeg.as_ref().map_err(Clone::clone).and_then(|ffmpeg| {
                    let arguments = choice.arguments(ffmpeg.as_ref());
                    let wanted = youtube::Download {
                        link: &item.url,
                        folder: &target,
                        stem,
                        arguments: &arguments,
                        account: account.as_deref(),
                    };
                    youtube::download(&wanted, &stop, progress).map_err(|error| error.to_string())
                });
                match result {
                    Ok(name) => done.push(name),
                    Err(_) if stop.is_cancelled() => break,
                    Err(detail) => failures.push((item.title.clone(), detail)),
                }
            }
            let reduced = choice.needs_ffmpeg() && matches!(ffmpeg, Ok(None));
            (done, failures, stop.is_cancelled(), reduced)
        };
        self.in_background("download", work, move |app, (done, failures, cancelled, reduced)| {
            app.downloading.replace(None);
            let error = failures.first().map(|(_, reason)| reason.clone()).unwrap_or_default();
            let count = done.len();
            let (mut text, notice) = match (count, total) {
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
            if reduced && count > 0 && !cancelled {
                let note = tr("Sem o FFmpeg, o arquivo foi baixado na qualidade original, sem conversão.");
                text = format!("{text} {note}");
            }
            match notice {
                Notice::Downloads => app.play_sound(Sound::DownloadDone),
                Notice::Errors => app.play_sound(Sound::Failure),
                _ => Duration::ZERO,
            };
            app.status(&text);
            app.announce(text, notice);
            if total > 1 {
                tasks::offer_failures(app, &tr("Falhas no download"), &failures);
            }
        });
    }
}
