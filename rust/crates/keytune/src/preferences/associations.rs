//! O KeyTune como programa para abrir arquivos de mídia e links no Windows.
//!
//! Tudo é gravado só para a pessoa (HKCU), com os mesmos nomes da versão em Python,
//! para as duas versões se entenderem. No modo portátil as chaves ganham outro
//! nome, para não apagar nem sobrescrever as de uma cópia instalada.

use std::rc::Rc;

use keytune_core::constants::{APP_TITLE, AUDIO_EXTENSIONS, VIDEO_EXTENSIONS};
use keytune_core::i18n::tr;
use keytune_core::tr;
use wxdragon::prelude::*;

use crate::app::App;
use crate::dialogs;

const PLAYLISTS: [&str; 2] = ["m3u", "m3u8"];
const BROWSERS_KEY: &str = r"Software\Clients\StartMenuInternet";
const CLASSES: &str = r"Software\Classes";
const REGISTERED_APPLICATIONS: &str = r"Software\RegisteredApplications";

/// `(ProgId da URL, nome em StartMenuInternet, nome em RegisteredApplications)`.
fn link_handler_names(portable: bool) -> (String, String, String) {
    if portable {
        (format!("{APP_TITLE}.PortableURL"), format!("{APP_TITLE} Portable"), format!("{APP_TITLE} Portable"))
    } else {
        (format!("{APP_TITLE}URL"), APP_TITLE.to_owned(), APP_TITLE.to_owned())
    }
}

/// `(ProgId dos arquivos, nome do verbo de adicionar à playlist)`.
fn association_names(portable: bool) -> (String, String) {
    let prefix = if portable { format!("{APP_TITLE}.Portable") } else { APP_TITLE.to_owned() };
    (format!("{prefix}.MediaFile"), format!("{prefix}.enqueue"))
}

fn open_command(program: &str) -> String {
    format!("\"{program}\" \"%1\"")
}

fn enqueue_command(program: &str) -> String {
    format!("\"{program}\" --enqueue \"%1\"")
}

/// As extensões que ganham o verbo de adicionar à playlist: as de mídia, sem as playlists.
fn media_extensions() -> Vec<String> {
    let mut found: Vec<String> =
        VIDEO_EXTENSIONS.iter().chain(AUDIO_EXTENSIONS.iter()).map(|ext| format!(".{ext}")).collect();
    found.sort();
    found.dedup();
    found
}

fn all_extensions() -> Vec<String> {
    let mut found = media_extensions();
    found.extend(PLAYLISTS.iter().map(|ext| format!(".{ext}")));
    found.sort();
    found
}

/// O executável de um comando do registro, com ou sem aspas.
fn executable_of(command: &str) -> String {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        return rest.split('"').next().unwrap_or_default().to_owned();
    }
    let lower = command.to_lowercase();
    match lower.find(".exe") {
        Some(end) => command[..end + 4].to_owned(),
        None => command.split(' ').next().unwrap_or_default().to_owned(),
    }
}

/// Comandos que nunca recebem um link repassado: vazios, o KeyTune, outros roteadores de links e o Internet Explorer.
fn is_forbidden_browser(command: &str) -> bool {
    if command.trim().is_empty() {
        return true;
    }
    let lower = command.to_lowercase();
    let program = executable_of(command).replace('/', "\\").to_lowercase();
    let name = program.rsplit('\\').next().unwrap_or_default();
    let routers = ["accessible reels", "accessible-reels", "accessiblereels"];
    name == format!("{APP_TITLE}.exe").to_lowercase()
        || name == "iexplore.exe"
        || routers.iter().any(|marker| lower.contains(marker))
}

/// A página do KeyTune em Configurações > Aplicativos padrão.
fn default_apps_uri(registered_name: &str, machine: bool) -> String {
    let parameter = if machine { "registeredAppMachine" } else { "registeredAppUser" };
    format!("ms-settings:defaultapps?{parameter}={}", keytune_net::http::encode(registered_name))
}

fn portable() -> bool {
    keytune_core::paths::portable_dir().is_some()
}

fn program() -> Option<String> {
    std::env::current_exe().ok().map(|path| path.to_string_lossy().into_owned())
}

/// Os navegadores instalados: o nome que a pessoa vê, sem o KeyTune nem o Internet Explorer.
pub fn registered_browsers() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (name, command) in platform::browsers() {
        if !is_forbidden_browser(&command) && !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

/// O comando do navegador que a pessoa escolheu, para onde vão os links que não são do YouTube.
#[allow(dead_code)]
pub fn browser_command(name: &str) -> Option<String> {
    platform::browsers()
        .into_iter()
        .find(|(shown, command)| shown == name && !is_forbidden_browser(command))
        .map(|(_, command)| command)
}

/// O que vai para o registro, para os testes conferirem sem mexer nele.
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub values: Vec<(String, String)>,
}

fn entry(key: impl Into<String>, default: impl Into<String>) -> Entry {
    Entry { key: key.into(), values: vec![(String::new(), default.into())] }
}

fn with(mut entry: Entry, name: &str, value: &str) -> Entry {
    entry.values.push((name.to_owned(), value.to_owned()));
    entry
}

fn enqueue_entries(key: &str, command: &str) -> [Entry; 2] {
    let label = tr!("Adicionar à playlist do {app}", app = APP_TITLE);
    [with(entry(key, label), "MultiSelectModel", "Player"), entry(format!(r"{key}\command"), command)]
}

/// As chaves do menu de contexto e do Abrir com, de cada tipo de arquivo.
fn association_entries(program: &str, portable: bool) -> Vec<Entry> {
    let (prog_id, verb) = association_names(portable);
    let prog_key = format!(r"{CLASSES}\{prog_id}");
    let mut found = vec![
        entry(prog_key.clone(), tr!("Arquivo de mídia — {app}", app = APP_TITLE)),
        entry(format!(r"{prog_key}\shell\open"), tr!("Abrir no {app}", app = APP_TITLE)),
        entry(format!(r"{prog_key}\shell\open\command"), open_command(program)),
    ];
    found.extend(enqueue_entries(&format!(r"{prog_key}\shell\{verb}"), &enqueue_command(program)));
    for ext in media_extensions() {
        found.extend(enqueue_entries(
            &format!(r"{CLASSES}\SystemFileAssociations\{ext}\shell\{verb}"),
            &enqueue_command(program),
        ));
    }
    found
}

/// As chaves que fazem o KeyTune aparecer como navegador.
fn link_entries(program: &str, portable: bool) -> Vec<Entry> {
    let (prog_id, client, _) = link_handler_names(portable);
    let icon = format!("{program},0");
    let client_key = format!(r"{BROWSERS_KEY}\{client}");
    let description = tr!("Abre links do YouTube e do YouTube Music no {app}.", app = APP_TITLE);
    let mut found = vec![
        with(entry(format!(r"{CLASSES}\{prog_id}"), tr!("Link da web — {app}", app = APP_TITLE)), "URL Protocol", ""),
        entry(format!(r"{CLASSES}\{prog_id}\DefaultIcon"), icon.clone()),
        entry(format!(r"{CLASSES}\{prog_id}\shell\open\command"), open_command(program)),
        entry(client_key.clone(), client.clone()),
        entry(format!(r"{client_key}\DefaultIcon"), icon),
        entry(format!(r"{client_key}\shell\open\command"), format!("\"{program}\"")),
    ];
    for capabilities in capabilities_paths(&client, portable) {
        found.push(Entry {
            key: capabilities.clone(),
            values: vec![
                ("ApplicationName".into(), client.clone()),
                ("ApplicationDescription".into(), description.clone()),
            ],
        });
        let schemes = ["http", "https"].map(|scheme| (scheme.to_owned(), prog_id.clone())).to_vec();
        found.push(Entry { key: format!(r"{capabilities}\URLAssociations"), values: schemes });
    }
    found
}

/// Onde ficam as capacidades; a primeira é a que o RegisteredApplications aponta.
///
/// O instalador aponta `RegisteredApplications\KeyTune` para `Software\KeyTune\Capabilities`;
/// reescrever esse valor tiraria os tipos de arquivo da página de aplicativos padrão,
/// por isso a cópia instalada põe os links ali.
fn capabilities_paths(client: &str, portable: bool) -> Vec<String> {
    let browser = format!(r"{BROWSERS_KEY}\{client}\Capabilities");
    if portable { vec![browser] } else { vec![format!(r"Software\{APP_TITLE}\Capabilities"), browser] }
}

impl App {
    fn registry_message(&self, parent: &dyn WxWidget, title: &str, text: &str) {
        dialogs::warn(parent, title, text);
    }

    /// No modo portátil, avisa que a associação grava no Windows deste computador.
    fn confirm_registry_change(&self, parent: &dyn WxWidget) -> bool {
        if !portable() {
            return true;
        }
        let text = tr(
            "No modo portátil, esta opção grava no Windows deste computador, não só na pasta do KeyTune. Deseja continuar?",
        );
        dialogs::confirm(parent, &tr("Associação de arquivos"), &text)
    }

    fn open_default_apps(&self, parent: &dyn WxWidget, uri: &str) {
        if platform::open_uri(uri) {
            return;
        }
        let text = format!(
            "{}\n\n{}",
            tr("Não foi possível abrir as configurações do Windows."),
            tr("Abra manualmente: Configurações > Aplicativos > Aplicativos padrão.")
        );
        dialogs::warn(parent, &tr("Aplicativos padrão"), &text);
    }

    pub fn register_associations(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Associação de arquivos");
        if !self.confirm_registry_change(parent) {
            return;
        }
        let portable = portable();
        let done = program().is_some_and(|program| {
            platform::register(
                &association_entries(&program, portable),
                &all_extensions(),
                &association_names(portable).0,
            )
        });
        if !done {
            self.registry_message(parent, &title, &tr("Não foi possível registrar as associações de arquivo."));
            return;
        }
        let text = format!(
            "{}\n\n{}",
            tr("Associações registradas com sucesso."),
            tr(
                "Para definir o KeyTune como player padrão, abra as configurações de Aplicativos padrão do Windows. Deseja abri-las agora?"
            )
        );
        if dialogs::confirm(parent, &title, &text) {
            self.open_default_apps(parent, "ms-settings:defaultapps");
        }
    }

    pub fn unregister_associations(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Associação de arquivos");
        if !self.confirm_registry_change(parent) {
            return;
        }
        let portable = portable();
        let (prog_id, verb) = association_names(portable);
        let done = program().is_some_and(|program| {
            platform::unregister_files(&program, &prog_id, &verb, &all_extensions(), &media_extensions(), portable)
        });
        let text = if done {
            tr("Associações removidas.")
        } else {
            tr("Não foi possível remover as associações de arquivo.")
        };
        dialogs::warn(parent, &title, &text);
    }

    pub fn set_default_browser(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Links do YouTube");
        let portable = portable();
        let (prog_id, _, registered) = link_handler_names(portable);
        if !platform::owns_link_handler(&prog_id, program().as_deref()) {
            if !self.confirm_registry_change(parent) {
                return;
            }
            let entries = program().map(|program| link_entries(&program, portable));
            let registered_ok = entries.is_some_and(|entries| {
                platform::register_links(
                    &entries,
                    &registered,
                    &capabilities_paths(&link_handler_names(portable).1, portable)[0],
                )
            });
            if !registered_ok {
                self.registry_message(parent, &title, &tr("Não foi possível registrar o KeyTune como navegador."));
                return;
            }
        }
        let text = format!(
            "{}\n\n{}",
            tr(
                "O Windows não deixa um programa abrir só os links de um site. Por isso o KeyTune entra como navegador: ele toca os links do YouTube e do YouTube Music e manda todos os outros para o navegador escolhido acima."
            ),
            tr("Nas configurações que vão abrir, escolha o KeyTune para HTTP e HTTPS. Abrir agora?")
        );
        if dialogs::confirm(parent, &title, &text) {
            self.open_default_apps(parent, &default_apps_uri(&registered, false));
        }
    }

    pub fn unregister_link_handler(self: &Rc<Self>, parent: &dyn WxWidget) {
        let title = tr("Links do YouTube");
        if !self.confirm_registry_change(parent) {
            return;
        }
        let portable = portable();
        let (prog_id, client, registered) = link_handler_names(portable);
        let capabilities = capabilities_paths(&client, portable);
        let done =
            platform::unregister_links(&prog_id, &client, &registered, &capabilities, portable, program().as_deref());
        if done {
            let text = format!(
                "{}\n\n{}",
                tr("O KeyTune saiu da lista de navegadores."),
                tr("Se ele era o navegador padrão, escolha outro em Configurações > Aplicativos > Aplicativos padrão.")
            );
            dialogs::warn(parent, &title, &text);
        } else {
            self.registry_message(parent, &title, &tr("Não foi possível remover o registro de navegador."));
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_NONE, REG_OPTION_NON_VOLATILE, REG_SZ,
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW,
    };

    use super::{BROWSERS_KEY, Entry, REGISTERED_APPLICATIONS, enqueue_command, executable_of, open_command};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn check(status: u32) -> Result<(), u32> {
        if status == 0 { Ok(()) } else { Err(status) }
    }

    /// Uma chave aberta, que fecha ao sair de cena.
    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: a chave foi aberta por `Key` e só fecha aqui.
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn create(subkey: &str) -> Result<Key, u32> {
        let mut key: HKEY = null_mut();
        // SAFETY: os ponteiros apontam para dados vivos durante a chamada.
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(subkey).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                null(),
                &mut key,
                null_mut(),
            )
        };
        check(status).map(|()| Key(key))
    }

    fn open(root: HKEY, subkey: &str, access: u32) -> Option<Key> {
        let mut key: HKEY = null_mut();
        // SAFETY: os ponteiros apontam para dados vivos durante a chamada.
        let status = unsafe { RegOpenKeyExW(root, wide(subkey).as_ptr(), 0, access, &mut key) };
        (status == 0).then_some(Key(key))
    }

    fn set_string(key: &Key, name: &str, value: &str) -> Result<(), u32> {
        let data = wide(value);
        // SAFETY: `data` vive durante a chamada e o tamanho é o dela em bytes.
        let status = unsafe {
            RegSetValueExW(key.0, wide(name).as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32)
        };
        check(status)
    }

    fn string_value(root: HKEY, subkey: &str, name: &str) -> Option<String> {
        let key = open(root, subkey, KEY_READ)?;
        let (mut kind, mut size) = (0u32, 0u32);
        // SAFETY: a primeira chamada só mede o valor.
        let status = unsafe { RegQueryValueExW(key.0, wide(name).as_ptr(), null(), &mut kind, null_mut(), &mut size) };
        if status != 0 || kind != REG_SZ || size == 0 {
            return None;
        }
        let mut data = vec![0u16; size as usize / 2 + 1];
        let mut size = (data.len() * 2) as u32;
        // SAFETY: `data` tem o espaço que `size` diz.
        let status = unsafe {
            RegQueryValueExW(key.0, wide(name).as_ptr(), null(), &mut kind, data.as_mut_ptr().cast(), &mut size)
        };
        if status != 0 {
            return None;
        }
        let length = (size as usize / 2).min(data.len());
        let text = String::from_utf16_lossy(&data[..length]);
        let text = text.trim_end_matches('\0').to_owned();
        (!text.is_empty()).then_some(text)
    }

    fn subkeys(root: HKEY, subkey: &str) -> Vec<String> {
        let Some(key) = open(root, subkey, KEY_READ) else { return Vec::new() };
        let mut found = Vec::new();
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            // SAFETY: `name` tem o espaço que `length` diz.
            let status = unsafe {
                RegEnumKeyExW(key.0, index, name.as_mut_ptr(), &mut length, null(), null_mut(), null_mut(), null_mut())
            };
            if status != 0 {
                break;
            }
            found.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        found
    }

    /// Apaga a chave e tudo o que há dentro. O que não existe já está apagado.
    fn delete_tree(subkey: &str) -> Result<(), u32> {
        // SAFETY: o ponteiro aponta para dados vivos durante a chamada.
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(subkey).as_ptr()) };
        if status == 2 { Ok(()) } else { check(status) }
    }

    fn delete_value(subkey: &str, name: &str) -> Result<(), u32> {
        let Some(key) = open(HKEY_CURRENT_USER, subkey, KEY_WRITE) else { return Ok(()) };
        // SAFETY: o ponteiro aponta para dados vivos durante a chamada.
        let status = unsafe { RegDeleteValueW(key.0, wide(name).as_ptr()) };
        if status == 2 { Ok(()) } else { check(status) }
    }

    fn write(entries: &[Entry]) -> Result<(), u32> {
        for entry in entries {
            let key = create(&entry.key)?;
            for (name, value) in &entry.values {
                set_string(&key, name, value)?;
            }
        }
        Ok(())
    }

    fn owns(subkey: &str, command: &str) -> bool {
        string_value(HKEY_CURRENT_USER, &format!(r"{subkey}\command"), "")
            .is_some_and(|found| found.eq_ignore_ascii_case(command))
    }

    fn notify_shell() {
        use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
        // SAFETY: sem itens, a chamada só avisa o Explorador de que as associações mudaram.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
    }

    pub fn register(entries: &[Entry], extensions: &[String], prog_id: &str) -> bool {
        let run = || -> Result<(), u32> {
            // O verbo é o mesmo nos dois lugares, para aparecer uma vez só.
            let prog_key = entries.first().map(|entry| entry.key.clone()).unwrap_or_default();
            delete_tree(&format!(r"{prog_key}\shell\enqueue"))?;
            write(entries)?;
            for ext in extensions {
                let key = create(&format!(r"{}\{ext}\OpenWithProgids", super::CLASSES))?;
                // SAFETY: valor vazio do tipo REG_NONE, sem dados.
                let status = unsafe { RegSetValueExW(key.0, wide(prog_id).as_ptr(), 0, REG_NONE, null(), 0) };
                check(status)?;
            }
            Ok(())
        };
        let done = run().is_ok();
        notify_shell();
        done
    }

    pub fn unregister_files(
        program: &str,
        prog_id: &str,
        verb: &str,
        all: &[String],
        media: &[String],
        _portable: bool,
    ) -> bool {
        let run = || -> Result<(), u32> {
            let prog_key = format!(r"{}\{prog_id}", super::CLASSES);
            if owns(&format!(r"{prog_key}\shell\open"), &open_command(program)) {
                for ext in all {
                    delete_value(&format!(r"{}\{ext}\OpenWithProgids", super::CLASSES), prog_id)?;
                }
                delete_tree(&prog_key)?;
            }
            for ext in media {
                let verb_key = format!(r"{}\SystemFileAssociations\{ext}\shell\{verb}", super::CLASSES);
                if owns(&verb_key, &enqueue_command(program)) {
                    delete_tree(&verb_key)?;
                }
            }
            Ok(())
        };
        let done = run().is_ok();
        notify_shell();
        done
    }

    pub fn owns_link_handler(prog_id: &str, program: Option<&str>) -> bool {
        program
            .is_some_and(|program| owns(&format!(r"{}\{prog_id}\shell\open", super::CLASSES), &open_command(program)))
    }

    pub fn register_links(entries: &[Entry], registered_name: &str, capabilities: &str) -> bool {
        let run = || -> Result<(), u32> {
            write(entries)?;
            let key = create(REGISTERED_APPLICATIONS)?;
            set_string(&key, registered_name, capabilities)
        };
        let done = run().is_ok();
        notify_shell();
        done
    }

    pub fn unregister_links(
        prog_id: &str,
        client: &str,
        registered_name: &str,
        capabilities: &[String],
        portable: bool,
        program: Option<&str>,
    ) -> bool {
        let Some(program) = program else { return false };
        let run = || -> Result<(), u32> {
            let prog_key = format!(r"{}\{prog_id}", super::CLASSES);
            if !owns(&format!(r"{prog_key}\shell\open"), &open_command(program)) {
                return Ok(());
            }
            delete_tree(&prog_key)?;
            delete_tree(&format!(r"{BROWSERS_KEY}\{client}"))?;
            if !portable && let Some(installed) = capabilities.first() {
                delete_tree(&format!(r"{installed}\URLAssociations"))?;
            }
            // O instalador é dono do RegisteredApplications da cópia instalada.
            let installed =
                string_value(HKEY_CURRENT_USER, &format!(r"Software\{}", super::APP_TITLE), "InstallDir").is_some();
            if portable || !installed {
                delete_value(REGISTERED_APPLICATIONS, registered_name)?;
            }
            Ok(())
        };
        let done = run().is_ok();
        notify_shell();
        done
    }

    /// Os navegadores do Windows: o nome que a pessoa vê e o comando que os abre.
    pub fn browsers() -> Vec<(String, String)> {
        let mut found = Vec::new();
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            for name in subkeys(root, BROWSERS_KEY) {
                let base = format!(r"{BROWSERS_KEY}\{name}");
                let command = string_value(root, &format!(r"{base}\shell\open\command"), "").unwrap_or_default();
                let shown = string_value(root, &base, "").unwrap_or_else(|| name.clone());
                if !found.iter().any(|(known, _)| *known == shown) {
                    found.push((shown, command));
                }
            }
        }
        // Só o nome importa para quem escolhe; o comando serve a quem repassa o link.
        found.retain(|(_, command)| !executable_of(command).is_empty());
        found
    }

    /// Abre um endereço do Windows, como as configurações de aplicativos padrão.
    pub fn open_uri(uri: &str) -> bool {
        std::process::Command::new("cmd").args(["/c", "start", "", uri]).spawn().is_ok()
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Entry;

    pub fn register(_: &[Entry], _: &[String], _: &str) -> bool {
        false
    }

    pub fn unregister_files(_: &str, _: &str, _: &str, _: &[String], _: &[String], _: bool) -> bool {
        false
    }

    pub fn owns_link_handler(_: &str, _: Option<&str>) -> bool {
        false
    }

    pub fn register_links(_: &[Entry], _: &str, _: &str) -> bool {
        false
    }

    pub fn unregister_links(_: &str, _: &str, _: &str, _: &[String], _: bool, _: Option<&str>) -> bool {
        false
    }

    pub fn browsers() -> Vec<(String, String)> {
        Vec::new()
    }

    pub fn open_uri(_: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_python_version() {
        assert_eq!(association_names(false), ("KeyTune.MediaFile".to_owned(), "KeyTune.enqueue".to_owned()));
        assert_eq!(association_names(true).0, "KeyTune.Portable.MediaFile");
        assert_eq!(link_handler_names(false).0, "KeyTuneURL");
        assert_eq!(link_handler_names(true).1, "KeyTune Portable");
    }

    #[test]
    fn commands_quote_the_program() {
        assert_eq!(open_command("C:\\a b\\KeyTune.exe"), "\"C:\\a b\\KeyTune.exe\" \"%1\"");
        assert_eq!(enqueue_command("K.exe"), "\"K.exe\" --enqueue \"%1\"");
    }

    #[test]
    fn the_program_is_found_in_a_registry_command() {
        assert_eq!(
            executable_of("\"C:\\Program Files\\Navegador\\n.exe\" --url \"%1\""),
            "C:\\Program Files\\Navegador\\n.exe"
        );
        assert_eq!(executable_of("C:\\Programas\\n.exe -x"), "C:\\Programas\\n.exe");
        assert_eq!(executable_of("  "), "");
    }

    #[test]
    fn browsers_that_must_not_receive_links_are_refused() {
        assert!(is_forbidden_browser(""));
        assert!(is_forbidden_browser("\"C:\\KeyTune\\KeyTune.exe\" \"%1\""));
        assert!(is_forbidden_browser("C:\\Arquivos\\Internet Explorer\\iexplore.exe -nohome"));
        assert!(is_forbidden_browser("\"C:\\Accessible Reels\\app.exe\""));
        assert!(!is_forbidden_browser("\"C:\\Firefox\\firefox.exe\" -osint -url \"%1\""));
    }

    #[test]
    fn the_context_menu_covers_every_media_type() {
        let entries = association_entries("K.exe", false);
        let verbs = entries
            .iter()
            .filter(|entry| entry.key.contains(r"\shell\KeyTune.enqueue") && !entry.key.ends_with("command"));
        assert_eq!(verbs.count(), media_extensions().len() + 1);
        assert!(media_extensions().contains(&".mp3".to_owned()) && !media_extensions().contains(&".m3u".to_owned()));
        assert!(all_extensions().contains(&".m3u8".to_owned()));
        let opens = entries.iter().find(|entry| entry.key.ends_with(r"MediaFile\shell\open\command")).expect("abrir");
        assert_eq!(opens.values[0].1, "\"K.exe\" \"%1\"");
    }

    #[test]
    fn links_are_listed_as_a_browser() {
        let entries = link_entries("K.exe", false);
        let schemes = entries.iter().find(|entry| entry.key.ends_with("URLAssociations")).expect("esquemas");
        assert_eq!(
            schemes.values,
            [("http".to_owned(), "KeyTuneURL".to_owned()), ("https".to_owned(), "KeyTuneURL".to_owned())]
        );
        assert_eq!(capabilities_paths("KeyTune", false).len(), 2);
        assert_eq!(capabilities_paths("KeyTune Portable", true).len(), 1);
        assert_eq!(
            default_apps_uri("KeyTune Portable", false),
            "ms-settings:defaultapps?registeredAppUser=KeyTune%20Portable"
        );
    }
}
