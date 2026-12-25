//! "AutoDJ desta playlist": o que a playlist muda em relação às preferências
//! (`playlists/autodj_dialog.py`).
//!
//! Cinco linhas curtas, sem grupos. Cada campo começa em "Seguir as
//! preferências", que diz o valor de agora.

use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::playlist::AutoDjOverrides;
use keytune_core::settings::Settings;
use keytune_core::tr;
use serde_json::Value;
use wxdragon::prelude::*;

use super::settings::{self, Choices};
use crate::app::{Notice, current};
use crate::dialogs::{add_buttons, new_dialog};

const MARGIN: i32 = 12;

type Options = Vec<(Value, String)>;

struct Row {
    label: &'static str,
    help: &'static str,
}

const ROWS: [Row; 5] = [
    Row { label: "&AutoDJ", help: "Liga ou desliga o AutoDJ só nesta playlist." },
    Row { label: "&Perfil", help: "Estilo da sequência e das transições." },
    Row { label: "Duração da &transição", help: "Batidas de sobreposição entre duas faixas." },
    Row { label: "&Efeitos de DJ", help: "Um efeito curto no início de cada transição." },
    Row { label: "&Crossfade", help: "Sobreposição entre duas faixas quando o AutoDJ não prepara a transição." },
];

fn options(choices: &Choices) -> [&Options; 5] {
    [&choices.enabled, &choices.profile, &choices.beats, &choices.transition_sounds, &choices.crossfade_seconds]
}

/// A posição de cada valor atual da playlist nas opções de cada campo.
fn selections(choices: &Choices, current: &AutoDjOverrides) -> [usize; 5] {
    let wanted: [Value; 5] = [
        current.enabled.map_or(Value::Null, Value::from),
        current.profile.clone().map_or(Value::Null, Value::from),
        current.beats.map_or(Value::Null, Value::from),
        current.transition_sounds.map_or(Value::Null, Value::from),
        current.crossfade_seconds.map_or(Value::Null, Value::from),
    ];
    let mut found = [0; 5];
    for (index, options) in options(choices).into_iter().enumerate() {
        found[index] = options.iter().position(|(value, _)| *value == wanted[index]).unwrap_or(0);
    }
    found
}

/// Os valores escolhidos, na ordem dos campos. `None` segue as preferências.
fn values(choices: &Choices, picked: [usize; 5]) -> [Option<Value>; 5] {
    let mut found: [Option<Value>; 5] = Default::default();
    for (index, options) in options(choices).into_iter().enumerate() {
        found[index] = options.get(picked[index]).map(|(value, _)| value.clone()).filter(|value| !value.is_null());
    }
    found
}

/// A playlist guarda só o que foi mudado. `None` se a pessoa desistiu.
pub fn ask(
    parent: &dyn WxWidget,
    title: &str,
    preferences: &Settings,
    current_values: &AutoDjOverrides,
) -> Option<AutoDjOverrides> {
    let choices = settings::choices(preferences);
    let dialog = new_dialog(parent, &tr!("AutoDJ da playlist {title}", title = title), 560, 360);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let rows = BoxSizer::builder(Orientation::Vertical).build();
    let start = selections(&choices, current_values);
    let mut controls = Vec::with_capacity(ROWS.len());
    for (index, (row, options)) in ROWS.iter().zip(options(&choices)).enumerate() {
        let line = BoxSizer::builder(Orientation::Horizontal).build();
        // O rótulo vem logo antes do campo: é dele que o Windows tira o nome.
        let caption = StaticText::builder(&dialog).with_label(&format!("{}:", tr(row.label))).build();
        let labels: Vec<String> = options.iter().map(|(_, text)| text.clone()).collect();
        let choice = Choice::builder(&dialog).with_choices(labels).build();
        choice.set_selection(start[index] as u32);
        let name = tr(row.label).replace('&', "");
        let help = tr(row.help);
        choice.set_tooltip(&help);
        choice.set_accessibility_label(&name);
        choice.set_accessibility_description(&help);
        line.add(&caption, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, MARGIN);
        line.add(&choice, 1, SizerFlag::Expand, 0);
        rows.add_sizer(&line, 0, SizerFlag::Expand | SizerFlag::Bottom, 8);
        controls.push(choice);
    }
    sizer.add_sizer(&rows, 0, SizerFlag::All | SizerFlag::Expand, MARGIN);
    add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Salvar")), (ID_CANCEL, &tr("Cancela&r"))]);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);

    let picked = {
        let controls = controls.clone();
        move || -> [usize; 5] {
            let mut picked = [0; 5];
            for (slot, choice) in picked.iter_mut().zip(&controls) {
                *slot = choice.get_selection().unwrap_or(0) as usize;
            }
            picked
        }
    };
    // Perfil, batidas e efeitos só valem com o AutoDJ ligado; o crossfade vale sempre.
    let preferences = Rc::new(preferences.clone());
    let shared_choices = Rc::new(choices.clone());
    let refresh = {
        let (controls, preferences, choices, picked) =
            (controls.clone(), preferences.clone(), shared_choices.clone(), picked.clone());
        move || -> bool {
            let chosen = settings::overrides_from(&values(&choices, picked()));
            let enabled = settings::resolve(&preferences, &chosen).enabled;
            for choice in &controls[1..4] {
                choice.enable(enabled);
            }
            enabled
        }
    };
    refresh();
    let refresh = Rc::new(refresh);
    {
        let (refresh, enabled_before) = (refresh.clone(), std::cell::Cell::new(controls[1].is_enabled()));
        controls[0].on_selection_changed(move |_| {
            let enabled = refresh();
            if enabled != enabled_before.replace(enabled)
                && let Some(app) = current()
            {
                let text = if enabled {
                    tr("AutoDJ ligado nesta playlist. Perfil, transição e efeitos disponíveis.")
                } else {
                    tr("AutoDJ desligado nesta playlist.")
                };
                app.announce(text, Notice::Answer);
            }
        });
    }
    controls[0].set_focus();
    dialog.centre();
    let answer = (dialog.show_modal() == ID_OK).then(|| settings::overrides_from(&values(&choices, picked())));
    dialog.destroy();
    answer
}

/// A janela para escolher as músicas que entram na sessão: só mídia, sem playlists.
pub fn choose_music(parent: &dyn WxWidget, folder: &str) -> Vec<String> {
    use keytune_core::constants::{AUDIO_EXTENSIONS, VIDEO_EXTENSIONS};
    let patterns: Vec<String> =
        AUDIO_EXTENSIONS.iter().chain(&VIDEO_EXTENSIONS).map(|extension| format!("*.{extension}")).collect();
    let wildcard = format!("{}|{}|{}|*.*", tr("Mídia suportada"), patterns.join(";"), tr("Todos os arquivos"));
    let dialog = FileDialog::builder(parent)
        .with_message(&tr("Adicionar músicas à sessão AutoDJ"))
        .with_default_dir(folder)
        .with_wildcard(&wildcard)
        .with_style(FileDialogStyle::Open | FileDialogStyle::Multiple | FileDialogStyle::FileMustExist)
        .build();
    if dialog.show_modal() == ID_OK { dialog.get_paths() } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices() -> Choices {
        settings::choices(&Settings::default())
    }

    #[test]
    fn the_current_values_select_their_options() {
        let choices = choices();
        let current = AutoDjOverrides {
            enabled: Some(false),
            profile: Some("party".into()),
            beats: Some(32),
            transition_sounds: None,
            crossfade_seconds: Some(3),
        };
        assert_eq!(selections(&choices, &current), [2, 2, 3, 0, 4]);
        assert_eq!(selections(&choices, &AutoDjOverrides::default()), [0; 5]);
        // Um valor que a lista não tem volta a seguir as preferências.
        let odd = AutoDjOverrides { beats: Some(7), ..AutoDjOverrides::default() };
        assert_eq!(selections(&choices, &odd)[2], 0);
    }

    #[test]
    fn the_picked_options_become_what_the_playlist_keeps() {
        let choices = choices();
        let kept = settings::overrides_from(&values(&choices, [1, 0, 2, 2, 4]));
        assert_eq!(
            kept,
            AutoDjOverrides {
                enabled: Some(true),
                profile: None,
                beats: Some(16),
                transition_sounds: Some(false),
                crossfade_seconds: Some(3)
            }
        );
        assert_eq!(settings::overrides_from(&values(&choices, [0; 5])), AutoDjOverrides::default());
    }
}
