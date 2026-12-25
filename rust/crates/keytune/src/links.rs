//! Links abertos por outros programas enquanto o KeyTune é o navegador padrão.
//!
//! O Windows não deixa um programa abrir só os links de um site: ou ele recebe todos os
//! `http` e `https`, ou nenhum. Por isso o KeyTune se registra como navegador (ver
//! `preferences/associations.rs`) e, quando a pessoa o escolhe como padrão, cada link passa
//! por aqui:
//!
//! - vídeo ou playlist do YouTube e do YouTube Music segue para o player, pelo mesmo caminho
//!   de um arquivo aberto pelo Explorador;
//! - qualquer outro link vai para o navegador escolhido nas preferências ou, sem escolha, para
//!   o que era o padrão antes do KeyTune. O processo sai logo, sem carregar a interface.
//!
//! Só o Windows tem esse roteamento.

use std::path::Path;

use keytune_core::constants::APP_TITLE;
use keytune_core::storage::{read_json, write_json};
use serde_json::{Value, json};

const MAX_URL_LENGTH: usize = 2048;
const STATE_FILE: &str = "link_router.json";
/// Outros programas que também se registram como navegador para rotear links. Repassar a eles
/// pode fazer o link ficar indo e voltando entre os dois, então nunca entram.
const OTHER_ROUTERS: [&str; 3] = ["accessible reels", "accessible-reels", "accessiblereels"];
const OTHER_ROUTER_PROG_IDS: [&str; 1] = ["accessiblereelsurl"];
const FORBIDDEN_PROGRAMS: [&str; 2] = ["iexplore.exe", "accessible reels.exe"];

/// O que fazer com a abertura que acabou de chegar.
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// O link já foi entregue a um navegador: o processo deve sair.
    Handled,
    /// O KeyTune segue a abertura normal, com estes caminhos.
    Continue(Vec<String>),
}

/// O primeiro endereço `http(s)` entre os argumentos.
pub fn link_from_arguments(arguments: &[String]) -> Option<String> {
    arguments.iter().find_map(|argument| {
        let text = argument.trim().trim_matches('"').trim();
        let lower = text.to_lowercase();
        let is_link = lower.starts_with("http://") || lower.starts_with("https://");
        (is_link && text.chars().count() <= MAX_URL_LENGTH).then(|| text.to_owned())
    })
}

/// Preenche o comando `open` do registro com o endereço.
///
/// O comando roda sem shell, mas navegadores como o Firefox põem `%1` entre aspas: tudo o que
/// fecharia a aspa ou separaria argumentos é codificado.
pub fn build_command(template: &str, url: &str) -> String {
    let safe = encode_url(url);
    let mut template = template.trim().to_owned();
    while let Some(position) = template.find("%*") {
        // Também some o espaço que vinha antes do `%*`.
        let start = template[..position].trim_end().len();
        template.replace_range(start..position + 2, "");
    }
    let has_placeholder = ["%1", "%l", "%L"].iter().any(|placeholder| template.contains(placeholder));
    if !has_placeholder {
        return format!("{template} \"{safe}\"");
    }
    ["%1", "%l", "%L"].iter().fold(template, |text, placeholder| text.replace(placeholder, &safe))
}

/// Codifica o que não é letra, número nem um destes sinais: `!#$&'()*+,/:;=?@[]~%-._`.
fn encode_url(url: &str) -> String {
    let mut encoded = String::with_capacity(url.len());
    for byte in url.bytes() {
        let keep = byte.is_ascii_alphanumeric() || b"!#$&'()*+,/:;=?@[]~%-._".contains(&byte);
        if keep {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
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

/// Os argumentos de um comando do registro: o que vem depois do executável.
fn arguments_of(command: &str) -> String {
    let command = command.trim();
    let rest = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map_or("", |(_, after)| after),
        None => &command[executable_of(command).len().min(command.len())..],
    };
    rest.trim().to_owned()
}

fn normalized_program(path: &str) -> String {
    path.replace('/', "\\").trim().to_lowercase()
}

/// Se o comando é o do próprio KeyTune.
fn is_own_command(command: &str) -> bool {
    let program = normalized_program(&executable_of(command));
    if program.is_empty() {
        return false;
    }
    let name = program.rsplit('\\').next().unwrap_or_default();
    let current = std::env::current_exe().ok().map(|path| normalized_program(&path.to_string_lossy()));
    name == format!("{APP_TITLE}.exe").to_lowercase() || current.is_some_and(|current| current == program)
}

/// Comandos que nunca recebem um link repassado: vazios, o KeyTune, outros roteadores de links
/// e o Internet Explorer.
pub fn is_forbidden_browser(command: &str) -> bool {
    if command.trim().is_empty() || is_own_command(command) {
        return true;
    }
    let lower = command.to_lowercase();
    if OTHER_ROUTERS.iter().any(|marker| lower.contains(marker)) {
        return true;
    }
    let program = normalized_program(&executable_of(command));
    FORBIDDEN_PROGRAMS.contains(&program.rsplit('\\').next().unwrap_or_default())
}

/// ProgIds que nunca contam como navegador: os do KeyTune e os de outros roteadores de links.
fn is_own_prog_id(prog_id: &str) -> bool {
    let prog_id = prog_id.to_lowercase();
    let own = [format!("{APP_TITLE}URL"), format!("{APP_TITLE}.PortableURL")];
    own.iter().any(|name| name.to_lowercase() == prog_id) || OTHER_ROUTER_PROG_IDS.contains(&prog_id.as_str())
}

/// Os comandos a tentar, sem repetir executável: o do navegador escolhido, o do padrão atual,
/// o do padrão de antes do KeyTune e os demais registrados.
fn candidates(
    preferred: &str,
    registered: &[(String, String)],
    current: Option<String>,
    remembered: Option<String>,
) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut accept = |command: &str| {
        let program = normalized_program(&executable_of(command));
        if is_forbidden_browser(command) || seen.contains(&program) {
            return;
        }
        seen.push(program);
        found.push(command.to_owned());
    };
    if !preferred.is_empty() {
        let chosen = registered.iter().find(|(name, _)| name.to_lowercase() == preferred.to_lowercase());
        if let Some((_, command)) = chosen {
            accept(command);
        }
    }
    for command in current.iter().chain(remembered.iter()) {
        accept(command);
    }
    for (_, command) in registered {
        accept(command);
    }
    found
}

/// Se o endereço é um vídeo ou uma playlist do YouTube ou do YouTube Music: o endereço
/// `watch` ou `playlist` equivalente, que o player já sabe abrir.
pub fn youtube_link(url: &str) -> Option<String> {
    let text = url.trim();
    let (scheme, rest) = text.split_once("://")?;
    if !["http", "https"].contains(&scheme.to_lowercase().as_str()) {
        return None;
    }
    let (location, query) = match rest.split_once('#').map_or(rest, |(before, _)| before).split_once('?') {
        Some((location, query)) => (location, query),
        None => (rest.split('#').next().unwrap_or_default(), ""),
    };
    let (host, path) = location.split_once('/').unwrap_or((location, ""));
    let host = host.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default();
    let host = host.to_lowercase();
    let host = host.trim_end_matches('.');
    let segments: Vec<&str> = path.split('/').filter(|segment| !segment.is_empty()).collect();
    let playlist = query_value(query, "list", |id| id.len() >= 2 && id.chars().all(is_id_char));
    let video = |id: &str| id.len() == 11 && id.chars().all(is_id_char);
    let (video_id, playlist_id) = if host == "youtu.be" {
        let id = segments.first().copied().filter(|id| video(id))?;
        (Some(id.to_owned()), playlist)
    } else if host == "music.youtube.com" || ["youtube.com", "www.youtube.com", "m.youtube.com"].contains(&host) {
        match (segments.first().map(|segment| segment.to_lowercase()).as_deref(), segments.len()) {
            (Some("watch"), 1) => (Some(query_value(query, "v", video)?), playlist),
            (Some("playlist"), 1) => (None, Some(playlist?)),
            (Some("shorts" | "live" | "embed" | "v"), 2) if video(segments[1]) => {
                (Some(segments[1].to_owned()), playlist)
            }
            _ => return None,
        }
    } else {
        return None;
    };
    let base = if host == "music.youtube.com" { "music.youtube.com" } else { "www.youtube.com" };
    // Um vídeo aberto de dentro de uma playlist toca só o vídeo, como no navegador.
    Some(match (video_id, playlist_id) {
        (Some(id), _) => format!("https://{base}/watch?v={id}"),
        (None, Some(list)) => format!("https://{base}/playlist?list={list}"),
        (None, None) => return None,
    })
}

fn is_id_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '-'
}

/// O primeiro valor de `name` na consulta que passa por `valid`.
fn query_value(query: &str, name: &str, valid: impl Fn(&str) -> bool) -> Option<String> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find_map(|(key, value)| {
        let value = value.trim();
        (key == name && valid(value)).then(|| value.to_owned())
    })
}

/// Decide o que esta abertura faz com um link, antes de a interface carregar.
///
/// `browser` é o navegador escolhido nas preferências (vazio: o padrão de antes do KeyTune).
pub fn route(paths: Vec<String>, folder: &Path, browser: &str) -> Route {
    if !cfg!(windows) {
        return Route::Continue(paths);
    }
    let Some(url) = link_from_arguments(&paths) else { return Route::Continue(paths) };
    remember_default_browser(folder);
    if let Some(normalized) = youtube_link(&url) {
        let paths =
            paths.into_iter().map(|path| if path.trim().trim_matches('"') == url { normalized.clone() } else { path });
        return Route::Continue(paths.collect());
    }
    if !open_in_browser(&url, browser, folder) {
        show_no_browser_message();
    }
    Route::Handled
}

fn remembered_prog_id(folder: &Path) -> Option<String> {
    let state = read_json(&folder.join(STATE_FILE))?;
    state.get("prog_id")?.as_str().filter(|id| !id.is_empty()).map(str::to_owned)
}

/// Guarda o navegador padrão atual, a menos que seja o próprio KeyTune.
fn remember_default_browser(folder: &Path) {
    let Some(prog_id) = crate::preferences::associations::default_prog_id() else { return };
    if is_own_prog_id(&prog_id) || remembered_prog_id(folder).as_deref() == Some(prog_id.as_str()) {
        return;
    }
    let mut state = read_json(&folder.join(STATE_FILE)).filter(Value::is_object).unwrap_or_else(|| json!({}));
    state["prog_id"] = Value::from(prog_id);
    let _ = write_json(&folder.join(STATE_FILE), &state);
}

/// Abre o endereço num navegador de verdade; devolve se algum aceitou.
fn open_in_browser(url: &str, browser: &str, folder: &Path) -> bool {
    use crate::preferences::associations::{browsers, default_prog_id, prog_id_command};
    let command_of =
        |prog_id: Option<String>| prog_id.filter(|id| !is_own_prog_id(id)).and_then(|id| prog_id_command(&id));
    let current = command_of(default_prog_id());
    let remembered = command_of(remembered_prog_id(folder));
    candidates(browser, &browsers(), current, remembered)
        .iter()
        .any(|template| platform::spawn(&build_command(template, url)))
}

fn show_no_browser_message() {
    let text = keytune_core::i18n::tr(
        "O KeyTune só abre links do YouTube e não encontrou um navegador para este link. Escolha outro navegador padrão nas configurações do Windows ou em Preferências do KeyTune.",
    );
    platform::message(&text);
}

#[cfg(windows)]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::ptr::null_mut;

    use keytune_core::constants::APP_TITLE;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

    use super::{arguments_of, executable_of};

    /// DETACHED_PROCESS e CREATE_NEW_PROCESS_GROUP: o navegador não depende deste processo.
    const DETACHED: u32 = 0x0000_0008 | 0x0000_0200;

    /// Roda o comando do registro como está, sem shell.
    pub fn spawn(command: &str) -> bool {
        let program = executable_of(command);
        Command::new(program).raw_arg(arguments_of(command)).creation_flags(DETACHED).spawn().is_ok()
    }

    pub fn message(text: &str) {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
        // SAFETY: os textos terminam em zero e valem durante a chamada.
        unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(APP_TITLE).as_ptr(), MB_ICONERROR) };
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn spawn(_: &str) -> bool {
        false
    }

    pub fn message(_: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(list: &[&str]) -> Vec<String> {
        list.iter().map(|argument| (*argument).to_owned()).collect()
    }

    #[test]
    fn the_first_web_address_is_the_link() {
        assert_eq!(
            link_from_arguments(&arguments(&["C:\\a.mp3", "\"https://x.com/a?b=1\"", "http://y"])).as_deref(),
            Some("https://x.com/a?b=1")
        );
        assert_eq!(link_from_arguments(&arguments(&["HTTP://X.COM"])).as_deref(), Some("HTTP://X.COM"));
        assert_eq!(link_from_arguments(&arguments(&["C:\\a.mp3", "ftp://x"])), None);
        assert_eq!(link_from_arguments(&arguments(&[&format!("https://x/{}", "a".repeat(3000))])), None);
        assert_eq!(link_from_arguments(&[]), None);
    }

    #[test]
    fn the_address_fills_the_registry_command_safely() {
        let url = "https://x.com/a b\"c?q=ç&r=1";
        assert_eq!(
            build_command("\"C:\\f\\firefox.exe\" -osint -url \"%1\"", url),
            "\"C:\\f\\firefox.exe\" -osint -url \"https://x.com/a%20b%22c?q=%C3%A7&r=1\""
        );
        assert_eq!(build_command("\"C:\\n.exe\" %L %*", "https://x"), "\"C:\\n.exe\" https://x");
        assert_eq!(build_command("\"C:\\n.exe\"", "https://x"), "\"C:\\n.exe\" \"https://x\"");
        assert_eq!(build_command("n.exe --a %l", "https://x"), "n.exe --a https://x");
    }

    #[test]
    fn the_program_and_its_arguments_are_split() {
        assert_eq!(
            executable_of("\"C:\\Program Files\\Navegador\\n.exe\" --url \"%1\""),
            "C:\\Program Files\\Navegador\\n.exe"
        );
        assert_eq!(executable_of("C:\\Programas\\n.exe -x"), "C:\\Programas\\n.exe");
        assert_eq!(executable_of("C:\\Programas\\n.exe.bat -x"), "C:\\Programas\\n.exe.bat");
        assert_eq!(executable_of("  "), "");
        assert_eq!(arguments_of("\"C:\\a b\\n.exe\" --url \"x\""), "--url \"x\"");
        assert_eq!(arguments_of("C:\\Programas\\n.exe -x"), "-x");
        assert_eq!(arguments_of("\"C:\\n.exe\""), "");
    }

    #[test]
    fn browsers_that_must_not_receive_links_are_refused() {
        assert!(is_forbidden_browser(""));
        assert!(is_forbidden_browser("\"C:\\KeyTune\\KeyTune.exe\" \"%1\""));
        assert!(is_forbidden_browser("C:\\Arquivos\\Internet Explorer\\iexplore.exe -nohome"));
        assert!(is_forbidden_browser("\"C:\\Accessible Reels\\app.exe\""));
        assert!(!is_forbidden_browser("\"C:\\Firefox\\firefox.exe\" -osint -url \"%1\""));
        assert!(
            is_own_prog_id("keytuneurl")
                && is_own_prog_id("KeyTune.PortableURL")
                && is_own_prog_id("AccessibleReelsURL")
        );
        assert!(!is_own_prog_id("ChromeHTML"));
    }

    #[test]
    fn the_chosen_browser_comes_first_without_repeats() {
        let registered = vec![
            ("Firefox".to_owned(), "\"C:\\ff\\firefox.exe\" \"%1\"".to_owned()),
            ("Edge".to_owned(), "\"C:\\edge\\msedge.exe\" \"%1\"".to_owned()),
            ("Chrome".to_owned(), "\"C:\\chrome\\chrome.exe\" \"%1\"".to_owned()),
            ("KeyTune".to_owned(), "\"C:\\k\\KeyTune.exe\"".to_owned()),
        ];
        let current = Some("\"C:\\chrome\\CHROME.exe\" --single \"%1\"".to_owned());
        let found = candidates("edge", &registered, current, Some("\"C:\\ff\\firefox.exe\" -new \"%1\"".to_owned()));
        let programs: Vec<String> = found.iter().map(|command| executable_of(command)).collect();
        assert_eq!(programs, ["C:\\edge\\msedge.exe", "C:\\chrome\\CHROME.exe", "C:\\ff\\firefox.exe"]);
        assert!(candidates("", &[], None, None).is_empty());
    }

    #[test]
    fn only_youtube_videos_and_playlists_stay() {
        let watch = Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_owned());
        assert_eq!(youtube_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10s"), watch);
        assert_eq!(youtube_link("https://youtu.be/dQw4w9WgXcQ?si=abc"), watch);
        assert_eq!(youtube_link("https://m.youtube.com/shorts/dQw4w9WgXcQ"), watch);
        assert_eq!(youtube_link("https://youtube.com/embed/dQw4w9WgXcQ"), watch);
        assert_eq!(youtube_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123456"), watch, "só o vídeo");
        assert_eq!(
            youtube_link("https://music.youtube.com/watch?v=dQw4w9WgXcQ"),
            Some("https://music.youtube.com/watch?v=dQw4w9WgXcQ".to_owned())
        );
        assert_eq!(
            youtube_link("https://www.youtube.com/playlist?list=PL123456"),
            Some("https://www.youtube.com/playlist?list=PL123456".to_owned())
        );
        for other in [
            "https://www.youtube.com/",
            "https://www.youtube.com/@canal",
            "https://www.youtube.com/results?search_query=a",
            "https://www.youtube.com/watch?v=curto",
            "https://youtu.be/curto",
            "https://exemplo.com/watch?v=dQw4w9WgXcQ",
            "ftp://youtu.be/dQw4w9WgXcQ",
            "youtu.be/dQw4w9WgXcQ",
        ] {
            assert_eq!(youtube_link(other), None, "{other}");
        }
    }

    #[test]
    fn a_launch_without_a_link_goes_on_unchanged() {
        let folder = tempfile::tempdir().unwrap();
        let paths = arguments(&["C:\\a.mp3"]);
        assert_eq!(route(paths.clone(), folder.path(), ""), Route::Continue(paths));
    }
}
