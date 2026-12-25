//! O registro do Windows, pelo mínimo que o KeyTune precisa: ler e gravar texto,
//! apagar chaves e listar subchaves.
//!
//! A gravação passa por `Registry`, para os testes usarem um registro de mentira em
//! memória: nenhum teste mexe no Windows de verdade.

use std::io;

/// A raiz do registro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root {
    CurrentUser,
    LocalMachine,
    ClassesRoot,
}

pub trait Registry {
    /// Grava um texto na chave (criando-a). `name` vazio é o valor padrão.
    fn set_string(&self, key: &str, name: &str, value: &str) -> io::Result<()>;
    /// Grava um valor vazio, do tipo `REG_NONE`.
    fn set_none(&self, key: &str, name: &str) -> io::Result<()>;
    fn get_string(&self, root: Root, key: &str, name: &str) -> Option<String>;
    /// Apaga um valor. Um valor que não existe não é erro.
    fn delete_value(&self, key: &str, name: &str) -> io::Result<()>;
    /// Apaga a chave e tudo dentro dela. Uma chave que não existe não é erro.
    fn delete_tree(&self, key: &str) -> io::Result<()>;
    fn subkeys(&self, root: Root, key: &str) -> Vec<String>;
    /// Avisa o Explorer de que as associações mudaram. O registro de mentira não faz nada.
    fn associations_changed(&self) {}
}

/// Avisa o Explorer que as associações mudaram.
pub fn notify_shell() {
    #[cfg(windows)]
    windows::notify_shell();
}

/// O registro do Windows de verdade. Em outros sistemas não faz nada.
#[cfg(windows)]
pub fn system() -> impl Registry {
    windows::System
}

#[cfg(not(windows))]
pub fn system() -> impl Registry {
    Unavailable
}

#[cfg(not(windows))]
struct Unavailable;

#[cfg(not(windows))]
impl Registry for Unavailable {
    fn set_string(&self, _: &str, _: &str, _: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn set_none(&self, _: &str, _: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn get_string(&self, _: Root, _: &str, _: &str) -> Option<String> {
        None
    }

    fn delete_value(&self, _: &str, _: &str) -> io::Result<()> {
        Ok(())
    }

    fn delete_tree(&self, _: &str) -> io::Result<()> {
        Ok(())
    }

    fn subkeys(&self, _: Root, _: &str) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::io;

    use super::{Registry, Root};

    type Hkey = isize;
    const HKEY_CLASSES_ROOT: Hkey = 0x8000_0000_u32 as i32 as isize;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001_u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: Hkey = 0x8000_0002_u32 as i32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_WRITE: u32 = 0x0002_0006;
    const REG_NONE: u32 = 0;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_NO_MORE_ITEMS: i32 = 259;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            key: Hkey,
            sub_key: *const u16,
            reserved: u32,
            class: *const u16,
            options: u32,
            access: u32,
            security: *const c_void,
            result: *mut Hkey,
            disposition: *mut u32,
        ) -> i32;
        fn RegOpenKeyExW(key: Hkey, sub_key: *const u16, options: u32, access: u32, result: *mut Hkey) -> i32;
        fn RegSetValueExW(key: Hkey, name: *const u16, reserved: u32, kind: u32, data: *const u8, size: u32) -> i32;
        fn RegQueryValueExW(
            key: Hkey,
            name: *const u16,
            reserved: *const u32,
            kind: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
        fn RegDeleteValueW(key: Hkey, name: *const u16) -> i32;
        fn RegDeleteTreeW(key: Hkey, sub_key: *const u16) -> i32;
        fn RegEnumKeyExW(
            key: Hkey,
            index: u32,
            name: *mut u16,
            name_length: *mut u32,
            reserved: *const u32,
            class: *mut u16,
            class_length: *mut u32,
            last_write: *mut u64,
        ) -> i32;
        fn RegCloseKey(key: Hkey) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, item1: *const c_void, item2: *const c_void);
    }

    pub fn notify_shell() {
        const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
        const SHCNF_IDLIST: u32 = 0;
        // SAFETY: sem itens, só o aviso geral de que as associações mudaram.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn root_key(root: Root) -> Hkey {
        match root {
            Root::CurrentUser => HKEY_CURRENT_USER,
            Root::LocalMachine => HKEY_LOCAL_MACHINE,
            Root::ClassesRoot => HKEY_CLASSES_ROOT,
        }
    }

    fn check(status: i32) -> io::Result<()> {
        if status == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(status)) }
    }

    /// Uma chave aberta, fechada ao sair do escopo.
    struct Key(Hkey);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: a chave foi aberta por nós e só é fechada aqui.
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn open(root: Root, sub_key: &str, access: u32) -> io::Result<Key> {
        let mut result: Hkey = 0;
        // SAFETY: `sub_key` termina em zero e `result` vale durante a chamada.
        check(unsafe { RegOpenKeyExW(root_key(root), wide(sub_key).as_ptr(), 0, access, &mut result) })?;
        Ok(Key(result))
    }

    fn create(sub_key: &str) -> io::Result<Key> {
        let mut result: Hkey = 0;
        // SAFETY: `sub_key` termina em zero e `result` vale durante a chamada.
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(sub_key).as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_WRITE,
                std::ptr::null(),
                &mut result,
                std::ptr::null_mut(),
            )
        })?;
        Ok(Key(result))
    }

    fn set(key: &Key, name: &str, kind: u32, data: &[u8]) -> io::Result<()> {
        let size = u32::try_from(data.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        // SAFETY: `data` tem `size` bytes e `name` termina em zero.
        check(unsafe { RegSetValueExW(key.0, wide(name).as_ptr(), 0, kind, data.as_ptr(), size) })
    }

    pub struct System;

    impl Registry for System {
        fn set_string(&self, key: &str, name: &str, value: &str) -> io::Result<()> {
            let bytes: Vec<u8> = wide(value).iter().flat_map(|unit| unit.to_le_bytes()).collect();
            set(&create(key)?, name, REG_SZ, &bytes)
        }

        fn set_none(&self, key: &str, name: &str) -> io::Result<()> {
            set(&create(key)?, name, REG_NONE, &[])
        }

        fn get_string(&self, root: Root, key: &str, name: &str) -> Option<String> {
            let key = open(root, key, KEY_READ).ok()?;
            let name = wide(name);
            let (mut kind, mut size) = (0u32, 0u32);
            // SAFETY: primeiro só pergunta o tamanho; os ponteiros valem durante a chamada.
            let status = unsafe {
                RegQueryValueExW(key.0, name.as_ptr(), std::ptr::null(), &mut kind, std::ptr::null_mut(), &mut size)
            };
            if status != ERROR_SUCCESS || ![REG_SZ, REG_EXPAND_SZ].contains(&kind) {
                return None;
            }
            let mut data = vec![0u8; size as usize + 2];
            let mut capacity = data.len() as u32;
            // SAFETY: `data` tem `capacity` bytes.
            let status = unsafe {
                RegQueryValueExW(key.0, name.as_ptr(), std::ptr::null(), &mut kind, data.as_mut_ptr(), &mut capacity)
            };
            if status != ERROR_SUCCESS {
                return None;
            }
            let units: Vec<u16> =
                data[..capacity as usize].chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
            let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
            Some(String::from_utf16_lossy(&units[..end]))
        }

        fn delete_value(&self, key: &str, name: &str) -> io::Result<()> {
            let Ok(key) = open(Root::CurrentUser, key, KEY_WRITE) else { return Ok(()) };
            // SAFETY: `name` termina em zero.
            match unsafe { RegDeleteValueW(key.0, wide(name).as_ptr()) } {
                ERROR_FILE_NOT_FOUND => Ok(()),
                status => check(status),
            }
        }

        fn delete_tree(&self, key: &str) -> io::Result<()> {
            // SAFETY: `key` termina em zero.
            match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) } {
                ERROR_FILE_NOT_FOUND => Ok(()),
                status => check(status),
            }
        }

        fn associations_changed(&self) {
            notify_shell();
        }

        fn subkeys(&self, root: Root, key: &str) -> Vec<String> {
            let Ok(key) = open(root, key, KEY_READ) else { return Vec::new() };
            let mut names = Vec::new();
            for index in 0.. {
                let mut name = [0u16; 256];
                let mut length = name.len() as u32;
                // SAFETY: `name` tem `length` unidades.
                let status = unsafe {
                    RegEnumKeyExW(
                        key.0,
                        index,
                        name.as_mut_ptr(),
                        &mut length,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if status == ERROR_NO_MORE_ITEMS || status != ERROR_SUCCESS {
                    break;
                }
                names.push(String::from_utf16_lossy(&name[..length as usize]));
            }
            names
        }
    }
}

/// Um registro em memória, para os testes.
#[cfg(test)]
pub(crate) mod fake {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::io;

    use super::{Registry, Root};

    /// Chave (sem maiúsculas) para valores (nome sem maiúsculas, texto). Um valor
    /// `REG_NONE` guarda `None`.
    #[derive(Default)]
    pub struct Memory {
        pub keys: RefCell<BTreeMap<String, BTreeMap<String, Option<String>>>>,
    }

    impl Memory {
        fn create(&self, key: &str) {
            let parts: Vec<&str> = key.split('\\').collect();
            let mut keys = self.keys.borrow_mut();
            for depth in 1..=parts.len() {
                keys.entry(parts[..depth].join("\\").to_lowercase()).or_default();
            }
        }

        pub fn values(&self, key: &str) -> BTreeMap<String, String> {
            let keys = self.keys.borrow();
            let values = keys.get(&key.to_lowercase()).cloned().unwrap_or_default();
            values.into_iter().map(|(name, value)| (name, value.unwrap_or_default())).collect()
        }

        pub fn has(&self, key: &str) -> bool {
            self.keys.borrow().contains_key(&key.to_lowercase())
        }

        pub fn any_key_contains(&self, text: &str) -> bool {
            self.keys.borrow().keys().any(|key| key.contains(&text.to_lowercase()))
        }
    }

    impl Registry for Memory {
        fn set_string(&self, key: &str, name: &str, value: &str) -> io::Result<()> {
            self.create(key);
            self.keys
                .borrow_mut()
                .get_mut(&key.to_lowercase())
                .unwrap()
                .insert(name.to_lowercase(), Some(value.to_owned()));
            Ok(())
        }

        fn set_none(&self, key: &str, name: &str) -> io::Result<()> {
            self.create(key);
            self.keys.borrow_mut().get_mut(&key.to_lowercase()).unwrap().insert(name.to_lowercase(), None);
            Ok(())
        }

        fn get_string(&self, _: Root, key: &str, name: &str) -> Option<String> {
            self.keys.borrow().get(&key.to_lowercase())?.get(&name.to_lowercase())?.clone()
        }

        fn delete_value(&self, key: &str, name: &str) -> io::Result<()> {
            if let Some(values) = self.keys.borrow_mut().get_mut(&key.to_lowercase()) {
                values.remove(&name.to_lowercase());
            }
            Ok(())
        }

        fn delete_tree(&self, key: &str) -> io::Result<()> {
            let key = key.to_lowercase();
            let below = format!("{key}\\");
            self.keys.borrow_mut().retain(|path, _| *path != key && !path.starts_with(&below));
            Ok(())
        }

        fn subkeys(&self, _: Root, key: &str) -> Vec<String> {
            let prefix = format!("{}\\", key.to_lowercase());
            let keys = self.keys.borrow();
            let direct = keys.keys().filter_map(|path| path.strip_prefix(&prefix)).filter(|rest| !rest.contains('\\'));
            direct.map(str::to_owned).collect()
        }
    }
}
