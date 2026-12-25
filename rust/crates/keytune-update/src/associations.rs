//! Associações de arquivos e de links do Windows (`file_associations.py`).
//!
//! Registra o programa como "Abrir com" das mídias e das playlists, com o verbo
//! "Adicionar à playlist" do Explorer, e como navegador para os links `http` e
//! `https`. Tudo vai para as chaves do usuário (HKCU), pelo `Registry` que vier de
//! fora: os testes usam o registro de mentira.
//!
//! Nada chama isto ao iniciar. Quem pergunta e decide é a tela de Preferências; na
//! versão portátil ela pede licença antes, porque as chaves são do Windows deste
//! computador, não da pasta do programa.

use keytune_core::constants::{APP_TITLE, AUDIO_EXTENSIONS, VIDEO_EXTENSIONS};
use keytune_core::tr;

use crate::links::{BROWSERS_KEY, link_handler_names};
use crate::registry::{Registry, Root};

const CLASSES: &str = r"Software\Classes";
const REGISTERED_APPLICATIONS: &str = r"Software\RegisteredApplications";
const URL_SCHEMES: [&str; 2] = ["http", "https"];
const PLAYLIST_EXTENSIONS: [&str; 2] = [".m3u", ".m3u8"];

/// Quem está registrando: o programa em uso e se é a cópia portátil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// O caminho do `KeyTune.exe`.
    pub executable: String,
    pub portable: bool,
}

impl Identity {
    pub fn current() -> Self {
        let executable = std::env::current_exe().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
        Self { executable, portable: keytune_core::paths::portable_dir().is_some() }
    }

    /// `"C:\...\KeyTune.exe"`: o começo de todo comando.
    fn lead(&self) -> String {
        format!("\"{}\"", self.executable)
    }

    fn open_command(&self) -> String {
        format!("{} \"%1\"", self.lead())
    }

    fn enqueue_command(&self) -> String {
        format!("{} --enqueue \"%1\"", self.lead())
    }

    /// O ProgId dos arquivos e o nome do verbo. A cópia portátil usa nomes próprios,
    /// para não apagar nem sobrescrever o registro de uma cópia instalada.
    fn names(&self) -> (String, String) {
        let prefix = if self.portable { format!("{APP_TITLE}.Portable") } else { APP_TITLE.to_owned() };
        (format!("{prefix}.MediaFile"), format!("{prefix}.enqueue"))
    }

    fn icon(&self) -> String {
        format!("{},0", self.executable)
    }
}

/// As extensões com ponto, em ordem: as mídias e as playlists.
pub(crate) fn media_extensions() -> Vec<String> {
    let mut extensions: Vec<String> =
        AUDIO_EXTENSIONS.iter().chain(VIDEO_EXTENSIONS.iter()).map(|extension| format!(".{extension}")).collect();
    extensions.sort();
    extensions
}

pub(crate) fn all_extensions() -> Vec<String> {
    let mut extensions = media_extensions();
    extensions.extend(PLAYLIST_EXTENSIONS.iter().map(|extension| (*extension).to_owned()));
    extensions.sort();
    extensions
}

fn extension_verb(extension: &str, verb: &str) -> String {
    format!(r"{CLASSES}\SystemFileAssociations\{extension}\shell\{verb}")
}

fn write_enqueue_verb(registry: &dyn Registry, key: &str, command: &str) -> std::io::Result<()> {
    registry.set_string(key, "", &tr!("Adicionar à playlist do {app}", app = APP_TITLE))?;
    registry.set_string(key, "MultiSelectModel", "Player")?;
    registry.set_string(&format!(r"{key}\command"), "", command)
}

/// O comando gravado em `<chave>\command` é o deste programa?
fn owns_command(registry: &dyn Registry, verb_key: &str, command: &str) -> bool {
    registry
        .get_string(Root::CurrentUser, &format!(r"{verb_key}\command"), "")
        .is_some_and(|registered| registered.to_lowercase() == command.to_lowercase())
}

/// Registra o programa como "Abrir com" das mídias e das playlists. `false` se o
/// Windows recusou alguma gravação.
pub fn register_file_associations(registry: &dyn Registry, identity: &Identity) -> bool {
    let write = || -> std::io::Result<()> {
        let (prog_id, verb) = identity.names();
        let prog_key = format!(r"{CLASSES}\{prog_id}");
        registry.set_string(&prog_key, "", &tr!("Arquivo de mídia — {app}", app = APP_TITLE))?;
        registry.set_string(&format!(r"{prog_key}\shell\open"), "", &tr!("Abrir no {app}", app = APP_TITLE))?;
        registry.set_string(&format!(r"{prog_key}\shell\open\command"), "", &identity.open_command())?;
        // O verbo de nome antigo sai, para ele aparecer uma vez só.
        registry.delete_tree(&format!(r"{prog_key}\shell\enqueue"))?;
        let enqueue = identity.enqueue_command();
        write_enqueue_verb(registry, &format!(r"{prog_key}\shell\{verb}"), &enqueue)?;
        for extension in all_extensions() {
            registry.set_none(&format!(r"{CLASSES}\{extension}\OpenWithProgids"), &prog_id)?;
        }
        for extension in media_extensions() {
            write_enqueue_verb(registry, &extension_verb(&extension, &verb), &enqueue)?;
        }
        Ok(())
    };
    let done = write().is_ok();
    if done {
        registry.associations_changed();
    }
    done
}

/// Tira só o que aponta para este programa: outra cópia (ou outro player) fica como está.
pub fn unregister_file_associations(registry: &dyn Registry, identity: &Identity) -> bool {
    let remove = || -> std::io::Result<()> {
        let (prog_id, verb) = identity.names();
        let prog_key = format!(r"{CLASSES}\{prog_id}");
        if owns_command(registry, &format!(r"{prog_key}\shell\open"), &identity.open_command()) {
            for extension in all_extensions() {
                registry.delete_value(&format!(r"{CLASSES}\{extension}\OpenWithProgids"), &prog_id)?;
            }
            registry.delete_tree(&prog_key)?;
        }
        let enqueue = identity.enqueue_command();
        for extension in media_extensions() {
            let verb_key = extension_verb(&extension, &verb);
            if owns_command(registry, &verb_key, &enqueue) {
                registry.delete_tree(&verb_key)?;
            }
        }
        Ok(())
    };
    let done = remove().is_ok();
    if done {
        registry.associations_changed();
    }
    done
}

/// Esta cópia é a dona do ProgId dos arquivos?
pub fn are_associations_registered(registry: &dyn Registry, identity: &Identity) -> bool {
    let (prog_id, _) = identity.names();
    owns_command(registry, &format!(r"{CLASSES}\{prog_id}\shell\open"), &identity.open_command())
}

fn installed_capabilities() -> String {
    format!(r"Software\{APP_TITLE}\Capabilities")
}

/// Onde vão as `URLAssociations`. A primeira é a que o `RegisteredApplications` aponta.
///
/// O instalador aponta `RegisteredApplications\KeyTune` para `Software\KeyTune\Capabilities`.
/// Reescrever esse valor tiraria os tipos de arquivo da página de aplicativos padrão,
/// então a cópia instalada põe os links ali também.
fn link_capabilities_paths(client: &str, portable: bool) -> Vec<String> {
    let browser = format!(r"{BROWSERS_KEY}\{client}\Capabilities");
    if portable { vec![browser] } else { vec![installed_capabilities(), browser] }
}

/// Lista o programa como navegador para links `http` e `https`.
///
/// Ele só vira o padrão quando a pessoa o escolhe em Configurações > Aplicativos padrão.
pub fn register_link_handler(registry: &dyn Registry, identity: &Identity) -> bool {
    let write = || -> std::io::Result<()> {
        let (prog_id, client, registered_name) = link_handler_names(identity.portable);
        let capabilities = link_capabilities_paths(&client, identity.portable);
        let prog_key = format!(r"{CLASSES}\{prog_id}");
        registry.set_string(&prog_key, "", &tr!("Link da web — {app}", app = APP_TITLE))?;
        registry.set_string(&prog_key, "URL Protocol", "")?;
        registry.set_string(&format!(r"{prog_key}\DefaultIcon"), "", &identity.icon())?;
        registry.set_string(&format!(r"{prog_key}\shell\open\command"), "", &identity.open_command())?;

        let client_key = format!(r"{BROWSERS_KEY}\{client}");
        registry.set_string(&client_key, "", &client)?;
        registry.set_string(&format!(r"{client_key}\DefaultIcon"), "", &identity.icon())?;
        registry.set_string(&format!(r"{client_key}\shell\open\command"), "", &identity.lead())?;
        let description = tr!("Abre links do YouTube e do YouTube Music no {app}.", app = APP_TITLE);
        for path in &capabilities {
            registry.set_string(path, "ApplicationName", &client)?;
            registry.set_string(path, "ApplicationDescription", &description)?;
            for scheme in URL_SCHEMES {
                registry.set_string(&format!(r"{path}\URLAssociations"), scheme, &prog_id)?;
            }
        }
        registry.set_string(REGISTERED_APPLICATIONS, &registered_name, &capabilities[0])
    };
    let done = write().is_ok();
    if done {
        registry.associations_changed();
    }
    done
}

/// Tira o registro de navegador, se for desta cópia.
pub fn unregister_link_handler(registry: &dyn Registry, identity: &Identity) -> bool {
    let remove = || -> std::io::Result<()> {
        let (prog_id, client, registered_name) = link_handler_names(identity.portable);
        let prog_key = format!(r"{CLASSES}\{prog_id}");
        if !owns_command(registry, &format!(r"{prog_key}\shell\open"), &identity.open_command()) {
            return Ok(());
        }
        registry.delete_tree(&prog_key)?;
        registry.delete_tree(&format!(r"{BROWSERS_KEY}\{client}"))?;
        if !identity.portable {
            registry.delete_tree(&format!(r"{}\URLAssociations", installed_capabilities()))?;
        }
        // Numa cópia instalada, o `RegisteredApplications` é do instalador.
        if identity.portable || !has_user_install_marker(registry) {
            registry.delete_value(REGISTERED_APPLICATIONS, &registered_name)?;
        }
        Ok(())
    };
    let done = remove().is_ok();
    if done {
        registry.associations_changed();
    }
    done
}

/// Esta cópia é a dona do ProgId dos links?
pub fn is_link_handler_registered(registry: &dyn Registry, identity: &Identity) -> bool {
    let (prog_id, _, _) = link_handler_names(identity.portable);
    owns_command(registry, &format!(r"{CLASSES}\{prog_id}\shell\open"), &identity.open_command())
}

fn has_user_install_marker(registry: &dyn Registry) -> bool {
    registry.get_string(Root::CurrentUser, &format!(r"Software\{APP_TITLE}"), "InstallDir").is_some()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::registry::fake::Memory;

    const INSTALLED: &str = r"C:\Program Files\KeyTune\KeyTune.exe";

    fn installed() -> Identity {
        Identity { executable: INSTALLED.into(), portable: false }
    }

    fn portable(executable: &str) -> Identity {
        Identity { executable: executable.into(), portable: true }
    }

    /// Os valores de `Software\Classes\<key>`, com os nomes em minúsculas.
    fn classes(registry: &Memory, key: &str) -> BTreeMap<String, String> {
        registry.values(&format!(r"{CLASSES}\{key}"))
    }

    fn at(registry: &Memory, key: &str, name: &str) -> String {
        registry.values(key).get(name).cloned().unwrap_or_default()
    }

    #[test]
    fn link_handler_lists_the_program_as_a_browser_and_keeps_file_types() {
        let registry = Memory::default();
        let me = installed();
        assert!(register_file_associations(&registry, &me));
        assert!(!is_link_handler_registered(&registry, &me));
        assert!(register_link_handler(&registry, &me));
        assert!(is_link_handler_registered(&registry, &me));

        assert_eq!(classes(&registry, "KeyTuneURL")["url protocol"], "");
        assert_eq!(classes(&registry, r"KeyTuneURL\shell\open\command")[""], format!("\"{INSTALLED}\" \"%1\""));
        let client = r"Software\Clients\StartMenuInternet\KeyTune";
        assert_eq!(at(&registry, &format!(r"{client}\shell\open\command"), ""), format!("\"{INSTALLED}\""));
        let urls: BTreeMap<String, String> =
            [("http", "KeyTuneURL"), ("https", "KeyTuneURL")].map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        assert_eq!(registry.values(&format!(r"{client}\Capabilities\URLAssociations")), urls);
        // O `RegisteredApplications` do instalador segue apontando para as capacidades dele.
        assert_eq!(at(&registry, r"Software\RegisteredApplications", "keytune"), r"Software\KeyTune\Capabilities");
        assert_eq!(at(&registry, r"Software\KeyTune\Capabilities\URLAssociations", "https"), "KeyTuneURL");

        assert!(unregister_link_handler(&registry, &me));
        assert!(!is_link_handler_registered(&registry, &me));
        assert!(!registry.has(client));
        assert!(!registry.has(r"Software\KeyTune\Capabilities\URLAssociations"));
        assert!(are_associations_registered(&registry, &me));
    }

    #[test]
    fn portable_link_handler_has_its_own_names() {
        let registry = Memory::default();
        let me = portable(r"E:\KeyTune\KeyTune.exe");
        assert!(register_link_handler(&registry, &me));
        let capabilities = r"Software\Clients\StartMenuInternet\KeyTune Portable\Capabilities";
        assert_eq!(at(&registry, r"Software\RegisteredApplications", "keytune portable"), capabilities);
        assert_eq!(at(&registry, &format!(r"{capabilities}\URLAssociations"), "http"), "KeyTune.PortableURL");
        assert!(!registry.has(r"Software\KeyTune\Capabilities"));
        assert!(unregister_link_handler(&registry, &me));
        assert!(!registry.values(r"Software\RegisteredApplications").contains_key("keytune portable"));
        assert!(!registry.has(r"Software\Classes\KeyTune.PortableURL"));
    }

    #[test]
    fn installed_link_handler_leaves_registered_applications_to_the_installer() {
        let registry = Memory::default();
        registry.set_string(r"Software\KeyTune", "InstallDir", r"C:\Program Files\KeyTune").unwrap();
        let me = installed();
        assert!(register_link_handler(&registry, &me));
        assert!(unregister_link_handler(&registry, &me));
        assert!(registry.values(r"Software\RegisteredApplications").contains_key("keytune"));
    }

    #[test]
    fn portable_and_installed_progids_and_verbs_are_independent() {
        let registry = Memory::default();
        let installed = installed();
        let copy = portable(r"E:\KeyTune\KeyTune.exe");
        assert!(register_file_associations(&registry, &installed));
        assert!(!are_associations_registered(&registry, &copy));
        assert!(register_file_associations(&registry, &copy));
        assert!(are_associations_registered(&registry, &copy));
        assert_eq!(
            classes(&registry, r"KeyTune.Portable.MediaFile\shell\open\command")[""],
            r#""E:\KeyTune\KeyTune.exe" "%1""#
        );
        let programs: Vec<String> = classes(&registry, r".mp3\OpenWithProgids").into_keys().collect();
        assert_eq!(programs, ["keytune.mediafile", "keytune.portable.mediafile"]);
        assert!(unregister_file_associations(&registry, &copy));
        assert!(!are_associations_registered(&registry, &copy));

        assert!(are_associations_registered(&registry, &installed));
        let programs: Vec<String> = classes(&registry, r".mp3\OpenWithProgids").into_keys().collect();
        assert_eq!(programs, ["keytune.mediafile"]);
        assert!(registry.has(r"software\classes\systemfileassociations\.mp3\shell\keytune.enqueue"));
        assert!(!registry.has(r"software\classes\systemfileassociations\.mp3\shell\keytune.portable.enqueue"));
    }

    #[test]
    fn unregistration_checks_which_portable_copy_owns_the_commands() {
        let registry = Memory::default();
        let first = portable(r"E:\First\KeyTune.exe");
        let second = portable(r"F:\Second\KeyTune.exe");
        assert!(register_file_associations(&registry, &first));
        assert!(register_file_associations(&registry, &second));
        assert!(!are_associations_registered(&registry, &first));
        assert!(unregister_file_associations(&registry, &first));
        // O Windows não distingue maiúsculas: a mesma pasta escrita de outro jeito é a mesma cópia.
        let same_copy = portable(r"f:\second\KEYTUNE.EXE");
        assert!(are_associations_registered(&registry, &same_copy));
        let key = r"SystemFileAssociations\.mp3\shell\KeyTune.Portable.enqueue\command";
        assert_eq!(classes(&registry, key)[""], r#""F:\Second\KeyTune.exe" --enqueue "%1""#);
        assert!(unregister_file_associations(&registry, &same_copy));
        assert!(classes(&registry, r".mp3\OpenWithProgids").is_empty());
        assert!(!registry.has(&format!(r"{CLASSES}\{key}")));
    }

    #[test]
    fn media_extensions_get_the_verb_and_playlists_only_open_with() {
        let registry = Memory::default();
        let unrelated = r"Software\Classes\SystemFileAssociations\.mp3\shell\OtherPlayer.Convert";
        registry.set_string(unrelated, "", "Convert").unwrap();
        let me = installed();
        assert!(register_file_associations(&registry, &me));

        for extension in media_extensions() {
            let verb = format!(r"SystemFileAssociations\{extension}\shell\KeyTune.enqueue");
            let expected: BTreeMap<String, String> =
                [("", "Adicionar à playlist do KeyTune"), ("multiselectmodel", "Player")]
                    .map(|(a, b)| (a.to_owned(), b.to_owned()))
                    .into();
            assert_eq!(classes(&registry, &verb), expected, "{extension}");
            assert_eq!(
                classes(&registry, &format!(r"{verb}\command"))[""],
                format!("\"{INSTALLED}\" --enqueue \"%1\"")
            );
        }
        assert_eq!(classes(&registry, r"KeyTune.MediaFile\shell\KeyTune.enqueue")["multiselectmodel"], "Player");
        for extension in PLAYLIST_EXTENSIONS {
            assert!(classes(&registry, &format!(r"{extension}\OpenWithProgids")).contains_key("keytune.mediafile"));
            assert!(
                !registry.has(&format!(r"software\classes\systemfileassociations\{extension}\shell\keytune.enqueue"))
            );
        }

        assert!(unregister_file_associations(&registry, &me));
        assert!(registry.has(unrelated));
        assert!(!registry.any_key_contains("keytune.enqueue"));
    }

    #[test]
    fn the_old_enqueue_verb_of_the_progid_is_replaced() {
        let registry = Memory::default();
        let me = installed();
        registry.set_string(r"Software\Classes\KeyTune.MediaFile\shell\enqueue", "", "antigo").unwrap();
        assert!(register_file_associations(&registry, &me));
        assert!(!registry.has(r"Software\Classes\KeyTune.MediaFile\shell\enqueue"));
    }

    #[test]
    fn names_follow_the_python_version() {
        assert_eq!(installed().names(), ("KeyTune.MediaFile".to_owned(), "KeyTune.enqueue".to_owned()));
        assert_eq!(portable("K.exe").names().0, "KeyTune.Portable.MediaFile");
        assert_eq!(link_handler_names(false).0, "KeyTuneURL");
        assert_eq!(link_handler_names(true).1, "KeyTune Portable");
    }

    #[test]
    fn commands_quote_the_program() {
        let spaced = Identity { executable: "C:\\a b\\KeyTune.exe".into(), portable: false };
        assert_eq!(spaced.open_command(), "\"C:\\a b\\KeyTune.exe\" \"%1\"");
        assert_eq!(portable("K.exe").enqueue_command(), "\"K.exe\" --enqueue \"%1\"");
    }

    #[test]
    fn the_installed_copy_also_fills_the_capabilities_of_the_installer() {
        assert_eq!(link_capabilities_paths("KeyTune", false).len(), 2);
        assert_eq!(link_capabilities_paths("KeyTune", false)[0], r"Software\KeyTune\Capabilities");
        assert_eq!(link_capabilities_paths("KeyTune Portable", true).len(), 1);
    }

    #[test]
    fn the_context_menu_covers_every_media_type() {
        let registry = Memory::default();
        assert!(register_file_associations(&registry, &installed()));
        let verbs = registry.keys.borrow().keys().filter(|key| key.contains(r"\shell\keytune.enqueue")).count();
        // Dois por tipo de mídia (o verbo e o comando) e dois do ProgId.
        assert_eq!(verbs, (media_extensions().len() + 1) * 2);
        assert!(all_extensions().contains(&".m3u8".to_owned()) && !media_extensions().contains(&".m3u".to_owned()));
    }

    #[test]
    fn all_media_extensions_of_the_player_are_covered() {
        let extensions = media_extensions();
        assert_eq!(extensions.len(), 30);
        assert!(extensions.contains(&".mp3".to_owned()) && extensions.contains(&".m2ts".to_owned()));
        assert!(!extensions.contains(&".m3u".to_owned()));
        assert!(all_extensions().contains(&".m3u8".to_owned()));
    }
}
