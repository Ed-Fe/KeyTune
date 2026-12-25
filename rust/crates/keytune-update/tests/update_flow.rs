//! A atualização de ponta a ponta, sem a internet: uma API de releases de mentira e os arquivos
//! num servidor HTTP no próprio computador (`127.0.0.1`).
//!
//! O programa procura a atualização, baixa, confere o SHA-256 e entrega ao instalador (ou ao
//! atualizador da versão portátil) por um lançador de mentira, que só anota o que abriria. Nada é
//! instalado e nenhum programa é aberto.

mod common;

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

use common::{Launch, Recorder, Reply, Server, fake_file, release, sha256_hex};
use keytune_update::release::{
    Context, PORTABLE_CHECKSUM_NAME, PORTABLE_NAME, RUST_MARKER_NAME, SETUP_CHECKSUM_NAME, SETUP_NAME,
};
use keytune_update::service::{self, Github, Progress};
use keytune_update::{Cancel, UpdateError, install, pending, portable};
use serde_json::Value;

const API: &str = "/repos/test-owner/test-repo/releases";

/// O que o servidor serve de cada release: o arquivo, o hash que o `.sha256` diz e o marcador.
struct Files {
    setup: Vec<u8>,
    /// O que o `.sha256` do instalador contém.
    setup_checksum: String,
    portable: Vec<u8>,
    portable_checksum: String,
}

impl Files {
    fn honest(portable: Vec<u8>) -> Self {
        let setup = fake_file(700_000, 7);
        Self {
            setup_checksum: format!("{}  {SETUP_NAME}\n", sha256_hex(&setup)),
            setup,
            portable_checksum: format!("{}  {PORTABLE_NAME}\n", sha256_hex(&portable)),
            portable,
        }
    }
}

fn skip_if_proxied() -> bool {
    let proxied = common::proxy_would_intercept_loopback();
    if proxied {
        eprintln!("Há um proxy configurado sem NO_PROXY para 127.0.0.1: o teste de rede local foi pulado.");
    }
    proxied
}

/// O servidor com a lista de releases `[v3.1.0, v3.0.0]`; só a primeira tem os arquivos do que `files` descreve.
fn serve(files: Files, newest_assets: &[&'static str]) -> Server {
    let assets: Vec<(&str, usize)> = newest_assets.iter().map(|name| (*name, 1000)).collect();
    Server::start(move |base| {
        let mut routes = HashMap::new();
        let list = serde_json::json!([
            release(base, "v3.1.0", false, &assets),
            release(base, "v3.0.0", false, &[(SETUP_NAME, 10), (SETUP_CHECKSUM_NAME, 10), (RUST_MARKER_NAME, 10)]),
        ]);
        routes.insert(format!("{API}?per_page=30&page=1"), Reply::json(&list));
        let file = |name: &str| format!("/download/v3.1.0/{name}");
        routes.insert(file(SETUP_NAME), Reply::bytes(&files.setup));
        routes.insert(file(SETUP_CHECKSUM_NAME), Reply::text(&files.setup_checksum));
        routes.insert(file(PORTABLE_NAME), Reply::bytes(&files.portable));
        routes.insert(file(PORTABLE_CHECKSUM_NAME), Reply::text(&files.portable_checksum));
        routes.insert(file(RUST_MARKER_NAME), Reply::text("KeyTune em Rust\n"));
        routes.insert(file("release-notes.en.md"), Reply::text("  Notes in English\n"));
        routes
    })
}

const ALL: [&str; 6] =
    [SETUP_NAME, SETUP_CHECKSUM_NAME, PORTABLE_NAME, PORTABLE_CHECKSUM_NAME, RUST_MARKER_NAME, "release-notes.en.md"];

fn context(version: &str, portable: bool) -> Context {
    Context { app_version: version.to_owned(), portable, language: "en".to_owned() }
}

fn check(
    server: &Server,
    version: &str,
    portable: bool,
) -> keytune_update::Result<Option<keytune_update::release::UpdateInfo>> {
    service::check_with(&Github, "alpha", &context(version, portable), &format!("{}{API}", server.base))
}

fn download(
    info: &keytune_update::release::UpdateInfo,
    portable: bool,
    cancel: &Cancel,
) -> (keytune_update::Result<std::path::PathBuf>, Vec<Progress>) {
    let mut steps = Vec::new();
    let result = service::download_release_archive(info, &context("3.0.0", portable), &Github, cancel, &mut |step| {
        steps.push(step)
    });
    (result, steps)
}

fn error_text(result: keytune_update::Result<impl std::fmt::Debug>) -> String {
    match result {
        Err(UpdateError::Failed(message)) => message,
        other => panic!("devia falhar com um texto: {other:?}"),
    }
}

// O instalador

#[test]
fn an_update_is_found_downloaded_verified_and_handed_to_the_installer() {
    if skip_if_proxied() {
        return;
    }
    let files = Files::honest(Vec::new());
    let setup = files.setup.clone();
    let server = serve(files, &ALL);

    // 1. Procurar: o 3.0.0 vê o 3.1.0, com as notas em inglês baixadas do asset.
    let info = check(&server, "3.0.0", false).unwrap().expect("o 3.1.0 devia ser oferecido ao 3.0.0");
    assert_eq!(info.latest_version, "3.1.0");
    assert_eq!(info.current_version, "3.0.0");
    assert_eq!(info.archive_name, SETUP_NAME);
    assert_eq!(info.archive_url, format!("{}/download/v3.1.0/{SETUP_NAME}", server.base));
    assert_eq!(info.checksum_name.as_deref(), Some(SETUP_CHECKSUM_NAME));
    assert_eq!(info.release_notes, "Notes in English");
    assert!(!info.prerelease);
    let asked = server.requests();
    assert_eq!(asked[0], format!("{API}?per_page=30&page=1"), "a lista de releases, 30 por página");
    assert!(asked.contains(&"/download/v3.1.0/release-notes.en.md".to_owned()));

    // 2. Baixar e conferir o SHA-256.
    let (result, steps) = download(&info, false, &Cancel::new());
    let downloaded = result.expect("o download devia dar certo");
    assert_eq!(downloaded.file_name().unwrap(), SETUP_NAME);
    assert_eq!(std::fs::read(&downloaded).unwrap(), setup);
    let last = steps.last().expect("a janela recebe o progresso");
    assert_eq!(last.downloaded, setup.len() as u64);
    assert!(steps.iter().any(|step| step.message == "Baixando atualização..."));
    assert!(steps.iter().any(|step| step.message == "Validando integridade do pacote..."));
    assert!(steps.windows(2).all(|pair| pair[0].downloaded <= pair[1].downloaded), "o progresso nunca anda para trás");
    assert!(
        downloaded.parent().unwrap().read_dir().unwrap().all(|entry| !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".part"))
    );

    // 3. Entregar ao instalador: uma cópia fora da pasta do download, com as opções silenciosas.
    let storage = tempfile::tempdir().unwrap();
    let recorder = Recorder::default();
    install::launch_installer_update_with(&recorder, &downloaded, storage.path(), &info.latest_version, false).unwrap();
    let Launch { program, working_dir, args, elevated, program_bytes } = recorder.only();
    assert_eq!(args, ["/VERYSILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCANCEL"]);
    assert!(!elevated);
    assert_eq!(program_bytes, setup, "o instalador copiado é o baixado");
    assert_eq!(program.file_name().unwrap(), SETUP_NAME);
    assert_eq!(program.parent().unwrap(), working_dir);
    assert!(working_dir.file_name().unwrap().to_string_lossy().starts_with("keytune-setup-runner-"));
    assert_ne!(working_dir, downloaded.parent().unwrap(), "fora da pasta do download, que pode ser limpa");

    // 4. A anotação: depois de abrir o programa que atualizou, ela some; se o instalador falhar, avisa uma vez.
    let marker: Value =
        serde_json::from_slice(&std::fs::read(storage.path().join("pending_update.json")).unwrap()).unwrap();
    assert_eq!(marker["target_version"], "3.1.0");
    assert_eq!(marker["from_version"], keytune_core::constants::APP_VERSION);
    let failed = pending::take_failed_update(storage.path(), "3.0.0").expect("ainda está no 3.0.0");
    assert_eq!(failed.target_version, "3.1.0");
    assert_eq!(pending::take_failed_update(storage.path(), "3.0.0"), None, "o aviso vem uma vez só");

    let _ = std::fs::remove_dir_all(working_dir);
    let _ = std::fs::remove_dir_all(downloaded.parent().unwrap());
}

#[test]
fn a_machine_wide_install_asks_for_administrator_rights() {
    let folder = tempfile::tempdir().unwrap();
    let setup = folder.path().join(SETUP_NAME);
    std::fs::write(&setup, b"setup").unwrap();
    let storage = tempfile::tempdir().unwrap();
    let recorder = Recorder::default();
    install::launch_installer_update_with(&recorder, &setup, storage.path(), "3.1.0", true).unwrap();
    let launch = recorder.only();
    assert!(launch.elevated);
    assert_eq!(launch.args, install::SILENT_FLAGS);
    let _ = std::fs::remove_dir_all(launch.working_dir);
}

#[test]
fn an_installer_that_does_not_open_leaves_no_pending_update_and_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let setup = folder.path().join(SETUP_NAME);
    std::fs::write(&setup, b"setup").unwrap();
    let storage = tempfile::tempdir().unwrap();
    let recorder = Recorder::failing();
    let result = install::launch_installer_update_with(&recorder, &setup, storage.path(), "3.1.0", false);
    assert_eq!(error_text(result), "Não foi possível abrir o instalador da atualização.");
    assert!(!storage.path().join("pending_update.json").exists(), "nada pendente se o instalador nem abriu");
    let _ = std::fs::remove_dir_all(recorder.only().working_dir);
}

#[test]
fn a_missing_download_is_reported_before_anything_is_copied() {
    let storage = tempfile::tempdir().unwrap();
    let recorder = Recorder::default();
    let result = install::launch_installer_update_with(
        &recorder,
        Path::new("nao-existe/KeyTune-Setup.exe"),
        storage.path(),
        "3.1.0",
        false,
    );
    assert_eq!(error_text(result), "Não foi possível encontrar o arquivo baixado.");
    assert!(recorder.launches.lock().unwrap().is_empty());
    assert!(!storage.path().join("pending_update.json").exists());
}

// O que a release e o servidor podem fazer de errado

#[test]
fn a_file_that_does_not_match_its_checksum_is_never_handed_over() {
    if skip_if_proxied() {
        return;
    }
    let mut files = Files::honest(Vec::new());
    files.setup_checksum = format!("{}  {SETUP_NAME}\n", sha256_hex(b"outro arquivo"));
    let server = serve(files, &ALL);
    let info = check(&server, "3.0.0", false).unwrap().unwrap();
    let (result, _) = download(&info, false, &Cancel::new());
    assert_eq!(error_text(result), "O arquivo baixado não pôde ser validado.");
}

#[test]
fn a_checksum_in_capital_letters_is_accepted() {
    if skip_if_proxied() {
        return;
    }
    let mut files = Files::honest(Vec::new());
    files.setup_checksum = sha256_hex(&files.setup).to_uppercase();
    let server = serve(files, &ALL);
    let info = check(&server, "3.0.0", false).unwrap().unwrap();
    let downloaded = download(&info, false, &Cancel::new()).0.expect("o hash em maiúsculas vale");
    let _ = std::fs::remove_dir_all(downloaded.parent().unwrap());
}

#[test]
fn an_unreadable_checksum_file_stops_the_update() {
    if skip_if_proxied() {
        return;
    }
    let mut files = Files::honest(Vec::new());
    files.setup_checksum = "isto não é um hash\n".to_owned();
    let server = serve(files, &ALL);
    let info = check(&server, "3.0.0", false).unwrap().unwrap();
    assert_eq!(
        error_text(download(&info, false, &Cancel::new()).0),
        "Não foi possível validar a integridade do arquivo."
    );
}

#[test]
fn a_release_without_its_checksum_or_the_rust_marker_is_not_offered() {
    if skip_if_proxied() {
        return;
    }
    // Ainda enviando: o arquivo já está lá e o .sha256 não.
    let server = serve(Files::honest(Vec::new()), &[SETUP_NAME, RUST_MARKER_NAME]);
    let offered = check(&server, "3.0.0", false).unwrap();
    assert!(offered.is_none(), "sem o .sha256 nada é instalado: {offered:?}");
    // Uma release do KeyTune em Python (sem o marcador) não serve a quem é Rust.
    let server = serve(Files::honest(Vec::new()), &[SETUP_NAME, SETUP_CHECKSUM_NAME]);
    assert!(check(&server, "3.0.0", false).unwrap().is_none());
}

#[test]
fn the_newest_release_is_not_offered_to_a_build_that_already_has_it_or_is_newer() {
    if skip_if_proxied() {
        return;
    }
    let server = serve(Files::honest(Vec::new()), &ALL);
    for version in ["3.1.0", "3.1.1", "3.2.0-alpha.1", "4.0.0"] {
        assert!(check(&server, version, false).unwrap().is_none(), "{version}");
    }
    assert!(check(&server, "3.1.0-alpha.9", false).unwrap().is_some(), "a alfa do mesmo número é mais velha");
    assert!(check(&server, "2.9.9", false).unwrap().is_some(), "o Python 2.x é atualizado para o 3.x");
}

#[test]
fn a_server_that_answers_with_an_error_gives_a_clear_message() {
    if skip_if_proxied() {
        return;
    }
    let server = Server::start(|_| HashMap::new());
    let result = service::check_with(&Github, "alpha", &context("3.0.0", false), &format!("{}{API}", server.base));
    assert_eq!(error_text(result), "Não foi possível acessar as atualizações.");

    let server =
        Server::start(|_| HashMap::from([(format!("{API}?per_page=30&page=1"), Reply::text("isto não é JSON"))]));
    let result = service::check_with(&Github, "alpha", &context("3.0.0", false), &format!("{}{API}", server.base));
    assert_eq!(error_text(result), "Não foi possível verificar as atualizações.");

    let server = Server::start(|_| {
        HashMap::from([(
            format!("{API}?per_page=30&page=1"),
            Reply::json(&serde_json::json!({"message": "rate limit"})),
        )])
    });
    let result = service::check_with(&Github, "alpha", &context("3.0.0", false), &format!("{}{API}", server.base));
    assert_eq!(error_text(result), "Não foi possível verificar as atualizações.");
}

#[test]
fn a_setup_that_cannot_be_downloaded_gives_a_clear_message() {
    if skip_if_proxied() {
        return;
    }
    let server = Server::start(|base| {
        let assets = [(SETUP_NAME, 10), (SETUP_CHECKSUM_NAME, 10), (RUST_MARKER_NAME, 10)];
        HashMap::from([
            (
                format!("{API}?per_page=30&page=1"),
                Reply::json(&serde_json::json!([release(base, "v3.1.0", false, &assets)])),
            ),
            (format!("/download/v3.1.0/{SETUP_CHECKSUM_NAME}"), Reply::text(&sha256_hex(b"x"))),
        ])
    });
    let info = check(&server, "3.0.0", false).unwrap().unwrap();
    assert_eq!(error_text(download(&info, false, &Cancel::new()).0), "Não foi possível baixar a atualização.");
}

#[test]
fn a_cancelled_download_stops_with_no_error_text() {
    if skip_if_proxied() {
        return;
    }
    let server = serve(Files::honest(Vec::new()), &ALL);
    let info = check(&server, "3.0.0", false).unwrap().unwrap();
    let cancel = Cancel::new();
    cancel.cancel();
    assert_eq!(download(&info, false, &cancel).0, Err(UpdateError::Cancelled));
}

#[test]
fn the_release_notes_fall_back_to_the_release_body() {
    if skip_if_proxied() {
        return;
    }
    // Sem o asset do idioma pedido, valem as notas da própria release.
    let server = serve(Files::honest(Vec::new()), &[SETUP_NAME, SETUP_CHECKSUM_NAME, RUST_MARKER_NAME]);
    let info = check(&server, "3.0.0", false).unwrap().unwrap();
    assert_eq!(info.release_notes, "Novidades da v3.1.0");
}

// A versão portátil

/// Um zip portátil como o do release: o programa, o atualizador, o `portable.ini` e uma pasta de recursos.
fn portable_zip(executable: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut archive = zip::ZipWriter::new(&mut bytes);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut entries: Vec<(&str, &[u8])> = vec![
        (executable, b"new program"),
        ("KeyTuneUpdater.exe", b"new updater"),
        ("portable.ini", b""),
        ("locale/en/LC_MESSAGES/keytune.mo", b"catalog"),
    ];
    entries.extend_from_slice(extra);
    for (name, contents) in entries {
        archive.start_file(name, options).unwrap();
        archive.write_all(contents).unwrap();
    }
    archive.finish().unwrap();
    bytes.into_inner()
}

/// O nome do programa que está rodando, como `service` o usa para conferir o zip.
fn running_program() -> String {
    std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn a_portable_update_is_downloaded_verified_copied_to_a_runner_and_applied() {
    if skip_if_proxied() {
        return;
    }
    let executable = running_program();
    let zip = portable_zip(&executable, &[]);
    let server = serve(Files::honest(zip.clone()), &ALL);

    let info = check(&server, "3.0.0", true).unwrap().expect("o zip portátil devia ser oferecido");
    assert_eq!(info.archive_name, PORTABLE_NAME);
    assert_eq!(info.checksum_name.as_deref(), Some(PORTABLE_CHECKSUM_NAME));
    let (result, _) = download(&info, true, &Cancel::new());
    let archive = result.expect("o download portátil");
    assert_eq!(std::fs::read(&archive).unwrap(), zip);

    // Uma pasta portátil antiga, com os dados da pessoa.
    let root = tempfile::tempdir().unwrap();
    let app = keytune_update_resolve(root.path()).join("KeyTune");
    std::fs::create_dir_all(app.join("data")).unwrap();
    std::fs::write(app.join("data").join("settings.json"), b"dados da pessoa").unwrap();
    std::fs::write(app.join(&executable), b"old program").unwrap();
    std::fs::write(app.join("KeyTuneUpdater.exe"), b"old updater").unwrap();
    std::fs::write(app.join("portable.ini"), b"").unwrap();
    std::fs::write(app.join("velho.txt"), b"so existe na versao antiga").unwrap();

    let storage = tempfile::tempdir().unwrap();
    let recorder = Recorder::default();
    portable::launch_portable_update_with(
        &recorder,
        &app,
        &executable,
        4242,
        &archive,
        storage.path(),
        &info.latest_version,
    )
    .unwrap();
    let launch = recorder.only();

    // O atualizador roda de uma cópia, fora da pasta que será trocada, com os quatro argumentos.
    assert_eq!(launch.program_bytes, b"old updater", "a cópia do atualizador que está na pasta");
    assert_eq!(launch.program.file_name().unwrap(), "KeyTuneUpdater.exe");
    assert!(launch.working_dir.file_name().unwrap().to_string_lossy().starts_with("keytune-updater-runner-"));
    assert!(!launch.program.starts_with(&app));
    assert_eq!(launch.args.len(), 8);
    assert_eq!(&launch.args[..2], ["--parent-pid", "4242"]);
    assert_eq!(launch.args[2], "--app-dir");
    assert_eq!(Path::new(&launch.args[3]), app);
    assert_eq!(launch.args[4], "--package");
    let runner_package = Path::new(&launch.args[5]);
    assert_eq!(runner_package.parent().unwrap(), launch.working_dir, "o zip também vai para fora da pasta");
    assert_eq!(std::fs::read(runner_package).unwrap(), zip);
    assert_eq!(&launch.args[6..], ["--restart-executable", executable.as_str()]);
    let marker: Value =
        serde_json::from_slice(&std::fs::read(storage.path().join("pending_update.json")).unwrap()).unwrap();
    assert_eq!(marker["target_version"], "3.1.0");

    // E o que o atualizador faz com esses argumentos: troca os arquivos, guarda os dados e não reabre nada (relaunch off).
    let mut options = portable::ApplyOptions::new(&executable);
    options.relaunch = false;
    options.retry_pause = std::time::Duration::ZERO;
    let mut statuses = Vec::new();
    portable::apply_portable_update(&app, runner_package, &options, &portable::RealSteps, &mut |title, _| {
        statuses.push(title.to_owned())
    })
    .expect("a troca devia dar certo");
    assert_eq!(std::fs::read(app.join(&executable)).unwrap(), b"new program");
    assert_eq!(std::fs::read(app.join("KeyTuneUpdater.exe")).unwrap(), b"new updater");
    assert_eq!(std::fs::read(app.join("data/settings.json")).unwrap(), b"dados da pessoa");
    assert!(app.join("locale/en/LC_MESSAGES/keytune.mo").is_file());
    assert!(app.join("portable.ini").is_file());
    assert!(app.join("data").join(portable::UPDATE_LOG_NAME).is_file(), "o registro da troca fica em data");
    assert!(!statuses.is_empty());

    let _ = std::fs::remove_dir_all(&launch.working_dir);
    let _ = std::fs::remove_dir_all(archive.parent().unwrap());
}

/// O mesmo `resolve` do programa (sem o prefixo `\\?\`), para as mensagens e os argumentos baterem.
fn keytune_update_resolve(path: &Path) -> std::path::PathBuf {
    let text = std::fs::canonicalize(path).unwrap().to_string_lossy().into_owned();
    std::path::PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

#[test]
fn a_portable_zip_without_the_program_is_refused_after_the_download() {
    if skip_if_proxied() {
        return;
    }
    let zip = portable_zip("OutroPrograma.exe", &[]);
    let server = serve(Files::honest(zip), &ALL);
    let info = check(&server, "3.0.0", true).unwrap().unwrap();
    assert_eq!(error_text(download(&info, true, &Cancel::new()).0), "O pacote de atualização não contém o programa.");
}

#[test]
fn a_portable_zip_that_carries_the_data_folder_is_refused() {
    if skip_if_proxied() {
        return;
    }
    let zip = portable_zip(&running_program(), &[("data/settings.json", b"{}")]);
    let server = serve(Files::honest(zip), &ALL);
    let info = check(&server, "3.0.0", true).unwrap().unwrap();
    assert_eq!(
        error_text(download(&info, true, &Cancel::new()).0),
        "O pacote de atualização contém a pasta de dados do KeyTune."
    );
}

#[test]
fn a_portable_install_never_falls_back_to_the_setup() {
    if skip_if_proxied() {
        return;
    }
    // A release só tem o instalador: quem é portátil não recebe oferta.
    let server = serve(Files::honest(Vec::new()), &[SETUP_NAME, SETUP_CHECKSUM_NAME, RUST_MARKER_NAME]);
    assert!(check(&server, "3.0.0", true).unwrap().is_none());
}

#[test]
fn the_portable_updater_copy_needs_the_updater_and_a_writable_folder() {
    let root = tempfile::tempdir().unwrap();
    let app = keytune_update_resolve(root.path()).join("KeyTune");
    std::fs::create_dir_all(app.join("data")).unwrap();
    let archive = root.path().join(PORTABLE_NAME);
    std::fs::write(&archive, b"zip").unwrap();
    let storage = tempfile::tempdir().unwrap();
    let recorder = Recorder::default();
    let result =
        portable::launch_portable_update_with(&recorder, &app, "KeyTune.exe", 1, &archive, storage.path(), "3.1.0");
    assert_eq!(error_text(result), "Não foi possível encontrar o atualizador da versão portátil.");
    std::fs::write(app.join("KeyTuneUpdater.exe"), b"updater").unwrap();
    let missing = root.path().join("nada.zip");
    let result =
        portable::launch_portable_update_with(&recorder, &app, "KeyTune.exe", 1, &missing, storage.path(), "3.1.0");
    assert_eq!(error_text(result), "Não foi possível encontrar o arquivo baixado.");
    assert!(recorder.launches.lock().unwrap().is_empty());
    assert!(!storage.path().join("pending_update.json").exists());

    // E se o atualizador não abrir, a anotação some e a cópia temporária também.
    let failing = Recorder::failing();
    let result =
        portable::launch_portable_update_with(&failing, &app, "KeyTune.exe", 1, &archive, storage.path(), "3.1.0");
    assert_eq!(error_text(result), "Não foi possível preparar a atualização portátil.");
    assert!(!storage.path().join("pending_update.json").exists());
    assert!(!failing.only().working_dir.exists());
}
