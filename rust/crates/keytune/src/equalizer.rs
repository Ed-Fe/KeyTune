//! O equalizador: escolher, criar, editar e excluir presets. A aba está em `tab`.

mod tab;

pub use tab::EqualizerTab;

use keytune_core::i18n::tr;
use keytune_core::settings::custom_preset_id;
use keytune_core::sound::{Preset, catalog};
use keytune_core::tr;
use serde_json::{Value, json};
use wxdragon::prelude::WxWidget;

use crate::app::{App, Notice};
use crate::dialogs;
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

/// O preset a que o próximo giro do dial leva. `current` é a linha do preset que está escolhido,
/// com o equalizador ligado ou não; `step` é 1 ou -1. Desligado, o primeiro giro só liga no preset
/// que já estava escolhido.
fn dial_index(count: usize, current: Option<usize>, enabled: bool, step: isize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match current {
        Some(index) if !enabled => index,
        Some(index) => (index as isize + step).rem_euclid(count as isize) as usize,
        None => 0,
    })
}

/// "Rock, 3 de 12."
fn dial_text(name: &str, index: usize, total: usize) -> String {
    tr!("{name}, {position} de {total}.", name = name, position = index + 1, total = total)
}

/// O texto que diz o que a normalização de volume faz, ligada ou desligada.
fn normalization_text(on: bool) -> String {
    tr(if on {
        "Mídias gravadas baixo e alto tocam com volume parecido."
    } else {
        "Cada mídia toca com o volume original."
    })
}

impl App {
    /// Passa ao preset vizinho, como quem gira o dial de um rádio; liga o equalizador se preciso.
    pub(crate) fn step_preset(&self, forward: bool) {
        if !tab::is_available() {
            self.announce(tr("O equalizador não está disponível nesta instalação."), Notice::Errors);
            return;
        }
        let (presets, current, enabled) = {
            let state = self.state.borrow();
            let presets = keytune_core::sound::presets(&state.settings);
            let playlist = state.playing();
            let (enabled, id) = if playlist.equalizer_custom {
                (playlist.equalizer_enabled, playlist.equalizer_preset_id.as_str())
            } else {
                (state.settings.bool("equalizer_enabled"), state.settings.text("equalizer_preset_id"))
            };
            let current = presets.iter().position(|preset| preset.id == id);
            (presets, current, enabled)
        };
        let Some(index) = dial_index(presets.len(), current, enabled, if forward { 1 } else { -1 }) else { return };
        self.select_preset(&presets[index].id);
        self.announce(dial_text(&shown_name(&presets[index]), index, presets.len()), Notice::State);
    }

    /// Liga ou desliga a normalização de volume ou o pular silêncio, e diz como ficou.
    pub(crate) fn set_sound_flag(&self, key: &str, on: bool) {
        if self.state.borrow().settings.bool(key) == on {
            return;
        }
        if key == "audio_normalization_enabled" {
            self.set_setting(key, on);
            self.apply_filters();
            let message =
                tr(if on { "Normalização de volume ligada." } else { "Normalização de volume desligada." });
            self.announce(format!("{message} {}", normalization_text(on)), Notice::State);
        } else {
            let enabled = "Pular silêncio ligado. As pausas longas passam rápido; rádios ao vivo tocam normal.";
            self.toggle_sound(key, enabled, "Pular silêncio desligado.");
        }
    }

    /// A normalização de volume vira o contrário do que está.
    pub(crate) fn toggle_normalization(&self) {
        let on = !self.state.borrow().settings.bool("audio_normalization_enabled");
        self.set_sound_flag("audio_normalization_enabled", on);
    }

    /// A aba que toca ganha um equalizador só dela, igual ao geral, ou volta a seguir o geral.
    fn set_own_equalizer(&self, own: bool) {
        let title = {
            let mut state = self.state.borrow_mut();
            let enabled = state.settings.bool("equalizer_enabled");
            let preset = state.settings.text("equalizer_preset_id").to_owned();
            let playlist = state.playing_mut();
            playlist.equalizer_custom = own;
            if own {
                playlist.equalizer_enabled = enabled;
                playlist.equalizer_preset_id = preset;
            }
            playlist.title.clone()
        };
        self.apply_filters();
        let text = if own {
            tr!("A aba {tab} agora tem um equalizador só dela.", tab = title)
        } else {
            tr!("A aba {tab} voltou a seguir o equalizador de todas as abas.", tab = title)
        };
        self.announce(text, Notice::State);
    }

    /// Pergunta o nome e os ganhos. `own` é o preset que está sendo editado.
    fn ask_preset(
        &self,
        parent: &dyn WxWidget,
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
            for (key, value) in form::ask(parent, &question, &read)? {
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
            dialogs::warn(parent, &tr("Preset do equalizador"), &tr(problem));
        }
    }

    /// Cria e já aplica o preset novo.
    fn create_preset(&self, parent: &dyn WxWidget, title: String, intro: String, base: Preset, presets: &[Preset]) {
        let Some((name, preamp, gains)) = self.ask_preset(parent, title, intro, &base, presets, None) else { return };
        let id = custom_preset_id();
        self.change_presets(|list| {
            list.push(json!({"id": id, "name": name, "preamp_db": preamp, "band_gains_db": gains}));
        });
        self.select_preset(&id);
        self.announce(tr!("Preset criado e aplicado: {name}.", name = name), Notice::Confirmations);
    }

    fn edit_preset(&self, parent: &dyn WxWidget, preset: Preset, presets: &[Preset]) {
        let title = tr!("Editar preset: {name}", name = preset.name);
        let intro = tr("Altere o nome, a pré-amplificação e as bandas do preset personalizado.");
        let Some((name, preamp, gains)) = self.ask_preset(parent, title, intro, &preset, presets, Some(&preset.id))
        else {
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

    fn delete_preset(&self, parent: &dyn WxWidget, preset: &Preset) {
        if is_builtin(preset) {
            self.announce(tr("Presets embutidos não podem ser excluídos."), Notice::Errors);
            return;
        }
        let question = tr!("Deseja realmente excluir o preset {name}?", name = preset.name);
        if !dialogs::confirm(parent, &tr("Excluir preset do equalizador"), &question) {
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
        let presets = keytune_core::sound::presets(&keytune_core::settings::Settings::default());
        assert_eq!((free_name("Meu", &presets), free_name("padrão", &presets)), ("Meu".into(), "padrão 2".into()));
    }

    #[test]
    fn the_dial_turns_from_the_chosen_preset_and_wraps_around() {
        assert_eq!(dial_index(5, Some(2), true, 1), Some(3));
        assert_eq!(dial_index(5, Some(4), true, 1), Some(0));
        assert_eq!(dial_index(5, Some(0), true, -1), Some(4));
        assert_eq!(dial_index(1, Some(0), true, 1), Some(0));
    }

    #[test]
    fn the_first_turn_of_a_switched_off_equalizer_only_switches_it_on() {
        assert_eq!(dial_index(5, Some(3), false, 1), Some(3));
        assert_eq!(dial_index(5, Some(3), false, -1), Some(3));
    }

    #[test]
    fn an_unknown_preset_or_no_presets_start_the_dial_at_the_top() {
        assert_eq!(dial_index(5, None, true, 1), Some(0));
        assert_eq!(dial_index(5, None, false, -1), Some(0));
        assert_eq!(dial_index(0, None, true, 1), None);
    }

    #[test]
    fn the_dial_says_the_name_and_the_position() {
        assert_eq!(dial_text("Rock", 2, 12), "Rock, 3 de 12.");
    }

    #[test]
    fn normalization_says_what_it_does() {
        assert_eq!(normalization_text(true), "Mídias gravadas baixo e alto tocam com volume parecido.");
        assert_eq!(normalization_text(false), "Cada mídia toca com o volume original.");
    }

    #[test]
    fn replaygain_modes_are_the_ones_the_settings_know() {
        let modes: Vec<&str> = REPLAYGAIN.iter().map(|(mode, ..)| *mode).collect();
        assert_eq!(modes, ["off", "track", "album"]);
    }
}
