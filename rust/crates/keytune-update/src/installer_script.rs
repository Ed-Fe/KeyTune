//! O `installer/keytune-rust.iss` não pode se afastar do que o programa e o Python esperam.
//!
//! Sem o `ISCC.exe` não dá para compilar o instalador em qualquer máquina; estes testes
//! leem o script como texto e conferem o que quebraria sem aviso: o mesmo `AppId` do
//! instalador do Python (para atualizar por cima), as extensões, os verbos "Adicionar à
//! playlist", os nomes do registro e as mensagens nos três idiomas. É o equivalente de
//! `InstallerAssociationTests` do Python.

use std::collections::BTreeSet;
use std::fs;

use keytune_core::constants::{AUDIO_EXTENSIONS, VIDEO_EXTENSIONS};

use crate::associations::{Identity, media_extensions, register_file_associations};
use crate::links::link_handler_names;
use crate::registry::fake::Memory;
use crate::release::{PORTABLE_CHECKSUM_NAME, PORTABLE_NAME, RUST_MARKER_NAME, SETUP_CHECKSUM_NAME, SETUP_NAME};

const APP_ID: &str = "{{A7F3C2E1-9B4D-4E6A-8C1F-2D5E7A9B3C4D}";
const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../installer/keytune-rust.iss");
const PYTHON_SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../installer/keytune.iss");
const WORKFLOW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.github/workflows/release-rust.yml");
const BUILD_SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/build_rust_release.ps1");
const CI_WORKFLOW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.github/workflows/rust.yml");
const CHECK_SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/check_rust_installer.ps1");

fn script() -> String {
    fs::read_to_string(SCRIPT).expect("installer/keytune-rust.iss")
}

/// O valor de `#define Nome "valor"`.
fn defined(script: &str, name: &str) -> Option<String> {
    let prefix = format!("#define {name} \"");
    script.lines().find_map(|line| Some(line.trim().strip_prefix(&prefix)?.strip_suffix('"')?.to_owned()))
}

/// O valor de `Chave=valor` na seção `[Setup]`.
fn setup(script: &str, key: &str) -> Option<String> {
    script.lines().find_map(|line| line.strip_prefix(&format!("{key}="))).map(str::to_owned)
}

/// As linhas de uma seção, sem comentários e sem linhas em branco.
fn section<'a>(script: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    script
        .lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with(';'))
        .collect()
}

/// As tarefas `assocaudio\mp3`, `assocvideo\mkv`... e a extensão de cada uma.
fn extension_tasks(script: &str, kind: &str) -> Vec<(String, String)> {
    let prefix = format!("Name: \"{kind}\\");
    section(script, "Tasks")
        .iter()
        .filter_map(|line| {
            let name = line.strip_prefix(&prefix)?;
            let (extension, rest) = name.split_once('"')?;
            let description = rest.split("Description: \"").nth(1)?.split('"').next()?;
            Some((format!("{kind}\\{extension}"), description.to_owned()))
        })
        .collect()
}

/// O valor de `ValueData: "..."`, como o Inno o grava: dentro de aspas, onde `""` é uma aspa.
fn value_data(line: &str) -> Option<String> {
    let mut chars = line.split("ValueData: \"").nth(1)?.chars().peekable();
    let mut value = String::new();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('"', Some('"')) => {
                value.push('"');
                chars.next();
            }
            ('"', _) => return Some(value),
            _ => value.push(c),
        }
    }
    None
}

#[test]
fn the_app_id_is_the_one_of_the_python_installer_so_it_upgrades_in_place() {
    let script = script();
    assert_eq!(defined(&script, "AppId").as_deref(), Some(APP_ID));
    assert!(section(&script, "Setup").contains(&"AppId={#AppId}"));
    // O instalador do Python continua no repositório: os dois têm de concordar.
    if let Ok(python) = fs::read_to_string(PYTHON_SCRIPT) {
        for name in ["AppId", "AppName", "AppExeName", "ProgId", "EnqueueVerb", "UrlProgId", "AppPublisher"] {
            assert_eq!(defined(&script, name), defined(&python, name), "{name}");
        }
    }
}

#[test]
fn the_setup_has_the_name_the_updater_downloads() {
    let script = script();
    assert_eq!(format!("{}.exe", setup(&script, "OutputBaseFilename").unwrap()), SETUP_NAME);
    // Sem pisar na pasta `dist` de uma versão em Python.
    assert_eq!(defined(&script, "OutputDir").as_deref(), Some(r"..\dist\rust"));
    assert_eq!(setup(&script, "OutputDir").as_deref(), Some("{#OutputDir}"));
    assert_eq!(setup(&script, "PrivilegesRequired").as_deref(), Some("lowest"));
    assert_eq!(setup(&script, "PrivilegesRequiredOverridesAllowed").as_deref(), Some("dialog commandline"));
    assert_eq!(setup(&script, "CloseApplications").as_deref(), Some("yes"));
    assert_eq!(setup(&script, "RestartApplications").as_deref(), Some("no"));
    assert_eq!(setup(&script, "SetupLogging").as_deref(), Some("yes"));
}

#[test]
fn the_release_keeps_the_strongest_compression_and_the_ci_may_ask_for_a_faster_one() {
    let script = script();
    assert_eq!(defined(&script, "SetupCompression").as_deref(), Some("lzma2/max"));
    assert_eq!(setup(&script, "Compression").as_deref(), Some("{#SetupCompression}"));
    assert_eq!(setup(&script, "SolidCompression").as_deref(), Some("yes"));
    // O mesmo ajuste do Python: só 64 bits (o Windows de 32 bits recebe a mensagem do próprio Setup).
    assert_eq!(setup(&script, "ArchitecturesAllowed").as_deref(), Some("x64compatible"));
    assert_eq!(setup(&script, "ArchitecturesInstallIn64BitMode").as_deref(), Some("x64compatible"));
}

#[test]
fn the_setup_options_the_python_installer_has_are_the_same() {
    // Instalar por cima do Python não pode mudar o jeito de instalar: usuário ou máquina, tela, idiomas.
    let (script, python) = (script(), fs::read_to_string(PYTHON_SCRIPT).expect("installer/keytune.iss"));
    for key in [
        "AppName",
        "AppVerName",
        "AppPublisher",
        "DefaultDirName",
        "DefaultGroupName",
        "DisableProgramGroupPage",
        "UninstallDisplayName",
        "UninstallDisplayIcon",
        "OutputBaseFilename",
        "SolidCompression",
        "WizardStyle",
        "ArchitecturesInstallIn64BitMode",
        "ShowTasksTreeLines",
        "PrivilegesRequired",
        "PrivilegesRequiredOverridesAllowed",
        "CloseApplications",
        "RestartApplications",
        "SetupLogging",
    ] {
        assert_eq!(setup(&script, key), setup(&python, key), "{key}");
        assert!(setup(&script, key).is_some(), "{key}");
    }
    for name in ["Languages", "Tasks", "Run", "CustomMessages"] {
        // Os idiomas, as tarefas e as mensagens são os mesmos linha a linha; o [Run] só ganha a verificação do manual.
        let (mine, theirs) = (section(&script, name), section(&python, name));
        if name == "Run" {
            assert_eq!(mine.len(), theirs.len(), "{name}");
            continue;
        }
        assert_eq!(mine, theirs, "{name}");
    }
}

#[test]
fn the_registry_section_is_the_same_as_the_python_installer() {
    // As associações, o Capabilities, os verbos e o registro de aplicativo: iguais, para atualizar por cima sem perder nada.
    // Só o "Abrir com" difere: o Python escreve `ValueType: none`, que cria a chave e não o valor.
    let (script, python) = (script(), fs::read_to_string(PYTHON_SCRIPT).expect("installer/keytune.iss"));
    let python_registry: Vec<String> = section(&python, "Registry")
        .into_iter()
        .map(|line| {
            line.replace(
                r#"OpenWithProgids"; ValueType: none; ValueName: "{#ProgId}";"#,
                r#"OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: "";"#,
            )
        })
        .collect();
    assert_eq!(section(&script, "Registry"), python_registry.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(section(&script, "Icons"), section(&python, "Icons"));
}

#[test]
fn open_with_gets_a_real_value_because_none_only_creates_the_key() {
    let script = script();
    let registry = section(&script, "Registry");
    let open_with: Vec<&&str> = registry.iter().filter(|line| line.contains(r#"\OpenWithProgids""#)).collect();
    assert!(!open_with.is_empty());
    for line in open_with {
        assert!(line.contains(r#"ValueType: string; ValueName: "{#ProgId}"; ValueData: "";"#), "{line}");
    }
    assert!(registry.iter().all(|line| !line.contains("ValueType: none")));
}

#[test]
fn the_extension_tasks_are_exactly_the_media_and_playlist_extensions_of_the_player() {
    let script = script();
    let media: BTreeSet<String> = [extension_tasks(&script, "assocvideo"), extension_tasks(&script, "assocaudio")]
        .concat()
        .into_iter()
        .map(|(_, e)| e)
        .collect();
    let expected: BTreeSet<String> = media_extensions().into_iter().collect();
    assert_eq!(media, expected);
    let video: BTreeSet<String> = extension_tasks(&script, "assocvideo").into_iter().map(|(_, e)| e).collect();
    let audio: BTreeSet<String> = extension_tasks(&script, "assocaudio").into_iter().map(|(_, e)| e).collect();
    assert_eq!(video, VIDEO_EXTENSIONS.iter().map(|e| format!(".{e}")).collect());
    assert_eq!(audio, AUDIO_EXTENSIONS.iter().map(|e| format!(".{e}")).collect());
    let playlists: Vec<String> = extension_tasks(&script, "assocplaylist").into_iter().map(|(_, e)| e).collect();
    assert_eq!(playlists, [".m3u", ".m3u8"]);
}

#[test]
fn extension_verbs_follow_the_same_tasks_as_open_with() {
    let script = script();
    let tasks = [extension_tasks(&script, "assocvideo"), extension_tasks(&script, "assocaudio")].concat();
    let verbs: Vec<&str> =
        section(&script, "Registry").into_iter().filter(|l| l.contains(r"\SystemFileAssociations\")).collect();
    assert_eq!(verbs.len(), 3 * tasks.len());
    for (task, extension) in &tasks {
        let key = format!(r#"Subkey: "Software\Classes\SystemFileAssociations\{extension}\shell\{{#EnqueueVerb}}"#);
        let rows: Vec<&&str> = verbs.iter().filter(|line| line.contains(&key)).collect();
        assert_eq!(rows.len(), 3, "{extension}");
        assert!(
            rows.iter().all(|r| r.starts_with("Root: HKA;") && r.ends_with(&format!("; Tasks: {task}"))),
            "{extension}"
        );
        assert!(
            rows.iter().any(|r| r.contains(r#"ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey"#)),
            "{extension}"
        );
        assert!(
            rows.iter().any(|r| r.contains(r#"ValueName: "MultiSelectModel"; ValueData: "Player""#)),
            "{extension}"
        );
        let command =
            r#"\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1""""#;
        assert!(rows.iter().any(|r| r.contains(command)), "{extension}");
    }
    // As playlists só ganham o "Abrir com": nenhum verbo próprio.
    assert!(!verbs.iter().any(|line| line.contains(".m3u")));
}

#[test]
fn the_registry_names_are_the_ones_the_program_registers_and_removes() {
    let script = script();
    let (prog_id, verb) = (defined(&script, "ProgId").unwrap(), defined(&script, "EnqueueVerb").unwrap());
    let url_prog_id = defined(&script, "UrlProgId").unwrap();
    assert_eq!(url_prog_id, link_handler_names(false).0);

    let registry = Memory::default();
    let me = Identity { executable: r"{app}\KeyTune.exe".into(), portable: false };
    assert!(register_file_associations(&registry, &me));
    let command_of = |key: &str| registry.values(&format!(r"Software\Classes\{key}\command")).get("").cloned();
    let program = command_of(&format!(r"{prog_id}\shell\{verb}")).expect("o programa grava o verbo do instalador");
    let opening = command_of(&format!(r"{prog_id}\shell\open")).expect("o programa grava o comando de abrir");

    let rows = section(&script, "Registry");
    let installer_command = |key: &str| {
        let wanted = format!(r#"Subkey: "Software\Classes\{key}\command""#);
        rows.iter()
            .find(|line| line.contains(&wanted))
            .and_then(|line| value_data(line))
            .map(|v| v.replace("{#AppExeName}", "KeyTune.exe"))
    };
    assert_eq!(installer_command(r"{#ProgId}\shell\{#EnqueueVerb}"), Some(program));
    assert_eq!(installer_command(r"{#ProgId}\shell\open"), Some(opening));
}

#[test]
fn the_install_marker_has_what_the_updater_reads() {
    let script = script();
    let rows = section(&script, "Registry");
    for name in ["InstallDir", "InstallMode", "Version"] {
        let wanted = format!(r#"Subkey: "Software\{{#AppName}}"; ValueType: string; ValueName: "{name}""#);
        assert!(rows.iter().any(|line| line.contains(&wanted)), "{name}");
    }
    assert!(rows.iter().any(|line| line.contains(r#"ValueData: "{code:GetInstallMode}""#)));
    assert!(script.contains("IsAdminInstallMode"));
    assert!(
        rows.iter().any(|line| line.contains(r"Software\RegisteredApplications") && line.contains("uninsdeletevalue"))
    );
    assert!(rows.iter().any(|line| line.contains(r"Software\{#AppName}\Capabilities")));
}

#[test]
fn a_silent_update_relaunches_unless_told_not_to() {
    let script = script();
    let run = section(&script, "Run");
    assert!(
        run.iter()
            .any(|line| line.contains("skipifnotsilent runasoriginaluser; Check: ShouldLaunchAfterSilentInstall"))
    );
    assert!(script.contains("/KEYTUNE_NOLAUNCH"));
    assert!(run.iter().any(|line| line.contains("postinstall skipifsilent") && line.contains(r"{app}\{#AppExeName}")));
}

#[test]
fn nothing_of_the_python_runtime_is_installed_and_the_old_one_is_removed() {
    let script = script();
    let files = section(&script, "Files");
    assert!(files.iter().all(|line| !line.contains("_internal")));
    let wildcard = files.iter().find(|line| line.starts_with(r#"Source: "{#SourceDir}\*""#)).expect("a pasta inteira");
    for leftover in [r"\data\*", r"\portable.ini", r"\KeyTuneUpdater.exe"] {
        assert!(wildcard.contains(leftover), "{leftover} não pode ir para a instalação");
    }
    // O programa que desenha as telas dos plugins portáteis vai por entradas nomeadas, uma a uma:
    // a pasta `portable_plugins` do Python (com o Python dentro) não entra pelo curinga.
    assert!(wildcard.contains(r"\portable_plugins\*"), "a pasta dos plugins portáteis só entra por nome");
    for named in ["keytune-portable-view-launcher.exe", "keytune-portable-view-worker.exe", "runtime-sha256.json"] {
        assert!(files.iter().any(|line| line.contains(named)), "{named}");
    }
    for needed in ["KeyTune.exe", "yt-dlp.exe", "node.exe", r"youtubejs\resolve.mjs"] {
        assert!(
            files.iter().any(|line| line.starts_with(&format!(r#"Source: "{{#SourceDir}}\{needed}""#))),
            "{needed}"
        );
    }
    let delete = section(&script, "InstallDelete");
    for old in [r"{app}\_internal", r"{app}\portable_plugins"] {
        assert!(
            delete.iter().any(|line| line.contains(&format!("Name: \"{old}\"")) && line.contains("filesandordirs")),
            "{old}"
        );
    }
    // Nada é apagado fora da pasta da instalação.
    assert!(delete.iter().all(|line| line.contains("Name: \"{app}\\")));
}

#[test]
fn the_old_documents_and_catalogs_of_the_python_release_are_removed_on_install() {
    let script = script();
    let delete = section(&script, "InstallDelete");
    // O Python entrega o manual e os créditos em HTML; o `manual.html` velho passaria à frente do `manual.md` novo.
    for folder in [r"{app}\docs", r"{app}\locale"] {
        assert!(
            delete.iter().any(|line| line.contains(&format!("Name: \"{folder}\"")) && line.contains("filesandordirs")),
            "{folder}"
        );
    }
    // E tudo o que essas pastas levam é instalado de novo pelo curinga da pasta inteira.
    let wildcard = section(&script, "Files").into_iter().find(|line| line.starts_with(r#"Source: "{#SourceDir}\*""#));
    let wildcard = wildcard.expect("a pasta inteira");
    assert!(!wildcard.contains(r"\docs") && !wildcard.contains(r"\locale\*"));
}

#[test]
fn an_uninstall_removes_only_folders_the_installation_owns() {
    let script = script();
    let delete = section(&script, "UninstallDelete");
    assert!(!delete.is_empty());
    let owned = ["youtubejs", "mpv", "portable_plugins", "docs", "locale", "THIRD_PARTY_LICENSES"];
    for line in &delete {
        let name = line.split("Name: \"{app}\\").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or_default();
        assert!(owned.contains(&name), "{line}");
        assert!(line.starts_with("Type: filesandordirs;"), "{line}");
    }
    // Nunca a pasta de dados nem a pasta inteira da instalação.
    assert!(!delete.iter().any(|line| line.contains("data") || line.contains("Name: \"{app}\"")));
}

#[test]
fn every_custom_message_exists_in_the_three_languages() {
    let script = script();
    let languages = ["brazilianportuguese", "english", "spanish"];
    assert_eq!(section(&script, "Languages").len(), languages.len());
    let messages = section(&script, "CustomMessages");
    let names = |language: &str| -> BTreeSet<String> {
        messages
            .iter()
            .filter_map(|line| line.strip_prefix(&format!("{language}."))?.split('=').next().map(str::to_owned))
            .collect()
    };
    let portuguese = names("brazilianportuguese");
    assert!(portuguese.contains("EnqueueWithApp") && portuguese.contains("LinkHandler"));
    for language in &languages[1..] {
        assert_eq!(names(language), portuguese, "{language}");
    }
    // Todo `{cm:Nome}` usado no script existe.
    let code: String = script.lines().filter(|line| !line.trim_start().starts_with(';')).collect::<Vec<_>>().join("\n");
    for used in code.split("{cm:").skip(1).filter_map(|rest| rest.split('}').next()) {
        assert!(portuguese.contains(used), "{{cm:{used}}} sem texto");
    }
}

#[test]
fn the_installer_never_makes_the_installed_copy_portable() {
    let script = script();
    assert!(!section(&script, "Files").iter().any(|line| line.contains("portable.ini") && !line.contains("Excludes")));
}

/// Os arquivos que o atualizador baixa e confere, e a marca que faz o app em Rust enxergar a release.
const RELEASE_FILES: [&str; 5] =
    [SETUP_NAME, SETUP_CHECKSUM_NAME, PORTABLE_NAME, PORTABLE_CHECKSUM_NAME, RUST_MARKER_NAME];

#[test]
fn the_release_workflow_only_runs_on_request_and_never_publishes_by_itself() {
    let workflow = fs::read_to_string(WORKFLOW).expect("release-rust.yml");
    let trigger: Vec<&str> = workflow
        .lines()
        .skip_while(|line| *line != "on:")
        .skip(1)
        .take_while(|line| line.starts_with(' ') && !line.starts_with("    "))
        .collect();
    assert_eq!(trigger, ["  workflow_dispatch:"], "só pode rodar quando alguém pedir");
    assert!(!workflow.contains("push:") && !workflow.contains("schedule:") && !workflow.contains("pull_request:"));
    // A opção de publicar vem desmarcada e, marcada, só cria um rascunho.
    let publish: Vec<&str> = workflow.lines().skip_while(|line| line.trim() != "publish:").take(4).collect();
    assert!(publish.iter().any(|line| line.trim() == "default: false"), "{publish:?}");
    assert!(workflow.contains("if: ${{ inputs.publish == true }}"));
    assert!(workflow.contains("draft: true"));
    assert!(!workflow.contains("draft: false"));
    // Só o job que cria o rascunho grava no repositório.
    assert_eq!(workflow.matches("contents: write").count(), 1);
}

#[test]
fn the_release_workflow_and_the_build_script_make_every_file_the_updater_needs() {
    let workflow = fs::read_to_string(WORKFLOW).expect("release-rust.yml");
    let build = fs::read_to_string(BUILD_SCRIPT).expect("build_rust_release.ps1");
    for name in RELEASE_FILES {
        assert!(workflow.contains(&format!("dist/rust/{name}")), "{name} não é guardado pelo workflow");
        assert!(workflow.contains(&format!("artifacts/{name}")), "{name} não vai para o rascunho");
        assert!(build.contains(name), "{name} não é gerado pelo script");
    }
    assert!(workflow.contains("artifacts/release-notes.*.md"), "as notas por idioma vão junto");
    assert!(build.contains("installer\\keytune-rust.iss") && !build.contains("installer\\keytune.iss"));
    // O zip portátil leva o atualizador e o instalador não.
    assert!(build.contains("-ExtraFile $updater"));
    assert!(build.contains("KeyTuneUpdater.exe"));
}

#[test]
fn the_ci_workflow_checks_the_installer_on_every_push_and_publishes_nothing() {
    // O git do Windows pode entregar os arquivos com CRLF.
    let workflow = fs::read_to_string(CI_WORKFLOW).expect("rust.yml").replace("\r\n", "\n");
    // Continua rodando só na branch da migração, sem permissão de escrita e sem criar release.
    assert!(workflow.contains("branches:\n      - ft/migrarust"));
    assert!(workflow.contains("permissions:\n  contents: read"));
    for forbidden in
        ["contents: write", "action-gh-release", "gh release", "workflow_dispatch", "schedule:", "pull_request:"]
    {
        assert!(!workflow.contains(forbidden), "{forbidden}");
    }
    // Os passos do instalador e do zip portátil, todos no pwsh, na ordem em que dependem um do outro.
    let order = [
        "choco install innosetup",
        "-Action Compile",
        "KeyTune-Rust-instalador-teste",
        "-Action Install",
        "-Action Update",
        "-Action Uninstall",
        "-Action Portable",
        "--test packaged_zip -- --ignored",
    ];
    let mut at = 0;
    for part in order {
        let found = workflow[at..].find(part).unwrap_or_else(|| panic!("falta (ou fora de ordem) no rust.yml: {part}"));
        at += found + part.len();
    }
    // O atualizador entra no build de uso, senão o zip portátil sairia sem ele.
    assert!(workflow.contains("cargo build --release -p keytune -p keytune-updater --locked"));
    assert!(workflow.contains("stage_rust_docs.ps1"));
    // Cada passo do instalador roda com o `pwsh` e nenhum mexe no repositório.
    let installer_steps = workflow.matches("& scripts\\check_rust_installer.ps1 -Action").count();
    assert_eq!(installer_steps, 5);
    assert!(workflow.matches("shell: pwsh").count() >= 6);
}

#[test]
fn the_ci_check_installs_with_the_options_of_the_app_and_never_outside_github() {
    let script = fs::read_to_string(CHECK_SCRIPT).expect("check_rust_installer.ps1").replace("\r\n", "\n");
    // A atualização por cima usa exatamente as opções que o KeyTune passa ao instalador.
    let quoted: Vec<String> = crate::install::SILENT_FLAGS.iter().map(|flag| format!("\"{flag}\"")).collect();
    assert!(script.contains(&format!("@({}, ", quoted.join(", "))), "as opções do Update não são as de SILENT_FLAGS");
    // A instalação e a desinstalação silenciosas do passo de teste.
    for option in [
        "/VERYSILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/SP-",
        "/CURRENTUSER",
        "/KEYTUNE_NOLAUNCH",
        "/DIR=",
        "/LOG=",
        "/TASKS=",
    ] {
        assert!(script.contains(option), "{option}");
    }
    // Só roda numa máquina descartável do GitHub.
    assert!(script.contains("GITHUB_ACTIONS") && script.contains("function Assert-DisposableMachine"));
    for action in ["Install", "Update", "Uninstall"] {
        let body =
            script.split(&format!("function Invoke-{action} ")).nth(1).unwrap_or_else(|| panic!("Invoke-{action}"));
        let body = body.split("\nfunction ").next().unwrap();
        assert!(body.contains("Assert-DisposableMachine"), "Invoke-{action} precisa recusar rodar fora do GitHub");
    }
    // O mesmo AppId do instalador, a mesma chave do desinstalador e os mesmos ProgIds.
    assert!(script.contains("{A7F3C2E1-9B4D-4E6A-8C1F-2D5E7A9B3C4D}_is1"));
    for name in ["KeyTune.MediaFile", "KeyTuneURL", "KeyTune.enqueue"] {
        assert!(script.contains(name), "{name}");
    }
}
