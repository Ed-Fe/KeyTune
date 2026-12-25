//! O equalizador da mistura do AutoDJ entra na cadeia onde o Python o põe.

use keytune_core::settings::Settings;
use keytune_core::sound::{ChainOptions, MIX_LABEL, filter_chain};
use serde_json::json;

fn settings() -> Settings {
    Settings::from_value(&json!({ "audio_compressor_mode": "off", "audio_skip_silence_enabled": true }))
}

#[test]
fn the_mix_group_sits_between_the_compressor_and_the_pitch() {
    let filters = vec![
        "equalizer@autodj_bass_80=f=80:t=q:w=1:g=0.00".to_owned(),
        "equalizer@autodj_mid=f=1200:t=q:w=0.8:g=0.00".to_owned(),
    ];
    let options = ChainOptions { pitch_semitones: 2, mix_filters: &filters, ..Default::default() };
    let chain = filter_chain(&settings(), &options);
    let group = format!("@{MIX_LABEL}:lavfi=[{}]", filters.join(","));
    let pitch = chain.find("rubberband").expect("o tom entra na cadeia");
    let silence = chain.find("@keytune_silence").expect("o detector de silêncio entra na cadeia");
    let mix = chain.find(&group).expect("o grupo da mistura entra na cadeia");
    assert!(mix < pitch && pitch < silence, "{chain}");
}

#[test]
fn without_filters_the_chain_has_no_group() {
    let chain = filter_chain(&settings(), &ChainOptions::default());
    assert!(!chain.contains(MIX_LABEL), "{chain}");
}
