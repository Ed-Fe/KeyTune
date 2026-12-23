//! A conta do YouTube: os cookies que a pessoa entrega e os arquivos em que
//! ficam. São os mesmos arquivos e o mesmo formato do KeyTune em Python.
//!
//! Os valores dos cookies valem como senha: nada aqui os mostra num erro.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use keytune_core::i18n::tr;
use serde_json::{Value, json};

use crate::http::{Error, Result};

const AUTH_FILE: &str = "ytmusic_browser.json";
const COOKIE_FILE: &str = "ytmusic_cookies.txt";
const ORIGIN: &str = "https://music.youtube.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:88.0) Gecko/20100101 Firefox/88.0";
const HTTP_ONLY: &str = "#HttpOnly_";
/// Os três levam o mesmo valor; o Python só lê o primeiro.
const SAPISID: [&str; 3] = ["__Secure-3PAPISID", "SAPISID", "__Secure-1PAPISID"];
const LOGIN_INFO: &str = "LOGIN_INFO";

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

#[derive(Clone, PartialEq)]
pub(crate) struct Cookie {
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    /// 0 para o que só dura enquanto o navegador está aberto.
    pub expiry: u64,
    pub name: String,
    pub value: String,
}

impl Cookie {
    fn from_pair(name: &str, value: &str) -> Self {
        Self {
            domain: ".youtube.com".into(),
            path: "/".into(),
            secure: true,
            http_only: false,
            expiry: 0,
            name: name.into(),
            value: value.into(),
        }
    }

    /// Um cookie em JSON, como os exportadores e o próprio navegador escrevem.
    pub(crate) fn from_json(entry: &Value) -> Option<Self> {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        let flag = |key: &str| entry.get(key).and_then(Value::as_bool).unwrap_or(false);
        let expiry = entry.get("expirationDate").or_else(|| entry.get("expires")).and_then(Value::as_f64);
        let domain = [text("domain"), text("host"), ".youtube.com".into()].into_iter().find(|name| !name.is_empty())?;
        let path = text("path");
        Some(Self {
            domain,
            path: if path.is_empty() { "/".into() } else { path },
            secure: flag("secure"),
            http_only: flag("httpOnly"),
            expiry: expiry.unwrap_or(0.0).max(0.0) as u64,
            name: text("name"),
            value: entry.get("value")?.as_str()?.trim().to_owned(),
        })
    }

    /// Uma linha do cookies.txt. Copiar de uma página costuma trocar as tabulações por espaços.
    fn from_line(line: &str) -> Option<Self> {
        let line = line.trim();
        let (http_only, line) = match line.strip_prefix(HTTP_ONLY) {
            Some(rest) => (true, rest),
            None if line.starts_with('#') => return None,
            None => (false, line),
        };
        let mut parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 7 {
            parts = line.split_whitespace().collect();
        }
        let [domain, subdomains, path, secure, expiry, name, value, ..] = parts[..] else { return None };
        let flag = |text: &str| ["TRUE", "FALSE"].iter().any(|known| text.eq_ignore_ascii_case(known));
        if !flag(subdomains) || !flag(secure) {
            return None;
        }
        Some(Self {
            domain: domain.trim().into(),
            path: path.trim().into(),
            secure: secure.eq_ignore_ascii_case("TRUE"),
            http_only,
            expiry: expiry.trim().parse::<f64>().map_or(0, |expiry| expiry.max(0.0) as u64),
            name: name.trim().into(),
            value: value.trim().into(),
        })
    }

    fn line(&self) -> String {
        let flag = |value: bool| if value { "TRUE" } else { "FALSE" };
        format!(
            "{}{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            if self.http_only { HTTP_ONLY } else { "" },
            self.domain,
            flag(self.domain.starts_with('.')),
            self.path,
            flag(self.secure),
            self.expiry,
            self.name,
            self.value
        )
    }

    fn is_youtube(&self) -> bool {
        let domain = self.domain.trim_start_matches('.').to_lowercase();
        domain == "youtube.com" || domain.ends_with(".youtube.com")
    }

    /// Do YouTube, dentro da validade e num formato que cabe num cabeçalho. Um
    /// valor com espaço ou acento faria o Python recusar todos os outros.
    fn is_usable(&self, now: u64) -> bool {
        let clean = |text: &str| {
            !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_graphic() && !b"\"\\;".contains(&byte))
        };
        self.is_youtube() && (self.expiry == 0 || self.expiry > now) && clean(&self.name) && clean(&self.value)
    }
}

fn cookies_from_header(header: &str) -> Vec<Cookie> {
    header
        .replace('"', "")
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| Cookie::from_pair(name.trim(), value.trim()))
        .collect()
}

fn collect_json(node: &Value, found: &mut Vec<Cookie>) {
    match node {
        Value::Object(entry) if entry.contains_key("name") && entry.contains_key("value") => {
            found.extend(Cookie::from_json(node));
        }
        Value::Object(entry) => entry.values().for_each(|value| collect_json(value, found)),
        Value::Array(items) => items.iter().for_each(|value| collect_json(value, found)),
        _ => {}
    }
}

/// "Nome: valor" em cada linha, como o navegador copia. Algumas versões põem o
/// nome numa linha e o valor na outra.
fn headers_from_text(text: &str) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    let mut waiting: Option<String> = None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with(':')) {
        if let Some((name, value)) = line.split_once(": ") {
            headers.insert(name.to_lowercase(), value.trim().to_owned());
            waiting = None;
        } else if let Some(name) = line.strip_suffix(':') {
            waiting = Some(name.to_lowercase());
        } else if let Some(name) = waiting.take() {
            headers.insert(name, line.to_owned());
        }
    }
    headers
}

fn headers_from_json(value: &Value) -> BTreeMap<String, String> {
    let entries = value.get("headers").filter(|headers| headers.is_object()).unwrap_or(value).as_object();
    let text = |value: &Value| value.as_str().map(str::to_owned).or_else(|| value.as_i64().map(|n| n.to_string()));
    entries.into_iter().flatten().filter_map(|(name, value)| Some((name.to_lowercase(), text(value)?))).collect()
}

/// Uma sessão conectada.
#[derive(Clone, PartialEq)]
pub struct Account {
    headers: BTreeMap<String, String>,
    cookies: Vec<Cookie>,
}

/// Sem os valores: isto pode ir para um registro.
impl std::fmt::Debug for Account {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(formatter, "Account({} cookies, conta {})", self.cookies.len(), self.index())
    }
}

impl Account {
    /// Entende um cookies.txt, cookies em JSON, um browser.json, os cabeçalhos
    /// copiados do navegador ou só o valor do cabeçalho Cookie.
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim_start_matches('\u{feff}').trim();
        let mut headers = BTreeMap::new();
        let mut cookies = Vec::new();
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            collect_json(&value, &mut cookies);
            if cookies.is_empty() {
                headers = headers_from_json(&value);
            }
        } else {
            cookies = text.lines().filter_map(Cookie::from_line).collect();
            if cookies.is_empty() {
                headers = headers_from_text(text);
            }
        }
        if cookies.is_empty() {
            cookies = cookies_from_header(headers.get("cookie").map_or(text, String::as_str));
        }
        Self::new(headers, cookies)
    }

    pub(crate) fn new(mut headers: BTreeMap<String, String>, cookies: Vec<Cookie>) -> Result<Self> {
        let now = now();
        let mut cookies: Vec<Cookie> = cookies.into_iter().filter(|cookie| cookie.is_usable(now)).collect();
        let sapisid = SAPISID.iter().find_map(|name| cookies.iter().find(|cookie| cookie.name == *name)).cloned();
        let Some(sapisid) = sapisid else {
            return Err(Error::Refused(tr(
                "O export de cookies não contém um cookie de autenticação compatível do YouTube Music. Faça login em music.youtube.com e exporte novamente os cookies da sessão ativa.",
            )));
        };
        if !cookies.iter().any(|cookie| cookie.name == SAPISID[0]) {
            cookies.push(Cookie { name: SAPISID[0].into(), ..sapisid });
        }
        cookies.sort_by_key(|cookie| !SAPISID.contains(&cookie.name.as_str()));
        let mut names = std::collections::HashSet::new();
        let pairs: Vec<String> = cookies
            .iter()
            .filter(|cookie| names.insert(cookie.name.as_str()))
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect();
        headers.insert("cookie".into(), pairs.join("; "));
        Ok(Self { headers, cookies })
    }

    pub(crate) fn cookie_header(&self) -> &str {
        self.headers.get("cookie").map_or("", String::as_str)
    }

    fn sapisid(&self) -> &str {
        self.cookies.iter().find(|cookie| cookie.name == SAPISID[0]).map_or("", |cookie| &cookie.value)
    }

    /// Qual das contas Google da sessão responde.
    pub fn index(&self) -> u32 {
        self.headers.get("x-goog-authuser").and_then(|index| index.trim().parse().ok()).unwrap_or(0)
    }

    /// A mesma sessão, com outra conta Google.
    pub fn with_index(&self, index: u32) -> Self {
        let mut other = self.clone();
        other.headers.insert("x-goog-authuser".into(), index.to_string());
        // A página de marca escolhida era da outra conta.
        other.headers.remove("x-goog-pageid");
        other
    }

    /// Sem ele a biblioteca abre, mas o que exige a conta pode não tocar.
    pub fn has_login_info(&self) -> bool {
        self.cookies.iter().any(|cookie| cookie.name == LOGIN_INFO)
    }

    fn authorization(&self, now: u64) -> String {
        let digest = sha1_smol::Sha1::from(format!("{now} {} {ORIGIN}", self.sapisid())).digest();
        format!("SAPISIDHASH {now}_{digest}")
    }

    /// Os cabeçalhos de um pedido feito agora.
    pub(crate) fn request_headers(&self) -> Vec<(&str, String)> {
        let kept = ["cookie", "x-goog-pageid", "x-goog-visitor-id"];
        let mut headers: Vec<(&str, String)> =
            kept.iter().filter_map(|name| Some((*name, self.headers.get(*name)?.clone()))).collect();
        headers.extend([
            ("authorization", self.authorization(now())),
            ("origin", ORIGIN.to_owned()),
            ("user-agent", USER_AGENT.to_owned()),
            ("x-goog-authuser", self.index().to_string()),
            ("x-origin", ORIGIN.to_owned()),
        ]);
        headers
    }

    fn cookie_text(&self) -> String {
        let lines: String = self.cookies.iter().map(Cookie::line).collect();
        format!("# Netscape HTTP Cookie File\n{lines}")
    }

    /// Se há uma conta guardada, sem ler o arquivo.
    pub fn is_saved(folder: &Path) -> bool {
        folder.join(AUTH_FILE).is_file()
    }

    /// A conta guardada por esta versão ou pela em Python.
    pub fn load(folder: &Path) -> Option<Self> {
        let saved: Value = serde_json::from_slice(&fs::read(folder.join(AUTH_FILE)).ok()?).ok()?;
        let headers = headers_from_json(&saved);
        let from_header = cookies_from_header(headers.get("cookie")?);
        // O arquivo do yt-dlp diz de que endereço é cada cookie; o cabeçalho, não.
        let text = fs::read_to_string(folder.join(COOKIE_FILE)).unwrap_or_default();
        let detailed: Vec<Cookie> = text.lines().filter_map(Cookie::from_line).collect();
        let same =
            |cookie: &&Cookie| detailed.iter().any(|known| known.name == cookie.name && known.value == cookie.value);
        let complete = !from_header.is_empty() && from_header.iter().filter(same).count() == from_header.len();
        Self::new(headers, if complete { detailed } else { from_header }).ok()
    }

    /// Grava os dois arquivos, no formato que a versão em Python também lê.
    pub fn save(&self, folder: &Path) -> io::Result<()> {
        let mut headers = self.headers.clone();
        // O Python calcula de novo a cada pedido, mas só aceita o arquivo com este campo.
        headers.insert("authorization".into(), self.authorization(now()));
        for (name, value) in [
            ("accept", "*/*"),
            ("accept-encoding", "gzip, deflate"),
            ("content-encoding", "gzip"),
            ("content-type", "application/json"),
            ("origin", ORIGIN),
            ("user-agent", USER_AGENT),
            ("x-origin", ORIGIN),
        ] {
            headers.insert(name.into(), value.into());
        }
        headers.insert("x-goog-authuser".into(), self.index().to_string());
        headers.retain(|name, _| !name.starts_with("sec") && !["host", "content-length"].contains(&name.as_str()));
        fs::create_dir_all(folder)?;
        write_private(&folder.join(COOKIE_FILE), &self.cookie_text())?;
        write_private(&folder.join(AUTH_FILE), &serde_json::to_string_pretty(&json!(headers))?)
    }

    /// Apaga a conta deste computador.
    pub fn forget(folder: &Path) -> io::Result<()> {
        for name in [AUTH_FILE, COOKIE_FILE] {
            match fs::remove_file(folder.join(name)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// Uma cópia dos cookies para o yt-dlp, que regrava o arquivo que recebe.
    pub(crate) fn cookie_copy(&self) -> io::Result<TemporaryFile> {
        let file = TemporaryFile::new("cookies.txt");
        write_private(&file.0, &self.cookie_text())?;
        Ok(file)
    }
}

/// Um arquivo que some junto com a variável.
pub(crate) struct TemporaryFile(pub PathBuf);

impl TemporaryFile {
    pub fn new(suffix: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("keytune_{}_{}_{number}_{suffix}", std::process::id(), now())))
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Grava ao lado e troca. Fora do Windows, só o dono lê; no Windows, as pastas
/// de dados e de temporários já são só da pessoa.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    let _ = fs::remove_file(&temporary);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let written = file.write_all(text.as_bytes()).and_then(|()| file.sync_all());
    drop(file);
    written.and_then(|()| fs::rename(&temporary, path)).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NETSCAPE: &str = "# Netscape HTTP Cookie File\n\
        #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\tinfo\n\
        .youtube.com\tTRUE\t/\tTRUE\t99999999999\tSAPISID\tsegredo/1\n\
        .youtube.com\tTRUE\t/\tTRUE\t1\tVELHO\tx\n\
        .notyoutube.com\tTRUE\t/\tTRUE\t0\tOUTRO\tx\n\
        .google.com\tTRUE\t/\tTRUE\t0\tSID\tx\n";

    #[test]
    fn every_input_gives_the_same_session() {
        let account = Account::parse(NETSCAPE).unwrap();
        assert_eq!(account.headers["cookie"], "SAPISID=segredo/1; __Secure-3PAPISID=segredo/1; LOGIN_INFO=info");
        assert!(account.has_login_info());
        let spaces = NETSCAPE.replace('\t', "   ");
        let json = r#"[{"name":"SAPISID","value":"segredo/1","domain":".youtube.com","expirationDate":99999999999.5},
            {"name":"SID","value":"x","domain":".google.com"}]"#;
        let headers = "accept: */*\nCookie: A=b; SAPISID=segredo/1\nX-Goog-AuthUser: 2";
        let chrome = "cookie:\nSAPISID=segredo/1\nx-goog-authuser:\n2";
        let saved = r#"{"cookie": "SAPISID=segredo/1", "x-goog-authuser": "2"}"#;
        for text in [&spaces, json, headers, chrome, saved, "SAPISID=segredo/1; A=b"] {
            assert_eq!(Account::parse(text).unwrap().sapisid(), "segredo/1", "{text}");
        }
        for text in [headers, chrome, saved] {
            assert_eq!(Account::parse(text).unwrap().index(), 2, "{text}");
        }
        for text in ["", "qualquer coisa", "{}", "A=b", ".youtube.com\tTRUE\t/\tTRUE\t1\tSAPISID\tvencido"] {
            assert!(Account::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn signature_is_the_known_one() {
        let account = Account::parse("SAPISID=abc").unwrap();
        // echo -n "1700000000 abc https://music.youtube.com" | sha1sum
        assert_eq!(
            account.authorization(1_700_000_000),
            "SAPISIDHASH 1700000000_2f3ec011e870f3fbd0238c090c2062c208cead32"
        );
        assert!(!format!("{account:?}").contains("abc"));
    }

    #[test]
    fn saves_loads_and_forgets() {
        let folder = tempfile::tempdir().unwrap();
        assert!(Account::load(folder.path()).is_none());
        let account = Account::parse(NETSCAPE).unwrap().with_index(1);
        account.save(folder.path()).unwrap();
        assert!(Account::is_saved(folder.path()));
        let loaded = Account::load(folder.path()).unwrap();
        assert!(loaded.index() == 1 && loaded.cookies == account.cookies);
        // Só o arquivo principal: a conta continua valendo.
        fs::remove_file(folder.path().join(COOKIE_FILE)).unwrap();
        assert_eq!(Account::load(folder.path()).unwrap().headers["cookie"], account.headers["cookie"]);
        let copy = account.cookie_copy().unwrap();
        let path = copy.0.clone();
        assert!(fs::read_to_string(&path).unwrap().contains("LOGIN_INFO\tinfo"));
        drop(copy);
        assert!(!path.exists());
        Account::forget(folder.path()).unwrap();
        Account::forget(folder.path()).unwrap();
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
