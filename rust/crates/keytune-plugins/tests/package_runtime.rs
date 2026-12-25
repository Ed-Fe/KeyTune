//! O runtime dos plugins portáteis numa pasta de programa já montada (a do pacote de teste ou
//! a da release). Só roda a pedido: `cargo test -p keytune-plugins --test package_runtime --
//! --ignored`, com `KEYTUNE_PACKAGE_DIR` apontando para a pasta que tem o `KeyTune.exe`.
//! É a mesma conferência de `scripts/check_portable_plugin_runtime.py` na versão em Python.
#![cfg(windows)]

use std::path::PathBuf;

use keytune_plugins::portable_runtime::{MANIFEST, PortableRuntime};
use serde_json::json;

const SOURCE: &str = r#"export function render(input) {
    return {version:1,id:"fixture",title:input.values.label,controls:[
      {id:"boundary",kind:"label",label:[typeof fetch,typeof require,typeof std,typeof os].join("/")}
    ]};
}"#;

/// O mesmo lugar onde o programa procura: `portable_plugins` e o manifesto ao lado do exe.
fn packaged() -> PortableRuntime {
    let folder = PathBuf::from(
        std::env::var_os("KEYTUNE_PACKAGE_DIR").expect("KEYTUNE_PACKAGE_DIR deve apontar para a pasta do programa"),
    );
    assert!(folder.join("KeyTune.exe").is_file(), "{} não tem o KeyTune.exe", folder.display());
    PortableRuntime::with_paths(folder.join("portable_plugins"), folder.join(MANIFEST))
}

#[test]
#[ignore = "precisa de uma pasta de programa montada (KEYTUNE_PACKAGE_DIR)"]
fn the_packaged_runtime_is_in_place_and_matches_both_manifests() {
    let runtime = packaged();
    assert!(runtime.available());
    runtime.verify().unwrap();
}

#[test]
#[ignore = "precisa de uma pasta de programa montada (KEYTUNE_PACKAGE_DIR) e lança o runtime"]
fn the_packaged_runtime_renders_a_view_without_any_capability() {
    let runtime = packaged();
    for marker in ["Acessibilidade", "Escuta ágil"] {
        let input = json!({"event": null, "values": {"label": marker}, "playback": null});
        let view = runtime.render(SOURCE.as_bytes(), &input).expect("o runtime do pacote deve renderizar");
        assert_eq!((view["id"].as_str(), view["title"].as_str()), (Some("fixture"), Some(marker)));
        assert_eq!(
            view["controls"],
            json!([{"id": "boundary", "kind": "label", "label": "undefined/undefined/undefined/undefined"}])
        );
    }
}
