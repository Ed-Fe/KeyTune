//! O ciclo de vida dos plugins em processo separado: iniciar, conversar, parar
//! e isolar as falhas. Uma falha de plugin nunca derruba o programa: ela vai para
//! o registro do plugin, que fica desativado.

use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Map, Value, json};

use crate::contract::{API_VERSION, HostError, authorize, windows_host};
use crate::manifest::{PluginManifest, permission_names};
use crate::registry::{InstalledPlugin, PluginRegistry};
use crate::util::py_str;

/// O tamanho máximo de uma linha do protocolo.
pub const MAX_RPC_LINE: usize = 4 * 1024 * 1024;
pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_GRACE: Duration = Duration::from_secs(2);
const EVENT_QUEUE: usize = 256;

/// Uma ação que o plugin registrou no menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contribution {
    pub kind: String,
    pub id: String,
    pub label: String,
    pub submenu: String,
}

/// Quem atende às chamadas dos plugins. A janela do programa implementa isto.
pub trait Host: Send + Sync + 'static {
    /// Executa uma chamada já autorizada. Roda na linha de leitura do plugin, nunca na da janela.
    fn dispatch(&self, method: &str, arguments: &Value, manifest: &PluginManifest) -> Result<Value, HostError>;
    fn contribution_added(&self, _manifest: &PluginManifest, _contribution: &Contribution) {}
    fn contributions_removed(&self, _manifest: &PluginManifest, _contributions: &[Contribution]) {}
    /// O plugin falhou depois de iniciar e foi desativado.
    fn plugin_failed(&self, _manifest: &PluginManifest, _error: &str) {}
}

/// Como o processo de um plugin é montado. O programa usa o Python; os testes, um falso.
pub trait Launcher: Send + Sync + 'static {
    /// O comando pronto (programa, argumentos e ambiente). Os pipes são do serviço.
    fn command(&self, installed: &InstalledPlugin) -> Result<Command, String>;
}

/// O que se sabe de um plugin em execução.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeStatus {
    pub error: String,
    pub ready: bool,
    pub has_process: bool,
    /// Não rodou por causa desta máquina ou desta versão (sem Python, plugin que só roda na
    /// versão em Python): o plugin não está quebrado e continua ativado no registro.
    pub unavailable: bool,
}

impl RuntimeStatus {
    /// O plugin não pôde rodar aqui, mas nada foi desativado.
    pub fn unsupported(&self) -> bool {
        self.unavailable
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Startup {
    Pending,
    Ready,
    Failed,
}

#[derive(Default)]
struct Contributions {
    list: Vec<Contribution>,
    ids: HashSet<(String, String)>,
}

struct Runtime {
    installed: InstalledPlugin,
    child: Mutex<Option<Child>>,
    outbox: Mutex<Option<SyncSender<String>>>,
    startup: Mutex<Startup>,
    startup_changed: Condvar,
    stopping: AtomicBool,
    error: Mutex<String>,
    unavailable: AtomicBool,
    contributions: Mutex<Contributions>,
}

impl Runtime {
    fn new(installed: InstalledPlugin) -> Arc<Self> {
        Arc::new(Self {
            installed,
            child: Mutex::new(None),
            outbox: Mutex::new(None),
            startup: Mutex::new(Startup::Pending),
            startup_changed: Condvar::new(),
            stopping: AtomicBool::new(false),
            error: Mutex::new(String::new()),
            unavailable: AtomicBool::new(false),
            contributions: Mutex::new(Contributions::default()),
        })
    }

    fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    fn error(&self) -> String {
        lock(&self.error).clone()
    }

    fn set_startup(&self, state: Startup) {
        *lock(&self.startup) = state;
        self.startup_changed.notify_all();
    }

    fn has_exited(&self) -> bool {
        match lock(&self.child).as_mut() {
            Some(child) => !matches!(child.try_wait(), Ok(None)),
            None => true,
        }
    }

    fn exit_code(&self) -> Option<i32> {
        lock(&self.child).as_mut().and_then(|child| child.try_wait().ok().flatten()).and_then(|status| status.code())
    }

    fn kill(&self) {
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn status(&self) -> RuntimeStatus {
        RuntimeStatus {
            error: self.error(),
            ready: *lock(&self.startup) == Startup::Ready,
            has_process: lock(&self.child).is_some(),
            unavailable: self.unavailable.load(Ordering::SeqCst),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Uma linha lida do plugin.
enum Line {
    Eof,
    Text(Vec<u8>),
    TooLong,
}

fn read_line(reader: &mut impl BufRead, maximum: usize) -> std::io::Result<Line> {
    let mut line = Vec::new();
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(if line.is_empty() { Line::Eof } else { Line::Text(line) });
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let take = end.unwrap_or(buffer.len());
        line.extend_from_slice(&buffer[..take]);
        reader.consume(take + usize::from(end.is_some()));
        if line.len() > maximum {
            return Ok(Line::TooLong);
        }
        if end.is_some() {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(Line::Text(line));
        }
    }
}

struct Inner {
    plugins_dir: PathBuf,
    data_dir: PathBuf,
    logs_dir: PathBuf,
    registry: PluginRegistry,
    host: Arc<dyn Host>,
    launcher: Arc<dyn Launcher>,
    startup_timeout: Mutex<Duration>,
    runtimes: Mutex<Vec<(String, Arc<Runtime>)>>,
}

/// Carrega só os plugins ativados; os desativados e os quebrados nunca travam a abertura.
#[derive(Clone)]
pub struct PluginService {
    inner: Arc<Inner>,
}

impl PluginService {
    /// `storage` é a pasta de dados do programa: `plugins/`, `plugin-data/` e `plugin-logs/` ficam nela.
    pub fn new(storage: &Path, host: Arc<dyn Host>, launcher: Arc<dyn Launcher>) -> Self {
        let plugins_dir = storage.join("plugins");
        Self {
            inner: Arc::new(Inner {
                registry: PluginRegistry::new(&plugins_dir),
                data_dir: storage.join("plugin-data"),
                logs_dir: storage.join("plugin-logs"),
                plugins_dir,
                host,
                launcher,
                startup_timeout: Mutex::new(STARTUP_TIMEOUT),
                runtimes: Mutex::new(Vec::new()),
            }),
        }
    }

    pub fn set_startup_timeout(&self, timeout: Duration) {
        *lock(&self.inner.startup_timeout) = timeout;
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.inner.plugins_dir
    }

    pub fn data_dir(&self) -> &Path {
        &self.inner.data_dir
    }

    pub fn logs_dir(&self) -> &Path {
        &self.inner.logs_dir
    }

    pub fn registry(&self) -> &PluginRegistry {
        &self.inner.registry
    }

    pub fn discover(&self) -> Vec<InstalledPlugin> {
        self.inner.registry.discover()
    }

    /// O que se sabe do plugin em execução, ou `None` se ele nunca foi iniciado.
    pub fn status(&self, plugin_id: &str) -> Option<RuntimeStatus> {
        self.inner.find(plugin_id).map(|runtime| runtime.status())
    }

    /// Se algum plugin está rodando: sem isso ninguém precisa receber eventos.
    pub fn has_running(&self) -> bool {
        lock(&self.inner.runtimes).iter().any(|(_, runtime)| runtime.status().ready)
    }

    /// Inicia todos os plugins ativados e devolve o estado de cada um.
    pub fn start_enabled(&self) -> Vec<(String, RuntimeStatus)> {
        let enabled: Vec<InstalledPlugin> = self.discover().into_iter().filter(|plugin| plugin.enabled).collect();
        enabled.iter().map(|plugin| (plugin.manifest.id.clone(), self.start(plugin))).collect()
    }

    /// Inicia (ou reinicia) um plugin. O erro de partida já volta no estado; o plugin
    /// com falha fica desativado.
    pub fn start(&self, installed: &InstalledPlugin) -> RuntimeStatus {
        self.stop(&installed.manifest.id);
        let runtime = Runtime::new(installed.clone());
        lock(&self.inner.runtimes).push((installed.manifest.id.clone(), runtime.clone()));
        if let Err(error) = self.inner.begin(&runtime) {
            let (message, destructive) = match error {
                StartError::Failed(message) => (message, true),
                // Um plugin que só roda na versão em Python não é defeituoso: continua ativado lá.
                StartError::Unsupported(message) => {
                    runtime.unavailable.store(true, Ordering::SeqCst);
                    (message, false)
                }
            };
            *lock(&runtime.error) = message.clone();
            runtime.set_startup(Startup::Failed);
            if destructive {
                self.inner.write_diagnostic(&runtime, "PluginError", &message);
                self.inner.remove_contributions(&runtime);
                self.inner.disable_failed(&runtime);
            }
        }
        runtime.status()
    }

    /// Manda um evento a um plugin só (por exemplo `ui.action`). `false` se não há processo vivo.
    pub fn send_event(&self, plugin_id: &str, event: &str, payload: Value) -> bool {
        match self.inner.find(plugin_id) {
            Some(runtime) => self.inner.send_event(&runtime, event, payload),
            None => false,
        }
    }

    /// Manda o evento a todos os plugins vivos, sem esperar por nenhum deles.
    pub fn emit(&self, event: &str, payload: Value) {
        let runtimes: Vec<Arc<Runtime>> =
            lock(&self.inner.runtimes).iter().map(|(_, runtime)| runtime.clone()).collect();
        for runtime in runtimes {
            self.inner.send_event(&runtime, event, payload.clone());
        }
    }

    pub fn stop(&self, plugin_id: &str) {
        let runtime = {
            let mut runtimes = lock(&self.inner.runtimes);
            runtimes.iter().position(|(id, _)| id == plugin_id).map(|index| runtimes.remove(index).1)
        };
        if let Some(runtime) = runtime {
            self.inner.stop_runtime(&runtime);
        }
    }

    pub fn stop_all(&self) {
        let runtimes: Vec<Arc<Runtime>> = lock(&self.inner.runtimes).drain(..).map(|(_, runtime)| runtime).collect();
        for runtime in runtimes {
            self.inner.stop_runtime(&runtime);
        }
    }
}

/// Por que um plugin não começou.
enum StartError {
    /// Quebrou: vai para o registro e o plugin é desativado.
    Failed(String),
    /// Só funciona na versão em Python: nada é gravado nem desativado.
    Unsupported(String),
}

/// A coluna "Estado" de um plugin que roda dentro do processo do player.
pub fn python_only_state() -> String {
    tr("Só na versão em Python")
}

/// O plugin abre as próprias janelas dentro do processo do player (isolamento `in_process`):
/// só a versão em Python do KeyTune consegue rodá-lo.
pub fn runs_only_in_python(manifest: &PluginManifest) -> bool {
    manifest.runtime == "python" && manifest.isolation != "process"
}

/// A frase para um plugin que roda dentro do processo do player. Leva o nome do plugin,
/// para quem ouve saber de qual se trata.
pub fn unsupported_isolation(name: &str) -> String {
    tr!("O plugin {name} roda dentro do processo do player e só funciona na versão em Python do KeyTune.", name = name)
}

/// O mesmo aviso para vários plugins de uma vez, na abertura do programa.
pub fn unsupported_isolation_many(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [name] => unsupported_isolation(name),
        _ => tr!(
            "Estes plugins rodam dentro do processo do player e só funcionam na versão em Python do KeyTune: {names}.",
            names = names.join(", ")
        ),
    }
}

/// `{id, label, submenu}` de um pedido `ui.register_menu`.
fn menu_contribution(arguments: &Value) -> Result<Contribution, HostError> {
    let missing = |key: &str| HostError::runtime(format!("'{key}'"));
    let text = |key: &str| arguments.get(key).map(|value| py_str(Some(value)));
    let id = text("id").ok_or_else(|| missing("id"))?;
    let label = text("label").ok_or_else(|| missing("label"))?;
    let submenu = text("submenu").unwrap_or_default();
    let (id, label, submenu) = (id.trim().to_owned(), label.trim().to_owned(), submenu.trim().to_owned());
    let valid_id = {
        let mut chars = id.chars();
        let first = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
        first && id.chars().count() <= 64 && chars.all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let valid = valid_id
        && !label.is_empty()
        && label.chars().count() <= 120
        && !label.contains('\n')
        && submenu.chars().count() <= 80
        && !submenu.contains('\n');
    if !valid {
        return Err(HostError::value(tr("A contribuição do plugin precisa de tipo, id e rótulo válidos.")));
    }
    Ok(Contribution { kind: "menu".to_owned(), id, label, submenu })
}

/// Variáveis de ambiente que um plugin recebe. As outras, com segredos, ficam de fora.
pub const ENVIRONMENT_ALLOWED: [&str; 27] = [
    "ALLUSERSPROFILE",
    "APPDATA",
    "COMMONPROGRAMFILES",
    "COMPUTERNAME",
    "COMSPEC",
    "HOMEDRIVE",
    "HOMEPATH",
    "LANG",
    "LC_ALL",
    "LOCALAPPDATA",
    "NUMBER_OF_PROCESSORS",
    "OS",
    "PATH",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PUBLIC",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "USERDOMAIN",
    "USERNAME",
    "USERPROFILE",
    "WINDIR",
];

/// O ambiente filtrado do plugin, mais o que o Python precisa para falar UTF-8.
pub fn plugin_environment() -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let mut environment: Vec<_> = std::env::vars_os()
        .filter(|(key, _)| ENVIRONMENT_ALLOWED.contains(&key.to_string_lossy().to_uppercase().as_str()))
        .collect();
    environment.extend([
        ("PYTHONIOENCODING".into(), "utf-8".into()),
        ("PYTHONPATH".into(), "".into()),
        ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
    ]);
    environment
}

impl Inner {
    fn find(&self, plugin_id: &str) -> Option<Arc<Runtime>> {
        lock(&self.runtimes).iter().find(|(id, _)| id == plugin_id).map(|(_, runtime)| runtime.clone())
    }

    /// Confere o plugin e abre o processo. O `Err` é a frase para a pessoa.
    fn begin(self: &Arc<Self>, runtime: &Arc<Runtime>) -> Result<(), StartError> {
        let installed = &runtime.installed;
        if let Some(error) = installed.manifest.compatibility_error(&windows_host()) {
            return Err(StartError::Failed(error));
        }
        if installed.granted_permissions != installed.manifest.permissions {
            return Err(StartError::Failed(tr("As permissões solicitadas ainda não foram integralmente aprovadas.")));
        }
        if installed.manifest.isolation != "process" {
            return Err(StartError::Unsupported(unsupported_isolation(&installed.manifest.name)));
        }
        self.start_process(runtime)
    }

    fn start_process(self: &Arc<Self>, runtime: &Arc<Runtime>) -> Result<(), StartError> {
        let installed = &runtime.installed;
        let data_directory = self.data_dir.join(&installed.manifest.id);
        fs::create_dir_all(&data_directory).map_err(|error| StartError::Failed(error.to_string()))?;
        let context = json!({
            "plugin_id": installed.manifest.id,
            "plugin_path": installed.path.to_string_lossy(),
            "data_directory": data_directory.to_string_lossy(),
            "entrypoint": installed.manifest.entrypoint,
            "api_version": API_VERSION,
            "permissions": permission_names(&installed.granted_permissions),
        });
        // Sem como abrir o processo (por exemplo, sem Python) o problema é desta máquina, não do plugin.
        let mut command = self.launcher.command(installed).map_err(StartError::Unsupported)?;
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::util::hide_window(&mut command);
        let mut child = command.spawn().map_err(|error| StartError::Unsupported(error.to_string()))?;
        let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            return Err(StartError::Failed(tr("O processo do plugin não está disponível.")));
        };
        *lock(&runtime.child) = Some(child);
        let (sender, receiver) = mpsc::sync_channel::<String>(EVENT_QUEUE);
        *lock(&runtime.outbox) = Some(sender);
        self.send_message(runtime, &json!({"type": "start", "context": context}))
            .map_err(|error| StartError::Failed(error.message))?;
        thread::spawn(move || {
            let mut stdin = stdin;
            for line in receiver {
                if stdin
                    .write_all(line.as_bytes())
                    .and_then(|()| stdin.write_all(b"\n"))
                    .and_then(|()| stdin.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        let (inner, shared) = (self.clone(), runtime.clone());
        thread::spawn(move || inner.serve(&shared, stdout));
        let (inner, shared) = (self.clone(), runtime.clone());
        thread::spawn(move || inner.drain_errors(&shared, stderr));
        let (inner, shared) = (self.clone(), runtime.clone());
        let timeout = *lock(&self.startup_timeout);
        thread::spawn(move || inner.watch_startup(&shared, timeout));
        Ok(())
    }

    /// Põe uma mensagem na fila de escrita. Bloqueia se a fila estiver cheia.
    fn send_message(&self, runtime: &Runtime, message: &Value) -> Result<(), HostError> {
        let encoded = message.to_string();
        if encoded.len() > MAX_RPC_LINE {
            return Err(HostError::value(tr("A mensagem para o plugin excede o limite de 4 MB.")));
        }
        let sender = lock(&runtime.outbox).clone();
        match sender {
            Some(sender) if !runtime.has_exited() && sender.send(encoded).is_ok() => Ok(()),
            _ => Err(HostError::runtime(tr("O processo do plugin não está disponível."))),
        }
    }

    fn send_event(&self, runtime: &Runtime, event: &str, payload: Value) -> bool {
        if runtime.is_stopping() || runtime.has_exited() {
            return false;
        }
        let message = json!({"type": "event", "event": event, "payload": payload}).to_string();
        let sender = lock(&runtime.outbox).clone();
        match sender {
            Some(sender) if message.len() <= MAX_RPC_LINE => match sender.try_send(message) {
                Ok(()) => true,
                Err(TrySendError::Full(_)) => {
                    self.write_message(runtime, "evento descartado: o plugin não está lendo as mensagens");
                    false
                }
                Err(TrySendError::Disconnected(_)) => false,
            },
            _ => false,
        }
    }

    /// Lê as mensagens do plugin até ele fechar a saída.
    fn serve(self: &Arc<Self>, runtime: &Arc<Runtime>, stdout: std::process::ChildStdout) {
        let mut reader = BufReader::with_capacity(64 * 1024, stdout);
        loop {
            match read_line(&mut reader, MAX_RPC_LINE) {
                Ok(Line::Text(line)) => self.handle_line(runtime, &line),
                Ok(Line::TooLong) => {
                    self.fail(runtime, "ValueError", tr("A mensagem do plugin excede o limite de 4 MB."));
                    return;
                }
                Ok(Line::Eof) | Err(_) => break,
            }
        }
        // O pipe fechou: dá um instante para o processo terminar e ler o código de saída.
        let deadline = Instant::now() + Duration::from_millis(500);
        while !runtime.has_exited() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if !runtime.is_stopping() && runtime.has_exited() && runtime.error().is_empty() {
            let code = runtime.exit_code().map_or_else(|| "?".to_owned(), |code| code.to_string());
            let message = tr!("O processo do plugin terminou com código {code}.", code = code);
            self.write_message(runtime, &message);
            self.fail_quiet(runtime, message);
        }
    }

    fn handle_line(self: &Arc<Self>, runtime: &Arc<Runtime>, line: &[u8]) {
        let text = String::from_utf8_lossy(line);
        let Ok(message) = serde_json::from_str::<Value>(&text) else {
            self.write_message(runtime, &format!("saída não protocolar ignorada: {}", text.trim_end()));
            return;
        };
        let Some(map) = message.as_object() else {
            self.write_message(runtime, "mensagem do plugin não é um objeto JSON");
            return;
        };
        match map.get("type").and_then(Value::as_str) {
            Some("ready") => runtime.set_startup(Startup::Ready),
            Some("request") => self.handle_request(runtime, map),
            _ => {}
        }
    }

    fn handle_request(self: &Arc<Self>, runtime: &Arc<Runtime>, request: &Map<String, Value>) {
        let method = py_str(request.get("method"));
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let arguments = request.get("arguments").cloned().unwrap_or_else(|| json!({}));
        let manifest = &runtime.installed.manifest;
        let outcome = authorize(&method, &arguments, &runtime.installed.granted_permissions).and_then(|()| {
            if method == "ui.register_menu" {
                return self.register_menu(runtime, &arguments);
            }
            let call = std::panic::AssertUnwindSafe(|| self.host.dispatch(&method, &arguments, manifest));
            std::panic::catch_unwind(call).unwrap_or_else(|_| Err(HostError::runtime("erro interno do host")))
        });
        let response = match outcome {
            Ok(result) => json!({"type": "response", "id": id, "result": result}),
            Err(error) => json!({
                "type": "response", "id": id, "error": error.message, "error_type": error.kind.python_name()
            }),
        };
        let _ = self.send_message(runtime, &response);
    }

    fn register_menu(&self, runtime: &Runtime, arguments: &Value) -> Result<Value, HostError> {
        let contribution = menu_contribution(arguments)?;
        {
            let mut contributions = lock(&runtime.contributions);
            let key = (contribution.kind.clone(), contribution.id.clone());
            if contributions.ids.contains(&key) {
                let message = tr!("Contribuição duplicada: {kind}:{identifier}", kind = key.0, identifier = key.1);
                return Err(HostError::value(message));
            }
            contributions.ids.insert(key);
            contributions.list.push(contribution.clone());
        }
        self.host.contribution_added(&runtime.installed.manifest, &contribution);
        Ok(json!({"id": contribution.id, "label": contribution.label, "submenu": contribution.submenu}))
    }

    fn drain_errors(&self, runtime: &Arc<Runtime>, stderr: std::process::ChildStderr) {
        let mut reader = BufReader::new(stderr);
        loop {
            match read_line(&mut reader, 64 * 1024) {
                Ok(Line::Text(line)) => {
                    let text = String::from_utf8_lossy(&line);
                    if !text.trim().is_empty() {
                        self.write_message(runtime, text.trim_end());
                    }
                }
                Ok(Line::TooLong) => self.write_message(runtime, "linha de erro longa demais descartada"),
                Ok(Line::Eof) | Err(_) => break,
            }
        }
    }

    /// Espera o `ready`; se o plugin não responder a tempo, ele é encerrado e desativado.
    fn watch_startup(self: &Arc<Self>, runtime: &Arc<Runtime>, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let mut state = lock(&runtime.startup);
        while *state == Startup::Pending {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else { break };
            state = runtime
                .startup_changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        let finished = *state != Startup::Pending;
        drop(state);
        if finished || runtime.is_stopping() {
            return;
        }
        if runtime.has_exited() {
            let message = tr("O processo do plugin terminou antes de concluir a inicialização.");
            self.fail_quiet(runtime, message);
        } else {
            let message =
                tr!("O plugin não concluiu a inicialização em {timeout} segundos.", timeout = timeout.as_secs());
            self.write_message(runtime, &message);
            self.fail_quiet(runtime, message);
        }
    }

    /// Falha com diagnóstico: grava o erro, encerra o processo e desativa o plugin.
    fn fail(self: &Arc<Self>, runtime: &Arc<Runtime>, kind: &str, error: String) {
        if runtime.is_stopping() || !runtime.error().is_empty() {
            return;
        }
        self.write_diagnostic(runtime, kind, &error);
        self.fail_quiet(runtime, error);
    }

    /// O mesmo, quando o diagnóstico já foi gravado.
    fn fail_quiet(self: &Arc<Self>, runtime: &Arc<Runtime>, error: String) {
        if runtime.is_stopping() {
            return;
        }
        {
            let mut current = lock(&runtime.error);
            if !current.is_empty() {
                return;
            }
            *current = error.clone();
        }
        runtime.set_startup(Startup::Failed);
        runtime.kill();
        self.remove_contributions(runtime);
        self.disable_failed(runtime);
        self.host.plugin_failed(&runtime.installed.manifest, &error);
    }

    fn stop_runtime(&self, runtime: &Arc<Runtime>) {
        if runtime.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        // Fechar a entrada avisa o plugin de que acabou: ele roda o `on_stop` e sai sozinho.
        lock(&runtime.outbox).take();
        let deadline = Instant::now() + STOP_GRACE;
        while !runtime.has_exited() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if !runtime.has_exited() {
            runtime.kill();
        }
        runtime.set_startup(Startup::Failed);
        self.remove_contributions(runtime);
    }

    fn remove_contributions(&self, runtime: &Runtime) {
        let removed = {
            let mut contributions = lock(&runtime.contributions);
            contributions.ids.clear();
            std::mem::take(&mut contributions.list)
        };
        if !removed.is_empty() {
            self.host.contributions_removed(&runtime.installed.manifest, &removed);
        }
    }

    fn disable_failed(&self, runtime: &Runtime) {
        if runtime.is_stopping() || runtime.error().is_empty() {
            return;
        }
        let installed = &runtime.installed;
        if let Err(error) = self.registry.update(&installed.manifest.id, false, &installed.granted_permissions) {
            self.write_message(runtime, &format!("não foi possível desativar o plugin: {error}"));
        }
    }

    fn append_log(&self, runtime: &Runtime, text: &str) {
        let _ = fs::create_dir_all(&self.logs_dir);
        let path = self.logs_dir.join(format!("{}.log", runtime.installed.manifest.id));
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{text}");
        }
    }

    fn write_diagnostic(&self, runtime: &Runtime, kind: &str, error: &str) {
        self.append_log(runtime, &format!("{kind}: {error}"));
    }

    fn write_message(&self, runtime: &Runtime, message: &str) {
        self.append_log(runtime, &format!("worker: {message}"));
    }
}
