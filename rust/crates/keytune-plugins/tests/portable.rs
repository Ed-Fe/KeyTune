//! A tela de um plugin portátil, com um renderizador de mentira no lugar do runtime isolado.
#![cfg(windows)]

use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use keytune_core::constants::APP_VERSION;
use keytune_plugins::portable_archive::{InactivePackage, store_inactive};
use keytune_plugins::portable_runtime::{LAUNCHER, MANIFEST, PortableRuntime, WORKER};
use keytune_plugins::portable_session::render_installed_view;
use keytune_plugins::sha256_hex;
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;

struct Setup {
    folder: tempfile::TempDir,
    runtime: PortableRuntime,
    store: PathBuf,
}

fn package(script: &str, permissions: Value) -> Vec<u8> {
    let manifest = json!({
        "id": "example-view", "name": "Exemplo", "author": "Testes", "version": "1.0.0",
        "runtime": "javascript", "platforms": ["windows"], "minimum_keytune_version": "3.0.0",
        "api_version": "3.0", "entrypoint": "plugin.mjs", "permissions": permissions
    });
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    writer.start_file("keytune-plugin.json", options).unwrap();
    writer.write_all(manifest.to_string().as_bytes()).unwrap();
    writer.start_file("plugin.mjs", options).unwrap();
    writer.write_all(script.as_bytes()).unwrap();
    writer.finish().unwrap().into_inner()
}

fn install(folder: &Path, script: &str, permissions: Value) -> (PathBuf, InactivePackage) {
    let store = folder.join("portable-plugin-archives");
    let payload = package(script, permissions);
    let package = store_inactive(&payload, &store, &sha256_hex(&payload), APP_VERSION, None, None).unwrap();
    (store, package)
}

fn prepare(script: &str, permissions: Value) -> (Setup, InactivePackage) {
    let folder = tempfile::tempdir().unwrap();
    let directory = folder.path().join("portable_plugins");
    fs::create_dir_all(&directory).unwrap();
    let launcher = fs::read(env!("CARGO_BIN_EXE_keytune-fake-plugin-worker")).unwrap();
    fs::write(directory.join(LAUNCHER), &launcher).unwrap();
    fs::write(directory.join(WORKER), b"worker de mentira").unwrap();
    let manifest = json!({
        "schema_version": 1,
        "files": {LAUNCHER: sha256_hex(&launcher), WORKER: sha256_hex(b"worker de mentira")}
    })
    .to_string();
    fs::write(directory.join(MANIFEST), &manifest).unwrap();
    let anchor = folder.path().join(MANIFEST);
    fs::write(&anchor, manifest).unwrap();
    let (store, package) = install(folder.path(), script, permissions);
    let runtime = PortableRuntime::with_paths(directory, anchor);
    (Setup { folder, runtime, store }, package)
}

fn labels(view: &Value) -> Vec<String> {
    view["controls"].as_array().unwrap().iter().map(|control| control["label"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn an_installed_view_renders_and_reacts_to_events() {
    let (setup, package) = prepare("export default {};", json!(["ui.view"]));
    assert!(setup.runtime.available());
    let stopped = AtomicBool::new(false);
    let first = render_installed_view(
        &setup.runtime,
        &setup.store,
        &package,
        &json!({"event": null, "values": {}, "playback": null}),
        false,
        &stopped,
    )
    .unwrap()
    .unwrap();
    assert_eq!(first["title"], "Tela de teste");
    assert_eq!(labels(&first), ["Plugin ok", "Atualizar"]);
    let event = json!({"viewId": "fake", "controlId": "go", "type": "activate"});
    let second = render_installed_view(
        &setup.runtime,
        &setup.store,
        &package,
        &json!({"event": event, "values": {}, "playback": null}),
        false,
        &stopped,
    )
    .unwrap()
    .unwrap();
    assert_eq!(labels(&second)[0], "Evento go");
    drop(setup.folder);
}

#[test]
fn playback_only_reaches_the_plugin_with_consent_and_permission() {
    let snapshot =
        json!({"event": null, "values": {}, "playback": {"title": "Canção", "artist": "Alguém", "playing": true}});
    let stopped = AtomicBool::new(false);
    let (granted, package) = prepare("export default {};", json!(["ui.view", "playback.read"]));
    let render = |setup: &Setup, package: &InactivePackage, allowed: bool| {
        render_installed_view(&setup.runtime, &setup.store, package, &snapshot, allowed, &stopped).unwrap().unwrap()
    };
    assert_eq!(labels(&render(&granted, &package, true))[0], "Plugin ok; faixa Canção");
    assert_eq!(labels(&render(&granted, &package, false))[0], "Plugin ok");
    let (without, package) = prepare("export default {};", json!(["ui.view"]));
    assert_eq!(labels(&render(&without, &package, true))[0], "Plugin ok");
}

#[test]
fn a_closed_view_is_not_rendered() {
    let (setup, package) = prepare("export default {};", json!(["ui.view"]));
    let stopped = AtomicBool::new(true);
    stopped.store(true, Ordering::SeqCst);
    let result = render_installed_view(&setup.runtime, &setup.store, &package, &json!({}), false, &stopped);
    assert_eq!(result, Ok(None));
}

#[test]
fn a_failing_or_invalid_plugin_never_returns_a_view() {
    let stopped = AtomicBool::new(false);
    for script in ["FAIL", "BADVIEW", "HUGE"] {
        let (setup, package) = prepare(script, json!(["ui.view"]));
        let result = render_installed_view(&setup.runtime, &setup.store, &package, &json!({}), false, &stopped);
        assert!(result.is_err(), "{script}: {result:?}");
    }
}

#[test]
fn a_plugin_that_never_answers_is_killed_after_the_deadline() {
    let (setup, package) = prepare("SLEEP", json!(["ui.view"]));
    let started = std::time::Instant::now();
    let result =
        render_installed_view(&setup.runtime, &setup.store, &package, &json!({}), false, &AtomicBool::new(false));
    assert!(result.is_err());
    assert!(started.elapsed().as_secs() < 15, "o launcher deveria ser encerrado em 7 segundos");
}

#[test]
fn a_tampered_executable_or_package_is_refused() {
    let stopped = AtomicBool::new(false);
    let (setup, package) = prepare("export default {};", json!(["ui.view"]));
    let launcher = setup.folder.path().join("portable_plugins").join(LAUNCHER);
    let mut bytes = fs::read(&launcher).unwrap();
    bytes.push(0);
    fs::write(&launcher, bytes).unwrap();
    assert!(render_installed_view(&setup.runtime, &setup.store, &package, &json!({}), false, &stopped).is_err());
    let (setup, package) = prepare("export default {};", json!(["ui.view"]));
    fs::write(setup.store.join("example-view.ktplugin"), package_with_other_script()).unwrap();
    assert!(render_installed_view(&setup.runtime, &setup.store, &package, &json!({}), false, &stopped).is_err());
}

fn package_with_other_script() -> Vec<u8> {
    package("export default { other: true };", json!(["ui.view"]))
}
