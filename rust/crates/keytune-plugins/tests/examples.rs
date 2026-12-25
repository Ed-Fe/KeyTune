//! Os arquivos de exemplo do repositório continuam sendo lidos como a versão em Python os lê.

use std::fs;
use std::path::PathBuf;

use keytune_plugins::manifest::PluginManifest;
use keytune_plugins::marketplace::parse_catalog;
use serde_json::Value;

fn repository(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..").join(path)
}

#[test]
fn the_example_catalog_is_a_valid_empty_catalog() {
    let payload = fs::read(repository("marketplace/catalog.example.json")).unwrap();
    assert!(parse_catalog(&payload).unwrap().is_empty());
}

#[test]
fn the_now_playing_example_is_read_but_needs_the_python_version() {
    let text = fs::read_to_string(repository("examples/plugins/now-playing/keytune-plugin.json")).unwrap();
    let manifest = PluginManifest::from_value(&serde_json::from_str::<Value>(&text).unwrap()).unwrap();
    assert_eq!(manifest.isolation, "in_process");
    assert!(!manifest.permissions.is_empty());
}
