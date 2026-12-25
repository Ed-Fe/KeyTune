//! O mínimo de `urllib.parse` que as verificações dos plugins usam.

/// As partes de um endereço, como `urlsplit`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Parts {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}

fn is_scheme(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
}

pub fn split(url: &str) -> Parts {
    let url = url.trim_matches(|c: char| c <= ' ');
    let (scheme, rest) = match url.split_once(':') {
        Some((scheme, rest)) if is_scheme(scheme) => (scheme.to_ascii_lowercase(), rest),
        _ => (String::new(), url),
    };
    let (rest, fragment) = rest.split_once('#').map_or((rest, ""), |(rest, fragment)| (rest, fragment));
    let (rest, query) = rest.split_once('?').map_or((rest, ""), |(rest, query)| (rest, query));
    let (netloc, path) = match rest.strip_prefix("//") {
        Some(after) => match after.find('/') {
            Some(slash) => (&after[..slash], &after[slash..]),
            None => (after, ""),
        },
        None => ("", rest),
    };
    Parts {
        scheme,
        netloc: netloc.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        fragment: fragment.to_owned(),
    }
}

impl Parts {
    /// Se havia usuário e senha no endereço.
    pub fn has_credentials(&self) -> bool {
        self.netloc.contains('@')
    }

    fn host_and_port(&self) -> (&str, Option<&str>) {
        let host = self.netloc.rsplit_once('@').map_or(self.netloc.as_str(), |(_, host)| host);
        if let Some(inner) = host.strip_prefix('[') {
            return match inner.split_once(']') {
                Some((address, rest)) => (address, rest.strip_prefix(':')),
                None => (inner, None),
            };
        }
        match host.split_once(':') {
            Some((name, port)) => (name, Some(port)),
            None => (host, None),
        }
    }

    /// O nome do servidor, em minúsculas. `None` se estiver vazio.
    pub fn hostname(&self) -> Option<String> {
        let (host, _) = self.host_and_port();
        (!host.is_empty()).then(|| host.to_lowercase())
    }

    /// A porta. `Err` onde o `.port` do Python levantaria `ValueError`.
    pub fn port(&self) -> Result<Option<u16>, ()> {
        match self.host_and_port().1 {
            None | Some("") => Ok(None),
            Some(port) if port.bytes().all(|byte| byte.is_ascii_digit()) => {
                port.parse::<u32>().ok().filter(|port| *port <= 65535).map(|port| Some(port as u16)).ok_or(())
            }
            Some(_) => Err(()),
        }
    }
}

/// `posixpath.normpath` só para os pontos: tira `.` e `..`.
fn remove_dot_segments(path: &str) -> String {
    let mut output: Vec<&str> = Vec::new();
    let segments: Vec<&str> = path.split('/').collect();
    let last = segments.len().saturating_sub(1);
    for (index, segment) in segments.iter().enumerate() {
        match *segment {
            "." => {
                if index == last {
                    output.push("");
                }
            }
            ".." => {
                if output.len() > 1 {
                    output.pop();
                }
                if index == last {
                    output.push("");
                }
            }
            other => output.push(other),
        }
    }
    let joined = output.join("/");
    if joined.is_empty() { "/".to_owned() } else { joined }
}

/// `urljoin(base, reference)` para endereços absolutos.
pub fn join(base: &str, reference: &str) -> String {
    let reference_parts = split(reference);
    if !reference_parts.scheme.is_empty() {
        return reference.to_owned();
    }
    let base_parts = split(base);
    let origin = format!("{}://{}", base_parts.scheme, base_parts.netloc);
    if let Some(rest) = reference.strip_prefix("//") {
        return format!("{}://{rest}", base_parts.scheme);
    }
    if reference.starts_with('/') {
        let path_end = reference.find(['?', '#']).unwrap_or(reference.len());
        return format!("{origin}{}{}", remove_dot_segments(&reference[..path_end]), &reference[path_end..]);
    }
    if reference.starts_with('?') {
        return format!("{origin}{}{reference}", base_parts.path);
    }
    if reference.starts_with('#') {
        let query = if base_parts.query.is_empty() { String::new() } else { format!("?{}", base_parts.query) };
        return format!("{origin}{}{query}{reference}", base_parts.path);
    }
    let directory = base_parts
        .path
        .rsplit_once('/')
        .map_or("/", |(directory, _)| if directory.is_empty() { "/" } else { directory });
    let path_end = reference.find(['?', '#']).unwrap_or(reference.len());
    let merged = format!("{}/{}", directory.trim_end_matches('/'), &reference[..path_end]);
    format!("{origin}{}{}", remove_dot_segments(&merged), &reference[path_end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_urlsplit() {
        let parts = split("https://User:pw@Host.example:8443/a/b?x=1#frag");
        assert_eq!((parts.scheme.as_str(), parts.path.as_str(), parts.query.as_str()), ("https", "/a/b", "x=1"));
        assert_eq!(parts.fragment, "frag");
        assert!(parts.has_credentials());
        assert_eq!(parts.hostname().as_deref(), Some("host.example"));
        assert_eq!(parts.port(), Ok(Some(8443)));
        assert_eq!(split("https://a.example:70000/").port(), Err(()));
        assert_eq!(split("https://a.example:x/").port(), Err(()));
        assert_eq!(split("https://[::1]:99/").hostname().as_deref(), Some("::1"));
        assert_eq!(split("example.com/path").scheme, "");
    }

    #[test]
    fn joins_references() {
        let base = "https://archive.example/x/browse";
        assert_eq!(join(base, "../items?page=2"), "https://archive.example/items?page=2");
        assert_eq!(join(base, "/next"), "https://archive.example/next");
        assert_eq!(join(base, "next"), "https://archive.example/x/next");
        assert_eq!(join(base, "https://other.example/a"), "https://other.example/a");
        assert_eq!(join(base, "//other.example/a"), "https://other.example/a");
        assert_eq!(join(base, "?q=1"), "https://archive.example/x/browse?q=1");
        assert_eq!(join("https://a.example", "b"), "https://a.example/b");
    }
}
