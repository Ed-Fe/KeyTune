//! O protocolo com o processo do plugin, testado com um processo de mentira.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keytune_plugins::contract::HostError;
use keytune_plugins::manifest::PluginManifest;
use keytune_plugins::registry::{InstalledPlugin, MANIFEST_NAME};
use keytune_plugins::service::{Contribution, Host, Launcher, PluginService, RuntimeStatus};
use serde_json::{Value, json};

#[derive(Default)]
struct Recorder {
    calls: Mutex<Vec<(String, Value)>>,
    added: Mutex<Vec<Contribution>>,
    removed: Mutex<Vec<Contribution>>,
    failed: Mutex<Vec<String>>,
}

impl Host for Recorder {
    fn dispatch(&self, method: &str, arguments: &Value, _manifest: &PluginManifest) -> Result<Value, HostError> {
        self.calls.lock().unwrap().push((method.to_owned(), arguments.clone()));
        match method {
            "notifications.show" => Ok(Value::Null),
            "storage.get" => Ok(json!("valor")),
            _ => Err(HostError::runtime("não suportado no teste")),
        }
    }

    fn contribution_added(&self, _manifest: &PluginManifest, contribution: &Contribution) {
        self.added.lock().unwrap().push(contribution.clone());
    }

    fn contributions_removed(&self, _manifest: &PluginManifest, contributions: &[Contribution]) {
        self.removed.lock().unwrap().extend(contributions.iter().cloned());
    }

    fn plugin_failed(&self, _manifest: &PluginManifest, error: &str) {
        self.failed.lock().unwrap().push(error.to_owned());
    }
}

struct FakeLauncher(&'static str);

impl Launcher for FakeLauncher {
    fn command(&self, _installed: &InstalledPlugin) -> Result<Command, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_keytune-fake-plugin-worker"));
        command.arg(self.0);
        Ok(command)
    }
}

struct Fixture {
    folder: tempfile::TempDir,
    service: PluginService,
    host: Arc<Recorder>,
}

const ID: &str = "org.test.fake";

fn manifest(changes: Value) -> Value {
    let mut value = json!({
        "id": ID, "name": "Falso", "version": "1.0.0", "api_version": "3.0",
        "entrypoint": "plugin:Plugin", "author": "Testes",
        "permissions": ["notifications", "ui.menu", "settings"]
    });
    for (key, item) in changes.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn fixture(mode: &'static str, changes: Value) -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let plugin = folder.path().join("plugins").join(ID);
    fs::create_dir_all(&plugin).unwrap();
    fs::write(plugin.join(MANIFEST_NAME), manifest(changes).to_string()).unwrap();
    let host = Arc::new(Recorder::default());
    let service = PluginService::new(folder.path(), host.clone(), Arc::new(FakeLauncher(mode)));
    Fixture { folder, service, host }
}

impl Fixture {
    /// Ativa o plugin com todas as permissões e inicia.
    fn start(&self) -> RuntimeStatus {
        let plugin = self.service.discover().remove(0);
        self.service.registry().update(ID, true, &plugin.manifest.permissions).unwrap();
        let plugin = self.service.discover().remove(0);
        assert!(plugin.enabled);
        self.service.start(&plugin)
    }

    fn log(&self) -> String {
        fs::read_to_string(self.folder.path().join("plugin-logs").join(format!("{ID}.log"))).unwrap_or_default()
    }

    fn enabled(&self) -> bool {
        self.service.discover()[0].enabled
    }

    fn call(&self, method: &str, arguments: Value) {
        assert!(self.service.send_event(ID, "call", json!({"method": method, "arguments": arguments})));
    }
}

fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !condition() {
        assert!(Instant::now() < deadline, "tempo esgotado esperando: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_ready(fixture: &Fixture) {
    wait_for("o plugin ficar pronto", || fixture.service.status(ID).is_some_and(|status| status.ready));
}

/// A resposta que o plugin recebeu da chamada `method`, lida do registro.
fn result_of(fixture: &Fixture, method: &str) -> Value {
    wait_for("a resposta no registro", || fixture.log().contains(&format!("\"method\":\"{method}\"")));
    let log = fixture.log();
    let line = log.lines().find(|line| line.contains(&format!("\"method\":\"{method}\""))).unwrap();
    serde_json::from_str::<Value>(line.trim_start_matches("worker: RESULT ")).unwrap()["response"].clone()
}

#[test]
fn a_plugin_starts_and_its_calls_reach_the_host() {
    let fixture = fixture("echo", json!({}));
    let status = fixture.start();
    assert!(status.error.is_empty() && status.has_process);
    wait_ready(&fixture);
    fixture.call("notifications.show", json!({"message": "oi"}));
    let response = result_of(&fixture, "notifications.show");
    assert_eq!(response["type"], "response");
    assert_eq!(response["result"], Value::Null);
    assert!(response.get("error").is_none());
    assert_eq!(fixture.host.calls.lock().unwrap()[0], ("notifications.show".to_owned(), json!({"message": "oi"})));
    fixture.call("storage.get", json!({"key": "a"}));
    assert_eq!(result_of(&fixture, "storage.get")["result"], "valor");
    fixture.service.stop_all();
}

#[test]
fn calls_without_permission_never_reach_the_host() {
    let fixture = fixture("echo", json!({}));
    fixture.start();
    wait_ready(&fixture);
    fixture.call("http.request", json!({"url": "https://example.invalid"}));
    let response = result_of(&fixture, "http.request");
    assert_eq!(response["error_type"], "PermissionDeniedError");
    assert_eq!(response["error"], "O plugin não recebeu: network.");
    fixture.call("unknown.method", json!({}));
    assert_eq!(result_of(&fixture, "unknown.method")["error_type"], "NotImplementedError");
    fixture.call("storage.get", json!([]));
    assert_eq!(result_of(&fixture, "storage.get")["error_type"], "ValueError");
    assert!(fixture.host.calls.lock().unwrap().is_empty());
    assert!(fixture.enabled(), "uma chamada negada não desativa o plugin");
    fixture.service.stop_all();
}

#[test]
fn host_errors_come_back_with_their_type() {
    let fixture = fixture("echo", json!({"permissions": ["clipboard"]}));
    fixture.start();
    wait_ready(&fixture);
    fixture.call("clipboard.read_text", json!({}));
    let response = result_of(&fixture, "clipboard.read_text");
    assert_eq!(response["error"], "não suportado no teste");
    assert_eq!(response["error_type"], "RuntimeError");
    fixture.service.stop_all();
}

#[test]
fn menu_contributions_are_validated_and_removed_on_stop() {
    let fixture = fixture("echo", json!({}));
    fixture.start();
    wait_ready(&fixture);
    fixture.call("ui.register_menu", json!({"id": "acao", "label": "  Minha ação ", "submenu": "Grupo"}));
    let response = result_of(&fixture, "ui.register_menu");
    assert_eq!(response["result"], json!({"id": "acao", "label": "Minha ação", "submenu": "Grupo"}));
    assert_eq!(fixture.host.added.lock().unwrap().len(), 1);
    assert_eq!(fixture.host.added.lock().unwrap()[0].submenu, "Grupo");
    fixture.service.stop("org.test.fake");
    assert_eq!(fixture.host.removed.lock().unwrap().len(), 1);
    assert_eq!(fixture.host.removed.lock().unwrap()[0].id, "acao");
    assert!(fixture.enabled(), "parar um plugin não o desativa");
}

#[test]
fn invalid_and_duplicate_contributions_are_refused() {
    let fixture = fixture("echo", json!({}));
    fixture.start();
    wait_ready(&fixture);
    let bad = [
        json!({"id": "-x", "label": "A"}),
        json!({"id": "ok", "label": ""}),
        json!({"id": "ok", "label": "a\nb"}),
        json!({"id": "ok", "label": "A", "submenu": "x".repeat(81)}),
        json!({"id": "x".repeat(65), "label": "A"}),
    ];
    for arguments in bad {
        fixture.call("ui.register_menu", arguments);
    }
    fixture.call("ui.register_menu", json!({"label": "Sem id"}));
    wait_for("seis respostas", || fixture.log().matches("RESULT").count() == 6);
    assert_eq!(fixture.log().matches("A contribuição do plugin precisa de tipo, id e rótulo válidos.").count(), 5);
    assert!(fixture.log().contains("\"error\":\"'id'\""));
    assert!(fixture.host.added.lock().unwrap().is_empty());
    fixture.call("ui.register_menu", json!({"id": "unico", "label": "Única"}));
    wait_for("a sétima resposta", || fixture.log().matches("RESULT").count() == 7);
    fixture.call("ui.register_menu", json!({"id": "unico", "label": "Outra"}));
    wait_for("a oitava resposta", || fixture.log().matches("RESULT").count() == 8);
    assert!(fixture.log().contains("Contribuição duplicada: menu:unico"));
    fixture.service.stop_all();
}

#[test]
fn a_plugin_that_dies_before_it_is_ready_is_disabled() {
    let fixture = fixture("crash", json!({}));
    fixture.start();
    wait_for("o erro", || !fixture.service.status(ID).unwrap().error.is_empty());
    let error = fixture.service.status(ID).unwrap().error;
    assert!(error.contains("terminou") && error.contains("3") || error.contains("antes de concluir"), "{error}");
    wait_for("o plugin desativado", || !fixture.enabled());
    assert!(fixture.log().contains(&error), "o erro vai para o registro do plugin: {}", fixture.log());
    wait_for("o aviso ao programa", || !fixture.host.failed.lock().unwrap().is_empty());
}

#[test]
fn a_plugin_that_never_answers_is_stopped_by_the_watchdog() {
    let fixture = fixture("silent", json!({}));
    fixture.service.set_startup_timeout(Duration::from_secs(1));
    fixture.start();
    assert!(!fixture.service.status(ID).unwrap().ready);
    wait_for("o erro do tempo", || !fixture.service.status(ID).unwrap().error.is_empty());
    assert_eq!(fixture.service.status(ID).unwrap().error, "O plugin não concluiu a inicialização em 1 segundos.");
    wait_for("o plugin desativado", || !fixture.enabled());
}

#[test]
fn a_plugin_that_exits_after_ready_is_disabled_with_its_exit_code() {
    let fixture = fixture("crash_after_ready", json!({}));
    fixture.start();
    wait_for("o erro", || !fixture.service.status(ID).unwrap().error.is_empty());
    assert_eq!(fixture.service.status(ID).unwrap().error, "O processo do plugin terminou com código 5.");
    wait_for("o plugin desativado", || !fixture.enabled());
}

#[test]
fn text_that_is_not_protocol_is_logged_and_ignored() {
    let fixture = fixture("garbage", json!({}));
    fixture.start();
    wait_ready(&fixture);
    wait_for("o registro da saída solta", || fixture.log().contains("mensagem do plugin não é um objeto JSON"));
    assert!(fixture.log().contains("saída não protocolar ignorada: isto não é JSON"));
    assert!(fixture.enabled());
    fixture.service.stop_all();
}

#[test]
fn a_message_over_four_megabytes_stops_the_plugin() {
    let fixture = fixture("huge", json!({}));
    fixture.start();
    wait_for("o erro", || !fixture.service.status(ID).unwrap().error.is_empty());
    assert_eq!(fixture.service.status(ID).unwrap().error, "A mensagem do plugin excede o limite de 4 MB.");
    wait_for("o plugin desativado", || !fixture.enabled());
}

#[test]
fn stopping_lets_the_plugin_finish_by_closing_its_input() {
    let fixture = fixture("echo", json!({}));
    fixture.start();
    wait_ready(&fixture);
    fixture.service.stop_all();
    wait_for("o plugin avisar que parou", || fixture.log().contains("STOPPED"));
    assert!(fixture.service.status(ID).is_none());
    assert!(!fixture.service.send_event(ID, "x", json!({})));
}

#[test]
fn events_reach_only_running_plugins() {
    let fixture = fixture("echo", json!({}));
    fixture.start();
    wait_ready(&fixture);
    fixture.service.emit("playback.media_changed", json!({"title": "Faixa"}));
    wait_for("o evento", || fixture.log().contains("EVENT playback.media_changed"));
    assert!(fixture.log().contains("Faixa"));
    fixture.service.stop_all();
    fixture.service.emit("tab.changed", json!({"index": 1}));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!fixture.log().contains("EVENT tab.changed"));
}

#[test]
fn plugins_that_cannot_start_say_why_and_become_disabled() {
    let cases: [(Value, &str); 2] = [
        (json!({"api_version": "9.0"}), "Plugin requer API 9.0"),
        (json!({"minimum_keytune_version": "99.0.0"}), "Plugin requer KeyTune 99.0.0"),
    ];
    for (changes, expected) in cases {
        let fixture = fixture("echo", changes);
        let status = fixture.start();
        assert!(status.error.contains(expected), "{}", status.error);
        assert!(!status.has_process);
        assert!(!fixture.enabled());
        assert!(fixture.log().contains(expected));
    }
}

#[test]
fn a_plugin_that_only_runs_in_the_python_version_is_left_enabled() {
    let fixture = fixture("echo", json!({"isolation": "in_process"}));
    let status = fixture.start();
    assert!(status.error.contains("só funciona na versão em Python"), "{}", status.error);
    assert!(status.error.contains("Falso"), "o aviso diz de qual plugin se trata: {}", status.error);
    assert!(!status.has_process);
    assert!(fixture.enabled(), "o registro é compartilhado com a versão em Python");
    assert!(fixture.log().is_empty());
    assert!(fixture.host.failed.lock().unwrap().is_empty());
    assert!(status.unsupported());
}

/// Sem programa para abrir o processo (por exemplo, sem Python) o plugin não está quebrado.
struct NoProgram;

impl Launcher for NoProgram {
    fn command(&self, _installed: &InstalledPlugin) -> Result<Command, String> {
        Err("sem Python nesta máquina".to_owned())
    }
}

#[test]
fn a_machine_without_the_program_to_run_a_plugin_does_not_disable_it() {
    let fixture = fixture("echo", json!({}));
    let service = PluginService::new(fixture.folder.path(), fixture.host.clone(), Arc::new(NoProgram));
    let plugin = service.discover().remove(0);
    service.registry().update(ID, true, &plugin.manifest.permissions).unwrap();
    let status = service.start(&service.discover().remove(0));
    assert_eq!(status.error, "sem Python nesta máquina");
    assert!(status.unsupported() && !status.has_process);
    assert!(fixture.enabled(), "o registro é compartilhado com a versão em Python");
    assert!(fixture.host.failed.lock().unwrap().is_empty());
}

#[test]
fn unapproved_permissions_never_start_a_plugin() {
    let fixture = fixture("echo", json!({}));
    let plugin = fixture.service.discover().remove(0);
    let status = fixture.service.start(&plugin);
    assert_eq!(status.error, "As permissões solicitadas ainda não foram integralmente aprovadas.");
    assert!(status.error.len() > 10);
    assert!(Path::new(&fixture.folder.path().join("plugin-logs")).exists());
}

#[test]
fn start_enabled_only_starts_enabled_plugins() {
    let fixture = fixture("echo", json!({}));
    assert!(fixture.service.start_enabled().is_empty());
    let plugin = fixture.service.discover().remove(0);
    fixture.service.registry().update(ID, true, &plugin.manifest.permissions).unwrap();
    let started = fixture.service.start_enabled();
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].0, ID);
    wait_ready(&fixture);
    fixture.service.stop_all();
}
