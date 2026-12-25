//! O zip portátil que o release montou, de verdade: confere o conteúdo e aplica a atualização por
//! cima de uma pasta portátil antiga (a do KeyTune em Python), sem reabrir nada.
//!
//! Só roda a pedido, com o zip pronto (o GitHub Actions o monta e chama isto):
//!
//! ```text
//! KEYTUNE_PORTABLE_ZIP=C:\caminho\KeyTune-Portable.zip cargo test -p keytune-update --test packaged_zip -- --ignored
//! ```

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

use keytune_update::portable::{self, ApplyOptions, RealSteps};

fn package() -> PathBuf {
    let path = PathBuf::from(
        std::env::var_os("KEYTUNE_PORTABLE_ZIP")
            .expect("KEYTUNE_PORTABLE_ZIP deve apontar para o KeyTune-Portable.zip"),
    );
    assert!(path.is_file(), "{} não existe", path.display());
    path
}

/// Os arquivos do zip (nome com `/` → conteúdo). As pastas não entram.
fn files() -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(package()).unwrap()).unwrap();
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if entry.is_dir() {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        files.insert(entry.name().expect("nome do arquivo no zip").into_owned(), bytes);
    }
    files
}

#[test]
#[ignore = "precisa do KeyTune-Portable.zip montado (KEYTUNE_PORTABLE_ZIP)"]
fn the_portable_zip_has_the_program_the_updater_and_the_plugin_runtime() {
    let files = files();
    for name in [
        "KeyTune.exe",
        "KeyTuneUpdater.exe",
        "portable.ini",
        "yt-dlp.exe",
        "node.exe",
        "youtubejs/resolve.mjs",
        "runtime-sha256.json",
        "portable_plugins/keytune-portable-view-launcher.exe",
        "portable_plugins/keytune-portable-view-worker.exe",
        "portable_plugins/runtime-sha256.json",
        "portable_plugins/QUICKJS-NG-LICENSE.txt",
        "locale/en/LC_MESSAGES/keytune.mo",
        "locale/es/LC_MESSAGES/keytune.mo",
        "docs/manual.md",
    ] {
        assert!(files.contains_key(name), "falta {name} no zip portátil");
    }
    assert!(files.keys().any(|name| name.starts_with("mpv/")), "falta a pasta mpv");
    assert!(files["portable.ini"].is_empty(), "o portable.ini do zip é só a marca");
    for name in files.keys() {
        assert!(!name.starts_with("data/") && !name.starts_with("_internal/"), "{name} não pode ir no zip portátil");
        assert!(!name.contains('\\'), "{name}: o zip usa barra normal");
    }
    assert_eq!(
        files["runtime-sha256.json"], files["portable_plugins/runtime-sha256.json"],
        "as duas cópias do manifesto"
    );
    assert!(files["KeyTune.exe"].starts_with(b"MZ") && files["KeyTuneUpdater.exe"].starts_with(b"MZ"));
}

#[test]
#[ignore = "precisa do KeyTune-Portable.zip montado (KEYTUNE_PORTABLE_ZIP)"]
fn the_portable_zip_passes_the_check_the_running_program_does_before_updating() {
    portable::validate_portable_archive(&package(), "KeyTune.exe", &|| Ok(())).expect("o zip devia valer");
}

#[test]
#[ignore = "precisa do KeyTune-Portable.zip montado (KEYTUNE_PORTABLE_ZIP)"]
fn the_portable_zip_updates_an_old_python_portable_folder_and_keeps_the_data() {
    let files = files();
    let root = tempfile::tempdir().unwrap();
    let app = std::fs::canonicalize(root.path()).unwrap().join("KeyTune");
    let app = PathBuf::from(app.to_string_lossy().strip_prefix(r"\\?\").unwrap_or(&app.to_string_lossy()).to_owned());
    let old = |name: &str, bytes: &[u8]| {
        let path = app.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    // Uma pasta portátil do KeyTune em Python, com os dados da pessoa.
    old("KeyTune.exe", b"python program");
    old("KeyTuneUpdater.exe", b"python updater");
    old("portable.ini", b"");
    old("_internal/base_library.zip", b"python runtime");
    old("docs/manual-antigo.html", b"old html manual");
    old("portable_plugins/python-runner.exe", b"old runner");
    old("data/settings.json", b"{\"language\": \"pt_BR\"}");
    old("data/playlists/lista.m3u8", b"#EXTM3U");

    let mut options = ApplyOptions::new("KeyTune.exe");
    options.relaunch = false;
    options.retry_pause = std::time::Duration::ZERO;
    portable::apply_portable_update(&app, &package(), &options, &RealSteps, &mut |_, _| {})
        .expect("a troca devia dar certo");

    for (name, bytes) in &files {
        if name == "portable.ini" {
            continue;
        }
        let installed = std::fs::read(app.join(name)).unwrap_or_else(|_| panic!("{name} não chegou à pasta"));
        assert!(installed == *bytes, "{name} está diferente do zip");
    }
    assert!(!app.join("docs/manual-antigo.html").exists(), "a pasta docs é trocada inteira");
    assert!(!app.join("portable_plugins/python-runner.exe").exists(), "a pasta portable_plugins é trocada inteira");
    assert_eq!(std::fs::read(app.join("data/settings.json")).unwrap(), b"{\"language\": \"pt_BR\"}");
    assert_eq!(std::fs::read(app.join("data/playlists/lista.m3u8")).unwrap(), b"#EXTM3U");
    // O `_internal` do PyInstaller sobra até o programa abrir e limpar.
    assert!(app.join("_internal").is_dir());
    assert!(portable::clean_python_leftovers(&app));
    assert!(!app.join("_internal").exists());
}
