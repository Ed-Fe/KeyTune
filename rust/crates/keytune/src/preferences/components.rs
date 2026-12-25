//! Os componentes opcionais na tela: instalar o que as preferências pedem, manter
//! atualizado no intervalo escolhido e a janela para baixar, atualizar e remover.

use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use keytune_core::i18n::tr;
use keytune_core::settings::Settings;
use keytune_core::tr;
use keytune_net::youtube::Stop;
use keytune_resources::{Component, Options, Status};
use wxdragon::prelude::WxWidget;

use crate::app::{App, Notice, post};
use crate::background::Release;
use crate::dialogs::{self, ListAnswer};

/// Só um download de componentes de cada vez.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Se os recursos adicionais do YouTube Music estão sendo baixados ou atualizados agora
/// (`_youtube_music_dependency_update_in_progress`).
pub fn resources_updating() -> bool {
    BUSY.load(Ordering::SeqCst)
}
static STOP: Mutex<Option<Stop>> = Mutex::new(None);

/// Uma instalação a fazer. `force` baixa de novo mesmo com o componente no lugar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Job {
    pub component: Component,
    pub force: bool,
}

fn job(component: Component, force: bool) -> Job {
    Job { component, force }
}

/// O que instalar depois de salvar as preferências.
pub fn plan(before: &Settings, after: &Settings) -> Vec<Job> {
    let managed = after.bool("youtube_music_manage_dependencies");
    if !managed {
        return Vec::new();
    }
    let flag = |settings: &Settings, key: &str| settings.bool(key);
    if !flag(before, "youtube_music_manage_dependencies") {
        let mut jobs = vec![job(Component::YtDlp, false), job(Component::Node, false)];
        if after.bool("youtube_music_use_youtubejs") {
            jobs.push(job(Component::YoutubeJs, false));
        }
        return jobs;
    }
    if after.bool("youtube_music_use_youtubejs") && !flag(before, "youtube_music_use_youtubejs") {
        return vec![job(Component::Node, false), job(Component::YoutubeJs, false)];
    }
    // Trocar de canal baixa o yt-dlp de novo, para o programa trocar de verdade.
    if flag(before, "youtube_music_use_nightly_yt_dlp") != after.bool("youtube_music_use_nightly_yt_dlp") {
        return vec![job(Component::YtDlp, true)];
    }
    Vec::new()
}

/// Se já passou o intervalo desde a última atualização automática.
pub fn auto_update_due(last: i64, interval_hours: i64, now: i64) -> bool {
    last <= 0 || now - last >= interval_hours.clamp(1, 720) * 3600
}

/// O que atualizar ao abrir o programa, se a atualização automática está ligada e é hora.
pub fn auto_plan(settings: &Settings, now: i64) -> Vec<Job> {
    let wanted =
        settings.bool("youtube_music_manage_dependencies") && settings.bool("youtube_music_auto_update_dependencies");
    let last = settings.int("youtube_music_dependency_last_auto_update_epoch");
    if !wanted || !auto_update_due(last, settings.int("youtube_music_dependency_update_interval_hours"), now) {
        return Vec::new();
    }
    let mut jobs = vec![job(Component::YtDlp, true), job(Component::Node, false)];
    if settings.bool("youtube_music_use_youtubejs") {
        jobs.push(job(Component::YoutubeJs, false));
    }
    jobs
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64)
}

/// A linha de um componente na lista.
fn describe(storage: &Path, component: Component) -> String {
    let status = match keytune_resources::status(storage, component) {
        Status::Managed => tr("instalado"),
        Status::Elsewhere => tr("encontrado em outro lugar do computador"),
        Status::Missing => tr!("não instalado (cerca de {size} MB para baixar)", size = component.download_mb()),
    };
    tr!("{name}: {status}. {purpose}.", name = component.name(), status = status, purpose = component.purpose())
}

/// Como a versão de um componente aparece na frase: o yt-dlp diz só o número e os pacotes já
/// trazem o nome de cada parte (`node 22.1.0, youtubejs 1.2.3`).
fn version_label(component: Component, version: &str) -> String {
    let version = version.trim();
    match component {
        Component::YtDlp if version.is_empty() => format!("{} {}", component.name(), tr("desconhecida")),
        Component::YtDlp => format!("{} {version}", component.name()),
        Component::Node | Component::YoutubeJs if !version.is_empty() => version.to_owned(),
        _ => component.name().to_owned(),
    }
}

/// As versões, como `yt-dlp 2025.1.1, node 22.1.0`.
fn versions_text(done: &[(Component, Result<String, String>)]) -> String {
    let versions: Vec<String> = done
        .iter()
        .filter(|(component, _)| *component != Component::Ffmpeg)
        .filter_map(|(component, result)| Some(version_label(*component, result.as_ref().ok()?)))
        .collect();
    if versions.is_empty() { tr("versão indisponível") } else { versions.join(", ") }
}

impl App {
    /// A janela para ver o que está instalado e baixar, atualizar ou remover.
    pub fn manage_components(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Gerenciar componentes");
        let mut row = 0;
        loop {
            let busy = BUSY.load(Ordering::SeqCst);
            let items: Vec<String> =
                Component::ALL.iter().map(|component| describe(&self.storage, *component)).collect();
            let mut actions = vec![tr("&Baixar ou atualizar"), tr("&Remover")];
            if busy {
                actions = vec![tr("Cancelar o &download")];
            }
            let label = if busy { tr("Há um download de componentes em andamento.") } else { tr("&Componentes:") };
            // Não há Python para copiar: a janela só tem os botões das ações e o que fecha.
            let extras = dialogs::Extras { only_close: true, ..dialogs::Extras::default() };
            let answer = dialogs::list_with(parent, &title, &label, &items, row, &actions, extras);
            let ListAnswer::Action(action, chosen) = answer else { return };
            if busy {
                if let Some(stop) = STOP.lock().ok().and_then(|stop| stop.clone()) {
                    stop.cancel();
                }
                return;
            }
            row = chosen.unwrap_or(row);
            let component = Component::ALL[row];
            match action {
                0 => {
                    let force = keytune_resources::status(&self.storage, component) == Status::Managed;
                    self.install_components(vec![job(component, force)], false);
                    return;
                }
                _ => self.remove_component(parent, component),
            }
        }
    }

    fn remove_component(&self, parent: &dyn WxWidget, component: Component) {
        if keytune_resources::status(&self.storage, component) != Status::Managed {
            let text =
                tr!("{name} não está na pasta de recursos do KeyTune; não há o que remover.", name = component.name());
            dialogs::warn(parent, &tr("Gerenciar componentes"), &text);
            return;
        }
        let question = tr!(
            "Remover o {name} da pasta de recursos do KeyTune? Dá para baixar de novo depois.",
            name = component.name()
        );
        if !dialogs::confirm(parent, &tr("Gerenciar componentes"), &question) {
            return;
        }
        match keytune_resources::remove(&self.storage, component) {
            Ok(()) => self.announce(tr!("{name} removido.", name = component.name()), Notice::Confirmations),
            Err(problem) => dialogs::warn(parent, &tr("Gerenciar componentes"), &problem),
        }
    }

    /// Depois de salvar as preferências: instala o que passou a ser pedido.
    pub fn components_after_save(self: &Rc<Self>, before: &Settings) {
        let after = self.state.borrow().settings.clone();
        let jobs = plan(before, &after);
        if jobs.is_empty() {
            return;
        }
        let text = if jobs.iter().all(|job| job.component != Component::YtDlp) {
            tr("Preparando Node.js e YouTube.js...")
        } else if jobs.iter().all(|job| job.force) {
            let channel = if after.bool("youtube_music_use_nightly_yt_dlp") { tr("nightly") } else { tr("estável") };
            tr!("Reinstalando yt-dlp na versão {channel}...", channel = channel)
        } else {
            tr("Recursos adicionais do YouTube Music ativados. Preparando dependências...")
        };
        self.status(&text);
        self.install_components(jobs, true);
    }

    /// Ao abrir o programa: atualiza os componentes, se a pessoa pediu e já é hora.
    pub fn update_components_if_due(self: &Rc<Self>) {
        let settings = self.state.borrow().settings.clone();
        let jobs = auto_plan(&settings, now());
        if !jobs.is_empty() {
            self.install_components(jobs, false);
        }
    }

    /// Baixa e instala, um de cada vez, fora da tela, falando o começo e o fim.
    fn install_components(self: &Rc<Self>, jobs: Vec<Job>, manual: bool) {
        if BUSY.swap(true, Ordering::SeqCst) {
            self.announce(tr("Há um download de componentes em andamento."), Notice::Errors);
            return;
        }
        let stop = Stop::default();
        if let Ok(mut slot) = STOP.lock() {
            *slot = Some(stop.clone());
        }
        let message = tr(
            "Atualizando os recursos adicionais do YouTube Music. A central ficará disponível quando a atualização terminar.",
        );
        self.status(&message);
        self.announce(message, Notice::Progress);
        let (storage, nightly) =
            (self.storage.clone(), self.state.borrow().settings.bool("youtube_music_use_nightly_yt_dlp"));
        let work = move || run_jobs(&storage, &jobs, nightly, &stop);
        // Se o download quebrar, a janela de componentes não pode ficar ocupada para sempre.
        let release = Release::new(|| {
            BUSY.store(false, Ordering::SeqCst);
            if let Ok(mut slot) = STOP.lock() {
                *slot = None;
            }
        });
        self.in_background("componentes", work, move |app, done| {
            release.now();
            app.finish_components(done, manual);
        });
    }

    fn finish_components(&self, done: Vec<(Component, Result<String, String>)>, manual: bool) {
        let failed: Vec<&(Component, Result<String, String>)> =
            done.iter().filter(|(_, result)| result.is_err()).collect();
        if done.iter().any(|(_, result)| result.is_ok()) {
            self.set_setting("youtube_music_dependency_last_auto_update_epoch", now());
        }
        if let Some((component, Err(reason))) = failed.first() {
            let text = tr("Não foi possível atualizar automaticamente os recursos adicionais do YouTube Music.");
            self.status(&text);
            self.announce(text.clone(), Notice::Errors);
            if manual {
                let detail = tr!("Detalhes: {detail}", detail = format!("{}: {reason}", component.name()));
                dialogs::warn(&self.ui.frame, "YouTube Music", &format!("{text}\n\n{detail}"));
            }
            return;
        }
        let text = tr!("Recursos adicionais do YouTube Music prontos ({versions}).", versions = versions_text(&done));
        self.status(&text);
        if manual || !done.is_empty() {
            self.announce(text, Notice::Confirmations);
        }
    }
}

/// O trabalho de instalar cada componente, com o andamento na barra de status.
fn run_jobs(storage: &Path, jobs: &[Job], nightly: bool, stop: &Stop) -> Vec<(Component, Result<String, String>)> {
    let mut done = Vec::new();
    for job in jobs {
        if stop.is_cancelled() {
            break;
        }
        let present = keytune_resources::status(storage, job.component) != Status::Missing;
        if present && !job.force {
            done.push((job.component, Ok(keytune_resources::version(storage, job.component).unwrap_or_default())));
            continue;
        }
        let name = job.component.name();
        let show = |text: String| post(move |app| app.status(&text));
        show(tr!("Baixando {name}...", name = name));
        let mut last = -1;
        let mut progress = |percent: i64| {
            if percent != last {
                last = percent;
                show(format!("{} {percent}%", tr!("Baixando {name}...", name = name)));
            }
        };
        let result = keytune_resources::install(storage, job.component, Options { nightly }, stop, &mut progress);
        done.push((job.component, result));
    }
    done
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn settings(pairs: &[(&str, serde_json::Value)]) -> Settings {
        let mut settings = Settings::default();
        for (key, value) in pairs {
            settings.set(key, value.clone());
        }
        settings
    }

    #[test]
    fn turning_the_integration_on_installs_what_is_missing() {
        let before = settings(&[("youtube_music_manage_dependencies", json!(false))]);
        let after = settings(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_use_youtubejs", json!(true)),
        ]);
        let components: Vec<Component> = plan(&before, &after).iter().map(|job| job.component).collect();
        assert_eq!(components, [Component::YtDlp, Component::Node, Component::YoutubeJs]);
        assert!(plan(&after, &after).is_empty());
        assert!(plan(&after, &before).is_empty());
    }

    #[test]
    fn youtubejs_alone_needs_node_too() {
        let before = settings(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_use_youtubejs", json!(false)),
        ]);
        let after = settings(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_use_youtubejs", json!(true)),
        ]);
        let components: Vec<Component> = plan(&before, &after).iter().map(|job| job.component).collect();
        assert_eq!(components, [Component::Node, Component::YoutubeJs]);
    }

    #[test]
    fn changing_the_channel_downloads_ytdlp_again() {
        let before = settings(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_use_nightly_yt_dlp", json!(true)),
        ]);
        let after = settings(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_use_nightly_yt_dlp", json!(false)),
        ]);
        assert_eq!(plan(&before, &after), [job(Component::YtDlp, true)]);
    }

    #[test]
    fn the_automatic_update_waits_for_the_interval() {
        assert!(auto_update_due(0, 24, 1000));
        assert!(!auto_update_due(1000, 24, 1000 + 3600));
        assert!(auto_update_due(1000, 24, 1000 + 24 * 3600));
        assert!(auto_update_due(1000, 0, 1000 + 3600), "o intervalo mínimo é de uma hora");
        let on = settings(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_auto_update_dependencies", json!(true)),
            ("youtube_music_dependency_last_auto_update_epoch", json!(0)),
        ]);
        assert_eq!(auto_plan(&on, 5000)[0], job(Component::YtDlp, true));
        let off = settings(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_auto_update_dependencies", json!(false)),
        ]);
        assert!(auto_plan(&off, 5000).is_empty());
        assert!(auto_plan(&Settings::default(), 5000).is_empty());
    }

    #[test]
    fn versions_are_listed_by_component() {
        let done = vec![
            (Component::YtDlp, Ok("2025.1.1".to_owned())),
            (Component::Node, Ok("node 22.1.0".to_owned())),
            (Component::YoutubeJs, Ok(String::new())),
            (Component::Ffmpeg, Ok(String::new())),
        ];
        assert_eq!(versions_text(&done), "yt-dlp 2025.1.1, node 22.1.0, YouTube.js");
        assert_eq!(versions_text(&[(Component::YtDlp, Ok(String::new()))]), "yt-dlp desconhecida");
        assert_eq!(versions_text(&[(Component::Node, Err("x".to_owned()))]), "versão indisponível");
        assert_eq!(versions_text(&[]), "versão indisponível");
    }
}
