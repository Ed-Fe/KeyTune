//! Presets do equalizador e a cadeia de filtros do MPV (`src/player/equalizer`).
//!
//! Os filtros prontos vêm de `data/sound.json`, gerado do Python. Só a curva
//! dos presets da pessoa é montada aqui.

use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::pyvalue::round1;
use crate::settings::{Settings, clamp_gain_db};

/// Rótulo do detector de silêncio na cadeia; é também o nome dos metadados lidos.
pub const SILENCE_LABEL: &str = "keytune_silence";

/// Rótulo do grupo de filtros do equalizador da mistura do AutoDJ: é por ele que o
/// player move o ganho de cada filtro durante a passagem.
pub const MIX_LABEL: &str = "autodj_mix";

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Escondido até o código secreto ser digitado.
    pub secret: bool,
    pub preamp_db: f64,
    pub band_gains_db: Vec<f64>,
    filter: String,
}

/// Uma opção de efeito ou de compressor.
#[derive(Debug, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub description: String,
    filter: String,
}

#[derive(Debug, Deserialize)]
pub struct Catalog {
    pub presets: Vec<Preset>,
    pub frequencies_hz: Vec<f64>,
    pub effects: Vec<Choice>,
    pub compressors: Vec<Choice>,
    normalization: String,
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| serde_json::from_str(include_str!("../data/sound.json")).expect("catálogo de som embutido"))
}

/// Os presets embutidos liberados e depois os da pessoa.
pub fn presets(settings: &Settings) -> Vec<Preset> {
    let unlocked = settings.bool("secret_presets_unlocked");
    let builtin = catalog().presets.iter().filter(|preset| unlocked || !preset.secret).cloned();
    let custom = settings.value("equalizer_custom_presets").as_array().into_iter().flatten().map(custom_preset);
    builtin.chain(custom).collect()
}

/// O que muda o som agora e pode ir para uma cópia do arquivo.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyEffect {
    pub kind: CopyKind,
    /// O nome do preset, do efeito ou do modo.
    pub name: String,
    /// O texto do filtro no FFmpeg.
    pub filter: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyKind {
    Equalizer,
    Special,
    Normalization,
    Compressor,
}

/// Os efeitos ligados, na ordem do player. Um equalizador plano não conta.
pub fn copy_effects(settings: &Settings, preset: Option<&str>, skip_normalization: bool) -> Vec<CopyEffect> {
    let mut found = Vec::new();
    let mut add = |kind, name: &str, filter: &str| {
        if !filter.is_empty() {
            found.push(CopyEffect { kind, name: name.to_owned(), filter: unwrap(filter) });
        }
    };
    let preset = preset.and_then(|id| presets(settings).into_iter().find(|preset| preset.id == id));
    if let Some(preset) = preset.filter(|preset| !is_flat(preset)) {
        add(CopyKind::Equalizer, &preset.name, &preset.filter);
    }
    let chosen = |choices: &'static [Choice], key: &str| {
        let id = settings.text(key);
        choices.iter().find(|choice| choice.id == id)
    };
    if let Some(effect) = chosen(&catalog().effects, "audio_effect") {
        add(CopyKind::Special, &effect.name, &effect.filter);
    }
    if settings.bool("audio_normalization_enabled") && !skip_normalization {
        add(CopyKind::Normalization, "", &catalog().normalization);
    }
    if let Some(mode) = chosen(&catalog().compressors, "audio_compressor_mode") {
        add(CopyKind::Compressor, &mode.name, &mode.filter);
    }
    found
}

/// Uma curva em zero, sem os filtros extras de alguns presets embutidos.
fn is_flat(preset: &Preset) -> bool {
    preset.preamp_db == 0.0
        && preset.band_gains_db.iter().all(|gain| *gain == 0.0)
        && preset.filter == curve_filter(0.0, &preset.band_gains_db)
}

/// O filtro do FFmpeg dentro de `lavfi=[...]` ou de `lavfi=graph=%N%...`.
fn unwrap(filter: &str) -> String {
    let body = filter.strip_prefix("lavfi=").unwrap_or(filter);
    if let Some(sized) = body.strip_prefix("graph=%") {
        return sized.split_once('%').map_or(sized, |(_, graph)| graph).to_owned();
    }
    body.strip_prefix('[').and_then(|body| body.strip_suffix(']')).unwrap_or(body).to_owned()
}

/// O filtro de um preset, como vai para uma cópia.
pub fn filter_for_copy(settings: &Settings, preset: &str) -> String {
    copy_effects(settings, Some(preset), false).into_iter().next().map(|effect| effect.filter).unwrap_or_default()
}

/// Todos os filtros prontos, pelo id, para conferir com o FFmpeg.
pub fn copy_filters() -> Vec<(String, String)> {
    let catalog = catalog();
    let presets = catalog.presets.iter().map(|preset| (preset.id.clone(), preset.filter.as_str()));
    let choices = catalog.effects.iter().chain(&catalog.compressors);
    let choices = choices.map(|choice| (choice.id.clone(), choice.filter.as_str()));
    let all = presets.chain(choices).chain([("normalization".to_owned(), catalog.normalization.as_str())]);
    all.filter(|(_, filter)| !filter.is_empty()).map(|(id, filter)| (id, unwrap(filter))).collect()
}

fn custom_preset(value: &Value) -> Preset {
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
    let mut gains: Vec<f64> =
        value["band_gains_db"].as_array().into_iter().flatten().map(|gain| clamp_gain_db(Some(gain))).collect();
    gains.resize(catalog().frequencies_hz.len(), 0.0);
    let preamp_db = clamp_gain_db(value.get("preamp_db"));
    Preset {
        id: text("id"),
        name: text("name"),
        description: String::new(),
        secret: false,
        filter: curve_filter(preamp_db, &gains),
        preamp_db,
        band_gains_db: gains,
    }
}

fn band_width_octaves(index: usize) -> f64 {
    let bands = &catalog().frequencies_hz;
    let current = bands[index];
    let previous = if index > 0 { bands[index - 1] } else { current / 2f64.sqrt() }.max(1.0);
    let next = bands.get(index + 1).copied().unwrap_or(current * 2f64.sqrt()).max(current + 1.0);
    (0.5 * (next / previous).log2()).max(0.25)
}

fn curve_filter(preamp_db: f64, gains: &[f64]) -> String {
    // Reserva metade do maior realce: as bandas raramente chegam juntas ao pico.
    let highest = gains.iter().copied().fold(0.0, f64::max);
    let preamp = if highest > 0.0 { preamp_db.min(round1(-highest / 2.0)) } else { preamp_db };
    let bands: Vec<String> = gains
        .iter()
        .enumerate()
        .map(|(index, gain)| {
            let frequency = catalog().frequencies_hz[index];
            format!("equalizer=f={frequency:.1}:t=o:w={:.3}:g={gain:.1}", band_width_octaves(index))
        })
        .collect();
    format!(
        "lavfi=[volume=volume={preamp:.1}dB,{},alimiter=limit=0.97:attack=5:release=50:level=disabled]",
        bands.join(",")
    )
}

/// O que muda na cadeia de uma aba para outra ou durante a reprodução.
#[derive(Debug, Clone, Default)]
pub struct ChainOptions<'a> {
    /// Id do preset em uso; `None` com o equalizador desligado.
    pub preset: Option<&'a str>,
    pub pitch_semitones: i64,
    /// O arquivo já tem ReplayGain: a normalização sai, para não somar os dois.
    pub skip_normalization: bool,
    /// Os filtros nomeados do equalizador da mistura do AutoDJ; vazio fora dele.
    pub mix_filters: &'a [String],
}

/// A cadeia `af` do MPV, na ordem em que o som passa pelos filtros:
/// equalizador, efeito, normalização, compressor, equalizador da mistura do
/// AutoDJ, tom e, por último, o detector de silêncio.
pub fn filter_chain(settings: &Settings, options: &ChainOptions) -> String {
    let chosen = |choices: &'static [Choice], key: &str| {
        let id = settings.text(key);
        choices.iter().find(|choice| choice.id == id).map_or(String::new(), |choice| choice.filter.clone())
    };
    let equalizer = options.preset.and_then(|id| presets(settings).into_iter().find(|preset| preset.id == id));
    let normalize = settings.bool("audio_normalization_enabled") && !options.skip_normalization;
    let mut parts = vec![
        equalizer.map(|preset| preset.filter).unwrap_or_default(),
        chosen(&catalog().effects, "audio_effect"),
        if normalize { catalog().normalization.clone() } else { String::new() },
        chosen(&catalog().compressors, "audio_compressor_mode"),
    ];
    if !options.mix_filters.is_empty() {
        parts.push(format!("@{MIX_LABEL}:lavfi=[{}]", options.mix_filters.join(",")));
    }
    if options.pitch_semitones != 0 {
        parts.push(format!("rubberband=pitch-scale={:.6}", 2f64.powf(options.pitch_semitones as f64 / 12.0)));
    }
    if settings.bool("audio_skip_silence_enabled") {
        parts.push(format!("@{SILENCE_LABEL}:lavfi=[silencedetect=n=-45dB:d=0.6]"));
    }
    parts.retain(|part| !part.is_empty());
    parts.join(",")
}
