//! Baixar do YouTube, de outros sites e de podcasts (`frames/download.py` do Python).
//!
//! Os itens de uma fila são baixados três de cada vez. Cada um recebe a pasta e o
//! nome antes de a fila começar, para dois downloads nunca disputarem um arquivo.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use keytune_core::i18n::tr;
use keytune_core::media::is_remote;
use keytune_core::tr;
use keytune_net::youtube::{self, Download, Downloaded, Progress, Stop};
use keytune_tasks::download::{self, Choice, Item, common_folder, existing_stems, folder_name, source_url};
use keytune_tasks::ffmpeg::{self, Ffmpeg};
use keytune_tasks::names::Rules;
use serde_json::Value;

use crate::app::{App, Notice, post};
use crate::background::Release;
use crate::dialogs;
use crate::download_dialog;
use crate::form::{Field, Form, Group};
use crate::online::Kind;
use crate::sounds::Sound;
use crate::task_progress::{self, Queue};
use crate::tasks::{self, Chosen};

/// Itens de uma fila baixados ao mesmo tempo. Cada item gasta alguns segundos
/// fixos (abrir o yt-dlp, resolver o endereço) que a conexão não acelera; com
/// mais do que isto o YouTube passa a recusar os pedidos.
const PARALLEL_DOWNLOADS: usize = 3;

/// As opções do download. O nome do arquivo e a pergunta de sempre mostrar a
/// janela ficam no diálogo (`download_dialog`).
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
    ],
}];

fn refresh(form: &Form) {
    let video = form.value("download_kind") == "video";
    let quality = form.value("download_audio_quality");
    form.enable("download_audio_quality", !video);
    form.enable("download_sample_rate", !video && Choice::resamples(quality.as_str().unwrap_or_default()));
    form.enable("download_video_quality", video);
}

/// Downloads/KeyTune, enquanto a pessoa não escolher outra.
pub(crate) fn default_folder() -> String {
    let home = std::env::home_dir().unwrap_or_default();
    home.join("Downloads").join("KeyTune").to_string_lossy().into_owned()
}

/// O que a barra e a pergunta de cancelar dizem do download em curso.
fn status_text(queue: &Queue, percent: i64) -> String {
    if queue.total > 1 {
        tr!("Baixando {index} de {total}... {percent}%", index = queue.index, total = queue.total, percent = percent)
    } else {
        tr!("Baixando... {percent}%", percent = percent)
    }
}

fn state_text(queue: &Queue) -> String {
    if queue.total > 1 {
        tr!("Download em andamento: item {index} de {total}.", index = queue.index, total = queue.total)
    } else if let Some(percent) = queue.percent {
        tr!("Download em andamento: {percent}%.", percent = percent)
    } else {
        tr("Download em andamento.")
    }
}

thread_local! {
    static RUNNING: RefCell<Option<Queue>> = const { RefCell::new(None) };
}

fn with_running<R>(change: impl FnOnce(&mut Queue) -> R) -> Option<R> {
    RUNNING.with(|running| running.borrow_mut().as_mut().map(change))
}

/// O item `position` começou.
fn item_started(app: &App, position: usize) {
    let Some((total, overall)) = with_running(|queue| (queue.total, queue.start_item(position))) else { return };
    task_progress::set(task_progress::DOWNLOAD, overall);
    if total > 1 {
        app.status(&tr!("Baixando {index} de {total}...", index = position, total = total));
    }
}

fn show_percent(app: &App, percent: i64) {
    let shown = with_running(|queue| {
        queue.advance(percent, Instant::now()).then(|| (status_text(queue, percent), queue.overall(percent)))
    });
    if let Some(Some((text, overall))) = shown {
        app.status(&text);
        task_progress::set(task_progress::DOWNLOAD, Some(overall));
    }
}

fn show_processing(app: &App) {
    if let Some(overall) = with_running(|queue| queue.overall(100)) {
        app.status(&tr("Processando o arquivo..."));
        task_progress::set(task_progress::DOWNLOAD, Some(overall));
    }
}

/// O download acabou, bem ou mal: nada mais está em andamento, a barra some e as atualizações
/// atrasadas deixam de valer.
fn download_ended(app: &App) {
    app.downloading.replace(None);
    RUNNING.with(|running| running.borrow_mut().take());
    task_progress::clear(task_progress::DOWNLOAD);
}

/// Se a playlist veio do YouTube Music: os rótulos dela são "artista — título".
fn is_music_source(source: Option<&str>) -> bool {
    let Some(source) = source else { return false };
    let source = source.trim();
    let Some(rest) = source.get(..10).filter(|start| start.eq_ignore_ascii_case("ytmusic://")).map(|_| &source[10..])
    else {
        return false;
    };
    let (kind, id) = rest.split_once('/').unwrap_or((rest, ""));
    matches!(kind.to_lowercase().as_str(), "playlist" | "mix") && !id.trim_matches('/').is_empty()
}

/// O item de uma mídia escolhida. Só nas playlists do YouTube Music o rótulo traz artista e título.
fn item_of(chosen: &Chosen, size: usize, playlist: &str, music: bool) -> Item {
    let (artist, title) = match chosen.label.split_once(" — ") {
        Some((artist, title)) if music => (artist.to_owned(), title.to_owned()),
        _ => (String::new(), String::new()),
    };
    Item {
        url: chosen.path.clone(),
        title: chosen.label.clone(),
        position: chosen.position,
        playlist_size: size,
        playlist: playlist.to_owned(),
        artist,
        name_title: title,
        ..Item::default()
    }
}

/// O que o download entregou, para o resumo.
#[derive(Debug, Default)]
struct Outcome {
    /// Os arquivos, na ordem dos itens.
    done: Vec<Downloaded>,
    /// O nome e o motivo de cada item que falhou.
    failures: Vec<(String, String)>,
    cancelled: bool,
    /// Sem o FFmpeg, o que foi pedido não saiu por inteiro.
    reduced: bool,
    /// O motivo de nem a fila ter começado.
    fatal: Option<String>,
}

/// O que dizer, e como, quando o download acaba.
#[derive(Debug, PartialEq)]
struct Summary {
    text: String,
    notice: Notice,
    sound: Option<Sound>,
    /// Se vale oferecer a lista das falhas.
    offer_failures: bool,
}

fn summarize(choice: &Choice, outcome: &Outcome, total: usize) -> Summary {
    let done = outcome.done.len();
    let say = |text: String, notice, sound| Summary { text, notice, sound, offer_failures: false };
    if let Some(reason) = &outcome.fatal {
        return say(tr!("Não foi possível baixar a mídia: {reason}", reason = reason), Notice::Errors, None);
    }
    if outcome.cancelled {
        let text = if total > 1 && done > 0 {
            tr!("Download cancelado. {done} de {total} itens já foram baixados.", done = done, total = total)
        } else {
            tr("Download cancelado.")
        };
        return say(text, Notice::Confirmations, None);
    }
    let reason = outcome.failures.first().map(|(_, reason)| reason.clone()).unwrap_or_default();
    if total == 1 {
        let Some(file) = outcome.done.first() else {
            return say(tr!("Não foi possível baixar a mídia: {reason}", reason = reason), Notice::Errors, None);
        };
        let mut parts = vec![tr!("Download concluído: {name}.", name = file.file())];
        if outcome.reduced {
            parts.push(tr("Sem o FFmpeg, o arquivo foi baixado na qualidade original, sem conversão."));
        }
        let differences = [
            download::describe_quality_difference(choice, file.height),
            download::describe_format_difference(choice, std::slice::from_ref(&file.path)),
        ];
        parts.extend(differences.into_iter().filter(|text| !text.is_empty()));
        return say(parts.join(" "), Notice::Downloads, Some(Sound::DownloadDone));
    }
    let failed = outcome.failures.len();
    let paths: Vec<String> = outcome.done.iter().map(|file| file.path.clone()).collect();
    let message = if done == 0 {
        tr!("Não foi possível baixar nenhum dos {total} itens: {reason}", total = total, reason = reason)
    } else if failed > 0 {
        let text = "Download concluído: {done} de {total} itens em {folder}. {failed} falharam.";
        tr!(text, done = done, total = total, folder = common_folder(&paths), failed = failed)
    } else {
        tr!("Download concluído: {done} itens em {folder}.", done = done, folder = common_folder(&paths))
    };
    let mut parts = vec![message];
    if done > 0 && outcome.reduced {
        parts.push(tr("Sem o FFmpeg, os arquivos foram baixados na qualidade original, sem conversão."));
    }
    let difference = download::describe_format_difference(choice, &paths);
    if !difference.is_empty() {
        parts.push(difference);
    }
    let sound = if done > 0 { Sound::DownloadDone } else { Sound::Failure };
    Summary {
        text: parts.join(" "),
        notice: Notice::Downloads,
        sound: Some(sound),
        offer_failures: failed > 0 && done > 0,
    }
}

/// Tudo o que a fila precisa, decidido antes de ela começar.
struct Order {
    items: Vec<Item>,
    choice: Choice,
    rules: Rules,
    /// A pasta de destino, já com a da playlist inteira, se for o caso.
    base: PathBuf,
    install_ffmpeg: bool,
}

impl App {
    /// Ctrl+Shift+B: a seleção, com o foco numa lista; senão, o que toca.
    pub fn download_focused(self: &Rc<Self>) {
        if self.offer_to_cancel_download() {
            return;
        }
        if self.is_explorer_focused() {
            // O explorador só mostra arquivos do computador.
            self.announce(tr("Esta mídia já está no seu computador."), Notice::Errors);
        } else if self.is_list_focused() {
            self.download_selection();
        } else {
            self.download_current();
        }
    }

    pub fn download_current(self: &Rc<Self>) {
        if self.offer_to_cancel_download() {
            return;
        }
        let player = self.state.borrow().player();
        let Some(path) = player.path else {
            self.announce(tr("Nenhuma mídia está tocando no momento."), Notice::Errors);
            return;
        };
        if player.live {
            self.announce(tr("Não é possível baixar uma transmissão ao vivo."), Notice::Errors);
            return;
        }
        if source_url(&path).is_none() {
            let text = if is_remote(&path) {
                "Não é possível baixar esta mídia: rádios, transmissões e endereços de playlists ficam de fora."
            } else {
                "Esta mídia já está no seu computador."
            };
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let music = is_music_source(self.state.borrow().playing().source_path.as_deref());
        let items: Vec<Item> = self.chosen_in_player().iter().map(|chosen| item_of(chosen, 0, "", music)).collect();
        self.begin_download(items, String::new(), false);
    }

    pub fn download_selection(self: &Rc<Self>) {
        let tab = self.visible_tab();
        // Nas abas de rádios, podcasts e YouTube os itens não têm lugar numa playlist.
        let lists = self.screen_download_lists(tab);
        if !lists.is_empty() {
            self.download_lists(lists);
            return;
        }
        if let Some((kind, entries)) = self.screen_downloads(tab) {
            if entries.is_empty() && self.downloading.borrow().is_none() {
                let podcasts = kind == Kind::Podcasts;
                let text = if podcasts {
                    "Selecione ao menos um episódio para baixar."
                } else {
                    "Nenhum item selecionado para baixar."
                };
                self.announce(tr(text), Notice::Errors);
                return;
            }
            self.download_media_entries(entries, String::new(), false);
            return;
        }
        let chosen = self.chosen_in_list();
        if chosen.is_empty() && self.downloading.borrow().is_none() {
            self.announce(tr("Nenhum item selecionado para baixar."), Notice::Errors);
            return;
        }
        let (title, size, music) = {
            let state = self.state.borrow();
            let playlist = &state.tabs[tab].playlist;
            (playlist.title.clone(), playlist.items().len(), is_music_source(playlist.source_path.as_deref()))
        };
        let items = chosen.iter().map(|item| item_of(item, size, &title, music)).collect();
        self.begin_download(items, String::new(), false);
    }

    /// Baixa mídias vindas de outras telas: o endereço, o nome e a subpasta de cada uma
    /// (vazia para ir direto à pasta de destino). `number_by_default` marca a numeração
    /// na ordem da lista, como ao baixar uma playlist inteira.
    pub fn download_media_entries(
        self: &Rc<Self>,
        entries: Vec<(String, String, String)>,
        folder_name: String,
        number_by_default: bool,
    ) {
        let item = |(url, title, folder): (String, String, String)| Item { url, title, folder, ..Item::default() };
        self.begin_download(entries.into_iter().map(item).collect(), folder_name, number_by_default);
    }

    /// A seleção do KeyTube com playlists ou álbuns: cada um vai inteiro para uma subpasta com o nome
    /// dele e as mídias soltas vão direto para a pasta de destino. As faixas são lidas fora da tela.
    fn download_lists(self: &Rc<Self>, picks: Vec<crate::online::DownloadPick>) {
        if self.offer_to_cancel_download() {
            return;
        }
        let (count, first) = crate::online::download_list_count(&picks);
        let text = if count == 1 {
            tr!("Carregando as faixas de {title} para baixar.", title = first)
        } else {
            tr("Carregando as faixas das listas selecionadas para baixar.")
        };
        self.announce(text, Notice::Progress);
        let account = self.account();
        let work = move || crate::online::expand_download_picks(picks, account.as_deref());
        self.in_background("download-lists", work, |app, found| match found {
            // Numerar na ordem da lista é o que se espera de uma playlist inteira.
            Ok(items) => app.begin_download(items, String::new(), true),
            Err(detail) => {
                let text = format!(
                    "{}\n\n{}",
                    tr("Não foi possível carregar as faixas para baixar."),
                    tr!("Detalhes: {detail}", detail = detail)
                );
                dialogs::warn(&app.ui.frame, "KeyTube", &text);
            }
        });
    }

    /// A playlist inteira, numa pasta com o nome dela.
    pub fn download_playlist(self: &Rc<Self>) {
        let (title, size, music, chosen) = {
            let state = self.state.borrow();
            let playlist = &state.tabs[self.playlist_tab()].playlist;
            let entries = playlist.items().iter().zip(playlist.labels()).enumerate();
            let chosen: Vec<Chosen> = entries
                .map(|(row, (path, label))| Chosen { path: path.clone(), label: label.clone(), position: row + 1 })
                .collect();
            let music = is_music_source(playlist.source_path.as_deref());
            (playlist.title.clone(), chosen.len(), music, chosen)
        };
        if chosen.is_empty() {
            self.announce(tr("Esta aba não tem uma playlist para baixar."), Notice::Errors);
            return;
        }
        let items = chosen.iter().map(|item| item_of(item, size, &title, music)).collect();
        self.begin_download(items, folder_name(&title), true);
    }

    /// Com um download em curso, pergunta se é para parar. `true` se havia um.
    fn offer_to_cancel_download(&self) -> bool {
        let Some(stop) = self.downloading.borrow().clone() else { return false };
        let state = with_running(|queue| state_text(queue)).unwrap_or_else(|| tr("Download em andamento."));
        let question = format!("{state}\n\n{}", tr("Deseja cancelar o download?"));
        if dialogs::confirm_no(&self.ui.frame, &tr("Baixar mídia"), &question) {
            stop.cancel();
        }
        true
    }

    /// Mostra as opções, se a pessoa não as dispensou. `None` se ela desistir.
    fn ask_download_options(
        &self,
        intro: String,
        sample: &Item,
        whole_playlist: bool,
    ) -> Option<(Choice, Rules, String)> {
        let mut show = self.state.borrow().settings.bool("download_always_ask");
        loop {
            let settings = self.state.borrow().settings.clone();
            let numbering = whole_playlist && settings.bool("download_number_playlist");
            let mut rules = Rules { number: numbering, pattern: settings.text("download_name_pattern").to_owned() };
            if show {
                let read = |key: &str| match settings.value(key) {
                    Value::String(folder) if key == "download_directory" && folder.is_empty() => {
                        default_folder().into()
                    }
                    value => value.clone(),
                };
                let request = download_dialog::Request {
                    title: tr("Baixar mídia"),
                    intro: intro.clone(),
                    groups: OPTIONS,
                    refresh,
                    sample: sample.clone(),
                    number_by_default: numbering,
                    pattern: rules.pattern.clone(),
                    always_ask: true,
                };
                let answer = download_dialog::ask(&self.ui.frame, &request, &read)?;
                // A última escolha vira o padrão das Preferências.
                let mut state = self.state.borrow_mut();
                for (key, value) in answer.values {
                    // A pasta padrão fica vazia no arquivo: vale para outro computador também.
                    let value =
                        if key == "download_directory" && value == default_folder() { "".into() } else { value };
                    state.settings.set(key, value);
                }
                state.settings.set("download_always_ask", answer.always_ask);
                state.settings.set("download_name_pattern", answer.rules.pattern.clone());
                if sample.position != 0 && whole_playlist {
                    state.settings.set("download_number_playlist", answer.rules.number);
                }
                drop(state);
                self.save_settings();
                rules = answer.rules;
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
                return Some((choice, rules, folder));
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

    /// Pede confirmação antes de uma fila: ela pode ser longa e ocupar disco.
    fn confirm_batch_download(&self, selection: &download::Selection, destination: &Path) -> bool {
        let count = selection.items.len();
        let mut lines =
            vec![tr!("Baixar {count} itens para a pasta:", count = count), destination.to_string_lossy().into_owned()];
        if selection.items.iter().any(|item| !item.folder.is_empty()) {
            lines.push(String::new());
            lines.push(tr("Cada playlist ou álbum fica em uma subpasta com o nome dele."));
        }
        if selection.skipped > 0 {
            lines.push(String::new());
            lines.push(tr!("{count} itens que não podem ser baixados serão ignorados.", count = selection.skipped));
        }
        dialogs::confirm(&self.ui.frame, &tr("Baixar mídia"), &lines.join("\n"))
    }

    /// `playlist_folder`: o nome da subpasta da playlist inteira que está sendo baixada, ou vazio.
    /// `whole_playlist`: a numeração já vem marcada, como o padrão das Preferências manda.
    fn begin_download(self: &Rc<Self>, items: Vec<Item>, playlist_folder: String, whole_playlist: bool) {
        if self.offer_to_cancel_download() {
            return;
        }
        let selection = download::select(items, source_url);
        if selection.items.is_empty() {
            let text = "Nada para baixar: a seleção só tem arquivos do computador, rádios ou endereços de playlists.";
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let count = selection.items.len();
        let intro = match selection.items.as_slice() {
            [item] => tr!("Baixar “{title}”", title = item.title),
            _ => tr!("Baixar {count} itens", count = count),
        };
        let sample = selection.items.iter().find(|item| item.position != 0).unwrap_or(&selection.items[0]).clone();
        let Some((choice, rules, directory)) = self.ask_download_options(intro, &sample, whole_playlist) else {
            return;
        };
        let mut base = PathBuf::from(directory);
        if !playlist_folder.is_empty() {
            base.push(&playlist_folder);
        }
        if count > 1 && !self.confirm_batch_download(&selection, &base) {
            return;
        }
        let Some(install_ffmpeg) = self.ask_ffmpeg_for_download(&choice) else { return };
        self.start_download(Order { items: selection.items, choice, rules, base, install_ffmpeg });
    }

    fn start_download(self: &Rc<Self>, order: Order) {
        let total = order.items.len();
        let text = if total == 1 {
            tr("Iniciando o download.")
        } else {
            tr!("Iniciando o download de {count} itens.", count = total)
        };
        self.announce(text, Notice::Progress);
        self.status(&tr("Baixando..."));
        RUNNING.with(|running| *running.borrow_mut() = Some(Queue::new(total)));
        task_progress::set(task_progress::DOWNLOAD, None);
        let stop = Stop::default();
        self.downloading.replace(Some(stop.clone()));
        let (storage, account) = (self.storage.clone(), self.account());
        let choice = order.choice.clone();
        let work = move || run_queue(&order, &storage, account.as_deref(), &stop);
        // Se o download quebrar, não pode ficar "em andamento" para sempre.
        let release = Release::app(download_ended);
        self.in_background("download", work, move |app, outcome| {
            release.now();
            let summary = summarize(&choice, &outcome, total);
            if let Some(sound) = summary.sound {
                app.play_sound(sound);
            }
            app.status(&summary.text);
            app.announce(summary.text, summary.notice);
            if summary.offer_failures {
                tasks::offer_failures(app, &tr("Falhas no download"), &outcome.failures);
            }
        });
    }
}

/// Baixa a fila inteira, fora da tela.
fn run_queue(order: &Order, storage: &Path, account: Option<&keytune_net::account::Account>, stop: &Stop) -> Outcome {
    let install = order.install_ffmpeg;
    let ffmpeg = match tasks::prepare_ffmpeg(storage, install, stop) {
        Ok(ffmpeg) => ffmpeg,
        Err(_) if stop.is_cancelled() => return Outcome { cancelled: true, ..Outcome::default() },
        Err(reason) => return Outcome { fatal: Some(reason), ..Outcome::default() },
    };
    if install {
        post(|app| app.status(&tr("Baixando...")));
    }
    let jobs = match download::plan(&order.items, &order.base, &order.rules, existing_stems) {
        Ok(jobs) => jobs,
        Err(reason) => return Outcome { fatal: Some(reason), ..Outcome::default() },
    };
    let reduced = order.choice.needs_ffmpeg() && ffmpeg.is_none();
    let arguments = order.choice.arguments(ffmpeg.as_ref());
    let total = order.items.len();
    let results: Mutex<Vec<Option<Result<Downloaded, String>>>> = Mutex::new((0..total).map(|_| None).collect());
    let (next, finished, stopped) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
    post(|app| item_started(app, 1));
    let (planned, wanted_arguments, slots) = (&jobs, &arguments, &results);
    let (next, finished, stopped) = (&next, &finished, &stopped);
    std::thread::scope(|scope| {
        for _ in 0..PARALLEL_DOWNLOADS.min(total) {
            // Cada processo tem o seu Stop: cancelar a fila cancela todos.
            let child = stop.child();
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    if index >= total || stopped.load(Ordering::SeqCst) || stop.is_cancelled() {
                        break;
                    }
                    let (item, job) = (&order.items[index], &planned[index]);
                    let result = download_one(item, job, wanted_arguments, account, total == 1, &child);
                    if result.is_err() && stop.is_cancelled() {
                        stopped.store(true, Ordering::SeqCst);
                    }
                    let outcome = if stop.is_cancelled() { None } else { Some(result) };
                    if let Ok(mut slots) = slots.lock() {
                        slots[index] = outcome;
                    }
                    let done = finished.fetch_add(1, Ordering::SeqCst) + 1;
                    if done < total && !stopped.load(Ordering::SeqCst) {
                        post(move |app| item_started(app, done + 1));
                    }
                }
            });
        }
    });
    let cancelled = stopped.load(Ordering::SeqCst) || stop.is_cancelled();
    let mut outcome = Outcome { cancelled, reduced, ..Outcome::default() };
    let results = results.into_inner().unwrap_or_default();
    for (item, result) in order.items.iter().zip(results) {
        match result {
            Some(Ok(file)) => outcome.done.push(file),
            Some(Err(reason)) => outcome.failures.push((item.title.clone(), reason)),
            None => {}
        }
    }
    outcome
}

/// Um item da fila. Com um item só, o andamento dele é o da barra.
fn download_one(
    item: &Item,
    job: &download::Job,
    arguments: &[String],
    account: Option<&keytune_net::account::Account>,
    single: bool,
    stop: &Stop,
) -> Result<Downloaded, String> {
    let folder = job.directory.to_string_lossy();
    let wanted = Download { link: &item.url, folder: &folder, stem: &job.stem, arguments, account };
    let mut last = None;
    let progress = |event: Progress| {
        if !single {
            return;
        }
        match event {
            Progress::Percent(percent) if last != Some(percent) => {
                last = Some(percent);
                post(move |app| show_percent(app, percent));
            }
            Progress::Processing => post(|app| show_processing(app)),
            Progress::Percent(_) => {}
        }
    };
    youtube::download_full(&wanted, stop, progress).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(path: &str, height: Option<i64>) -> Downloaded {
        Downloaded { path: path.into(), height }
    }

    fn audio(quality: &str) -> Choice {
        Choice { video: false, audio_quality: quality.into(), video_quality: "best".into(), sample_rate: 0 }
    }

    #[test]
    fn says_where_the_download_is() {
        let single = Queue { index: 1, total: 1, percent: Some(40), last_status: None };
        assert_eq!(state_text(&single), "Download em andamento: 40%.");
        assert_eq!(status_text(&single, 40), "Baixando... 40%");
        let queue = Queue { index: 2, total: 5, percent: Some(40), last_status: None };
        assert_eq!(state_text(&queue), "Download em andamento: item 2 de 5.");
        assert_eq!(status_text(&queue, 40), "Baixando 2 de 5... 40%");
        assert_eq!(state_text(&Queue::new(1)), "Download em andamento.");
    }

    #[test]
    fn music_playlists_are_told_by_their_source() {
        assert!(is_music_source(Some("ytmusic://playlist/PL123")));
        assert!(is_music_source(Some("YTMUSIC://mix/abc")));
        assert!(!is_music_source(Some("ytmusic://search/rock")));
        assert!(!is_music_source(Some("ytmusic://playlist/")));
        assert!(!is_music_source(Some("C:\\musicas\\lista.m3u8")));
        assert!(!is_music_source(None));
    }

    #[test]
    fn music_labels_give_the_artist_and_the_title_only_in_music_playlists() {
        let chosen = Chosen { path: "https://x".into(), label: "Artista — Canção".into(), position: 7 };
        let music = item_of(&chosen, 103, "Lista", true);
        assert_eq!((music.artist.as_str(), music.name_title.as_str()), ("Artista", "Canção"));
        assert_eq!((music.position, music.playlist_size, music.playlist.as_str()), (7, 103, "Lista"));
        let plain = item_of(&chosen, 0, "", false);
        assert_eq!((plain.artist.as_str(), plain.name_title.as_str()), ("", ""));
        assert_eq!(plain.title, "Artista — Canção");
    }

    #[test]
    fn a_single_download_tells_the_name_and_what_differed() {
        let video = Choice { video: true, video_quality: "1080".into(), ..audio("original") };
        let outcome = Outcome { done: vec![done("D:\\v\\clipe.mp4", Some(720))], reduced: true, ..Outcome::default() };
        let summary = summarize(&video, &outcome, 1);
        assert_eq!(
            summary.text,
            "Download concluído: clipe.mp4. Sem o FFmpeg, o arquivo foi baixado na qualidade original, sem conversão. A qualidade 1080p não estava disponível; o vídeo foi baixado em 720p."
        );
        assert_eq!((summary.notice, summary.sound), (Notice::Downloads, Some(Sound::DownloadDone)));
        let failed = Outcome { failures: vec![("A".into(), "Video unavailable".into())], ..Outcome::default() };
        let summary = summarize(&audio("original"), &failed, 1);
        assert_eq!(summary.text, "Não foi possível baixar a mídia: Video unavailable");
        assert_eq!((summary.notice, summary.sound), (Notice::Errors, None));
    }

    #[test]
    fn a_queue_tells_how_many_worked_and_offers_the_failures() {
        let choice = audio("original");
        let files = vec![done("D:\\Musicas\\Rock\\a.webm", None), done("D:\\Musicas\\Pop\\b.webm", None)];
        let all = Outcome { done: files, ..Outcome::default() };
        assert_eq!(summarize(&choice, &all, 2).text, "Download concluído: 2 itens em D:\\Musicas.");
        let some = Outcome {
            done: vec![done("D:\\Musicas\\a.webm", None)],
            failures: vec![("B".into(), "HTTP 429".into())],
            ..Outcome::default()
        };
        let summary = summarize(&choice, &some, 3);
        assert_eq!(summary.text, "Download concluído: 1 de 3 itens em D:\\Musicas. 1 falharam.");
        assert!(summary.offer_failures);
        let none = Outcome { failures: vec![("A".into(), "HTTP 429".into()); 3], ..Outcome::default() };
        let summary = summarize(&choice, &none, 3);
        assert_eq!(summary.text, "Não foi possível baixar nenhum dos 3 itens: HTTP 429");
        assert_eq!((summary.sound, summary.offer_failures), (Some(Sound::Failure), false));
    }

    #[test]
    fn cancelling_says_how_many_were_already_downloaded() {
        let choice = audio("original");
        let some = Outcome { done: vec![done("D:\\a.webm", None)], cancelled: true, ..Outcome::default() };
        assert_eq!(summarize(&choice, &some, 3).text, "Download cancelado. 1 de 3 itens já foram baixados.");
        assert_eq!(
            summarize(&choice, &Outcome { cancelled: true, ..Outcome::default() }, 3).text,
            "Download cancelado."
        );
        assert_eq!(summarize(&choice, &some, 1).notice, Notice::Confirmations);
    }

    #[test]
    fn a_reduced_queue_and_a_missing_format_are_told() {
        let m4a = audio("m4a");
        let outcome = Outcome {
            done: vec![done("D:\\M\\a.m4a", None), done("D:\\M\\b.webm", None)],
            reduced: true,
            ..Outcome::default()
        };
        let text = summarize(&m4a, &outcome, 2).text;
        assert!(
            text.contains("Sem o FFmpeg, os arquivos foram baixados na qualidade original, sem conversão."),
            "{text}"
        );
        assert!(
            text.ends_with("O site não tinha o áudio em M4A e, sem o FFmpeg para converter, ele veio em WEBM."),
            "{text}"
        );
    }

    #[test]
    fn a_queue_that_could_not_start_says_why() {
        let outcome = Outcome { fatal: Some("O modelo tem um campo desconhecido.".into()), ..Outcome::default() };
        let summary = summarize(&audio("original"), &outcome, 4);
        assert_eq!(summary.text, "Não foi possível baixar a mídia: O modelo tem um campo desconhecido.");
    }
}
