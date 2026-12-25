//! O contrato da atualização com o KeyTune em Python: os nomes dos arquivos da release, o JSON da
//! API, as versões, o SHA-256, o arquivo de atualização pendente e as opções do instalador.
//!
//! As respostas do Python estão em `tests/data/update_reference.json`, geradas por
//! `tests/data/generate_update_reference.py` com o `service.py` de verdade. Nada aqui usa a rede.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use keytune_update::release::{self, Context};
use keytune_update::service::{self, Source};
use keytune_update::{channels, install, pending};
use serde_json::Value;

fn reference() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/update_reference.json");
    serde_json::from_slice(&std::fs::read(path).expect(path)).expect(path)
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().unwrap_or_else(|| panic!("{key} devia ser uma lista"))
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_else(|| panic!("{key} devia ser um texto em {value}"))
}

fn context(version: &str, portable: bool, language: &str) -> Context {
    Context { app_version: version.to_owned(), portable, language: language.to_owned() }
}

// Os nomes que a release e o atualizador combinam

#[test]
fn the_asset_names_are_the_ones_python_publishes_and_downloads() {
    let constants = &reference()["constants"];
    assert_eq!(release::SETUP_NAME, text(constants, "setup"));
    assert_eq!(release::SETUP_CHECKSUM_NAME, text(constants, "setup_checksum"));
    assert_eq!(release::PORTABLE_NAME, text(constants, "portable"));
    assert_eq!(release::PORTABLE_CHECKSUM_NAME, text(constants, "portable_checksum"));
    assert_eq!(release::UPDATER_NAME, text(constants, "updater"));
    assert_eq!(release::release_notes_asset_name("en"), text(constants, "release_notes_asset"));
    // E os quatro de verdade, por extenso: o `release-windows.yml` e o `release-rust.yml` publicam estes.
    assert_eq!(
        [release::SETUP_NAME, release::SETUP_CHECKSUM_NAME, release::PORTABLE_NAME, release::PORTABLE_CHECKSUM_NAME],
        ["KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256", "KeyTune-Portable.zip", "KeyTune-Portable.zip.sha256"]
    );
    assert_eq!(release::RUST_MARKER_NAME, "KeyTune-Rust.txt");
}

#[test]
fn the_repository_and_its_overrides_are_the_ones_python_uses() {
    let constants = &reference()["constants"];
    assert_eq!(service::REPOSITORY_OWNER_ENV, text(constants, "owner_env"));
    assert_eq!(service::REPOSITORY_NAME_ENV, text(constants, "name_env"));
    if std::env::var_os(service::REPOSITORY_OWNER_ENV).is_none()
        && std::env::var_os(service::REPOSITORY_NAME_ENV).is_none()
    {
        assert_eq!(
            service::repository().unwrap(),
            (text(constants, "owner").to_owned(), text(constants, "name").to_owned())
        );
    }
    assert_eq!(
        service::releases_url("ed-fe", "KeyTune"),
        format!("https://api.github.com/repos/{}/{}/releases", text(constants, "owner"), text(constants, "name"))
    );
}

#[test]
fn the_installer_is_run_with_the_same_silent_options_as_python() {
    let reference = reference();
    let flags: Vec<&str> = list(&reference["constants"], "silent_flags").iter().filter_map(Value::as_str).collect();
    assert_eq!(install::SILENT_FLAGS.to_vec(), flags);
    assert_eq!(flags.join(" "), "/VERYSILENT /SP- /SUPPRESSMSGBOXES /NORESTART /NOCANCEL");
}

// As versões

#[test]
fn versions_are_compared_like_python_does() {
    let mut wrong = Vec::new();
    for case in list(&reference(), "versions") {
        let (candidate, current) = (text(case, "candidate"), text(case, "current"));
        let mut check = |what: &str, rust: String, python: String| {
            if rust != python {
                wrong.push(format!("{what}({candidate:?}, {current:?}): Rust {rust}, Python {python}"));
            }
        };
        check("is_newer", channels::is_newer_version(candidate, current).to_string(), case["newer"].to_string());
        check("normalize", channels::normalize_version(candidate), text(case, "normalized_candidate").to_owned());
        check("normalize", channels::normalize_version(current), text(case, "normalized_current").to_owned());
        check(
            "compare",
            channels::compare_versions(candidate, current).signum().to_string(),
            case["compare"].to_string(),
        );
        check(
            "prerelease",
            channels::is_prerelease_version(candidate).to_string(),
            case["prerelease_candidate"].to_string(),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn version_three_replaces_every_two_and_the_way_back_is_never_offered() {
    // Independente do Python: o que o 3.0.0 deve a quem vem do 2.x e a quem volta para ele.
    for old in ["2.0.0", "2.9.9", "2.10.0", "2.99.99", "2.7.0-alpha.12"] {
        assert!(channels::is_newer_version("3.0.0", old), "3.0.0 devia atualizar o {old}");
        assert!(!channels::is_newer_version(old, "3.0.0"), "o {old} não pode ser oferecido ao 3.0.0");
    }
    assert!(!channels::is_newer_version("3.0.0", "3.0.0"));
    // Uma alfa da 3.1 é mais nova que a estável da 3.0, e a estável vale mais que a alfa do mesmo número.
    assert!(channels::is_newer_version("3.1.0-alpha.1", "3.0.9"));
    assert!(channels::is_newer_version("3.1.0", "3.1.0-alpha.99"));
    assert!(!channels::is_newer_version("3.1.0-alpha.99", "3.1.0"));
    assert!(channels::is_newer_version("3.1.0-alpha.10", "3.1.0-alpha.9"));
}

// O SHA-256

#[test]
fn the_checksum_is_read_like_python_reads_it() {
    for case in list(&reference(), "checksums") {
        let input = text(case, "text");
        let expected = case["expected"].as_str().map(str::to_owned);
        assert_eq!(release::parse_checksum(input), expected, "{input:?}");
    }
}

// O JSON da release

#[test]
fn the_release_json_is_read_like_python_reads_it() {
    let mut wrong = Vec::new();
    for case in list(&reference(), "payloads") {
        let title = text(case, "title");
        let (portable, language) = (case["portable"].as_bool().unwrap(), text(case, "language"));
        let notes: HashMap<String, String> = case["notes"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(url, body)| (url.clone(), body.as_str().unwrap().to_owned()))
            .collect();
        let fetch = |url: &str| notes.get(url).cloned().ok_or_else(|| keytune_update::UpdateError::failed("sem texto"));
        let ctx = context("3.0.0", portable, language);
        let rust = release::update_info_from_payload(&case["payload"], &ctx, &fetch);
        match (&case["info"], &case["error"], rust) {
            (Value::Null, Value::String(message), Err(error)) => {
                if &error.to_string() != message {
                    wrong.push(format!("{title}: erro {error:?}, e o do Python é {message:?}"));
                }
            }
            (Value::Object(info), Value::Null, Ok(rust)) => {
                let actual = serde_json::json!({
                    "current_version": rust.current_version,
                    "latest_version": rust.latest_version,
                    "release_name": rust.release_name,
                    "release_page_url": rust.release_page_url,
                    "release_notes": rust.release_notes,
                    "archive_name": rust.archive_name,
                    "archive_url": rust.archive_url,
                    "archive_size_bytes": rust.archive_size_bytes,
                    "checksum_name": rust.checksum_name,
                    "checksum_url": rust.checksum_url,
                    "prerelease": rust.prerelease,
                });
                for (key, expected) in info {
                    if &actual[key] != expected {
                        wrong.push(format!("{title}: {key} é {} no Rust e {expected} no Python", actual[key]));
                    }
                }
            }
            (info, error, rust) => wrong.push(format!("{title}: Python {info} {error}, Rust {rust:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_release_is_offered_only_with_its_file_and_checksum_and_the_rust_marker() {
    let mut wrong = Vec::new();
    for case in list(&reference(), "payloads") {
        let title = text(case, "title");
        let payload = &case["payload"];
        let portable = case["portable"].as_bool().unwrap();
        let has_marker = payload["assets"].as_array().is_some_and(|assets| {
            assets
                .iter()
                .any(|asset| asset["name"].as_str().is_some_and(|name| name.eq_ignore_ascii_case("KeyTune-Rust.txt")))
        });
        // O Python só pede o arquivo e o .sha256; o Rust pede também o `KeyTune-Rust.txt`, para nunca
        // oferecer a uma versão em Rust o instalador de uma versão em Python.
        let python = case["has_archive"].as_bool().unwrap();
        let rust = release::has_archive(payload, portable);
        if rust != (python && has_marker) {
            wrong.push(format!("{title}: Rust {rust}, Python {python}, marcador {has_marker}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_release_made_for_the_python_version_is_never_offered_to_the_rust_one() {
    let mut python_only = reference()["payloads"][0]["payload"].clone();
    let assets = python_only["assets"].as_array_mut().unwrap();
    assets.retain(|asset| asset["name"] != "KeyTune-Rust.txt");
    assert_eq!(assets.len(), 2, "o instalador e o .sha256");
    assert!(!release::has_archive(&python_only, false));
    assert!(!release::has_archive(&python_only, true));
}

// A procura na lista de releases

struct Pages(Vec<Vec<Value>>);

impl Source for Pages {
    fn releases(&self, url: &str) -> keytune_update::Result<Vec<Value>> {
        let page: usize = url.rsplit("page=").next().unwrap().parse().unwrap();
        Ok(self.0.get(page - 1).cloned().unwrap_or_default())
    }

    fn text(&self, _: &str) -> keytune_update::Result<String> {
        Err(keytune_update::UpdateError::failed("sem texto"))
    }
}

#[test]
fn the_update_is_looked_for_like_python_looks_for_it() {
    let mut wrong = Vec::new();
    for case in list(&reference(), "checks") {
        let title = text(case, "title");
        let pages: Vec<Vec<Value>> =
            case["pages"].as_array().unwrap().iter().map(|page| page.as_array().unwrap().clone()).collect();
        let ctx = context(text(case, "app_version"), false, "pt_BR");
        let found = service::check_with(&Pages(pages), text(case, "channel"), &ctx, "http://127.0.0.1/releases");
        let rust = match found {
            Ok(Some(info)) => Value::String(info.latest_version),
            Ok(None) => Value::Null,
            Err(error) => Value::String(format!("erro: {error}")),
        };
        if rust != case["latest"] {
            wrong.push(format!("{title}: Rust {rust}, Python {}", case["latest"]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// O arquivo de atualização pendente

#[test]
fn the_pending_file_has_the_keys_python_reads_and_writes() {
    for case in list(&reference()["pending"], "written") {
        let folder = tempfile::tempdir().unwrap();
        pending::record(folder.path(), text(case, "target"), text(case, "current"));
        let written = std::fs::read_to_string(folder.path().join("pending_update.json")).unwrap();
        let rust: Value = serde_json::from_str(&written).unwrap();
        let python: Value = serde_json::from_str(text(case, "text")).unwrap();
        assert_eq!(rust, python, "{written}");
        assert_eq!(text(&reference()["constants"], "pending_file"), "pending_update.json");
    }
}

#[test]
fn a_pending_file_is_judged_like_python_judges_it() {
    let mut wrong = Vec::new();
    for case in list(&reference()["pending"], "cases") {
        let (file, current) = (text(case, "file"), text(case, "current"));
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("pending_update.json");
        std::fs::write(&path, file).unwrap();
        let failed = pending::take_failed_update(folder.path(), current);
        let rust = failed.map(|failed| serde_json::json!({"target_version": failed.target_version, "current_version": failed.current_version}));
        if rust.clone().unwrap_or(Value::Null) != case["failed"] {
            wrong.push(format!("{file:?} em {current}: Rust {rust:?}, Python {}", case["failed"]));
        }
        // Um arquivo que o Python lê é apagado; um que ele não consegue ler fica como está.
        if path.exists() != case["left_behind"].as_bool().unwrap() {
            wrong.push(format!(
                "{file:?} em {current}: o arquivo {} depois",
                if path.exists() { "ficou" } else { "sumiu" }
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_update_that_python_left_pending_is_noticed_by_rust_and_the_other_way_round() {
    // O arquivo é o mesmo: o que um grava, o outro lê (a pessoa pode ter trocado de versão no meio).
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join("pending_update.json"),
        r#"{"target_version": "2.4.0", "from_version": "2.3.1"}"#,
    )
    .unwrap();
    let failed = pending::take_failed_update(folder.path(), "2.3.1").expect("o 2.4.0 não chegou");
    assert_eq!((failed.target_version.as_str(), failed.current_version.as_str()), ("2.4.0", "2.3.1"));
    // O 3.0.0 em Rust anotou a ida para o 3.1.0; abrir o 3.1.0 em qualquer versão encerra a pendência.
    pending::record(folder.path(), "v3.1.0", "3.0.0");
    assert_eq!(pending::take_failed_update(folder.path(), "3.1.0"), None);
    assert!(!folder.path().join("pending_update.json").exists());
}

// Para o teste "o gerador ainda gera isto"

fn python() -> Option<String> {
    ["python", "python3", "py"]
        .into_iter()
        .find(|name| Command::new(name).arg("--version").output().is_ok_and(|output| output.status.success()))
        .map(str::to_owned)
}

#[test]
fn the_reference_is_what_python_answers_today() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let service = root.join("src/player/update/service.py");
    let Some(python) = python().filter(|_| service.is_file()) else {
        eprintln!("Sem Python ou sem src/player/update/service.py: a referência não foi refeita.");
        return;
    };
    let generator = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/generate_update_reference.py");
    let output = Command::new(python)
        .args(["-I", generator])
        .env("PYTHONUTF8", "1")
        .output()
        .expect("rodar o gerador da referência");
    assert!(
        output.status.success(),
        "o gerador falhou:\n{}",
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .rev()
            .take(15)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n")
    );
    let fresh: Value = serde_json::from_slice(&output.stdout).expect("o gerador devia imprimir JSON");
    assert!(
        fresh == reference(),
        "tests/data/update_reference.json está velho: rode `python -I rust/crates/keytune-update/tests/data/generate_update_reference.py > rust/crates/keytune-update/tests/data/update_reference.json`"
    );
}
