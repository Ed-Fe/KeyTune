//! Salvar uma cópia do que toca com o som em uso (Ctrl+Alt+S).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use keytune_core::i18n::tr;
use keytune_core::media::is_remote;
use keytune_core::paths::display_name;
use keytune_core::sound::{CopyEffect, CopyKind, copy_effects};
use keytune_core::tr;
use keytune_net::youtube::Stop;
use keytune_tasks::convert::kind_of;
use keytune_tasks::ffmpeg::{self, Ffmpeg};
use keytune_tasks::save_copy::{self, Request};
use serde_json::Value;

use crate::app::{App, Notice, post};
use crate::background::Release;
use crate::dialogs;
use crate::form::{self, Field, Group, Question};
use crate::task_progress::{self, Queue};
use crate::tasks::prepare_ffmpeg;

const REPLAYGAIN: &str = "replaygain";
const SPEED: &str = "speed";

fn key(kind: CopyKind) -> &'static str {
    match kind {
        CopyKind::Equalizer => "equalizer",
        CopyKind::Special => "special",
        CopyKind::Normalization => "normalization",
        CopyKind::Compressor => "compressor",
    }
}

fn label(effect: &CopyEffect) -> String {
    let name = tr(&effect.name);
    match effect.kind {
        CopyKind::Equalizer => tr!("Equalizador: {preset}", preset = name),
        CopyKind::Special => tr!("Efeito especial: {effect}", effect = name),
        CopyKind::Normalization => tr("Normalização de volume"),
        CopyKind::Compressor => tr!("Compressor: {mode}", mode = name),
    }
}

fn destinations() -> Vec<(Value, String)> {
    vec![(true.into(), tr("Mesma pasta da original")), (false.into(), tr("Outra pasta..."))]
}

/// O tom da cópia, o primeiro campo da janela.
pub(crate) const PITCH: Field<'static> = Field::Number {
    key: "pitch",
    label: "&Tom em semitons:",
    help: "Começa no tom do player; 0 mantém o tom original.",
    range: (-12, 12),
};

/// Para onde vai a cópia: a mesma pasta da original ou outra.
pub(crate) const DESTINATION: [Field<'static>; 2] = [
    Field::Choice {
        key: "save_copy_same_folder",
        label: "Salvar &em",
        help: "O arquivo original nunca é alterado.",
        options: destinations,
    },
    Field::Folder {
        key: "save_copy_directory",
        label: "&Outra pasta",
        help: "Só vale com a opção Outra pasta.",
        choose: "Escolha a pasta da cópia",
        browse: "Escolher &pasta...",
    },
];

/// O que muda o som agora, além do tom.
struct Sound {
    pitch: i64,
    speed: f64,
    effects: Vec<CopyEffect>,
    replaygain: Option<String>,
}

impl App {
    pub fn save_copy(self: &Rc<Self>) {
        if let Some(stop) = self.saving_copy.borrow().clone() {
            let state = with_copying(|queue| state_text(queue)).unwrap_or_else(|| tr("Cópia em andamento."));
            let question = format!("{state}\n\n{}", tr("Deseja cancelar a cópia?"));
            if dialogs::confirm_no(&self.ui.frame, &tr("Salvar cópia"), &question) {
                stop.cancel();
            }
            return;
        }
        let path = self.state.borrow().player().path;
        let refused = match &path {
            None => "Nenhuma mídia está aberta para salvar uma cópia.",
            Some(path) if is_remote(path) => {
                "Salvar uma cópia funciona com arquivos do computador. Para mídias do YouTube, use Baixar (Ctrl+Shift+B) primeiro."
            }
            Some(path) if kind_of(path).is_none() => "Não é possível salvar uma cópia deste tipo de arquivo.",
            Some(_) => "",
        };
        let Some(source) = path.filter(|_| refused.is_empty()) else {
            self.announce(tr(refused), Notice::Errors);
            return;
        };
        // Tirado agora: mudar o tom depois não muda o que foi pedido.
        let sound = self.current_sound();
        let Some(request) = self.ask_copy(source, sound) else { return };
        let mut install = false;
        if Ffmpeg::find(&self.storage).is_none() {
            if !ffmpeg::can_install() {
                let text = "Salvar a cópia precisa do FFmpeg, que não foi encontrado. Instale-o e tente de novo.";
                self.announce(tr(text), Notice::Errors);
                return;
            }
            let question = tr!(
                "Para salvar a cópia, o KeyTune precisa do FFmpeg, que não foi encontrado. Ele será baixado das versões oficiais (cerca de {size} MB) e guardado na pasta de recursos do KeyTune.\n\nDeseja instalar o FFmpeg e salvar a cópia agora?",
                size = ffmpeg::DOWNLOAD_MB
            );
            install = dialogs::confirm(&self.ui.frame, &tr("FFmpeg necessário"), &question);
            if !install {
                return;
            }
        }
        self.start_copy(request, install);
    }

    fn current_sound(&self) -> Sound {
        let state = self.state.borrow();
        let playlist = state.playing();
        let settings = &state.settings;
        let (enabled, preset) = if playlist.equalizer_custom {
            (playlist.equalizer_enabled, playlist.equalizer_preset_id.as_str())
        } else {
            (settings.bool("equalizer_enabled"), settings.text("equalizer_preset_id"))
        };
        // Como no player: com o ganho gravado no arquivo, a normalização sai.
        let mode = settings.text("audio_replaygain_mode");
        let replaygain = (["track", "album"].contains(&mode) && state.player().has_replaygain).then(|| mode.to_owned());
        Sound {
            pitch: state.pitch,
            speed: state.rate,
            effects: copy_effects(settings, enabled.then_some(preset), replaygain.is_some()),
            replaygain,
        }
    }

    /// Pergunta o tom, os efeitos e a pasta.
    fn ask_copy(&self, source: String, sound: Sound) -> Option<Request> {
        let mut choices: Vec<(&'static str, String)> = Vec::new();
        if (sound.speed - 1.0).abs() > 1e-6 {
            choices.push((SPEED, tr!("Velocidade: {rate}", rate = save_copy::speed_text(sound.speed))));
        }
        choices.extend(sound.effects.iter().map(|effect| (key(effect.kind), label(effect))));
        if let Some(mode) = &sound.replaygain {
            let mode = tr(if mode == "album" { "Por álbum" } else { "Por faixa" });
            choices.push((REPLAYGAIN, tr!("ReplayGain: {mode}", mode = mode)));
        }
        // Um "&" no nome de um preset não pode virar tecla de atalho.
        choices.iter_mut().for_each(|(_, label)| *label = label.replace('&', "&&"));
        let mut effects = vec![PITCH];
        effects.extend(choices.iter().map(|(key, label)| form::check(key, label, "")));
        let destination = DESTINATION;
        let groups =
            [Group { title: "Efeitos da cópia", fields: &effects }, Group { title: "Destino", fields: &destination }];
        let title = tr("Salvar cópia");
        let mut shown: std::collections::HashMap<&str, Value> =
            choices.iter().map(|(key, _)| (*key, true.into())).collect();
        shown.insert("pitch", sound.pitch.into());
        for key in ["save_copy_same_folder", "save_copy_directory"] {
            shown.insert(key, self.state.borrow().settings.value(key).clone());
        }
        loop {
            let question = Question {
                title: title.clone(),
                intro: tr!("Cópia de “{name}”", name = display_name(&source)),
                groups: &groups,
                confirm: tr("&Salvar"),
                refresh: |form| {
                    form.enable("save_copy_directory", form.value("save_copy_same_folder").as_bool() == Some(false));
                },
            };
            let read = |key: &str| shown.get(key).cloned().unwrap_or_default();
            for (key, value) in form::ask(&self.ui.frame, &question, &read)? {
                shown.insert(key, value);
            }
            let chosen = |key: &str| shown.get(key).and_then(Value::as_bool).unwrap_or(false);
            let pitch = shown["pitch"].as_i64().unwrap_or(0);
            let folder = shown["save_copy_directory"].as_str().unwrap_or_default().to_owned();
            let other = !chosen("save_copy_same_folder");
            let nothing = pitch == 0 && !choices.iter().any(|(key, _)| chosen(key));
            if nothing || (other && !Path::new(&folder).is_absolute()) {
                let text = if nothing {
                    "Mude o tom ou deixe pelo menos um efeito marcado para salvar a cópia."
                } else {
                    "Escolha uma pasta de destino para a cópia."
                };
                dialogs::warn(&self.ui.frame, &title, &tr(text));
                continue;
            }
            self.set_setting("save_copy_same_folder", !other);
            self.set_setting("save_copy_directory", folder.clone());
            return Some(Request {
                source,
                folder: other.then(|| PathBuf::from(folder)),
                pitch,
                speed: if chosen(SPEED) { sound.speed } else { 1.0 },
                filters: sound.effects.into_iter().filter(|e| chosen(key(e.kind))).map(|e| e.filter).collect(),
                replaygain: sound.replaygain.filter(|_| chosen(REPLAYGAIN)),
            });
        }
    }

    fn start_copy(self: &Rc<Self>, request: Request, install: bool) {
        self.announce(tr("Salvando a cópia."), Notice::Progress);
        self.status(&tr("Salvando a cópia..."));
        COPYING.with(|queue| *queue.borrow_mut() = Some(Queue::new(1)));
        task_progress::set(task_progress::SAVE_COPY, None);
        let stop = Stop::default();
        self.saving_copy.replace(Some(stop.clone()));
        let storage = self.storage.clone();
        let work = move || {
            let ffmpeg = match prepare_ffmpeg(&storage, install, &stop) {
                Ok(Some(ffmpeg)) => ffmpeg,
                Ok(None) => return Err(tr("O FFmpeg não foi encontrado.")),
                Err(_) if stop.is_cancelled() => return Ok(None),
                Err(reason) => return Err(reason),
            };
            post(|app| app.status(&tr("Salvando a cópia...")));
            let mut last = -1;
            let progress = |percent: i64| {
                if percent != last {
                    last = percent;
                    post(move |app| show_percent(app, percent));
                }
            };
            let result = save_copy::save(&ffmpeg, &request, &stop, progress);
            if stop.is_cancelled() { Ok(None) } else { result.map(Some) }
        };
        // Se a gravação quebrar, a cópia não pode ficar "em andamento" para sempre.
        let release = Release::app(copy_ended);
        self.in_background("copia", work, move |app, result: Result<Option<PathBuf>, String>| {
            release.now();
            let (text, notice) = match result {
                Ok(Some(path)) => {
                    let name = display_name(&path.to_string_lossy()).to_owned();
                    (tr!("Cópia salva: {name}.", name = name), Notice::Confirmations)
                }
                Ok(None) => (tr("Cópia cancelada."), Notice::Confirmations),
                Err(reason) => (tr!("Não foi possível salvar a cópia: {reason}", reason = reason), Notice::Errors),
            };
            app.status(&text);
            app.announce(text, notice);
        });
    }
}

/// A cópia acabou, bem ou mal: nada mais está em andamento.
fn copy_ended(app: &App) {
    app.saving_copy.replace(None);
    COPYING.with(|queue| queue.borrow_mut().take());
    task_progress::clear(task_progress::SAVE_COPY);
}

thread_local! {
    static COPYING: RefCell<Option<Queue>> = const { RefCell::new(None) };
}

fn with_copying<R>(change: impl FnOnce(&mut Queue) -> R) -> Option<R> {
    COPYING.with(|queue| queue.borrow_mut().as_mut().map(change))
}

fn state_text(queue: &Queue) -> String {
    match queue.percent {
        Some(percent) => tr!("Cópia em andamento: {percent}%.", percent = percent),
        None => tr("Cópia em andamento."),
    }
}

fn show_percent(app: &App, percent: i64) {
    let shown = with_copying(|queue| queue.advance(percent, Instant::now()));
    if shown == Some(true) {
        app.status(&tr!("Salvando a cópia... {percent}%", percent = percent));
        task_progress::set(task_progress::SAVE_COPY, Some(percent as f64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_far_the_copy_is() {
        let mut queue = Queue::new(1);
        assert_eq!(state_text(&queue), "Cópia em andamento.");
        queue.advance(37, Instant::now());
        assert_eq!(state_text(&queue), "Cópia em andamento: 37%.");
    }
}
