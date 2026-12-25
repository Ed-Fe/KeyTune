//! A regra, sem rede, para os pedidos HTTP de um plugin portátil (`portable_capabilities.py`).
//!
//! Aqui não há resolvedor de nomes, cliente de rede nem conta do programa. Só o anfitrião,
//! depois da fronteira do processo isolado, chama estas funções: elas decidem se um pedido,
//! um redirecionamento ou as respostas do DNS podem seguir. Os motivos são códigos curtos que
//! não repetem endereços, respostas do DNS nem dados do plugin.

use std::collections::BTreeSet;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::Value;

use crate::manifest::{Permission, Permissions, is_plugin_id};
use crate::url;
use crate::util::is_sha256_hex;

pub const MAX_URL_CHARS: usize = 2048;
pub const MAX_HEADER_CHARS: usize = 512;
pub const MAX_DNS_ANSWERS: usize = 16;
pub const MAX_REDIRECTS: u32 = 3;
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;
pub const HTTP_DEADLINE_SECONDS: u64 = 5;
const ALLOWED_HEADERS: [&str; 2] = ["accept", "accept-language"];

/// O motivo da recusa, sempre um dos códigos abaixo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityDenied(pub &'static str);

impl fmt::Display for CapabilityDenied {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for CapabilityDenied {}

type Result<T> = std::result::Result<T, CapabilityDenied>;

const INVALID_URL: CapabilityDenied = CapabilityDenied("invalid_http_url");
const INVALID_HEADERS: CapabilityDenied = CapabilityDenied("invalid_http_headers");
const INVALID_REQUEST: CapabilityDenied = CapabilityDenied("invalid_http_request");
const INVALID_METHOD: CapabilityDenied = CapabilityDenied("invalid_http_method");
const PERMISSION_DENIED: CapabilityDenied = CapabilityDenied("network_permission_denied");
const UNSAFE_ANSWER: CapabilityDenied = CapabilityDenied("unsafe_dns_answer");
const UNEXPECTED_PEER: CapabilityDenied = CapabilityDenied("unexpected_http_peer");
const REDIRECT_DENIED: CapabilityDenied = CapabilityDenied("redirect_origin_denied");
const TOO_MANY_REDIRECTS: CapabilityDenied = CapabilityDenied("too_many_redirects");

/// O plugin instalado, identificado pelos bytes verificados e nunca por JSON do processo isolado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginArtifact {
    plugin_id: String,
    sha256: String,
}

impl PluginArtifact {
    pub fn new(plugin_id: &str, sha256: &str) -> Result<Self> {
        if !is_plugin_id(plugin_id) || !is_sha256_hex(sha256) {
            return Err(CapabilityDenied("invalid_plugin_artifact"));
        }
        Ok(Self { plugin_id: plugin_id.to_owned(), sha256: sha256.to_owned() })
    }

    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

/// O que a pessoa aprovou, lido de novo do registro a cada decisão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpGrant {
    pub artifact: PluginArtifact,
    pub enabled: bool,
    pub permissions: Permissions,
    pub declared_origins: BTreeSet<String>,
    pub approved_origins: BTreeSet<String>,
}

/// Um pedido que passou pela regra: só GET, sem corpo, com poucos cabeçalhos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequestPlan {
    pub artifact: PluginArtifact,
    pub url: String,
    pub origin: String,
    pub host: String,
    pub port: u16,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub redirects: u32,
}

impl HttpRequestPlan {
    pub fn method(&self) -> &'static str {
        "GET"
    }
}

/// Os únicos endereços aos quais o transporte pode se ligar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionPlan {
    pub request: HttpRequestPlan,
    pub addresses: Vec<IpAddr>,
    pub max_response_bytes: usize,
}

/// Só caracteres visíveis do ASCII, sem `\`, sem `#` e sem `%` solto.
fn safe_reference(value: &str) -> Result<&str> {
    let length = value.chars().count();
    let visible = value.chars().all(|c| ('\u{21}'..='\u{7e}').contains(&c));
    let bad_escape = value.match_indices('%').any(|(at, _)| {
        let escape = value.get(at + 1..at + 3);
        !escape.is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
    });
    if length == 0 || length > MAX_URL_CHARS || !visible || value.contains(['\\', '#']) || bad_escape {
        return Err(INVALID_URL);
    }
    Ok(value)
}

/// `host` e `:porta`, nada além disso (sem usuário, sem colchetes).
fn authority(netloc: &str) -> Option<(&str, Option<&str>)> {
    let (host, port) = match netloc.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (netloc, None),
    };
    let host_ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let port_ok = port.is_none_or(|port| {
        (1..=5).contains(&port.len())
            && port.starts_with(|c: char| ('1'..='9').contains(&c))
            && port.bytes().all(|byte| byte.is_ascii_digit())
    });
    (host_ok && port_ok).then_some((host, port))
}

/// Um nome de domínio completo, em ASCII: nunca nome simples, número ambíguo nem endereço.
fn is_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let edge = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    (1..=63).contains(&bytes.len())
        && edge(bytes[0])
        && edge(bytes[bytes.len() - 1])
        && bytes.iter().all(|byte| edge(*byte) || *byte == b'-')
}

struct Destination {
    url: String,
    origin: String,
    host: String,
    port: u16,
    target: String,
}

fn destination(raw: &str) -> Result<Destination> {
    let raw = safe_reference(raw)?;
    let parts = url::split(raw);
    let Some((host, port)) = authority(&parts.netloc) else { return Err(INVALID_URL) };
    if parts.scheme != "https" || !raw.starts_with("https://") {
        return Err(INVALID_URL);
    }
    let host = host.to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let top = labels[labels.len() - 1];
    if host.len() > 253
        || labels.len() < 2
        || !top.starts_with(|c: char| c.is_ascii_alphabetic())
        || !labels.iter().all(|label| is_label(label))
    {
        return Err(INVALID_URL);
    }
    let port = match port {
        Some(text) => text.parse::<u32>().ok().filter(|port| *port <= 65535).ok_or(INVALID_URL)? as u16,
        None => 443,
    };
    let origin = if port == 443 { format!("https://{host}") } else { format!("https://{host}:{port}") };
    let path = if parts.path.is_empty() { "/" } else { parts.path.as_str() };
    let target = if parts.query.is_empty() { path.to_owned() } else { format!("{path}?{}", parts.query) };
    if target.starts_with("//") {
        return Err(INVALID_URL);
    }
    Ok(Destination { url: format!("{origin}{target}"), origin, host, port, target })
}

/// Só `Accept` e `Accept-Language`, sem repetição e com valores simples.
fn headers(value: Option<&Value>) -> Result<Vec<(String, String)>> {
    let empty = serde_json::Map::new();
    let map = match value {
        None => &empty,
        Some(Value::Object(map)) => map,
        Some(_) => return Err(INVALID_HEADERS),
    };
    if map.len() > ALLOWED_HEADERS.len() {
        return Err(INVALID_HEADERS);
    }
    let mut result: Vec<(String, String)> = Vec::new();
    for (key, data) in map {
        let name = key.to_lowercase();
        let Some(text) = data.as_str() else { return Err(INVALID_HEADERS) };
        let simple = text.chars().all(|c| (' '..='~').contains(&c));
        let bounded = !text.is_empty() && text.chars().count() <= MAX_HEADER_CHARS;
        let known = ALLOWED_HEADERS.contains(&name.as_str()) && !result.iter().any(|(seen, _)| *seen == name);
        if key.chars().count() > 32 || !known || !bounded || text != text.trim() || !simple {
            return Err(INVALID_HEADERS);
        }
        result.push((name, text.to_owned()));
    }
    result.sort();
    Ok(result)
}

fn v4_in(address: Ipv4Addr, network: [u8; 4], bits: u32) -> bool {
    let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
    u32::from(address) & mask == u32::from(Ipv4Addr::from(network)) & mask
}

fn v6_in(address: Ipv6Addr, network: Ipv6Addr, bits: u32) -> bool {
    let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
    u128::from(address) & mask == u128::from(network) & mask
}

/// Um endereço IPv4 que não é público: privado, de uso especial, multicast ou reservado.
fn is_blocked_v4(address: Ipv4Addr) -> bool {
    const BLOCKED: [([u8; 4], u32); 15] = [
        ([0, 0, 0, 0], 8),
        ([10, 0, 0, 0], 8),
        ([100, 64, 0, 0], 10),
        ([127, 0, 0, 0], 8),
        ([169, 254, 0, 0], 16),
        ([172, 16, 0, 0], 12),
        ([192, 0, 0, 0], 24),
        ([192, 0, 2, 0], 24),
        ([192, 88, 99, 0], 24),
        ([192, 168, 0, 0], 16),
        ([198, 18, 0, 0], 15),
        ([198, 51, 100, 0], 24),
        ([203, 0, 113, 0], 24),
        ([224, 0, 0, 0], 4),
        ([240, 0, 0, 0], 4),
    ];
    BLOCKED.iter().any(|(network, bits)| v4_in(address, *network, *bits))
}

/// IPv6 só vale dentro de `2000::/3`, fora de 6to4, Teredo e protocolos de uso especial.
fn is_blocked_v6(address: Ipv6Addr) -> bool {
    let network = |text: &str| text.parse::<Ipv6Addr>().unwrap_or(Ipv6Addr::UNSPECIFIED);
    if !v6_in(address, network("2000::"), 3) {
        return true;
    }
    [("2001::", 23), ("2001:db8::", 32), ("2002::", 16), ("3fff::", 20)]
        .iter()
        .any(|(text, bits)| v6_in(address, network(text), *bits))
}

/// Aceita só um endereço público, escrito sem zona (`%`) e com até 45 letras.
fn public_address(text: &str) -> Result<IpAddr> {
    if text.chars().count() > 45 || text.contains('%') {
        return Err(UNSAFE_ANSWER);
    }
    let address = text.parse::<IpAddr>().map_err(|_| UNSAFE_ANSWER)?;
    let blocked = match address {
        IpAddr::V4(address) => is_blocked_v4(address),
        IpAddr::V6(address) => is_blocked_v6(address),
    };
    if blocked { Err(UNSAFE_ANSWER) } else { Ok(address) }
}

/// Decide, a cada passo, se o pedido do plugin pode seguir. Lê o que foi aprovado de novo a
/// cada decisão: um plugin desativado ou sem permissão para de funcionar no meio do caminho.
pub struct PortableHttpPolicy {
    load_grant: Box<dyn Fn(&PluginArtifact) -> Option<HttpGrant> + Send + Sync>,
}

impl PortableHttpPolicy {
    pub fn new(load_grant: impl Fn(&PluginArtifact) -> Option<HttpGrant> + Send + Sync + 'static) -> Self {
        Self { load_grant: Box::new(load_grant) }
    }

    fn require_grant(&self, artifact: &PluginArtifact, origin: &str) -> Result<()> {
        let allowed = (self.load_grant)(artifact).is_some_and(|grant| {
            grant.artifact == *artifact
                && grant.enabled
                && grant.permissions.contains(&Permission::Network)
                && grant.declared_origins.contains(origin)
                && grant.approved_origins.contains(origin)
        });
        if allowed { Ok(()) } else { Err(PERMISSION_DENIED) }
    }

    /// O primeiro pedido: `{url, method?, headers?}`, só GET e sem corpo.
    pub fn request(&self, artifact: &PluginArtifact, args: &Value) -> Result<HttpRequestPlan> {
        let Some(map) = args.as_object() else { return Err(INVALID_REQUEST) };
        if map.len() > 3 || map.keys().any(|key| !["url", "method", "headers"].contains(&key.as_str())) {
            return Err(INVALID_REQUEST);
        }
        if map.get("method").is_some_and(|method| method != "GET") {
            return Err(INVALID_METHOD);
        }
        let Some(Value::String(address)) = map.get("url") else { return Err(INVALID_URL) };
        let place = destination(address)?;
        let headers = headers(map.get("headers"))?;
        self.require_grant(artifact, &place.origin)?;
        Ok(HttpRequestPlan {
            artifact: artifact.clone(),
            url: place.url,
            origin: place.origin,
            host: place.host,
            port: place.port,
            target: place.target,
            headers,
            redirects: 0,
        })
    }

    /// Um redirecionamento: no máximo três e sempre para a mesma origem.
    pub fn redirect(&self, previous: &HttpRequestPlan, location: &str) -> Result<HttpRequestPlan> {
        self.require_grant(&previous.artifact, &previous.origin)?;
        if previous.redirects >= MAX_REDIRECTS {
            return Err(TOO_MANY_REDIRECTS);
        }
        let reference = safe_reference(location)?;
        if reference.starts_with("//") {
            return Err(INVALID_URL);
        }
        let place = destination(&url::join(&previous.url, reference))?;
        // Outra origem aprovada só vale se o plugin a pedir de propósito.
        if place.origin != previous.origin {
            return Err(REDIRECT_DENIED);
        }
        self.require_grant(&previous.artifact, &place.origin)?;
        Ok(HttpRequestPlan {
            artifact: previous.artifact.clone(),
            url: place.url,
            origin: place.origin,
            host: place.host,
            port: place.port,
            target: place.target,
            headers: previous.headers.clone(),
            redirects: previous.redirects + 1,
        })
    }

    /// As respostas do DNS: qualquer endereço não público recusa todas.
    pub fn after_dns<'a>(
        &self,
        request: &HttpRequestPlan,
        answers: impl IntoIterator<Item = &'a str>,
    ) -> Result<ConnectionPlan> {
        let mut addresses: Vec<IpAddr> = Vec::new();
        for (index, answer) in answers.into_iter().enumerate() {
            if index >= MAX_DNS_ANSWERS {
                return Err(UNSAFE_ANSWER);
            }
            let address = public_address(answer)?;
            if !addresses.contains(&address) {
                addresses.push(address);
            }
        }
        if addresses.is_empty() {
            return Err(UNSAFE_ANSWER);
        }
        self.require_grant(&request.artifact, &request.origin)?;
        Ok(ConnectionPlan { request: request.clone(), addresses, max_response_bytes: MAX_RESPONSE_BYTES })
    }

    /// Antes de mandar qualquer byte: o endereço realmente ligado é um dos permitidos?
    pub fn verify_peer(&self, connection: &ConnectionPlan, actual_address: &str) -> Result<()> {
        if !connection.addresses.contains(&public_address(actual_address)?) {
            return Err(UNEXPECTED_PEER);
        }
        self.require_grant(&connection.request.artifact, &connection.request.origin)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;

    const ORIGIN: &str = "https://archive.example";
    const SECOND: &str = "https://second.example:8443";

    fn artifact() -> PluginArtifact {
        PluginArtifact::new("org.keytune.example", &"1".repeat(64)).unwrap()
    }

    fn grant() -> HttpGrant {
        let origins: BTreeSet<String> = [ORIGIN, SECOND].iter().map(|origin| (*origin).to_owned()).collect();
        HttpGrant {
            artifact: artifact(),
            enabled: true,
            permissions: [Permission::Network].into_iter().collect(),
            declared_origins: origins.clone(),
            approved_origins: origins,
        }
    }

    /// A regra e o consentimento que ela lê, para os testes trocarem no meio do caminho.
    fn policy() -> (PortableHttpPolicy, Arc<Mutex<Option<HttpGrant>>>) {
        let current = Arc::new(Mutex::new(Some(grant())));
        let shared = current.clone();
        (PortableHttpPolicy::new(move |_| shared.lock().unwrap().clone()), current)
    }

    fn denied(result: Result<impl fmt::Debug>, code: &str) {
        assert_eq!(result.unwrap_err().0, code);
    }

    #[test]
    fn the_origin_is_canonical_and_the_request_is_a_bounded_anonymous_get() {
        let (policy, _) = policy();
        let plan = policy
            .request(
                &artifact(),
                &json!({
                    "url": "https://ARCHIVE.example:443/items?q=caf%C3%A9",
                    "method": "GET",
                    "headers": {"Accept": "application/json", "accept-language": "pt-BR"},
                }),
            )
            .unwrap();
        assert_eq!((plan.origin.as_str(), plan.host.as_str(), plan.port), (ORIGIN, "archive.example", 443));
        assert_eq!(plan.target, "/items?q=caf%C3%A9");
        assert_eq!(plan.url, format!("{}{}", plan.origin, plan.target));
        let expected = [("accept", "application/json"), ("accept-language", "pt-BR")];
        assert_eq!(plan.headers, expected.map(|(name, value)| (name.to_owned(), value.to_owned())));
        assert_eq!(plan.method(), "GET");
    }

    #[test]
    fn the_exact_declared_and_approved_origin_and_artifact_are_required() {
        let (policy, current) = policy();
        assert_eq!(policy.request(&artifact(), &json!({"url": SECOND})).unwrap().port, 8443);
        for url in [
            "https://notarchive.example",
            "https://www.archive.example",
            "https://archive.example:444",
            "https://archive.example.evil.example",
            "https://second.example",
        ] {
            denied(policy.request(&artifact(), &json!({"url": url})), "network_permission_denied");
        }
        let other = PluginArtifact::new("org.keytune.example", &"2".repeat(64)).unwrap();
        let altered = [
            None,
            Some(HttpGrant { enabled: false, ..grant() }),
            Some(HttpGrant { permissions: Permissions::new(), ..grant() }),
            Some(HttpGrant { approved_origins: BTreeSet::new(), ..grant() }),
            Some(HttpGrant { declared_origins: BTreeSet::new(), ..grant() }),
            Some(HttpGrant { artifact: other, ..grant() }),
        ];
        for value in altered {
            *current.lock().unwrap() = value;
            denied(
                policy.request(&artifact(), &json!({"url": format!("{ORIGIN}/browse")})),
                "network_permission_denied",
            );
        }
    }

    #[test]
    fn uncanonical_or_ambiguous_urls_are_refused() {
        let (policy, _) = policy();
        let long = format!("https://archive.example/{}", "x".repeat(2048));
        for url in [
            "http://archive.example",
            "https://archive.example.",
            "https://archive.example:0443",
            "https://archive.example:70000",
            "https://archive.example@other.example",
            "https://user:secret@archive.example",
            "https://arch%69ve.example",
            "https://archive.example\\path",
            "https://archive.example//x",
            "https://archive.example/#fragment",
            "https://archive.example/%z0",
            "https://archive.example/x\r\n",
            "https://archive.example/café",
            long.as_str(),
            "https://localhost",
            "https://[::1]",
            "https://127.0.0.1",
            "https://0x7f.0x00.0x00.0x01",
        ] {
            denied(policy.request(&artifact(), &json!({"url": url})), "invalid_http_url");
        }
    }

    #[test]
    fn there_is_no_body_other_method_auth_or_ambient_header() {
        let (policy, _) = policy();
        let arguments = [
            json!({"method": "POST"}),
            json!({"method": "HEAD"}),
            json!({"method": null}),
            json!({"body": null}),
            json!({"cookies": "secret"}),
            json!({"headers": null}),
            json!({"headers": {"Authorization": "secret"}}),
            json!({"headers": {"Cookie": "secret"}}),
            json!({"headers": {"Proxy-Authorization": "secret"}}),
            json!({"headers": {"Host": "elsewhere"}}),
            json!({"headers": {"Referer": "https://user.example"}}),
            json!({"headers": {"Range": "bytes=0-9"}}),
            json!({"headers": {"Accept": "anything\r\nCookie: secret"}}),
            json!({"headers": {"Accept": " x"}}),
            json!({"headers": {"Accept": "x".repeat(513)}}),
            json!({"headers": {"Accept": "x", "ACCEPT": "y"}}),
        ];
        for extra in arguments {
            let mut request = json!({"url": format!("{ORIGIN}/browse")});
            request.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let error = policy.request(&artifact(), &request).unwrap_err();
            assert!(!error.to_string().contains("secret"), "{request}");
        }
        denied(policy.request(&artifact(), &json!(["url"])), "invalid_http_request");
        denied(policy.request(&artifact(), &json!({"url": 5})), "invalid_http_url");
    }

    #[test]
    fn redirects_check_the_consent_again_and_stay_on_the_same_origin() {
        let (policy, current) = policy();
        let original = policy.request(&artifact(), &json!({"url": format!("{ORIGIN}/x/browse")})).unwrap();
        let redirected = policy.redirect(&original, "../items?page=2").unwrap();
        assert_eq!(redirected.target, "/items?page=2");
        assert_eq!(redirected.redirects, 1);
        assert_eq!(policy.redirect(&redirected, &format!("{ORIGIN}/next")).unwrap().redirects, 2);
        denied(policy.redirect(&original, &format!("{SECOND}/next")), "redirect_origin_denied");
        for reference in ["http://archive.example", "//archive.example/next", "/x#frag", "/x\r"] {
            assert!(policy.redirect(&original, reference).is_err(), "{reference}");
        }
        current.lock().unwrap().as_mut().unwrap().enabled = false;
        denied(policy.redirect(&original, "/next"), "network_permission_denied");
    }

    #[test]
    fn the_number_of_redirects_is_bounded() {
        let (policy, _) = policy();
        let mut plan = policy.request(&artifact(), &json!({"url": format!("{ORIGIN}/browse")})).unwrap();
        for hop in 0..MAX_REDIRECTS {
            plan = policy.redirect(&plan, &format!("/next/{hop}")).unwrap();
        }
        denied(policy.redirect(&plan, "/one-more"), "too_many_redirects");
    }

    #[test]
    fn dns_answers_and_the_connected_peer_fail_closed() {
        let (policy, current) = policy();
        let plan = policy.request(&artifact(), &json!({"url": format!("{ORIGIN}/browse")})).unwrap();
        let (v4, v6) = ("8.8.8.8", "2600:1900::1");
        let result = policy.after_dns(&plan, [v4, v4, v6]).unwrap();
        assert_eq!(result.addresses, [v4.parse::<IpAddr>().unwrap(), v6.parse().unwrap()]);
        assert_eq!(result.max_response_bytes, MAX_RESPONSE_BYTES);
        assert_eq!(HTTP_DEADLINE_SECONDS, 5);
        policy.verify_peer(&result, "2600:1900:0:0:0:0:0:1").unwrap();
        denied(policy.verify_peer(&result, "1.1.1.1"), "unexpected_http_peer");
        denied(policy.verify_peer(&result, "127.0.0.1"), "unsafe_dns_answer");
        for bad in [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "192.0.0.9",
            "192.88.99.1",
            "192.168.0.1",
            "192.0.2.1",
            "198.18.0.10",
            "224.10.0.1",
            "240.0.0.1",
            "::",
            "::1",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
            "2001:0:1234::1",
            "2002:0808:0808::1",
            "2001:db8::1",
            "3fff::1",
            "fc00::1",
            "fe80::1%3",
            "ff02::1",
            "invalid",
        ] {
            denied(policy.after_dns(&plan, [v4, bad]), "unsafe_dns_answer");
        }
        denied(policy.after_dns(&plan, []), "unsafe_dns_answer");
        denied(policy.after_dns(&plan, vec![v4; MAX_DNS_ANSWERS + 1]), "unsafe_dns_answer");
        *current.lock().unwrap() = None;
        denied(policy.after_dns(&plan, [v4]), "network_permission_denied");
        denied(policy.verify_peer(&result, v4), "network_permission_denied");
    }

    #[test]
    fn well_known_public_addresses_are_accepted() {
        for good in [
            "1.1.1.1",
            "8.8.4.4",
            "93.184.216.34",
            "172.32.0.1",
            "100.63.255.255",
            "192.31.196.1",
            "2606:4700:4700::1111",
            "2a00:1450:4001::1",
        ] {
            assert!(public_address(good).is_ok(), "{good}");
        }
        assert!(public_address("010.0.0.1").is_err());
        assert!(public_address(&"1".repeat(46)).is_err());
    }

    #[test]
    fn an_artifact_needs_a_real_id_and_a_lowercase_digest() {
        assert!(PluginArtifact::new("org.keytune.example", &"a".repeat(64)).is_ok());
        for (id, digest) in
            [("", "a".repeat(64)), ("org.keytune.example", "A".repeat(64)), ("org.keytune.example", "a".repeat(63))]
        {
            assert_eq!(PluginArtifact::new(id, &digest).unwrap_err().0, "invalid_plugin_artifact");
        }
    }
}
