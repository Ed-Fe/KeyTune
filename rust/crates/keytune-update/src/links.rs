//! Links abertos por outros programas enquanto o KeyTune é o navegador padrão
//! (`link_router.py`).
//!
//! O Windows não deixa um programa abrir só os links de um site: ou ele recebe todos
//! os `http` e `https`, ou nenhum. Por isso o KeyTune se registra como navegador
//! (`associations::register_link_handler`) e, quando a pessoa o escolhe como padrão,
//! cada link passa por aqui:
//!
//! - vídeo ou playlist do YouTube e do YouTube Music segue para o player, pelo mesmo
//!   caminho de um arquivo aberto pelo Explorador;
//! - qualquer outro link vai para o navegador escolhido nas preferências ou, sem
//!   escolha, para o que era o padrão antes do KeyTune. O processo sai logo, sem
//!   carregar a interface nem o MPV.

use std::path::Path;

use keytune_core::constants::APP_TITLE;
use keytune_core::i18n::tr;
use keytune_core::storage::{read_json, write_json};
use serde_json::{Map, Value, json};

use crate::registry::{Registry, Root};

pub const BROWSERS_KEY: &str = r"Software\Clients\StartMenuInternet";
pub const MAX_URL_LENGTH: usize = 2048;
const STATE_FILE_NAME: &str = "link_router.json";
const SETTINGS_FILE_NAME: &str = "settings.json";
const BROWSER_SETTING_KEY: &str = "link_browser";
const USER_CHOICE: &str = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}\UserChoice";
const FORBIDDEN_EXECUTABLES: [&str; 2] = ["iexplore.exe", "accessible reels.exe"];
/// Outros apps que também se registram como navegador para rotear links. Repassar a
/// eles pode fazer o link ficar indo e voltando entre os dois, então nunca entram.
const OTHER_ROUTER_MARKERS: [&str; 3] = ["accessible reels", "accessible-reels", "accessiblereels"];
const OTHER_ROUTER_PROG_IDS: [&str; 1] = ["accessiblereelsurl"];

/// `(ProgId da URL, nome em StartMenuInternet, nome em RegisteredApplications)`.
///
/// A cópia portátil usa nomes próprios, para não apagar nem sobrescrever o registro
/// de uma cópia instalada no mesmo Windows.
pub fn link_handler_names(portable: bool) -> (String, String, String) {
    if portable {
        (format!("{APP_TITLE}.PortableURL"), format!("{APP_TITLE} Portable"), format!("{APP_TITLE} Portable"))
    } else {
        (format!("{APP_TITLE}URL"), APP_TITLE.to_owned(), APP_TITLE.to_owned())
    }
}

/// Os ProgIds que nunca contam como navegador: os do KeyTune e os de outros roteadores.
fn own_prog_ids() -> Vec<String> {
    let mut own: Vec<String> =
        [false, true].iter().map(|portable| link_handler_names(*portable).0.to_lowercase()).collect();
    own.extend(OTHER_ROUTER_PROG_IDS.iter().map(|id| (*id).to_owned()));
    own
}

/// O primeiro endereço `http(s)` entre os argumentos (sem o nome do programa).
pub fn link_from_arguments(arguments: &[String]) -> Option<String> {
    arguments.iter().find_map(|argument| {
        let text = argument.trim().trim_matches('"');
        let lower = text.to_lowercase();
        let is_web = lower.starts_with("http://") || lower.starts_with("https://");
        (is_web && text.chars().count() <= MAX_URL_LENGTH).then(|| text.to_owned())
    })
}

/// Como o Python `urllib.parse.quote`: só o que é seguro passa, o resto vira `%XX`.
pub fn quote(text: &str, safe: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    for byte in text.bytes() {
        let letter = byte as char;
        if byte.is_ascii_alphanumeric() || "_.-~".contains(letter) || (byte.is_ascii() && safe.contains(letter)) {
            quoted.push(letter);
        } else {
            quoted.push_str(&format!("%{byte:02X}"));
        }
    }
    quoted
}

/// Quanto do endereço passa sem codificar. Fecha aspas e separa argumentos? Isso é codificado.
const URL_SAFE: &str = "!#$&'()*+,/:;=?@[]~%-._";

fn is_url_placeholder(window: &[char]) -> bool {
    matches!(window, ['%', '1' | 'l' | 'L'])
}

/// Preenche o comando `open` do registro com o endereço.
///
/// O comando roda sem shell, mas navegadores como o Firefox põem `%1` entre aspas:
/// tudo o que fecharia a aspa ou separaria argumentos é codificado.
pub fn build_command(template: &str, url: &str) -> String {
    let safe = quote(url, URL_SAFE);
    let template = remove_extra_placeholders(template.trim());
    let chars: Vec<char> = template.chars().collect();
    if !chars.windows(2).any(is_url_placeholder) {
        return format!("{template} \"{safe}\"");
    }
    let mut command = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars.get(index..index + 2).is_some_and(is_url_placeholder) {
            command.push_str(&safe);
            index += 2;
        } else {
            command.push(chars[index]);
            index += 1;
        }
    }
    command
}

/// `\s*%\*` sai do comando: o KeyTune só repassa um endereço.
fn remove_extra_placeholders(template: &str) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut result = String::new();
    let mut index = 0;
    while index < chars.len() {
        let blanks = chars[index..].iter().take_while(|letter| letter.is_whitespace()).count();
        if chars.get(index + blanks) == Some(&'%') && chars.get(index + blanks + 1) == Some(&'*') {
            index += blanks + 2;
        } else {
            result.push(chars[index]);
            index += 1;
        }
    }
    result
}

/// O executável de um comando do registro, com ou sem aspas.
pub fn executable_of(command: &str) -> String {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        return rest.split('"').next().unwrap_or_default().to_owned();
    }
    let lower = command.to_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(".exe") {
        let end = from + found + 4;
        if lower[end..].chars().next().is_none_or(char::is_whitespace) {
            return command[..end].to_owned();
        }
        from = end;
    }
    command.split(' ').next().unwrap_or_default().to_owned()
}

fn base_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase()
}

/// O caminho sem diferença de maiúsculas nem de barras, para comparar executáveis.
fn normalized(path: &str) -> String {
    path.trim().replace('/', "\\").to_lowercase()
}

fn is_own_command(command: &str, own_executable: &str) -> bool {
    let executable = executable_of(command);
    if executable.is_empty() {
        return false;
    }
    base_name(&executable) == format!("{APP_TITLE}.exe").to_lowercase()
        || (!own_executable.is_empty() && normalized(&executable) == normalized(own_executable))
}

/// Comandos que nunca recebem um link repassado: vazios, o KeyTune, outros
/// roteadores de links e o Internet Explorer.
pub fn is_forbidden_browser(command: Option<&str>, own_executable: &str) -> bool {
    let Some(command) = command.filter(|command| !command.trim().is_empty()) else { return true };
    if is_own_command(command, own_executable) {
        return true;
    }
    let lower = command.to_lowercase();
    if OTHER_ROUTER_MARKERS.iter().any(|marker| lower.contains(marker)) {
        return true;
    }
    FORBIDDEN_EXECUTABLES.contains(&base_name(&executable_of(command)).as_str())
}

fn registry_value(registry: &dyn Registry, root: Root, key: &str, name: &str) -> Option<String> {
    registry.get_string(root, key, name).filter(|value| !value.is_empty())
}

/// O ProgId do navegador padrão do usuário para um esquema.
pub fn current_default_prog_id(registry: &dyn Registry, scheme: &str) -> Option<String> {
    registry_value(registry, Root::CurrentUser, &USER_CHOICE.replace("{scheme}", scheme), "ProgId")
}

fn prog_id_command(registry: &dyn Registry, prog_id: &str) -> Option<String> {
    registry_value(registry, Root::ClassesRoot, &format!(r"{prog_id}\shell\open\command"), "")
}

/// Os navegadores instalados: nome visível e comando, sem o KeyTune nem o Internet Explorer.
pub fn registered_browsers(registry: &dyn Registry, own_executable: &str) -> Vec<(String, String)> {
    let mut browsers: Vec<(String, String)> = Vec::new();
    for root in [Root::CurrentUser, Root::LocalMachine] {
        for name in registry.subkeys(root, BROWSERS_KEY) {
            let command = registry_value(registry, root, &format!(r"{BROWSERS_KEY}\{name}\shell\open\command"), "");
            if is_forbidden_browser(command.as_deref(), own_executable) {
                continue;
            }
            let display = registry_value(registry, root, &format!(r"{BROWSERS_KEY}\{name}"), "").unwrap_or(name);
            if !browsers.iter().any(|(known, _)| *known == display) {
                browsers.push((display, command.unwrap_or_default()));
            }
        }
    }
    browsers
}

fn state(storage: &Path) -> Map<String, Value> {
    read_json(&storage.join(STATE_FILE_NAME)).and_then(|value| value.as_object().cloned()).unwrap_or_default()
}

/// O navegador escolhido em Preferências para os outros links, ou vazio (o padrão anterior).
pub fn preferred_browser(storage: &Path) -> String {
    let settings = read_json(&storage.join(SETTINGS_FILE_NAME));
    let value = settings.as_ref().and_then(|settings| settings.get(BROWSER_SETTING_KEY)).and_then(Value::as_str);
    value.unwrap_or_default().trim().to_owned()
}

fn remembered_prog_id(storage: &Path) -> Option<String> {
    state(storage).get("prog_id").and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_owned)
}

/// Guarda o navegador padrão de agora, a menos que seja o próprio KeyTune.
pub fn remember_default_browser(registry: &dyn Registry, storage: &Path) {
    let Some(prog_id) = current_default_prog_id(registry, "https") else { return };
    if own_prog_ids().contains(&prog_id.to_lowercase()) || remembered_prog_id(storage).as_deref() == Some(&prog_id) {
        return;
    }
    let mut state = state(storage);
    state.insert("prog_id".to_owned(), json!(prog_id));
    // Sem gravar, o link ainda é repassado: só se perde o "navegador de antes".
    let _ = write_json(&storage.join(STATE_FILE_NAME), &Value::Object(state));
}

/// Tudo de onde saem os navegadores candidatos, já lido.
#[derive(Debug, Clone, Default)]
pub struct Candidates {
    pub preferred: String,
    pub registered: Vec<(String, String)>,
    pub default_prog_id: Option<String>,
    pub remembered_prog_id: Option<String>,
    /// O comando de um ProgId, se ele tiver um.
    pub prog_commands: Vec<(String, String)>,
}

/// Os comandos a tentar, sem repetir executável: o preferido, o padrão de agora ou o
/// de antes, e os instalados.
pub fn browser_commands(candidates: &Candidates, own_executable: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut commands = Vec::new();
    let mut accept = |command: &str| {
        if is_forbidden_browser(Some(command), own_executable) {
            return false;
        }
        let executable = normalized(&executable_of(command));
        if seen.contains(&executable) {
            return false;
        }
        seen.push(executable);
        commands.push(command.to_owned());
        true
    };
    if !candidates.preferred.is_empty() {
        let chosen =
            candidates.registered.iter().find(|(name, _)| name.to_lowercase() == candidates.preferred.to_lowercase());
        if let Some((_, command)) = chosen {
            accept(command);
        }
    }
    let own = own_prog_ids();
    for prog_id in [&candidates.default_prog_id, &candidates.remembered_prog_id].into_iter().flatten() {
        if own.contains(&prog_id.to_lowercase()) {
            continue;
        }
        if let Some((_, command)) = candidates.prog_commands.iter().find(|(known, _)| known == prog_id) {
            accept(command);
        }
    }
    for (_, command) in &candidates.registered {
        accept(command);
    }
    commands
}

/// Lê do Windows tudo o que `browser_commands` precisa.
pub fn read_candidates(registry: &dyn Registry, storage: &Path, own_executable: &str) -> Candidates {
    let default_prog_id = current_default_prog_id(registry, "https");
    let remembered = remembered_prog_id(storage);
    let prog_commands = [&default_prog_id, &remembered]
        .into_iter()
        .flatten()
        .filter_map(|prog_id| Some((prog_id.clone(), prog_id_command(registry, prog_id)?)))
        .collect();
    Candidates {
        preferred: preferred_browser(storage),
        registered: registered_browsers(registry, own_executable),
        default_prog_id,
        remembered_prog_id: remembered,
        prog_commands,
    }
}

/// O que o Windows deve rodar: o executável e o resto da linha, sem mexer nas aspas.
fn split_command(command: &str) -> (String, String) {
    let executable = executable_of(command);
    let command = command.trim();
    // Com aspas, o executável vem entre elas.
    let skip = executable.len() + if command.starts_with('"') { 2 } else { 0 };
    (executable, command.get(skip..).unwrap_or_default().to_owned())
}

/// Abre o endereço num navegador de verdade. `true` se algum aceitou.
#[cfg(windows)]
pub fn open_in_browser(registry: &dyn Registry, storage: &Path, url: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    const DETACHED: u32 = 0x0000_0008 | 0x0000_0200;
    let own = std::env::current_exe().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let candidates = read_candidates(registry, storage, &own);
    for template in browser_commands(&candidates, &own) {
        let (executable, rest) = split_command(&build_command(&template, url));
        if Command::new(executable).raw_arg(rest).creation_flags(DETACHED).spawn().is_ok() {
            return true;
        }
    }
    false
}

#[cfg(not(windows))]
pub fn open_in_browser(_: &dyn Registry, _: &Path, _: &str) -> bool {
    false
}

/// O que uma abertura faz com um link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Sem link, ou um link do YouTube (que vira um caminho para tocar): segue a abertura normal.
    Continue,
    /// O link já foi entregue a um navegador e o processo deve sair.
    Forwarded,
    /// Nenhum navegador aceitou o link; vale avisar com `no_browser_message`.
    NoBrowser,
}

/// A regra, sem tocar no Windows: quem chama diz o que fazer em cada passo.
pub fn route_with(
    arguments: &[String],
    on_windows: bool,
    remember_default: impl FnOnce(),
    open_in_browser: impl FnOnce(&str) -> bool,
) -> Route {
    if !on_windows {
        return Route::Continue;
    }
    let url = link_from_arguments(arguments);
    remember_default();
    match url {
        Some(url) if !is_youtube_link(&url) => {
            if open_in_browser(&url) {
                Route::Forwarded
            } else {
                Route::NoBrowser
            }
        }
        _ => Route::Continue,
    }
}

/// Decide o que esta abertura faz com um link, no Windows de verdade.
pub fn route_launch(arguments: &[String], storage: &Path) -> Route {
    let registry = crate::registry::system();
    route_with(
        arguments,
        cfg!(windows),
        || remember_default_browser(&registry, storage),
        |url| open_in_browser(&registry, storage, url),
    )
}

pub fn no_browser_message() -> String {
    tr(
        "O KeyTune só abre links do YouTube e não encontrou um navegador para este link. Escolha outro navegador padrão nas configurações do Windows ou em Preferências do KeyTune.",
    )
}

/// A página do KeyTune em Configurações > Aplicativos padrão.
pub fn default_apps_uri(portable: bool, install_mode: Option<&str>) -> String {
    let (_, _, registered_name) = link_handler_names(portable);
    let machine = !portable && install_mode == Some("machine");
    let parameter = if machine { "registeredAppMachine" } else { "registeredAppUser" };
    format!("ms-settings:defaultapps?{parameter}={}", quote(&registered_name, "/"))
}

const YOUTUBE_HOSTS: [&str; 3] = ["youtube.com", "www.youtube.com", "m.youtube.com"];
const YOUTUBE_MUSIC_HOST: &str = "music.youtube.com";
const YOUTUBE_SHORT_HOST: &str = "youtu.be";
const VIDEO_PATH_PREFIXES: [&str; 4] = ["shorts", "live", "embed", "v"];

fn is_video_id(text: &str) -> bool {
    text.len() == 11 && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn is_playlist_id(text: &str) -> bool {
    text.len() >= 2 && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// O valor do primeiro parâmetro `name` que combina com `valid`.
fn query_value<'a>(query: &'a str, name: &str, valid: fn(&str) -> bool) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter(|(key, _)| *key == name)
        .map(|(_, value)| value.trim())
        .find(|value| valid(value))
}

/// Vídeo ou playlist do YouTube e do YouTube Music (`youtube_links.is_youtube_link`).
///
/// Só contam os endereços que o KeyTune toca: `watch`, `youtu.be`, `shorts`, `live`,
/// `embed` e playlist. Canais, buscas e a página inicial ficam no navegador.
pub fn is_youtube_link(url: &str) -> bool {
    let text = url.trim();
    let Some((scheme, rest)) = text.split_once("://") else { return false };
    if !["http", "https"].contains(&scheme.to_lowercase().as_str()) {
        return false;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, after) = rest.split_at(end);
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default().to_lowercase();
    let host = host.trim_end_matches('.');
    let after = after.split('#').next().unwrap_or_default();
    let (path, query) = after.split_once('?').unwrap_or((after, ""));
    let segments: Vec<&str> = path.split('/').filter(|segment| !segment.is_empty()).collect();
    let playlist = query_value(query, "list", is_playlist_id);

    if host == YOUTUBE_SHORT_HOST {
        return segments.first().is_some_and(|segment| is_video_id(segment));
    }
    if host != YOUTUBE_MUSIC_HOST && !YOUTUBE_HOSTS.contains(&host) {
        return false;
    }
    let first = segments.first().map(|segment| segment.to_lowercase()).unwrap_or_default();
    match (first.as_str(), segments.len()) {
        ("watch", 1) => query_value(query, "v", is_video_id).is_some(),
        ("playlist", 1) => playlist.is_some(),
        (prefix, 2) if VIDEO_PATH_PREFIXES.contains(&prefix) => is_video_id(segments[1]),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::registry::fake::Memory;

    const VIDEO: &str = "dQw4w9WgXcQ";

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn video_and_playlist_links_are_youtube() {
        for url in [
            format!("https://www.youtube.com/watch?v={VIDEO}"),
            format!("https://youtube.com/watch?v={VIDEO}&t=42s"),
            format!("https://m.youtube.com/watch?v={VIDEO}"),
            format!("https://music.youtube.com/watch?v={VIDEO}&list=RDAMVM{VIDEO}"),
            format!("https://youtu.be/{VIDEO}?si=abc"),
            format!("https://www.youtube.com/shorts/{VIDEO}"),
            format!("https://www.youtube.com/live/{VIDEO}?feature=share"),
            format!("https://www.youtube.com/embed/{VIDEO}"),
            "https://www.youtube.com/playlist?list=PLabcdefgh".to_owned(),
            "https://music.youtube.com/playlist?list=OLAK5uy_abc".to_owned(),
            format!("HTTPS://WWW.YOUTUBE.COM/watch?v={VIDEO}"),
        ] {
            assert!(is_youtube_link(&url), "{url}");
        }
    }

    #[test]
    fn other_links_go_to_the_browser() {
        for url in [
            "https://www.youtube.com/".to_owned(),
            "https://www.youtube.com/@canal".to_owned(),
            "https://www.youtube.com/results?search_query=musica".to_owned(),
            "https://www.youtube.com/watch".to_owned(),
            "https://www.youtube.com/watch?v=curto".to_owned(),
            "https://www.youtube.com/playlist".to_owned(),
            "https://music.youtube.com/".to_owned(),
            "https://youtu.be/".to_owned(),
            format!("https://example.com/watch?v={VIDEO}"),
            format!("https://notyoutube.com/watch?v={VIDEO}"),
            format!("https://youtube.com.example.com/watch?v={VIDEO}"),
            format!("ftp://youtube.com/watch?v={VIDEO}"),
            format!("youtube.com/watch?v={VIDEO}"),
            String::new(),
        ] {
            assert!(!is_youtube_link(&url), "{url}");
        }
    }

    #[test]
    fn first_web_link_is_taken() {
        let arguments = strings(&["--enqueue", "\"https://a.example/x\"", "https://b.example"]);
        assert_eq!(link_from_arguments(&arguments).as_deref(), Some("https://a.example/x"));
    }

    #[test]
    fn files_and_long_links_are_not_links() {
        assert_eq!(link_from_arguments(&strings(&[r"C:\midia\a.mp3", "file:///C:/a.mp3"])), None);
        assert_eq!(link_from_arguments(&[format!("https://a.example/{}", "x".repeat(3000))]), None);
        assert_eq!(link_from_arguments(&[]), None);
    }

    #[test]
    fn placeholder_is_replaced() {
        assert_eq!(
            build_command(r#""C:\Firefox\firefox.exe" -osint -url "%1""#, "https://a.example/?q=1&b=2"),
            r#""C:\Firefox\firefox.exe" -osint -url "https://a.example/?q=1&b=2""#
        );
        assert_eq!(
            build_command(r#""C:\Chrome\chrome.exe" --single-argument %L"#, "https://a.example"),
            r#""C:\Chrome\chrome.exe" --single-argument https://a.example"#
        );
    }

    #[test]
    fn url_is_appended_when_there_is_no_placeholder() {
        assert_eq!(
            build_command(r#""C:\Chrome\chrome.exe""#, "https://a.example"),
            r#""C:\Chrome\chrome.exe" "https://a.example""#
        );
    }

    #[test]
    fn quotes_and_spaces_cannot_break_out_of_the_argument() {
        let command = build_command(r#""C:\B\b.exe" "%1""#, "https://a.example/\" --evil x");
        assert_eq!(command, r#""C:\B\b.exe" "https://a.example/%22%20--evil%20x""#);
    }

    #[test]
    fn extra_argument_placeholders_are_dropped() {
        assert_eq!(
            build_command(r#""C:\B\b.exe" "%1" %*"#, "https://a.example"),
            r#""C:\B\b.exe" "https://a.example""#
        );
    }

    #[test]
    fn executable_of_quoted_and_unquoted_commands() {
        assert_eq!(executable_of(r#""C:\Program Files\B\b.exe" -url "%1""#), r"C:\Program Files\B\b.exe");
        assert_eq!(executable_of(r"C:\Program Files\B\b.exe -url %1"), r"C:\Program Files\B\b.exe");
        assert_eq!(executable_of("b %1"), "b");
    }

    #[test]
    fn the_command_line_is_split_without_touching_the_quotes() {
        let (executable, rest) = split_command(r#""C:\B B\b.exe" -url "https://a.example""#);
        assert_eq!((executable.as_str(), rest.as_str()), (r"C:\B B\b.exe", r#" -url "https://a.example""#));
        let (executable, rest) = split_command(r"C:\B\b.exe -url x");
        assert_eq!((executable.as_str(), rest.as_str()), (r"C:\B\b.exe", " -url x"));
    }

    #[test]
    fn keytune_and_internet_explorer_never_receive_links() {
        let own = r"C:\Apps\KeyTune\KeyTune.exe";
        assert!(is_forbidden_browser(Some(r#""C:\Apps\KeyTune\KeyTune.exe" "%1""#), own));
        assert!(is_forbidden_browser(Some(r#""D:\Outra\pasta\keytune.exe" "%1""#), own));
        assert!(is_forbidden_browser(Some(r#""C:\Program Files\Internet Explorer\iexplore.exe" %1"#), own));
        assert!(is_forbidden_browser(Some(""), own));
        assert!(is_forbidden_browser(None, own));
        assert!(!is_forbidden_browser(Some(r#""C:\Firefox\firefox.exe" "%1""#), own));
    }

    #[test]
    fn accessible_reels_never_receives_links() {
        assert!(is_forbidden_browser(Some(r#""C:\Apps\Accessible Reels\Accessible Reels.exe" "%1""#), ""));
        assert!(is_forbidden_browser(Some(r#""C:\Python\python.exe" "C:\git\accessible-reels\main.py" "%1""#), ""));
        assert!(own_prog_ids().contains(&"accessiblereelsurl".to_owned()));
    }

    fn candidates(preferred: &str, registered: &[(&str, &str)], remembered: &str, edge: &str) -> Candidates {
        Candidates {
            preferred: preferred.to_owned(),
            registered: registered.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect(),
            default_prog_id: Some("KeyTuneURL".to_owned()),
            remembered_prog_id: Some(remembered.to_owned()),
            prog_commands: vec![(remembered.to_owned(), edge.to_owned())],
        }
    }

    #[test]
    fn preferred_browser_comes_first_without_repeats() {
        let firefox = r#""C:\Firefox\firefox.exe" -url "%1""#;
        let edge = r"C:\Edge\msedge.exe --single-argument %1";
        let wanted = candidates("Firefox", &[("Microsoft Edge", edge), ("Firefox", firefox)], "MSEdgeHTM", edge);
        assert_eq!(browser_commands(&wanted, ""), [firefox, edge]);
    }

    #[test]
    fn previous_default_is_used_when_nothing_is_preferred() {
        let edge = r"C:\Edge\msedge.exe --single-argument %1";
        let firefox = r#""C:\Firefox\firefox.exe" -url "%1""#;
        let wanted = candidates("", &[("Firefox", firefox)], "MSEdgeHTM", edge);
        assert_eq!(browser_commands(&wanted, ""), [edge, firefox]);
    }

    #[test]
    fn browsers_come_from_both_registry_roots_without_the_program_itself() {
        let registry = Memory::default();
        let base = BROWSERS_KEY;
        registry.set_string(&format!(r"{base}\Firefox"), "", "Mozilla Firefox").unwrap();
        registry.set_string(&format!(r"{base}\Firefox\shell\open\command"), "", r#""C:\Firefox\firefox.exe""#).unwrap();
        registry.set_string(&format!(r"{base}\KeyTune"), "", "KeyTune").unwrap();
        registry.set_string(&format!(r"{base}\KeyTune\shell\open\command"), "", r#""C:\KeyTune\KeyTune.exe""#).unwrap();
        registry.set_string(&format!(r"{base}\SemComando"), "", "Vazio").unwrap();
        let found = registered_browsers(&registry, r"C:\KeyTune\KeyTune.exe");
        assert_eq!(found, [("Mozilla Firefox".to_owned(), r#""C:\Firefox\firefox.exe""#.to_owned())]);
    }

    fn route(arguments: &[&str], opens: bool) -> (Route, Option<String>, bool) {
        let opened = std::cell::RefCell::new(None);
        let remembered = Cell::new(false);
        let result = route_with(
            &strings(arguments),
            true,
            || remembered.set(true),
            |url| {
                *opened.borrow_mut() = Some(url.to_owned());
                opens
            },
        );
        (result, opened.into_inner(), remembered.get())
    }

    #[test]
    fn youtube_link_and_bare_launch_continue_into_keytune() {
        for arguments in [vec![format!("https://youtu.be/{VIDEO}")], vec![], vec![r"C:\midia\a.mp3".to_owned()]] {
            let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
            let (result, opened, _) = route(&arguments, true);
            assert_eq!(result, Route::Continue);
            assert_eq!(opened, None);
        }
    }

    #[test]
    fn other_link_goes_to_the_browser_and_exits() {
        let (result, opened, remembered) = route(&["https://example.com/page"], true);
        assert_eq!(result, Route::Forwarded);
        assert_eq!(opened.as_deref(), Some("https://example.com/page"));
        assert!(remembered);
    }

    #[test]
    fn warns_when_no_browser_takes_the_link() {
        assert_eq!(route(&["https://example.com/page"], false).0, Route::NoBrowser);
    }

    #[test]
    fn does_nothing_outside_windows() {
        let result = route_with(
            &strings(&["https://example.com/page"]),
            false,
            || panic!("nada a lembrar"),
            |_| panic!("nada a abrir"),
        );
        assert_eq!(result, Route::Continue);
    }

    #[test]
    fn the_previous_default_browser_is_remembered_once_and_never_the_program_itself() {
        let registry = Memory::default();
        let storage = tempfile::tempdir().unwrap();
        let choice = USER_CHOICE.replace("{scheme}", "https");
        registry.set_string(&choice, "ProgId", "KeyTuneURL").unwrap();
        remember_default_browser(&registry, storage.path());
        assert_eq!(remembered_prog_id(storage.path()), None);
        registry.set_string(&choice, "ProgId", "MSEdgeHTM").unwrap();
        remember_default_browser(&registry, storage.path());
        assert_eq!(remembered_prog_id(storage.path()).as_deref(), Some("MSEdgeHTM"));
        registry.set_string(&choice, "ProgId", "KeyTune.PortableURL").unwrap();
        remember_default_browser(&registry, storage.path());
        assert_eq!(remembered_prog_id(storage.path()).as_deref(), Some("MSEdgeHTM"));
    }

    #[test]
    fn the_preferred_browser_is_read_from_the_settings_file() {
        let storage = tempfile::tempdir().unwrap();
        assert_eq!(preferred_browser(storage.path()), "");
        std::fs::write(storage.path().join("settings.json"), r#"{"link_browser": " Firefox "}"#).unwrap();
        assert_eq!(preferred_browser(storage.path()), "Firefox");
        std::fs::write(storage.path().join("settings.json"), r#"{"link_browser": 3}"#).unwrap();
        assert_eq!(preferred_browser(storage.path()), "");
    }

    #[test]
    fn default_apps_page_follows_the_install_scope() {
        assert_eq!(default_apps_uri(false, None), "ms-settings:defaultapps?registeredAppUser=KeyTune");
        assert_eq!(default_apps_uri(false, Some("machine")), "ms-settings:defaultapps?registeredAppMachine=KeyTune");
        assert_eq!(
            default_apps_uri(true, Some("machine")),
            "ms-settings:defaultapps?registeredAppUser=KeyTune%20Portable"
        );
    }

    #[test]
    fn handler_names_are_separate_for_the_portable_copy() {
        assert_eq!(link_handler_names(false), ("KeyTuneURL".into(), "KeyTune".into(), "KeyTune".into()));
        assert_eq!(
            link_handler_names(true),
            ("KeyTune.PortableURL".into(), "KeyTune Portable".into(), "KeyTune Portable".into())
        );
    }
}
