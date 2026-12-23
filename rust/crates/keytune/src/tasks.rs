//! O que converter e baixar têm em comum, e a conversão.

use std::path::PathBuf;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::media::is_remote;
use keytune_core::paths::display_name;
use keytune_core::tr;
use keytune_net::youtube::Stop;
use keytune_tasks::convert::{self, Kind, Mode, Options};
use keytune_tasks::ffmpeg::{self, Ffmpeg};
use serde_json::Value;
use wxdragon::prelude::WxWidget;

use crate::app::{App, Notice, post, selected_rows};
use crate::dialogs;
use crate::form::{self, Field, Form, Group, Question};

const fn choice(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    options: fn() -> Vec<(Value, String)>,
) -> Field<'static> {
    Field::Choice { key, label, help, options }
}

pub const AUDIO_QUALITY: Field<'static> = choice(
    "download_audio_quality",
    "&Qualidade do áudio",
    "Original não converte. M4A vem pronto do YouTube, sem conversão, um pouco abaixo do Original; de outros sites, pode precisar do FFmpeg. MP3 e FLAC convertem o áudio e exigem o FFmpeg.",
    audio_qualities,
);
pub const SAMPLE_RATE: Field<'static> = choice(
    "download_sample_rate",
    "Taxa de &amostragem do áudio",
    "Só vale quando o áudio é convertido para MP3 ou FLAC.",
    sample_rates,
);
pub const VIDEO_QUALITY: Field<'static> = choice(
    "download_video_quality",
    "Qualidade do &vídeo",
    "Altura máxima do vídeo; sem ela, vem a melhor disponível.",
    video_qualities,
);
pub const DOWNLOAD_FOLDER: Field<'static> = Field::Folder {
    key: "download_directory",
    label: "Pasta de &download",
    help: "Pasta onde os arquivos baixados serão salvos.",
    choose: "Escolha a pasta de download",
};

const SAVE_IN: Field<'static> = choice(
    "convert_same_folder",
    "&Salvar em",
    "Mesma pasta do arquivo original ou outra pasta à sua escolha. O arquivo original nunca é alterado.",
    destinations,
);
const OTHER_FOLDER: Field<'static> = Field::Folder {
    key: "convert_directory",
    label: "&Outra pasta",
    help: "Pasta onde o arquivo convertido será salvo. Só vale com a opção Outra pasta.",
    choose: "Escolha a pasta de destino",
};

const TO_AUDIO: &[Group] = &[Group {
    title: "Converter mídia",
    fields: &[
        choice("convert_audio_format", "&Formato de destino", "Formato do arquivo de áudio gerado.", audio_formats),
        choice(
            "convert_audio_bitrate",
            "&Qualidade do áudio",
            "Taxa de bits dos formatos com perdas (MP3, M4A, OGG e Opus). FLAC e WAV não usam esta opção.",
            bitrates,
        ),
        choice(
            "convert_sample_rate",
            "Taxa de &amostragem do áudio",
            "Original mantém a taxa do arquivo. O Opus sempre usa 48000 Hz.",
            sample_rates,
        ),
        SAVE_IN,
        OTHER_FOLDER,
    ],
}];
const AUDIO_TO_VIDEO: &[Group] = &[Group {
    title: "Converter mídia",
    fields: &[
        choice(
            "convert_video_format",
            "&Formato de destino",
            "Formato do vídeo gerado. O áudio é mantido e a imagem fica parada durante toda a duração.",
            video_from_audio,
        ),
        choice(
            "convert_video_height",
            "&Resolução do vídeo",
            "Tamanho do quadro do vídeo gerado. Resoluções maiores geram arquivos maiores.",
            heights,
        ),
        form::check(
            "convert_use_cover",
            "&Usar a capa do álbum como imagem, se houver",
            "Marcado, o vídeo mostra a capa embutida no áudio. Sem capa, ou desmarcado, o fundo é preto.",
        ),
        SAVE_IN,
        OTHER_FOLDER,
    ],
}];
const VIDEO_TO_VIDEO: &[Group] = &[Group {
    title: "Converter mídia",
    fields: &[
        choice(
            "convert_container_format",
            "&Formato de destino",
            "Novo formato do vídeo. O nome do arquivo é mantido, com a nova extensão. As faixas compatíveis com o novo formato são copiadas sem perda de qualidade, e as demais são recodificadas.",
            video_formats,
        ),
        SAVE_IN,
        OTHER_FOLDER,
    ],
}];

#[cfg(test)]
pub const CONVERT: [&[Group]; 3] = [TO_AUDIO, AUDIO_TO_VIDEO, VIDEO_TO_VIDEO];

pub fn download_kinds() -> Vec<(Value, String)> {
    crate::preferences::options(&[("audio", "Áudio"), ("video", "Vídeo")])
}

fn audio_qualities() -> Vec<(Value, String)> {
    let label = |quality: &str| match quality {
        "original" => tr("Original (sem conversão)"),
        "m4a" => tr("M4A (AAC)"),
        "flac" => tr("FLAC (sem perdas)"),
        other => tr!("MP3 {bitrate} kbps", bitrate = other.trim_start_matches("mp3_")),
    };
    keytune_tasks::download::AUDIO_QUALITIES.map(|quality| (quality.into(), label(quality))).to_vec()
}

fn video_qualities() -> Vec<(Value, String)> {
    let label = |quality: &str| match quality {
        "best" => tr("Melhor disponível"),
        height => tr!("{height}p", height = height),
    };
    keytune_tasks::download::VIDEO_QUALITIES.map(|quality| (quality.into(), label(quality))).to_vec()
}

fn sample_rates() -> Vec<(Value, String)> {
    let label = |rate: i64| if rate == 0 { tr("Original") } else { tr!("{rate} Hz", rate = rate) };
    [0, 44_100, 48_000].map(|rate: i64| (rate.into(), label(rate))).to_vec()
}

fn audio_formats() -> Vec<(Value, String)> {
    let label = |format: &str| match format {
        "m4a" => tr("M4A (AAC)"),
        "ogg" => tr("OGG (Vorbis)"),
        "flac" => tr("FLAC (sem perdas)"),
        "wav" => tr("WAV (sem compressão)"),
        "opus" => "Opus".to_owned(),
        other => other.to_uppercase(),
    };
    convert::AUDIO_FORMATS.map(|format| (format.into(), label(format))).to_vec()
}

fn containers(formats: &[&str]) -> Vec<(Value, String)> {
    let label = |format: &str| if format == "webm" { "WebM".to_owned() } else { format.to_uppercase() };
    formats.iter().map(|format| (Value::from(*format), label(format))).collect()
}

fn video_from_audio() -> Vec<(Value, String)> {
    containers(&convert::VIDEO_FROM_AUDIO)
}

fn video_formats() -> Vec<(Value, String)> {
    containers(&convert::VIDEO_FORMATS)
}

fn bitrates() -> Vec<(Value, String)> {
    convert::AUDIO_BITRATES.map(|rate| (rate.into(), tr!("{bitrate} kbps", bitrate = rate))).to_vec()
}

fn heights() -> Vec<(Value, String)> {
    convert::VIDEO_HEIGHTS.map(|height| (height.into(), tr!("{height}p", height = height))).to_vec()
}

fn destinations() -> Vec<(Value, String)> {
    vec![(true.into(), tr("Mesma pasta do arquivo original")), (false.into(), tr("Outra pasta"))]
}

/// Só fica ligado o que vale para o que foi escolhido.
fn refresh_convert(form: &Form) {
    let format = form.value("convert_audio_format");
    form.enable("convert_audio_bitrate", format != "flac" && format != "wav");
    form.enable("convert_sample_rate", format != "opus");
    form.enable("convert_directory", form.value("convert_same_folder") == Value::from(false));
}

/// Mostra o que falhou num lote, se a pessoa quiser.
pub fn offer_failures(app: &App, title: &str, failures: &[(String, String)]) {
    if failures.is_empty() {
        return;
    }
    let question = tr!("{count} itens falharam. Deseja ver os detalhes?", count = failures.len());
    if dialogs::confirm(&app.ui.frame, title, &question) {
        let lines: Vec<String> = failures.iter().map(|(name, reason)| format!("{name}: {reason}")).collect();
        dialogs::read_text(&app.ui.frame, title, title, &lines.join("\n"));
    }
}

/// O FFmpeg já instalado ou, com `may_install`, um baixado agora.
pub fn prepare_ffmpeg(storage: &std::path::Path, may_install: bool, stop: &Stop) -> Result<Option<Ffmpeg>, String> {
    if let Some(found) = Ffmpeg::find(storage) {
        return Ok(Some(found));
    }
    if !may_install {
        return Ok(None);
    }
    let show = |text: String| post(move |app| app.status(&text));
    show(tr("Instalando o FFmpeg..."));
    let mut last = -1;
    let progress = |percent: i64| {
        if percent != last {
            last = percent;
            show(format!("{} {percent}%", tr("Instalando o FFmpeg...")));
        }
    };
    ffmpeg::install(storage, stop, progress).map(Some)
}

/// Uma mídia escolhida: o caminho, o nome e o lugar na lista, a partir de 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub path: String,
    pub label: String,
    pub position: usize,
}

impl App {
    /// A seleção da lista à vista.
    pub fn chosen_in_list(&self) -> Vec<Chosen> {
        let tab = self.visible_tab();
        if let Some(media) = self.screen_media(tab) {
            return media.into_iter().map(|(path, label)| Chosen { path, label, position: 0 }).collect();
        }
        let Some(page) = self.page(tab) else { return Vec::new() };
        let rows = selected_rows(&page.list);
        let state = self.state.borrow();
        let playlist = &state.tabs[tab].playlist;
        let entry = |row: usize| {
            let (path, label) = (playlist.items().get(row)?.clone(), playlist.labels().get(row)?.clone());
            Some(Chosen { path, label, position: row + 1 })
        };
        rows.into_iter().filter_map(entry).collect()
    }

    /// O que está no player.
    pub fn chosen_in_player(&self) -> Vec<Chosen> {
        let Some(path) = self.state.borrow().player().path else { return Vec::new() };
        let label = self.state.borrow().playing().current_label().map(str::to_owned);
        let label = label.unwrap_or_else(|| display_name(&path).to_owned());
        vec![Chosen { path, label, position: 0 }]
    }

    pub fn is_list_focused(&self) -> bool {
        self.page(self.visible_tab()).is_some_and(|page| page.list.has_focus())
    }

    /// Ctrl+Shift+K: a seleção, com o foco na lista; senão, o que toca.
    pub fn convert_focused(self: &Rc<Self>) {
        if self.is_list_focused() { self.convert_selection() } else { self.convert_current() }
    }

    pub fn convert_current(self: &Rc<Self>) {
        let chosen = self.chosen_in_player();
        if chosen.is_empty() && self.converting.borrow().is_none() {
            self.announce(tr("Nenhuma mídia está aberta para converter."), Notice::Errors);
            return;
        }
        self.convert(chosen);
    }

    pub fn convert_selection(self: &Rc<Self>) {
        self.convert(self.chosen_in_list());
    }

    pub fn convert(self: &Rc<Self>, chosen: Vec<Chosen>) {
        if self.offer_to_cancel_conversion() {
            return;
        }
        let remote = chosen.iter().any(|item| is_remote(&item.path));
        let paths: Vec<String> = chosen.into_iter().map(|item| item.path).filter(|path| !is_remote(path)).collect();
        let modes = Mode::for_paths(&paths);
        if modes.is_empty() {
            let text = if remote {
                "A conversão funciona com arquivos do computador. Para mídias do YouTube, use Baixar (Ctrl+Shift+B)."
            } else {
                "Nenhum arquivo de áudio ou vídeo do computador está selecionado."
            };
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let title = tr("Converter mídia");
        let name = |(mode, count): &(Mode, usize)| match paths.len() {
            1 => mode.label(),
            _ => tr!("{mode} (arquivos: {count})", mode = mode.label(), count = count),
        };
        let labels: Vec<String> = modes.iter().map(name).collect();
        let question = tr("O que você quer fazer com esta mídia?");
        let Some(row) = dialogs::choose(&self.ui.frame, &title, &question, &labels, 0) else { return };
        let (mode, count) = modes[row];
        let intro = if count == 1 {
            let path = paths.iter().find(|path| convert::kind_of(path) == Some(mode.from));
            let name = path.map(|path| display_name(path)).unwrap_or_default();
            tr!("{mode}: “{name}”", mode = mode.label(), name = name)
        } else {
            tr!("{mode}: {count} arquivos", mode = mode.label(), count = count)
        };
        let Some(options) = self.ask_convert_options(mode, title.clone(), intro) else { return };
        let wanted = convert::wanted(&paths, &options);
        if wanted.is_empty() {
            self.announce(tr("Nenhum dos arquivos selecionados precisa desta conversão."), Notice::Errors);
            return;
        }
        let mut install = false;
        if Ffmpeg::find(&self.storage).is_none() {
            if !ffmpeg::can_install() {
                let text = "A conversão precisa do FFmpeg, que não foi encontrado. Instale-o e tente de novo.";
                self.announce(tr(text), Notice::Errors);
                return;
            }
            let question = ffmpeg::install_question();
            install = dialogs::confirm(&self.ui.frame, &tr("FFmpeg necessário"), &question);
            if !install {
                return;
            }
        }
        let skipped = paths.len() - wanted.len();
        self.start_conversion(wanted, options, install, skipped);
    }

    fn ask_convert_options(&self, mode: Mode, title: String, intro: String) -> Option<Options> {
        let (groups, format_key) = match (mode.from, mode.to) {
            (_, Kind::Audio) => (TO_AUDIO, "convert_audio_format"),
            (Kind::Audio, Kind::Video) => (AUDIO_TO_VIDEO, "convert_video_format"),
            (Kind::Video, Kind::Video) => (VIDEO_TO_VIDEO, "convert_container_format"),
        };
        loop {
            let settings = self.state.borrow().settings.clone();
            let question = Question {
                title: title.clone(),
                intro: intro.clone(),
                groups,
                confirm: tr("Con&verter"),
                refresh: refresh_convert,
            };
            let answer = form::ask(&self.ui.frame, &question, &|key| settings.value(key).clone())?;
            for (key, value) in answer {
                self.state.borrow_mut().settings.set(key, value);
            }
            self.save_settings();
            let state = self.state.borrow();
            let settings = &state.settings;
            let folder = (!settings.bool("convert_same_folder")).then(|| settings.text("convert_directory").to_owned());
            if folder.as_ref().is_some_and(String::is_empty) {
                drop(state);
                let text = tr("Escolha uma pasta de destino para o arquivo convertido.");
                dialogs::warn(&self.ui.frame, &title, &text);
                continue;
            }
            return Some(Options {
                mode,
                format: settings.text(format_key).to_owned(),
                bitrate: settings.int("convert_audio_bitrate"),
                sample_rate: settings.int("convert_sample_rate"),
                height: settings.int("convert_video_height"),
                use_cover: settings.bool("convert_use_cover"),
                folder: folder.map(PathBuf::from),
            });
        }
    }

    /// Com uma conversão em curso, pergunta se é para parar. `true` se havia uma.
    fn offer_to_cancel_conversion(&self) -> bool {
        let Some(stop) = self.converting.borrow().clone() else { return false };
        let question = format!("{}\n\n{}", tr("Conversão em andamento."), tr("Deseja cancelar a conversão?"));
        if dialogs::confirm(&self.ui.frame, &tr("Converter mídia"), &question) {
            stop.cancel();
        }
        true
    }

    fn start_conversion(self: &Rc<Self>, paths: Vec<String>, options: Options, install: bool, skipped: usize) {
        let total = paths.len();
        let text = match total {
            1 => tr("Iniciando a conversão."),
            _ => tr!("Iniciando a conversão de {count} arquivos.", count = total),
        };
        self.announce(text, Notice::Progress);
        self.status(&tr("Convertendo..."));
        let stop = Stop::default();
        self.converting.replace(Some(stop.clone()));
        let storage = self.storage.clone();
        let work = move || {
            let mut done: Vec<PathBuf> = Vec::new();
            let mut failures: Vec<(String, String)> = Vec::new();
            let ffmpeg = prepare_ffmpeg(&storage, install, &stop);
            let ffmpeg = ffmpeg.and_then(|found| found.ok_or_else(|| tr("O FFmpeg não foi encontrado.")));
            for (index, path) in paths.iter().enumerate() {
                if stop.is_cancelled() {
                    break;
                }
                let mut last = -1;
                let progress = |percent: i64| {
                    if percent != last {
                        last = percent;
                        let (index, percent) = (index + 1, percent);
                        post(move |app| {
                            app.status(&match total {
                                1 => tr!("Convertendo... {percent}%", percent = percent),
                                _ => tr!(
                                    "Convertendo {index} de {total}... {percent}%",
                                    index = index,
                                    total = total,
                                    percent = percent
                                ),
                            });
                        });
                    }
                };
                let result = match &ffmpeg {
                    Ok(ffmpeg) => convert::convert(ffmpeg, path, &options, &stop, progress),
                    Err(reason) => Err(reason.clone()),
                };
                match result {
                    Ok(output) => done.push(output),
                    Err(_) if stop.is_cancelled() => break,
                    Err(reason) => failures.push((display_name(path).to_owned(), reason)),
                }
            }
            (done, failures, stop.is_cancelled())
        };
        self.in_background("converter", work, move |app, (done, failures, cancelled)| {
            app.converting.replace(None);
            let reason = failures.first().map(|(_, reason)| reason.clone()).unwrap_or_default();
            let count = done.len();
            let (mut text, notice) = match (count, total) {
                (1.., 2..) if cancelled => (
                    tr!(
                        "Conversão cancelada. {done} de {total} arquivos já foram convertidos.",
                        done = count,
                        total = total
                    ),
                    Notice::Confirmations,
                ),
                _ if cancelled => (tr("Conversão cancelada."), Notice::Confirmations),
                (0, 1) => (tr!("Não foi possível converter a mídia: {reason}", reason = reason), Notice::Errors),
                (0, _) => {
                    let text = "Não foi possível converter nenhum dos {total} arquivos: {reason}";
                    (tr!(text, total = total, reason = reason), Notice::Errors)
                }
                (_, 1) => {
                    let name = display_name(&done[0].to_string_lossy()).to_owned();
                    (tr!("Conversão concluída: {name}.", name = name), Notice::Confirmations)
                }
                _ if failures.is_empty() => {
                    (tr!("Conversão concluída: {done} arquivos.", done = count), Notice::Confirmations)
                }
                _ => {
                    let text = "Conversão concluída: {done} de {total} arquivos. {failed} falharam.";
                    (tr!(text, done = count, total = total, failed = failures.len()), Notice::Confirmations)
                }
            };
            if skipped > 0 {
                text = format!("{text} {}", tr!("{count} arquivos foram ignorados.", count = skipped));
            }
            app.status(&text);
            app.announce(text, notice);
            if total > 1 {
                offer_failures(app, &tr("Falhas na conversão"), &failures);
            }
        });
    }
}
