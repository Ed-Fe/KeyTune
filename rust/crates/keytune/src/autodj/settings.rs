//! O AutoDJ de uma playlist: o que ela guarda de seu e o que vale de fato
//! (`playlists/autodj_settings.py`).

use keytune_autodj::Profile;
use keytune_core::constants::{AUTODJ_BEAT_COUNTS, AUTODJ_PROFILES, MAX_CROSSFADE_SECONDS};
use keytune_core::i18n::{fill, tr, trn};
use keytune_core::playlist::AutoDjOverrides;
use keytune_core::settings::Settings;
use keytune_core::tr;
use serde_json::Value;

const DEFAULT_BEATS: i64 = 16;

/// Os valores que valem para uma playlist: as preferências preenchem o que ela não mudou.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effective {
    pub enabled: bool,
    pub profile: Profile,
    pub beats: i64,
    pub transition_sounds: bool,
    pub crossfade_seconds: i64,
    /// A playlist mudou algo por conta própria.
    pub own: bool,
}

pub fn resolve(settings: &Settings, own: &AutoDjOverrides) -> Effective {
    let profile = own
        .profile
        .as_deref()
        .filter(|profile| AUTODJ_PROFILES.contains(profile))
        .unwrap_or_else(|| settings.text("autodj_profile"));
    let beats = own.beats.filter(|beats| AUTODJ_BEAT_COUNTS.contains(beats)).unwrap_or_else(|| {
        Some(settings.int("autodj_beats")).filter(|beats| AUTODJ_BEAT_COUNTS.contains(beats)).unwrap_or(DEFAULT_BEATS)
    });
    Effective {
        enabled: own.enabled.unwrap_or_else(|| settings.bool("autodj_enabled")),
        profile: Profile::from_id(profile),
        beats,
        transition_sounds: own.transition_sounds.unwrap_or_else(|| settings.bool("autodj_transition_sounds_enabled")),
        crossfade_seconds: own
            .crossfade_seconds
            .unwrap_or_else(|| settings.int("crossfade_seconds"))
            .clamp(0, MAX_CROSSFADE_SECONDS),
        own: *own != AutoDjOverrides::default(),
    }
}

pub fn profile_label(profile: Profile) -> String {
    match profile {
        Profile::Smooth => tr("Suave"),
        Profile::Party => tr("Festa"),
        Profile::Electronic => tr("Eletrônica"),
    }
}

/// Uma frase com o que a playlist usa.
pub fn describe(effective: &Effective) -> String {
    let mut sentence = if effective.enabled {
        tr!(
            "AutoDJ desta playlist: ligado, perfil {profile}, {beats} batidas.",
            profile = profile_label(effective.profile),
            beats = effective.beats
        )
    } else {
        tr("AutoDJ desta playlist: desligado.")
    };
    if effective.crossfade_seconds > 0 {
        let text =
            trn("Crossfade de {seconds} segundo.", "Crossfade de {seconds} segundos.", effective.crossfade_seconds);
        sentence.push(' ');
        sentence.push_str(&fill(&text, &[("seconds", &effective.crossfade_seconds.to_string())]));
    }
    sentence
}

fn crossfade_label(seconds: i64) -> String {
    if seconds == 0 {
        return tr("Desligado");
    }
    fill(&trn("{seconds} segundo", "{seconds} segundos", seconds), &[("seconds", &seconds.to_string())])
}

fn beats_label(beats: i64) -> String {
    tr!("{count} batidas", count = beats)
}

/// As opções de cada campo: o valor (`null` é seguir as preferências) e o texto.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices {
    pub enabled: Vec<(Value, String)>,
    pub profile: Vec<(Value, String)>,
    pub beats: Vec<(Value, String)>,
    pub transition_sounds: Vec<(Value, String)>,
    pub crossfade_seconds: Vec<(Value, String)>,
}

pub fn choices(settings: &Settings) -> Choices {
    let preferences = resolve(settings, &AutoDjOverrides::default());
    let follow = |current: String| (Value::Null, tr!("Seguir as preferências: {value}", value = current));
    let yes_no = |on: &str, off: &str| vec![(Value::Bool(true), tr(on)), (Value::Bool(false), tr(off))];
    let mut enabled = vec![follow(tr(if preferences.enabled { "ligado" } else { "desligado" }))];
    enabled.extend(yes_no("Ligado", "Desligado"));
    let mut profile = vec![follow(profile_label(preferences.profile))];
    profile.extend(Profile::ALL.iter().map(|profile| (Value::from(profile.id()), profile_label(*profile))));
    let mut beats = vec![follow(beats_label(preferences.beats))];
    beats.extend(AUTODJ_BEAT_COUNTS.iter().map(|count| (Value::from(*count), beats_label(*count))));
    let mut sounds = vec![follow(tr(if preferences.transition_sounds { "ligados" } else { "desligados" }))];
    sounds.extend(yes_no("Ligados", "Desligados"));
    let current = if preferences.crossfade_seconds > 0 {
        crossfade_label(preferences.crossfade_seconds)
    } else {
        tr("desligado")
    };
    let mut crossfade = vec![follow(current)];
    crossfade.extend((0..=MAX_CROSSFADE_SECONDS).map(|seconds| (Value::from(seconds), crossfade_label(seconds))));
    Choices { enabled, profile, beats, transition_sounds: sounds, crossfade_seconds: crossfade }
}

/// Os campos que o formulário devolve viram o que a playlist guarda.
pub fn overrides_from(values: &[Option<Value>; 5]) -> AutoDjOverrides {
    let flag = |value: &Option<Value>| value.as_ref().and_then(Value::as_bool);
    AutoDjOverrides {
        enabled: flag(&values[0]),
        profile: values[1].as_ref().and_then(Value::as_str).map(str::to_owned),
        beats: values[2].as_ref().and_then(Value::as_i64),
        transition_sounds: flag(&values[3]),
        crossfade_seconds: values[4].as_ref().and_then(Value::as_i64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(values: &[(&str, Value)]) -> Settings {
        let mut settings = Settings::default();
        settings.set("autodj_optional_resources_confirmed", true);
        for (key, value) in values {
            settings.set(key, value.clone());
        }
        settings
    }

    #[test]
    fn a_playlist_follows_preferences_until_it_changes_something() {
        let preferences = settings(&[
            ("autodj_enabled", true.into()),
            ("autodj_profile", "party".into()),
            ("autodj_beats", 32.into()),
            ("crossfade_seconds", 4.into()),
        ]);
        let followed = resolve(&preferences, &AutoDjOverrides::default());
        assert_eq!(
            (followed.enabled, followed.profile, followed.beats, followed.crossfade_seconds, followed.own),
            (true, Profile::Party, 32, 4, false)
        );
        let own = AutoDjOverrides { enabled: Some(false), profile: Some("electronic".into()), ..Default::default() };
        let mine = resolve(&preferences, &own);
        assert_eq!((mine.enabled, mine.profile, mine.beats, mine.own), (false, Profile::Electronic, 32, true));
    }

    #[test]
    fn invalid_values_fall_back_to_the_defaults() {
        let own = AutoDjOverrides {
            beats: Some(7),
            profile: Some("x".into()),
            crossfade_seconds: Some(99),
            ..Default::default()
        };
        let effective = resolve(&Settings::default(), &own);
        assert_eq!((effective.beats, effective.profile, effective.crossfade_seconds), (16, Profile::Smooth, 12));
    }

    #[test]
    fn the_sentence_says_what_the_playlist_uses() {
        let preferences = settings(&[]);
        let on =
            AutoDjOverrides { enabled: Some(true), beats: Some(8), crossfade_seconds: Some(1), ..Default::default() };
        assert_eq!(
            describe(&resolve(&preferences, &on)),
            "AutoDJ desta playlist: ligado, perfil Suave, 8 batidas. Crossfade de 1 segundo."
        );
        let off = AutoDjOverrides { enabled: Some(false), crossfade_seconds: Some(5), ..Default::default() };
        assert_eq!(
            describe(&resolve(&preferences, &off)),
            "AutoDJ desta playlist: desligado. Crossfade de 5 segundos."
        );
    }

    #[test]
    fn each_field_starts_with_the_preference_and_says_its_value() {
        let preferences = settings(&[("autodj_enabled", true.into()), ("crossfade_seconds", 3.into())]);
        let choices = choices(&preferences);
        assert_eq!(choices.enabled[0], (Value::Null, "Seguir as preferências: ligado".to_owned()));
        assert_eq!(choices.profile[0].1, "Seguir as preferências: Suave");
        assert_eq!(choices.beats[0].1, "Seguir as preferências: 16 batidas");
        assert_eq!(choices.transition_sounds[0].1, "Seguir as preferências: desligados");
        assert_eq!(choices.crossfade_seconds[0].1, "Seguir as preferências: 3 segundos");
        assert_eq!(choices.crossfade_seconds.len(), 1 + 13);
        assert_eq!(choices.crossfade_seconds[1], (Value::from(0), "Desligado".to_owned()));
        assert_eq!(choices.crossfade_seconds[2].1, "1 segundo");
        let silent = self::choices(&settings(&[]));
        assert_eq!(silent.crossfade_seconds[0].1, "Seguir as preferências: desligado");
    }

    #[test]
    fn the_form_values_become_what_the_playlist_keeps() {
        let values = [Some(Value::Null), Some("party".into()), Some(8.into()), Some(false.into()), Some(0.into())];
        let kept = overrides_from(&values);
        assert_eq!(
            kept,
            AutoDjOverrides {
                enabled: None,
                profile: Some("party".into()),
                beats: Some(8),
                transition_sounds: Some(false),
                crossfade_seconds: Some(0),
            }
        );
        assert_eq!(overrides_from(&[None, None, None, None, None]), AutoDjOverrides::default());
    }
}
