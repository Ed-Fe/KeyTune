//! A API em C do MPV, carregada em tempo de execução.
//!
//! O KeyTune abre mesmo sem o MPV: só a reprodução fica indisponível, com a
//! explicação do que falta.

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use libloading::Library;

const LIBRARY_NAMES: &[&str] =
    if cfg!(windows) { &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"] } else { &["libmpv.so.2", "libmpv.so.1"] };

const FORMAT_STRING: c_int = 1;
pub const END_FILE_ERROR: c_int = 4;

#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct RawLog {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
    log_level: c_int,
}

#[repr(C)]
struct RawStartFile {
    entry_id: i64,
}

#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
    entry_id: i64,
}

/// Um evento já copiado para fora da memória do MPV.
#[derive(Debug)]
pub enum MpvEvent {
    None,
    Shutdown,
    Log(String),
    StartFile(i64),
    EndFile { reason: c_int, error: String, entry_id: i64 },
    FileLoaded,
    PlaybackRestart,
    Seek,
    Property(String, Option<String>),
    Other,
}

macro_rules! api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Api {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            // Por último: as funções acima apontam para dentro dela.
            _library: Library,
        }

        impl Api {
            fn load(library: Library) -> Result<Self, libloading::Error> {
                // SAFETY: as assinaturas são as de `mpv/client.h`, estáveis desde a API 1.x,
                // e a biblioteca fica viva junto com os ponteiros.
                unsafe { Ok(Self { $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)* _library: library }) }
            }
        }
    };
}

api! {
    mpv_create: fn() -> *mut c_void;
    mpv_initialize: fn(*mut c_void) -> c_int;
    mpv_terminate_destroy: fn(*mut c_void);
    mpv_set_option_string: fn(*mut c_void, *const c_char, *const c_char) -> c_int;
    mpv_command: fn(*mut c_void, *const *const c_char) -> c_int;
    mpv_set_property_string: fn(*mut c_void, *const c_char, *const c_char) -> c_int;
    mpv_get_property_string: fn(*mut c_void, *const c_char) -> *mut c_char;
    mpv_observe_property: fn(*mut c_void, u64, *const c_char, c_int) -> c_int;
    mpv_request_log_messages: fn(*mut c_void, *const c_char) -> c_int;
    mpv_wait_event: fn(*mut c_void, c_double) -> *const RawEvent;
    mpv_wakeup: fn(*mut c_void);
    mpv_free: fn(*mut c_void);
    mpv_error_string: fn(c_int) -> *const c_char;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// Nenhuma pasta conhecida tem a biblioteca do MPV.
    NotFound,
    /// A biblioteca existe, mas o sistema não conseguiu abrir.
    Unusable(String),
    /// O MPV abriu e não quis começar.
    Start(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("MPV não encontrado"),
            Self::Unusable(detail) | Self::Start(detail) => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for LoadError {}

/// Onde a biblioteca do MPV pode estar: as pastas indicadas por `KEYTUNE_MPV_DIR`, `MPV_HOME`
/// e `MPV_DLL_DIR`, a pasta `mpv` ao lado do programa e a pasta do programa.
pub fn search_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> =
        ["KEYTUNE_MPV_DIR", "MPV_HOME", "MPV_DLL_DIR"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    if let Some(folder) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        folders.push(folder.join("mpv"));
        folders.push(folder.to_owned());
    }
    folders
}

/// O primeiro arquivo do MPV entre as pastas dadas.
pub fn find_library(folders: &[PathBuf]) -> Option<PathBuf> {
    folders
        .iter()
        .flat_map(|folder| LIBRARY_NAMES.iter().map(move |name| folder.join(name)))
        .find(|path| path.is_file())
}

/// A biblioteca do MPV aberta. Copiar é barato: todos usam a mesma.
#[derive(Clone)]
pub struct Mpv(Arc<Api>);

impl Mpv {
    /// Abre o arquivo dado; sem ele, o MPV instalado no sistema.
    pub fn open(path: Option<&Path>) -> Result<Self, LoadError> {
        let library = match path {
            Some(path) => open_file(path).map_err(|error| LoadError::Unusable(error.to_string()))?,
            None => LIBRARY_NAMES
                .iter()
                // SAFETY: a inicialização do MPV não tem exigências sobre a thread ou o estado do processo.
                .find_map(|name| unsafe { Library::new(name) }.ok())
                .ok_or(LoadError::NotFound)?,
        };
        Api::load(library).map(|api| Self(Arc::new(api))).map_err(|error| LoadError::Unusable(error.to_string()))
    }

    fn error(&self, code: c_int) -> String {
        // SAFETY: devolve sempre um texto estático, mesmo para códigos desconhecidos.
        unsafe { copy_text((self.0.mpv_error_string)(code)) }.unwrap_or_default()
    }

    pub fn create(&self, options: &[(&str, &str)]) -> Result<Handle, LoadError> {
        numeric_locale_c();
        // SAFETY: sem parâmetros; nulo é a falha, tratada logo abaixo.
        let raw = unsafe { (self.0.mpv_create)() };
        if raw.is_null() {
            return Err(LoadError::Start("mpv_create".into()));
        }
        let handle = Handle { mpv: self.clone(), raw };
        for (name, value) in options {
            let (name, value) = (text(name), text(value));
            // SAFETY: `raw` é válido e os textos vivem durante a chamada. Uma opção
            // que este MPV não conhece devolve erro e é ignorada.
            unsafe { (self.0.mpv_set_option_string)(raw, name.as_ptr(), value.as_ptr()) };
        }
        // SAFETY: `raw` acabou de ser criado e só é iniciado uma vez.
        let code = unsafe { (self.0.mpv_initialize)(raw) };
        if code < 0 {
            return Err(LoadError::Start(self.error(code)));
        }
        let level = text("warn");
        // SAFETY: `raw` é válido e o texto vive durante a chamada.
        unsafe { (self.0.mpv_request_log_messages)(raw, level.as_ptr()) };
        Ok(handle)
    }
}

#[cfg(windows)]
fn open_file(path: &Path) -> Result<Library, libloading::Error> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, Library as Dll};
    // As dependências do MPV ficam na pasta dele. A pasta atual não entra na busca.
    let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
    // SAFETY: a inicialização do MPV não tem exigências sobre a thread ou o estado do processo.
    unsafe { Dll::load_with_flags(path, flags) }.map(Library::from)
}

#[cfg(not(windows))]
fn open_file(path: &Path) -> Result<Library, libloading::Error> {
    // SAFETY: a inicialização do MPV não tem exigências sobre a thread ou o estado do processo.
    unsafe { Library::new(path) }
}

/// O MPV se recusa a começar se os números do processo usarem vírgula.
fn numeric_locale_c() {
    unsafe extern "C" {
        fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
    }
    const LC_NUMERIC: c_int = if cfg!(windows) || cfg!(target_os = "macos") { 4 } else { 1 };
    // SAFETY: função da biblioteca C, com um texto estático terminado em zero.
    unsafe { setlocale(LC_NUMERIC, c"C".as_ptr()) };
}

/// Texto em C; um zero no meio encerra o texto ali.
fn text(value: &str) -> CString {
    CString::new(value.split('\0').next().unwrap_or_default()).unwrap_or_default()
}

/// # Safety
/// `pointer` é nulo ou aponta para um texto terminado em zero.
unsafe fn copy_text(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: garantido por quem chama.
    Some(unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned())
}

/// Uma instância do MPV. É da thread que a criou, menos o [`Waker`].
pub struct Handle {
    mpv: Mpv,
    raw: *mut c_void,
}

impl Handle {
    pub fn command(&self, arguments: &[&str]) -> Result<(), String> {
        let arguments: Vec<CString> = arguments.iter().map(|argument| text(argument)).collect();
        let mut pointers: Vec<*const c_char> = arguments.iter().map(|argument| argument.as_ptr()).collect();
        pointers.push(std::ptr::null());
        // SAFETY: lista terminada em nulo; os textos vivem até o fim da chamada.
        self.check(unsafe { (self.mpv.0.mpv_command)(self.raw, pointers.as_ptr()) })
    }

    pub fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let (name, value) = (text(name), text(value));
        // SAFETY: os textos vivem durante a chamada.
        self.check(unsafe { (self.mpv.0.mpv_set_property_string)(self.raw, name.as_ptr(), value.as_ptr()) })
    }

    pub fn get(&self, name: &str) -> Option<String> {
        let name = text(name);
        // SAFETY: o texto devolvido é copiado e liberado com `mpv_free`, como a API pede.
        unsafe {
            let value = (self.mpv.0.mpv_get_property_string)(self.raw, name.as_ptr());
            let copy = copy_text(value);
            if !value.is_null() {
                (self.mpv.0.mpv_free)(value.cast());
            }
            copy
        }
    }

    pub fn observe(&self, name: &str) {
        let name = text(name);
        // SAFETY: o MPV copia o nome.
        unsafe { (self.mpv.0.mpv_observe_property)(self.raw, 0, name.as_ptr(), FORMAT_STRING) };
    }

    fn check(&self, code: c_int) -> Result<(), String> {
        if code < 0 { Err(self.mpv.error(code)) } else { Ok(()) }
    }

    /// Espera o próximo evento. Um [`Waker`] encerra a espera antes.
    pub fn wait(&self, seconds: f64) -> MpvEvent {
        // SAFETY: o evento vale até a próxima chamada, que só esta thread faz;
        // tudo é copiado antes de sair. O tipo de `data` segue o número do evento.
        unsafe {
            let event = &*(self.mpv.0.mpv_wait_event)(self.raw, seconds);
            if event.data.is_null() && matches!(event.id, 2 | 6 | 7 | 22) {
                return MpvEvent::Other;
            }
            match event.id {
                0 => MpvEvent::None,
                1 => MpvEvent::Shutdown,
                2 => {
                    let log = &*event.data.cast::<RawLog>();
                    let part = |pointer| copy_text(pointer).unwrap_or_default();
                    MpvEvent::Log(format!("[{}] {}", part(log.prefix), part(log.text).trim_end()))
                }
                6 => MpvEvent::StartFile((*event.data.cast::<RawStartFile>()).entry_id),
                7 => {
                    let end = &*event.data.cast::<RawEndFile>();
                    MpvEvent::EndFile { reason: end.reason, error: self.mpv.error(end.error), entry_id: end.entry_id }
                }
                8 => MpvEvent::FileLoaded,
                20 => MpvEvent::Seek,
                21 => MpvEvent::PlaybackRestart,
                22 => {
                    let property = &*event.data.cast::<RawProperty>();
                    let value = (property.format == FORMAT_STRING && !property.data.is_null())
                        .then(|| copy_text(*property.data.cast::<*const c_char>()))
                        .flatten();
                    MpvEvent::Property(copy_text(property.name).unwrap_or_default(), value)
                }
                _ => MpvEvent::Other,
            }
        }
    }

    pub fn waker(&self) -> Waker {
        Waker { mpv: self.mpv.clone(), raw: self.raw }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: última ação sobre `raw`; quem tem um `Waker` já foi avisado (ver `player.rs`).
        unsafe { (self.mpv.0.mpv_terminate_destroy)(self.raw) };
    }
}

/// Acorda a thread do MPV a partir de outra.
pub struct Waker {
    mpv: Mpv,
    raw: *mut c_void,
}

// SAFETY: `mpv_wakeup` é a função que a API permite chamar de qualquer thread,
// e é a única que este tipo chama.
unsafe impl Send for Waker {}

impl Waker {
    pub fn wake(&self) {
        // SAFETY: `player.rs` descarta o `Waker` antes de o MPV ser encerrado.
        unsafe { (self.mpv.0.mpv_wakeup)(self.raw) };
    }
}
