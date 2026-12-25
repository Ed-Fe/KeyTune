//! O equalizador: escolher, criar, editar e excluir presets.

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::settings::custom_preset_id;
use keytune_core::sound::{self, Preset, catalog};
use keytune_core::tr;
use serde_json::{Value, json};

use crate::app::{App, Notice};
use crate::dialogs::{self, Checks, Extras, ListAnswer};
use crate::form::{self, Field, Group, Question};

const BANDS: [&str; 10] = ["b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9"];

/// "60 Hz", "3 kHz".
fn frequency(hertz: f64) -> String {
    if hertz >= 1000.0 { format!("{} kHz", hertz / 1000.0) } else { format!("{hertz:.0} Hz") }
}

/// Os modos do ReplayGain: o valor guardado, o nome e o que ele faz.
const REPLAYGAIN: [(&str, &str, &str); 3] = [
    ("off", "Desligado", "O ganho gravado nos arquivos é ignorado."),
    ("track", "Por faixa", "Cada faixa toca no volume medido para ela."),
    ("album", "Por álbum", "O álbum inteiro sobe ou desce junto, sem mudar a diferença entre as faixas."),
];

/// O que o resumo do preset diz: a descrição, a pré-amplificação e uma linha por banda.
fn preset_summary(preset: &Preset, frequencies_hz: &[f64]) -> String {
    let description = preset.description.trim();
    let description = if !description.is_empty() {
        if is_builtin(preset) { tr(description) } else { description.to_owned() }
    } else if is_builtin(preset) {
        tr("Preset embutido sem descrição adicional.")
    } else {
        tr("Preset personalizado sem descrição adicional.")
    };
    let mut lines =
        vec![description, String::new(), format!("{} {:+.1} dB", tr("Pré-amplificação:"), preset.preamp_db)];
    for (hertz, gain) in frequencies_hz.iter().zip(&preset.band_gains_db) {
        lines.push(format!("{}: {gain:+.1} dB", frequency(*hertz)));
    }
    lines.join("\n")
}

fn shown_name(preset: &Preset) -> String {
    if is_builtin(preset) { tr(&preset.name) } else { preset.name.clone() }
}

fn is_builtin(preset: &Preset) -> bool {
    preset.id.starts_with("builtin:")
}

fn renamed(preset: &Preset, name: String) -> Preset {
    let mut copy = preset.clone();
    copy.name = name;
    copy
}

/// O nome, com um número se outro preset já o usa.
fn free_name(base: &str, presets: &[Preset]) -> String {
    let taken = |name: &str| presets.iter().any(|preset| shown_name(preset).to_lowercase() == name.to_lowercase());
    let names = std::iter::once(base.to_owned()).chain((2..).map(|number| format!("{base} {number}")));
    names.into_iter().find(|name| !taken(name)).unwrap_or_default()
}

impl App {
    pub fn show_equalizer(self: &Rc<Self>) {
        let mut focus: Option<String> = None;
        loop {
            let presets = sound::presets(&self.state.borrow().settings);
            let current = self.current_preset();
            let wanted = focus.take().or_else(|| current.clone()).unwrap_or_default();
            let selected = presets.iter().position(|preset| preset.id == wanted).unwrap_or(0);
            let names: Vec<String> = presets
                .iter()
                .map(|preset| {
                    let suffix = if is_builtin(preset) { tr(" (embutido)") } else { String::new() };
                    format!("{}{suffix}", shown_name(preset))
                })
                .collect();
            let actions = [
                "&Novo...",
                "&Editar...",
                "&Duplicar...",
                "E&xcluir",
                "Efeito es&pecial",
                "&Compressor",
                "Replay&Gain",
                "&Resumo do preset...",
            ]
            .map(tr);
            let title = tr("Equalizador");
            let turned_off = Rc::new(Cell::new(false));
            let checks = self.equalizer_checks(&presets, turned_off.clone());
            let extras = Extras { checks: Some(checks), ..Extras::default() };
            let label = tr("Prese&t:");
            let answer = dialogs::list_with(&self.ui.frame, &title, &label, &names, selected, &actions, extras);
            let (action, preset) = match answer {
                ListAnswer::Cancelled => return,
                // Quem desligou aqui e deu OK quer sair com ele desligado.
                ListAnswer::Chosen(_) if turned_off.get() => return,
                ListAnswer::Chosen(row) => {
                    self.use_preset(&presets[row].id, &shown_name(&presets[row]));
                    return;
                }
                ListAnswer::Action(action, row) => (action, presets[row.unwrap_or(selected)].clone()),
            };
            focus = Some(preset.id.clone());
            match action {
                0 => {
                    let title = tr("Novo preset do equalizador");
                    let intro = tr("Crie um preset personalizado. Ele fica salvo nas preferências.");
                    let name = free_name(&tr("Preset personalizado"), &presets);
                    let mut base = renamed(&preset, name);
                    base.preamp_db = 0.0;
                    base.band_gains_db.fill(0.0);
                    focus = self.create_preset(title, intro, base, &presets).or(focus);
                }
                // Um embutido não muda: o que se edita é uma cópia dele.
                1 if is_builtin(&preset) => {
                    let intro = tr("Crie uma cópia editável do preset selecionado.");
                    let name = free_name(&tr!("{name} personalizado", name = shown_name(&preset)), &presets);
                    let base = renamed(&preset, name);
                    let title = tr("Salvar cópia do preset embutido");
                    focus = self.create_preset(title, intro, base, &presets).or(focus);
                }
                1 => self.edit_preset(preset, &presets),
                2 => {
                    let title = tr!("Duplicar preset: {name}", name = shown_name(&preset));
                    let intro = tr("Crie uma cópia editável do preset selecionado.");
                    let name = free_name(&tr!("{name} personalizado", name = shown_name(&preset)), &presets);
                    focus = self.create_preset(title, intro, renamed(&preset, name), &presets).or(focus);
                }
                3 => self.delete_preset(&preset),
                4 => self.choose_effect(),
                5 => self.choose_compressor(),
                6 => self.choose_replaygain(),
                _ => self.show_preset_summary(&preset),
            }
        }
    }

    /// As caixas de ligar o equalizador e de separar o desta aba.
    fn equalizer_checks(self: &Rc<Self>, presets: &[Preset], turned_off: Rc<Cell<bool>>) -> Checks {
        let values = |app: &App| {
            let state = app.state.borrow();
            vec![
                app.current_preset().is_some(),
                state.playing().equalizer_custom,
                state.settings.bool("audio_normalization_enabled"),
                state.settings.bool("audio_skip_silence_enabled"),
            ]
        };
        let (app, presets) = (self.clone(), presets.to_vec());
        Checks {
            labels: [
                "Ativar &equalizador",
                "Usar um equalizador só para esta a&ba",
                "Nor&malizar volume",
                "P&ular silêncio",
            ]
            .map(tr)
            .to_vec(),
            values: values(self),
            change: Box::new(move |index, on, row| {
                match row.and_then(|row| presets.get(row)) {
                    _ if index == 1 => app.toggle_own_equalizer(),
                    _ if index == 2 => app.set_sound_flag("audio_normalization_enabled", on),
                    _ if index == 3 => app.set_sound_flag("audio_skip_silence_enabled", on),
                    Some(preset) if on => app.use_preset(&preset.id, &shown_name(preset)),
                    _ => app.disable_equalizer(),
                }
                let values = values(&app);
                // Só a primeira caixa desliga: depois dela, o OK não liga de novo.
                if index == 0 {
                    turned_off.set(!values[0]);
                }
                values
            }),
        }
    }

    /// Liga ou desliga a normalização de volume ou o pular silêncio, e diz como ficou.
    fn set_sound_flag(&self, key: &str, on: bool) {
        if self.state.borrow().settings.bool(key) == on {
            return;
        }
        if key == "audio_normalization_enabled" {
            self.toggle_sound(key, "Normalização de volume ligada.", "Normalização de volume desligada.");
        } else {
            let enabled = "Pular silêncio ligado. As pausas longas passam rápido; rádios ao vivo tocam normal.";
            self.toggle_sound(key, enabled, "Pular silêncio desligado.");
        }
    }

    /// O modo do ReplayGain: desligado, por faixa ou por álbum.
    fn choose_replaygain(&self) {
        let current = self.state.borrow().settings.text("audio_replaygain_mode").to_owned();
        let names: Vec<String> = REPLAYGAIN.iter().map(|(_, name, _)| tr(name)).collect();
        let selected = REPLAYGAIN.iter().position(|(mode, ..)| *mode == current).unwrap_or(0);
        let label = tr("Replay&Gain");
        let Some(index) = dialogs::choose(&self.ui.frame, &tr("Efeitos"), &label, &names, selected) else { return };
        let (mode, name, description) = REPLAYGAIN[index];
        if mode == current {
            return;
        }
        self.set_setting("audio_replaygain_mode", mode);
        self.apply_filters();
        let mut text = tr!("ReplayGain: {mode}. {description}", mode = tr(name), description = tr(description));
        if mode != "off" && self.state.borrow().settings.bool("audio_normalization_enabled") {
            text = format!("{text} {}", tr("A normalização de volume fica só para os arquivos sem ReplayGain."));
        }
        self.announce(text, Notice::State);
    }

    /// A descrição do preset, a pré-amplificação e o ganho de cada banda, para ler.
    fn show_preset_summary(&self, preset: &Preset) {
        let text = preset_summary(preset, &catalog().frequencies_hz);
        dialogs::read_text(&self.ui.frame, &shown_name(preset), &tr("Resumo do preset"), &text);
    }

    /// A aba que toca ganha um equalizador só dela, igual ao geral, ou volta a seguir o geral.
    fn toggle_own_equalizer(&self) {
        let (own, title) = {
            let mut state = self.state.borrow_mut();
            let enabled = state.settings.bool("equalizer_enabled");
            let preset = state.settings.text("equalizer_preset_id").to_owned();
            let playlist = state.playing_mut();
            playlist.equalizer_custom = !playlist.equalizer_custom;
            if playlist.equalizer_custom {
                playlist.equalizer_enabled = enabled;
                playlist.equalizer_preset_id = preset;
            }
            (playlist.equalizer_custom, playlist.title.clone())
        };
        self.apply_filters();
        let text = if own {
            tr!("A aba {tab} agora tem um equalizador só dela.", tab = title)
        } else {
            tr!("A aba {tab} voltou a seguir o equalizador de todas as abas.", tab = title)
        };
        self.announce(text, Notice::State);
    }

    /// O preset em uso, se o equalizador está ligado.
    fn current_preset(&self) -> Option<String> {
        let state = self.state.borrow();
        let playlist = state.playing();
        if playlist.equalizer_custom {
            return playlist.equalizer_enabled.then(|| playlist.equalizer_preset_id.clone());
        }
        let settings = &state.settings;
        settings.bool("equalizer_enabled").then(|| settings.text("equalizer_preset_id").to_owned())
    }

    /// Pergunta o nome e os ganhos. `own` é o preset que está sendo editado.
    fn ask_preset(
        &self,
        title: String,
        intro: String,
        preset: &Preset,
        presets: &[Preset],
        own: Option<&str>,
    ) -> Option<(String, f64, Vec<f64>)> {
        let labels: Vec<String> =
            catalog().frequencies_hz.iter().map(|hertz| tr!("Banda {freq}", freq = frequency(*hertz))).collect();
        let bands: Vec<Field> =
            BANDS.iter().zip(&labels).map(|(key, label)| Field::Gain { key, label, help: "" }).collect();
        let name_field =
            [Field::Text { key: "name", label: "&Nome do preset:", help: "Curto e fácil de reconhecer." }];
        let preamp_field = [Field::Gain {
            key: "preamp",
            label: "&Pré-amplificação:",
            help: "Ajusta o ganho geral antes das bandas. Se o som distorcer, reduza este valor.",
        }];
        let groups = [
            Group { title: "Identificação do preset", fields: &name_field },
            Group { title: "Pré-amplificação", fields: &preamp_field },
            Group { title: "Bandas do equalizador", fields: &bands },
        ];
        let mut shown: std::collections::HashMap<&str, Value> =
            BANDS.iter().zip(&preset.band_gains_db).map(|(key, gain)| (*key, json!(gain))).collect();
        shown.insert("name", preset.name.clone().into());
        shown.insert("preamp", json!(preset.preamp_db));
        loop {
            let question = Question {
                title: title.clone(),
                intro: intro.clone(),
                groups: &groups,
                confirm: tr("&Salvar"),
                refresh: |_| {},
            };
            let read = |key: &str| shown.get(key).cloned().unwrap_or_default();
            for (key, value) in form::ask(&self.ui.frame, &question, &read)? {
                shown.insert(key, value);
            }
            let name = shown["name"].as_str().unwrap_or_default().to_owned();
            let taken = |preset: &Preset| {
                Some(preset.id.as_str()) != own && shown_name(preset).to_lowercase() == name.to_lowercase()
            };
            let problem = if name.is_empty() {
                "Digite um nome para o preset antes de salvar."
            } else if presets.iter().any(taken) {
                "Já existe um preset com esse nome. Escolha outro nome."
            } else {
                let gain = |key: &str| shown[key].as_f64().unwrap_or(0.0);
                return Some((name, gain("preamp"), BANDS.iter().map(|key| gain(key)).collect()));
            };
            dialogs::warn(&self.ui.frame, &tr("Preset do equalizador"), &tr(problem));
        }
    }

    /// Cria e já aplica. Devolve o id.
    fn create_preset(&self, title: String, intro: String, base: Preset, presets: &[Preset]) -> Option<String> {
        let (name, preamp, gains) = self.ask_preset(title, intro, &base, presets, None)?;
        let id = custom_preset_id();
        self.change_presets(|list| {
            list.push(json!({"id": id, "name": name, "preamp_db": preamp, "band_gains_db": gains}));
        });
        self.select_preset(&id);
        self.announce(tr!("Preset criado e aplicado: {name}.", name = name), Notice::Confirmations);
        Some(id)
    }

    fn edit_preset(&self, preset: Preset, presets: &[Preset]) {
        let title = tr!("Editar preset: {name}", name = preset.name);
        let intro = tr("Altere o nome, a pré-amplificação e as bandas do preset personalizado.");
        let Some((name, preamp, gains)) = self.ask_preset(title, intro, &preset, presets, Some(&preset.id)) else {
            return;
        };
        self.change_presets(|list| {
            if let Some(entry) = list.iter_mut().find(|entry| entry["id"] == preset.id.as_str()) {
                *entry = json!({"id": preset.id, "name": name, "preamp_db": preamp, "band_gains_db": gains});
            }
        });
        self.apply_filters();
        self.announce(tr!("Preset atualizado: {name}.", name = name), Notice::Confirmations);
    }

    fn delete_preset(&self, preset: &Preset) {
        if is_builtin(preset) {
            self.announce(tr("Presets embutidos não podem ser excluídos."), Notice::Errors);
            return;
        }
        let question = tr!("Deseja realmente excluir o preset {name}?", name = preset.name);
        if !dialogs::confirm(&self.ui.frame, &tr("Excluir preset do equalizador"), &question) {
            return;
        }
        self.change_presets(|list| list.retain(|entry| entry["id"] != preset.id.as_str()));
        {
            // Quem usava o preset volta ao padrão.
            let default = keytune_core::constants::DEFAULT_EQUALIZER_PRESET_ID;
            let mut state = self.state.borrow_mut();
            if state.settings.text("equalizer_preset_id") == preset.id {
                state.settings.set("equalizer_preset_id", default);
            }
            for tab in &mut state.tabs {
                if tab.playlist.equalizer_preset_id == preset.id {
                    tab.playlist.equalizer_preset_id = default.to_owned();
                }
            }
        }
        self.save_settings();
        self.apply_filters();
        self.announce(tr!("Preset excluído: {name}.", name = preset.name), Notice::Confirmations);
    }

    fn change_presets(&self, change: impl FnOnce(&mut Vec<Value>)) {
        let mut list = match self.state.borrow().settings.value("equalizer_custom_presets") {
            Value::Array(list) => list.clone(),
            _ => Vec::new(),
        };
        change(&mut list);
        self.set_setting("equalizer_custom_presets", list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_frequencies() {
        assert_eq!((frequency(60.0), frequency(12000.0)), ("60 Hz".into(), "12 kHz".into()));
        assert_eq!(BANDS.len(), catalog().frequencies_hz.len());
        let presets = sound::presets(&keytune_core::settings::Settings::default());
        assert_eq!((free_name("Meu", &presets), free_name("padrão", &presets)), ("Meu".into(), "padrão 2".into()));
    }

    #[test]
    fn the_summary_has_the_description_the_preamp_and_one_line_per_band() {
        let presets = sound::presets(&keytune_core::settings::Settings::default());
        let flat = presets.iter().find(|preset| preset.id == "builtin:flat").unwrap();
        let lines: Vec<String> = preset_summary(flat, &catalog().frequencies_hz).lines().map(str::to_owned).collect();
        assert_eq!(lines[0], "Curva neutra, útil para manter o som original da mídia.");
        assert_eq!((lines[1].as_str(), lines[2].as_str()), ("", "Pré-amplificação: +0.0 dB"));
        assert_eq!((lines[3].as_str(), lines.len()), ("60 Hz: +0.0 dB", 13));
        let mut custom = flat.clone();
        (custom.id, custom.name, custom.description) = ("custom:a".into(), "A".into(), String::new());
        assert!(preset_summary(&custom, &[]).starts_with("Preset personalizado sem descrição adicional."));
    }

    #[test]
    fn replaygain_modes_are_the_ones_the_settings_know() {
        let modes: Vec<&str> = REPLAYGAIN.iter().map(|(mode, ..)| *mode).collect();
        assert_eq!(modes, ["off", "track", "album"]);
    }
}
