//! Por que a biblioteca do MPV não carregou.
//!
//! Lê a tabela de imports da DLL e pergunta ao Windows por cada dependência,
//! porque a mensagem de erro dele não diz o que falta. Igual a
//! `diagnostics/mpv_library.py`.

use std::path::{Path, PathBuf};

use keytune_core::i18n::tr;
use keytune_core::tr;

/// `LOAD_LIBRARY_SEARCH_DEFAULT_DIRS | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR`.
pub const LOAD_WITH_DLL_DIR: u32 = 0x1100;
/// A pasta do aplicativo, o System32 e as pastas adicionadas.
pub const LOAD_DEFAULT_DIRS: u32 = 0x1000;
const ERROR_ACCESS_DENIED: i64 = 5;
const ERROR_BAD_EXE_FORMAT: i64 = 193;
const ERROR_VIRUS_INFECTED: i64 = 225;
const VULKAN_LOADER: &str = "vulkan-1.dll";
const VISUAL_CPP_PREFIXES: [&str; 4] = ["vcruntime", "msvcp", "vcomp", "concrt"];
const UNIVERSAL_CRT_PREFIXES: [&str; 2] = ["api-ms-win-crt-", "ucrtbase"];
pub const VISUAL_CPP_REDISTRIBUTABLE_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

/// O que o Windows respondeu ao carregar a DLL do MPV.
///
/// `dll_path` é `None` quando nenhuma pasta candidata tem a DLL; `error_code`
/// é 0 quando ela carregou. `missing_functions` traz pares (função, DLL que
/// deveria tê-la); `broken_libraries`, as DLLs da pasta do MPV que o Windows
/// recusou sem que faltasse nada a elas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MpvLibraryDiagnosis {
    pub dll_path: Option<PathBuf>,
    pub error_code: i64,
    pub imported_libraries: Vec<String>,
    pub missing_libraries: Vec<String>,
    pub missing_functions: Vec<(String, String)>,
    pub broken_libraries: Vec<String>,
}

impl MpvLibraryDiagnosis {
    pub fn loaded(&self) -> bool {
        self.dll_path.is_some() && self.error_code == 0
    }

    pub fn imports(&self, library_name: &str) -> bool {
        self.imported_libraries.iter().any(|name| name.eq_ignore_ascii_case(library_name))
    }
}

/// Onde a biblioteca do MPV pode estar, como em `playback::mpv_folders`.
pub fn search_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> =
        ["KEYTUNE_MPV_DIR", "MPV_HOME", "MPV_DLL_DIR"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    if let Some(folder) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        folders.push(folder.join("mpv"));
        folders.push(folder.to_owned());
    }
    folders
}

/// Os imports de um PE: (DLL importada, funções importadas por nome), na ordem do arquivo.
pub type Imports = Vec<(String, Vec<String>)>;

fn bytes<const N: usize>(data: &[u8], offset: usize) -> Option<[u8; N]> {
    data.get(offset..offset.checked_add(N)?)?.try_into().ok()
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    bytes(data, offset).map(u16::from_le_bytes)
}

fn u32_at(data: &[u8], offset: usize) -> Option<usize> {
    bytes(data, offset).map(|raw| u32::from_le_bytes(raw) as usize)
}

/// O mais que se segue de descritores ou funções antes de dar o arquivo por inválido.
const LIMIT: usize = 100_000;

/// Os imports da tabela de um arquivo PE; vazio se ele não existe ou não é um PE inteiro.
pub fn pe_imports(path: &Path) -> Imports {
    std::fs::read(path).ok().and_then(|data| parse_imports(&data)).unwrap_or_default()
}

fn parse_imports(data: &[u8]) -> Option<Imports> {
    let pe = u32_at(data, 0x3C)?;
    let sections = usize::from(u16_at(data, pe + 6)?);
    let optional_size = usize::from(u16_at(data, pe + 20)?);
    let optional = pe + 24;
    let is_64_bit = u16_at(data, optional)? == 0x20B;
    let import_rva = u32_at(data, optional + if is_64_bit { 112 } else { 96 } + 8)?;
    let table = optional + optional_size;
    let mut spans = Vec::new();
    for index in 0..sections {
        let at = table + 40 * index + 8;
        spans.push((u32_at(data, at)?, u32_at(data, at + 4)?, u32_at(data, at + 8)?, u32_at(data, at + 12)?));
    }
    let to_offset = |rva: usize| -> Option<usize> {
        spans
            .iter()
            .find(|(virtual_size, address, raw_size, _)| {
                *address <= rva && rva < address + (*virtual_size).max(*raw_size)
            })
            .map(|(_, address, _, pointer)| rva - address + pointer)
    };
    let text_at = |offset: usize| -> Option<String> {
        let rest = data.get(offset..)?;
        let end = rest.iter().position(|byte| *byte == 0)?;
        Some(rest[..end].iter().map(|byte| if byte.is_ascii() { char::from(*byte) } else { '\u{fffd}' }).collect())
    };
    let thunk_size: usize = if is_64_bit { 8 } else { 4 };
    let ordinal_flag: u64 = 1 << (thunk_size * 8 - 1);
    let mut imports: Imports = Vec::new();
    if import_rva == 0 {
        return Some(imports);
    }
    let mut cursor = to_offset(import_rva)?;
    for _ in 0..LIMIT {
        let lookup_rva = u32_at(data, cursor)?;
        let name_rva = u32_at(data, cursor + 12)?;
        let address_rva = u32_at(data, cursor + 16)?;
        if name_rva == 0 {
            return Some(imports);
        }
        let name = text_at(to_offset(name_rva)?)?;
        let index = match imports.iter().position(|(known, _)| *known == name) {
            Some(index) => index,
            None => {
                imports.push((name, Vec::new()));
                imports.len() - 1
            }
        };
        let mut thunk = to_offset(if lookup_rva != 0 { lookup_rva } else { address_rva })?;
        for _ in 0..LIMIT {
            let mut raw = [0u8; 8];
            let available = data.get(thunk..).map_or(0, |rest| rest.len().min(thunk_size));
            if available > 0 {
                raw[..available].copy_from_slice(&data[thunk..thunk + available]);
            }
            let entry = u64::from_le_bytes(raw);
            if entry == 0 {
                break;
            }
            if entry & ordinal_flag == 0 {
                let function = text_at(to_offset((entry & 0x7FFF_FFFF) as usize)? + 2)?;
                imports[index].1.push(function);
            }
            thunk += thunk_size;
        }
        cursor += 20;
    }
    None
}

/// O que o Windows (ou um programa de mentira, nos testes) responde ao carregar uma DLL.
pub trait Loader {
    type Module: Copy;
    /// Carrega um arquivo, procurando as dependências na pasta dele.
    fn load_file(&self, path: &Path) -> Option<Self::Module>;
    /// Carrega uma DLL do sistema pelo nome.
    fn load_system(&self, name: &str) -> Option<Self::Module>;
    /// Onde a DLL carregada está; vazio se não souber.
    fn module_path(&self, module: Self::Module) -> String;
    fn has_function(&self, module: Self::Module, function: &str) -> bool;
    /// O código de erro do último carregamento que falhou.
    fn last_error(&self) -> i64;
}

/// Tenta carregar a DLL e, se o Windows recusar, aponta o que falta.
pub fn diagnose_with<L: Loader>(
    loader: &L,
    dll_path: Option<PathBuf>,
    read_imports: &dyn Fn(&Path) -> Imports,
) -> MpvLibraryDiagnosis {
    let Some(dll_path) = dll_path else { return MpvLibraryDiagnosis::default() };
    let imports = read_imports(&dll_path);
    let imported_libraries: Vec<String> = imports.iter().map(|(name, _)| name.clone()).collect();
    if loader.load_file(&dll_path).is_some() {
        return MpvLibraryDiagnosis { dll_path: Some(dll_path), imported_libraries, ..Default::default() };
    }
    let error_code = match loader.last_error() {
        0 => -1,
        code => code,
    };
    let runtime_dir = dll_path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut found = Findings::default();
    found.check(loader, &runtime_dir, &imports, read_imports);
    log::error!(
        "MPV library {} failed to load (error {error_code}). Missing libraries: {:?}; missing functions: {:?}; broken: {:?}",
        dll_path.display(),
        found.missing_libraries,
        found
            .missing_functions
            .iter()
            .map(|(function, owner)| format!("{function} ({})", file_name(owner)))
            .collect::<Vec<_>>(),
        found.broken_libraries,
    );
    MpvLibraryDiagnosis {
        dll_path: Some(dll_path),
        error_code,
        imported_libraries,
        missing_libraries: found.missing_libraries,
        missing_functions: found.missing_functions,
        broken_libraries: found.broken_libraries,
    }
}

#[derive(Default)]
struct Findings {
    visited: Vec<String>,
    missing_libraries: Vec<String>,
    missing_functions: Vec<(String, String)>,
    broken_libraries: Vec<String>,
}

impl Findings {
    fn total(&self) -> usize {
        self.missing_libraries.len() + self.missing_functions.len() + self.broken_libraries.len()
    }

    fn check<L: Loader>(
        &mut self,
        loader: &L,
        runtime_dir: &Path,
        imports: &Imports,
        read_imports: &dyn Fn(&Path) -> Imports,
    ) {
        for (library_name, functions) in imports {
            let key = library_name.to_lowercase();
            if self.visited.contains(&key) {
                continue;
            }
            self.visited.push(key);
            let local_path = runtime_dir.join(library_name);
            let module = if local_path.is_file() {
                match loader.load_file(&local_path) {
                    Some(module) => module,
                    None => {
                        // Só as DLLs que vêm com o MPV são abertas por dentro: as do
                        // Windows resolvem as próprias dependências.
                        let before = self.total();
                        self.check(loader, runtime_dir, &read_imports(&local_path), read_imports);
                        if before == self.total() {
                            self.broken_libraries.push(library_name.clone());
                        }
                        continue;
                    }
                }
            } else {
                match loader.load_system(library_name) {
                    Some(module) => module,
                    None => {
                        self.missing_libraries.push(library_name.clone());
                        continue;
                    }
                }
            };
            let resolved = loader.module_path(module);
            for function in functions {
                if !loader.has_function(module, function) {
                    let owner = if resolved.is_empty() { library_name.clone() } else { resolved.clone() };
                    self.missing_functions.push((function.clone(), owner));
                }
            }
        }
    }
}

/// O nome do arquivo de um caminho do Windows ou de outro sistema.
fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn starts_with_any(library_name: &str, prefixes: &[&str]) -> bool {
    let lowered = library_name.to_lowercase();
    prefixes.iter().any(|prefix| lowered.starts_with(prefix))
}

/// (o que aconteceu, o que fazer); os dois vazios quando a DLL carregou.
pub fn explain_mpv_library(diagnosis: &MpvLibraryDiagnosis) -> (String, String) {
    if diagnosis.loaded() {
        return (String::new(), String::new());
    }
    let Some(dll_path) = &diagnosis.dll_path else {
        return (tr("A biblioteca do MPV não foi encontrada na instalação."), tr("Reinstale o KeyTune."));
    };
    let dll_name = dll_path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    if !diagnosis.missing_functions.is_empty() {
        let names: Vec<String> = diagnosis
            .missing_functions
            .iter()
            .take(6)
            .map(|(function, owner)| format!("{function} ({})", file_name(owner)))
            .collect();
        let detail = tr!("Estas funções não existem na DLL do sistema: {names}.", names = names.join("; "));
        let old_vulkan =
            diagnosis.missing_functions.iter().any(|(_, owner)| file_name(owner).eq_ignore_ascii_case(VULKAN_LOADER));
        if old_vulkan {
            return (
                detail,
                tr(
                    "O vulkan-1.dll em uso é antigo. Reinstale o KeyTune, que leva o próprio vulkan-1.dll na pasta mpv, ou atualize o driver de vídeo.",
                ),
            );
        }
        return (detail, tr("Instale as atualizações pendentes do Windows."));
    }
    if !diagnosis.missing_libraries.is_empty() {
        let missing = &diagnosis.missing_libraries;
        let detail = tr!("Faltam estas bibliotecas do Windows: {names}.", names = missing.join(", "));
        if missing.iter().any(|name| starts_with_any(name, &VISUAL_CPP_PREFIXES)) {
            let advice = tr!(
                "Instale o Microsoft Visual C++ Redistributable 2015-2022 (x64), disponível em {url}.",
                url = VISUAL_CPP_REDISTRIBUTABLE_URL
            );
            return (detail, advice);
        }
        if missing.iter().any(|name| starts_with_any(name, &UNIVERSAL_CRT_PREFIXES)) {
            return (
                detail,
                tr(
                    "Falta o Universal C Runtime, que faz parte do Windows. Instale as atualizações pendentes do Windows.",
                ),
            );
        }
        if missing.iter().any(|name| name.eq_ignore_ascii_case(VULKAN_LOADER)) {
            return (
                detail,
                tr("Reinstale o KeyTune, que leva o próprio vulkan-1.dll na pasta mpv, ou atualize o driver de vídeo."),
            );
        }
        return (detail, tr("Reinstale o KeyTune. Se o erro continuar, instale as atualizações pendentes do Windows."));
    }
    if !diagnosis.broken_libraries.is_empty() {
        return (
            tr!(
                "O Windows recusou estes arquivos da pasta do MPV: {names}. Eles estão danificados ou bloqueados.",
                names = diagnosis.broken_libraries.join(", ")
            ),
            tr("Reinstale o KeyTune. Se o antivírus removeu os arquivos, adicione a pasta do KeyTune às exclusões."),
        );
    }
    match diagnosis.error_code {
        ERROR_ACCESS_DENIED | ERROR_VIRUS_INFECTED => (
            tr!(
                "O Windows ou o antivírus bloqueou o carregamento de {name}. Restaure o arquivo da quarentena e adicione a pasta do KeyTune às exclusões.",
                name = dll_name
            ),
            String::new(),
        ),
        ERROR_BAD_EXE_FORMAT => (
            tr!("{name} não é compatível com esta versão do aplicativo. Reinstale o KeyTune.", name = dll_name),
            String::new(),
        ),
        code => (tr!("Erro {code} ao carregar {name}.", code = code, name = dll_name), tr("Reinstale o KeyTune.")),
    }
}

/// O Windows de verdade.
#[cfg(windows)]
pub mod windows {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use super::{LOAD_DEFAULT_DIRS, LOAD_WITH_DLL_DIR, Loader};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn GetModuleFileNameW(module: *mut c_void, buffer: *mut u16, size: u32) -> u32;
        fn GetLastError() -> u32;
        fn SetLastError(code: u32);
    }

    /// Carrega as DLLs de verdade e as solta ao terminar, para não deixar nada preso.
    #[derive(Default)]
    pub struct WindowsLoader {
        loaded: RefCell<Vec<usize>>,
    }

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    }

    impl WindowsLoader {
        fn load(&self, name: &std::ffi::OsStr, flags: u32) -> Option<usize> {
            let name = wide(name);
            // SAFETY: o nome termina em zero e vive durante a chamada; a DLL carregada só é lida.
            let module = unsafe {
                SetLastError(0);
                LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), flags)
            };
            if module.is_null() {
                return None;
            }
            self.loaded.borrow_mut().push(module as usize);
            Some(module as usize)
        }
    }

    impl Drop for WindowsLoader {
        fn drop(&mut self) {
            for module in self.loaded.borrow().iter() {
                // SAFETY: cada módulo foi devolvido por `LoadLibraryExW` e é solto uma vez só.
                unsafe { FreeLibrary(*module as *mut c_void) };
            }
        }
    }

    impl Loader for WindowsLoader {
        type Module = usize;

        fn load_file(&self, path: &Path) -> Option<usize> {
            self.load(path.as_os_str(), LOAD_WITH_DLL_DIR)
        }

        fn load_system(&self, name: &str) -> Option<usize> {
            self.load(std::ffi::OsStr::new(name), LOAD_DEFAULT_DIRS)
        }

        fn module_path(&self, module: usize) -> String {
            let mut buffer = [0u16; 520];
            // SAFETY: o buffer tem o tamanho informado.
            let length = unsafe { GetModuleFileNameW(module as *mut c_void, buffer.as_mut_ptr(), 520) } as usize;
            String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
        }

        fn has_function(&self, module: usize, function: &str) -> bool {
            let Ok(name) = std::ffi::CString::new(function) else { return false };
            // SAFETY: o nome termina em zero e vive durante a chamada.
            !unsafe { GetProcAddress(module as *mut c_void, name.as_ptr().cast()) }.is_null()
        }

        fn last_error(&self) -> i64 {
            // SAFETY: só lê o código de erro desta thread.
            i64::from(unsafe { GetLastError() })
        }
    }
}

/// Procura a DLL do MPV e tenta carregá-la como o player faria.
///
/// Fora do Windows não há o que perguntar ao sistema: só se diz onde ela está.
pub fn diagnose_mpv_library(dll_path: Option<PathBuf>) -> MpvLibraryDiagnosis {
    #[cfg(windows)]
    {
        diagnose_with(&windows::WindowsLoader::default(), dll_path, &pe_imports)
    }
    #[cfg(not(windows))]
    {
        match dll_path {
            Some(path) => {
                let imported = pe_imports(&path).into_iter().map(|(name, _)| name).collect();
                MpvLibraryDiagnosis { dll_path: Some(path), imported_libraries: imported, ..Default::default() }
            }
            None => MpvLibraryDiagnosis::default(),
        }
    }
}

/// Uma frase para a mensagem de erro do player; vazia se a DLL carrega ou não existe.
pub fn describe_mpv_load_failure(dll_path: Option<PathBuf>) -> String {
    let diagnosis = diagnose_mpv_library(dll_path);
    if diagnosis.dll_path.is_none() {
        return String::new();
    }
    let (detail, advice) = explain_mpv_library(&diagnosis);
    [detail, advice].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;

    fn failed(dll: &str) -> MpvLibraryDiagnosis {
        MpvLibraryDiagnosis { dll_path: Some(PathBuf::from(dll)), error_code: 126, ..Default::default() }
    }

    #[test]
    fn nothing_to_explain_when_it_loaded() {
        let loaded = MpvLibraryDiagnosis { dll_path: Some(PathBuf::from("libmpv-2.dll")), ..Default::default() };
        assert!(loaded.loaded());
        assert_eq!(explain_mpv_library(&loaded), (String::new(), String::new()));
    }

    #[test]
    fn a_missing_dll_means_reinstalling() {
        let (detail, advice) = explain_mpv_library(&MpvLibraryDiagnosis::default());
        assert_eq!(detail, "A biblioteca do MPV não foi encontrada na instalação.");
        assert_eq!(advice, "Reinstale o KeyTune.");
    }

    #[test]
    fn missing_functions_in_an_old_vulkan_point_at_the_loader() {
        let mut diagnosis = failed("C:/KeyTune/mpv/libmpv-2.dll");
        diagnosis.missing_functions = vec![
            ("vkGetFoo".into(), "C:\\Windows\\System32\\vulkan-1.dll".into()),
            ("vkGetBar".into(), "C:\\Windows\\System32\\vulkan-1.dll".into()),
        ];
        let (detail, advice) = explain_mpv_library(&diagnosis);
        assert_eq!(
            detail,
            "Estas funções não existem na DLL do sistema: vkGetFoo (vulkan-1.dll); vkGetBar (vulkan-1.dll)."
        );
        assert!(advice.starts_with("O vulkan-1.dll em uso é antigo."), "{advice}");
        diagnosis.missing_functions = vec![("Foo".into(), "C:\\Windows\\System32\\kernel32.dll".into())];
        assert_eq!(explain_mpv_library(&diagnosis).1, "Instale as atualizações pendentes do Windows.");
    }

    #[test]
    fn only_six_functions_are_listed() {
        let mut diagnosis = failed("libmpv-2.dll");
        diagnosis.missing_functions = (0..9).map(|n| (format!("f{n}"), "a.dll".to_owned())).collect();
        let detail = explain_mpv_library(&diagnosis).0;
        assert!(detail.contains("f5 (a.dll).") && !detail.contains("f6"), "{detail}");
    }

    #[test]
    fn missing_libraries_choose_their_advice() {
        let mut diagnosis = failed("libmpv-2.dll");
        diagnosis.missing_libraries = vec!["VCRUNTIME140.dll".into(), "other.dll".into()];
        let (detail, advice) = explain_mpv_library(&diagnosis);
        assert_eq!(detail, "Faltam estas bibliotecas do Windows: VCRUNTIME140.dll, other.dll.");
        assert!(advice.contains(VISUAL_CPP_REDISTRIBUTABLE_URL), "{advice}");
        diagnosis.missing_libraries = vec!["api-ms-win-crt-runtime-l1-1-0.dll".into()];
        assert!(explain_mpv_library(&diagnosis).1.starts_with("Falta o Universal C Runtime"));
        diagnosis.missing_libraries = vec!["Vulkan-1.dll".into()];
        assert!(explain_mpv_library(&diagnosis).1.starts_with("Reinstale o KeyTune, que leva o próprio vulkan-1.dll"));
        diagnosis.missing_libraries = vec!["outra.dll".into()];
        assert!(explain_mpv_library(&diagnosis).1.starts_with("Reinstale o KeyTune. Se o erro continuar"));
    }

    #[test]
    fn broken_files_and_error_codes_have_their_own_texts() {
        let mut diagnosis = failed("C:/KeyTune/mpv/libmpv-2.dll");
        diagnosis.broken_libraries = vec!["avcodec.dll".into()];
        assert!(
            explain_mpv_library(&diagnosis)
                .0
                .starts_with("O Windows recusou estes arquivos da pasta do MPV: avcodec.dll.")
        );
        diagnosis.broken_libraries.clear();
        diagnosis.error_code = 5;
        let (detail, advice) = explain_mpv_library(&diagnosis);
        assert!(detail.starts_with("O Windows ou o antivírus bloqueou o carregamento de libmpv-2.dll."), "{detail}");
        assert_eq!(advice, "");
        diagnosis.error_code = 193;
        assert_eq!(
            explain_mpv_library(&diagnosis).0,
            "libmpv-2.dll não é compatível com esta versão do aplicativo. Reinstale o KeyTune."
        );
        diagnosis.error_code = 126;
        assert_eq!(
            explain_mpv_library(&diagnosis),
            ("Erro 126 ao carregar libmpv-2.dll.".to_owned(), "Reinstale o KeyTune.".to_owned())
        );
    }

    /// Um sistema de mentira: diz quais arquivos recusa, quais DLLs do sistema existem e quais funções elas têm.
    struct Fake {
        refuse: HashSet<String>,
        system: HashMap<String, Vec<String>>,
        error: i64,
    }

    impl Loader for Fake {
        type Module = usize;

        fn load_file(&self, path: &Path) -> Option<usize> {
            let name = path.file_name()?.to_string_lossy().to_lowercase();
            (!self.refuse.contains(&name)).then_some(1)
        }

        fn load_system(&self, name: &str) -> Option<usize> {
            let found = self.system.keys().position(|known| known.eq_ignore_ascii_case(name))?;
            Some(100 + found)
        }

        fn module_path(&self, module: usize) -> String {
            self.system
                .keys()
                .nth(module - 100)
                .map(|name| format!("C:\\Windows\\System32\\{name}"))
                .unwrap_or_default()
        }

        fn has_function(&self, module: usize, function: &str) -> bool {
            self.system
                .values()
                .nth(module - 100)
                .is_some_and(|functions| functions.iter().any(|known| known == function))
        }

        fn last_error(&self) -> i64 {
            self.error
        }
    }

    fn refusing(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn imports(list: &[(&str, &[&str])]) -> Imports {
        list.iter()
            .map(|(name, functions)| ((*name).to_owned(), functions.iter().map(|f| (*f).to_owned()).collect()))
            .collect()
    }

    #[test]
    fn probing_finds_what_the_system_lacks() {
        let folder = tempfile::tempdir().unwrap();
        let dll = folder.path().join("libmpv-2.dll");
        std::fs::write(&dll, "").unwrap();
        std::fs::write(folder.path().join("broken-helper.dll"), "").unwrap();
        let main_imports = imports(&[
            ("KERNEL32.dll", &["Sleep", "NoSuchFunction"]),
            ("vcruntime140.dll", &["memcpy"]),
            ("broken-helper.dll", &["x"]),
            ("KERNEL32.DLL", &["Sleep"]),
        ]);
        let fake = Fake {
            refuse: refusing(&["libmpv-2.dll", "broken-helper.dll"]),
            system: HashMap::from([("kernel32.dll".to_owned(), vec!["Sleep".to_owned()])]),
            error: 126,
        };
        let read = |path: &Path| -> Imports {
            if path == dll { main_imports.clone() } else { imports(&[("ghost.dll", &[])]) }
        };
        let diagnosis = diagnose_with(&fake, Some(dll.clone()), &read);
        assert_eq!(diagnosis.error_code, 126);
        assert_eq!(
            diagnosis.imported_libraries,
            ["KERNEL32.dll", "vcruntime140.dll", "broken-helper.dll", "KERNEL32.DLL"]
        );
        assert_eq!(
            diagnosis.missing_functions,
            [("NoSuchFunction".to_owned(), "C:\\Windows\\System32\\kernel32.dll".to_owned())]
        );
        // O ghost.dll que o arquivo recusado importa também não existe: é isso que falta, e não o arquivo.
        assert_eq!(diagnosis.missing_libraries, ["vcruntime140.dll", "ghost.dll"]);
        assert!(diagnosis.broken_libraries.is_empty());
        assert!(diagnosis.imports("kernel32.DLL"));
    }

    #[test]
    fn a_refused_file_with_nothing_missing_inside_is_broken() {
        let folder = tempfile::tempdir().unwrap();
        let dll = folder.path().join("libmpv-2.dll");
        std::fs::write(&dll, "").unwrap();
        std::fs::write(folder.path().join("broken-helper.dll"), "").unwrap();
        let fake = Fake { refuse: refusing(&["libmpv-2.dll", "broken-helper.dll"]), system: HashMap::new(), error: 0 };
        let read = |path: &Path| -> Imports {
            if path == dll { imports(&[("broken-helper.dll", &["x"])]) } else { Vec::new() }
        };
        let diagnosis = diagnose_with(&fake, Some(dll.clone()), &read);
        assert_eq!(diagnosis.broken_libraries, ["broken-helper.dll"]);
        // Sem código do Windows, o erro vale -1.
        assert_eq!(diagnosis.error_code, -1);
    }

    #[test]
    fn a_library_that_loads_is_reported_as_loaded() {
        let folder = tempfile::tempdir().unwrap();
        let dll = folder.path().join("libmpv-2.dll");
        let fake = Fake { refuse: HashSet::new(), system: HashMap::new(), error: 0 };
        let diagnosis = diagnose_with(&fake, Some(dll), &|_| imports(&[("a.dll", &["f"])]));
        assert!(diagnosis.loaded());
        assert_eq!(diagnosis.imported_libraries, ["a.dll"]);
        assert!(!diagnose_with(&fake, None, &|_| Vec::new()).loaded());
    }

    /// Um PE mínimo de 64 bits que importa `Sleep` de KERNEL32.dll e, de USER32.dll, só uma função por ordinal.
    fn tiny_pe() -> Vec<u8> {
        fn put(data: &mut [u8], at: usize, value: &[u8]) {
            data[at..at + value.len()].copy_from_slice(value);
        }
        let mut data = vec![0u8; 0x600];
        put(&mut data, 0x3C, &0x80u32.to_le_bytes());
        // Cabeçalho: uma seção e 0xF0 bytes de cabeçalho opcional de 64 bits.
        put(&mut data, 0x80 + 6, &1u16.to_le_bytes());
        put(&mut data, 0x80 + 20, &0xF0u16.to_le_bytes());
        let optional = 0x80 + 24;
        put(&mut data, optional, &0x20Bu16.to_le_bytes());
        // A tabela de imports está no RVA 0x1000.
        put(&mut data, optional + 112 + 8, &0x1000u32.to_le_bytes());
        // A seção: RVA 0x1000..0x1400, no arquivo a partir de 0x200.
        let section = optional + 0xF0;
        for (field, value) in [(8, 0x400u32), (12, 0x1000), (16, 0x400), (20, 0x200)] {
            put(&mut data, section + field, &value.to_le_bytes());
        }
        // Os descritores de KERNEL32 e USER32; o terceiro, zerado, termina a lista.
        for (descriptor, thunks, name) in [(0x200, 0x1100u32, 0x1200u32), (0x214, 0x1140, 0x1210)] {
            put(&mut data, descriptor, &thunks.to_le_bytes());
            put(&mut data, descriptor + 12, &name.to_le_bytes());
            put(&mut data, descriptor + 16, &thunks.to_le_bytes());
        }
        put(&mut data, 0x300, &0x1300u64.to_le_bytes());
        put(&mut data, 0x340, &0x8000_0000_0000_0001u64.to_le_bytes());
        put(&mut data, 0x400, b"KERNEL32.dll\0");
        put(&mut data, 0x410, b"USER32.dll\0");
        put(&mut data, 0x502, b"Sleep\0");
        data
    }

    #[test]
    fn reads_the_import_table_of_a_pe() {
        let found = parse_imports(&tiny_pe()).unwrap();
        assert_eq!(
            found,
            [("KERNEL32.dll".to_owned(), vec!["Sleep".to_owned()]), ("USER32.dll".to_owned(), Vec::new())]
        );
        let mut broken = tiny_pe();
        broken.truncate(0x420);
        assert!(parse_imports(&broken).is_none());
    }

    #[test]
    fn a_file_that_is_not_a_pe_has_no_imports() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("texto.dll");
        std::fs::write(&path, "isto não é uma DLL").unwrap();
        assert!(pe_imports(&path).is_empty());
        assert!(pe_imports(&folder.path().join("nao-existe.dll")).is_empty());
        assert!(parse_imports(&[0u8; 8]).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_system_library_lists_its_imports_and_loads() {
        let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap().join("System32");
        let imports = pe_imports(&system.join("version.dll"));
        assert!(!imports.is_empty());
        assert!(
            imports
                .iter()
                .any(|(name, functions)| name.to_lowercase().starts_with("api-ms-win") && !functions.is_empty())
        );
        let diagnosis = diagnose_mpv_library(Some(system.join("version.dll")));
        assert!(diagnosis.loaded(), "{diagnosis:?}");
    }

    #[test]
    fn describes_nothing_without_a_library() {
        assert_eq!(describe_mpv_load_failure(None), "");
    }
}
