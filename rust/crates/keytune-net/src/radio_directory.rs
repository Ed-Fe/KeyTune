//! Publicar uma rádio no diretório do Radio Browser (`radio/submission.py` e
//! `RadioService.add_to_directory` do Python).
//!
//! O cadastro é público: o KeyTune não consegue desfazê-lo nem editá-lo.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::Value;

use crate::http;
use crate::radio::{self, Station};

pub const NAME_LIMIT: usize = 400;

/// O que se envia ao diretório.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Submission {
    pub name: String,
    pub url: String,
    pub country_code: String,
    pub language_codes: String,
    pub tags: String,
    pub homepage: String,
    pub favicon: String,
}

/// O campo com o primeiro erro, para a janela levar o foco até ele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Url,
    CountryCode,
    Homepage,
    Favicon,
}

fn comma_list(value: &str) -> String {
    value.split(',').map(str::trim).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(",")
}

/// O endereço, se é `http` ou `https` com servidor; `None` para qualquer outra coisa, inclusive em branco.
pub fn web_address(value: &str) -> Option<String> {
    http_url(value).filter(|address| !address.is_empty())
}

/// O endereço se for http(s) com servidor; vazio se estiver em branco; `None` se não vale.
fn http_url(value: &str) -> Option<String> {
    let text = value.trim();
    if text.is_empty() {
        return Some(String::new());
    }
    let (scheme, rest) = text.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) {
        return None;
    }
    let server = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // Um endereço IPv6 entre colchetes só vale se os colchetes fecham.
    let brackets_match = server.contains('[') == server.contains(']');
    (!server.is_empty() && brackets_match).then(|| text.to_owned())
}

/// O que será enviado, uma linha por dado, e o aviso de que o cadastro é público.
pub fn preview(submission: &Submission) -> String {
    let line = |template: &str, value: &str| tr(template).replace("{value}", value);
    let mut lines = vec![line("Nome: {value}", &submission.name), line("Endereço do stream: {value}", &submission.url)];
    let optional = [
        ("Código do país: {value}", &submission.country_code),
        ("Códigos de idioma: {value}", &submission.language_codes),
        ("Gêneros: {value}", &submission.tags),
        ("Site: {value}", &submission.homepage),
        ("Endereço do ícone: {value}", &submission.favicon),
    ];
    lines.extend(optional.iter().filter(|(_, value)| !value.is_empty()).map(|(template, value)| line(template, value)));
    lines.push(String::new());
    lines.push(tr("O cadastro é público e o KeyTune não pode desfazê-lo."));
    lines.join("\n")
}

/// Nome e endereço só entram quando há uma única rádio ainda fora do diretório.
pub fn initial(country_code: &str, selected: &[Option<&Station>]) -> Submission {
    let country_code = country_code.trim().to_uppercase();
    if let [Some(station)] = selected
        && station.station_uuid.trim().is_empty()
    {
        return Submission {
            name: station.name.trim().to_owned(),
            url: station.stream_url.trim().to_owned(),
            country_code,
            ..Submission::default()
        };
    }
    Submission { country_code, ..Submission::default() }
}

/// O primeiro erro de um cadastro, com o campo e a mensagem; sem erro, o que enviar.
pub fn validate(entered: &Submission) -> Result<Submission, (Field, String)> {
    let name = entered.name.trim();
    if name.is_empty() {
        return Err((Field::Name, tr("Digite o nome da rádio.")));
    }
    if name.chars().count() > NAME_LIMIT {
        return Err((Field::Name, tr!("O nome pode ter no máximo {limit} caracteres.", limit = NAME_LIMIT)));
    }
    if entered.url.trim().is_empty() {
        return Err((Field::Url, tr("Digite o endereço do stream.")));
    }
    let url = match http_url(&entered.url) {
        Some(url) if !url.is_empty() => url,
        _ => return Err((Field::Url, tr("O endereço do stream precisa começar com http:// ou https://."))),
    };
    let country = entered.country_code.trim();
    if !country.is_empty() && !(country.chars().count() == 2 && country.chars().all(char::is_alphabetic)) {
        return Err((Field::CountryCode, tr("O código do país fica em branco ou tem duas letras, como BR.")));
    }
    let Some(homepage) = http_url(&entered.homepage) else {
        return Err((Field::Homepage, tr("O site precisa começar com http:// ou https://.")));
    };
    let Some(favicon) = http_url(&entered.favicon) else {
        return Err((Field::Favicon, tr("O endereço do ícone precisa começar com http:// ou https://.")));
    };
    Ok(Submission {
        name: name.to_owned(),
        url,
        country_code: country.to_uppercase(),
        language_codes: comma_list(&entered.language_codes),
        tags: comma_list(&entered.tags),
        homepage,
        favicon,
    })
}

/// O que aconteceu ao publicar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Added,
    Duplicate,
    Rejected,
    /// A consulta de duplicata falhou: nada foi enviado.
    CheckFailed,
    /// O envio não respondeu: a rádio pode ter sido gravada mesmo assim.
    Uncertain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub status: Status,
    /// A mensagem do diretório, quando há.
    pub message: String,
    pub uuid: String,
    pub existing_name: String,
}

impl Outcome {
    fn of(status: Status) -> Self {
        Self { status, message: String::new(), uuid: String::new(), existing_name: String::new() }
    }
}

/// `(aceito, mensagem, uuid)`. `ok` ausente ou falso, em texto ou booleano, é recusa.
fn read_answer(answer: &Value) -> (bool, String, String) {
    let text = |key: &str| answer.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
    let accepted = match answer.get("ok") {
        Some(Value::Bool(ok)) => *ok,
        Some(Value::String(ok)) => ok.trim().eq_ignore_ascii_case("true"),
        _ => false,
    };
    (accepted, text("message"), text("uuid"))
}

fn existing_name(matches: &[Value]) -> String {
    let named = matches.iter().filter_map(|entry| entry.get("name")?.as_str());
    named.map(str::trim).find(|name| !name.is_empty()).unwrap_or_default().to_owned()
}

/// Confere se o endereço já existe e, só então, publica. Uma tentativa de envio.
///
/// Se a consulta de duplicata falhar, nada é enviado. Se o envio em si falhar, o
/// resultado é incerto: a estação pode ter sido gravada mesmo assim.
pub fn add_to_directory(submission: &Submission) -> Outcome {
    let found = match radio::get("stations/byurl", &[("url", submission.url.trim())]) {
        Ok(Value::Array(found)) => found,
        Ok(_) | Err(_) => return Outcome::of(Status::CheckFailed),
    };
    if !found.is_empty() {
        return Outcome { existing_name: existing_name(&found), ..Outcome::of(Status::Duplicate) };
    }
    // O espelho é escolhido antes. Se o envio falhar, não há segunda tentativa: um
    // tempo esgotado pode ter gravado a estação, e repetir noutro espelho a duplicaria.
    let Some(server) = radio::servers().into_iter().next() else { return Outcome::of(Status::Uncertain) };
    let fields = [
        ("name", submission.name.as_str()),
        ("url", &submission.url),
        ("homepage", &submission.homepage),
        ("favicon", &submission.favicon),
        ("countrycode", &submission.country_code),
        ("languagecodes", &submission.language_codes),
        ("tags", &submission.tags),
    ];
    let answer = match http::post_form(&format!("https://{server}/json/add"), &fields) {
        Ok(answer) => answer,
        Err(_) => return Outcome::of(Status::Uncertain),
    };
    let (accepted, message, uuid) = read_answer(&answer);
    let status = if accepted { Status::Added } else { Status::Rejected };
    Outcome { message, uuid, ..Outcome::of(status) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entered(change: impl FnOnce(&mut Submission)) -> Submission {
        let mut submission = Submission {
            name: "Rádio Nova".into(),
            url: "https://stream.example/a".into(),
            country_code: "BR".into(),
            ..Submission::default()
        };
        change(&mut submission);
        submission
    }

    fn field_of(change: impl FnOnce(&mut Submission)) -> Option<Field> {
        validate(&entered(change)).err().map(|(field, _)| field)
    }

    #[test]
    fn accepts_a_complete_station_and_drops_blank_optional_parts() {
        let submission = validate(&Submission {
            name: "  Rádio Nova  ".into(),
            url: " https://stream.example/a ".into(),
            country_code: " br ".into(),
            language_codes: " pt, ,en ".into(),
            tags: " rock, jazz ".into(),
            homepage: String::new(),
            favicon: " https://example.com/icon.png ".into(),
        })
        .unwrap();
        assert_eq!(submission.name, "Rádio Nova");
        assert_eq!(submission.url, "https://stream.example/a");
        assert_eq!(submission.country_code, "BR");
        assert_eq!(submission.language_codes, "pt,en");
        assert_eq!(submission.tags, "rock,jazz");
        assert_eq!(submission.homepage, "");
        assert_eq!(submission.favicon, "https://example.com/icon.png");
    }

    #[test]
    fn the_name_is_required_and_limited_to_400_characters() {
        let (field, message) = validate(&entered(|s| s.name = "   ".into())).unwrap_err();
        assert_eq!((field, message.as_str()), (Field::Name, "Digite o nome da rádio."));
        assert!(validate(&entered(|s| s.name = "a".repeat(NAME_LIMIT))).is_ok());
        let (field, message) = validate(&entered(|s| s.name = "a".repeat(NAME_LIMIT + 1))).unwrap_err();
        assert_eq!(field, Field::Name);
        assert!(message.contains("400"), "{message}");
    }

    #[test]
    fn the_stream_address_must_be_http_or_https() {
        for url in ["", "   ", "ftp://example.com/a", "notaurl", "http://", "https://", "http://[x"] {
            assert_eq!(field_of(|s| s.url = url.into()), Some(Field::Url), "{url}");
        }
        let kept = validate(&entered(|s| s.url = "HTTP://Example.com/Live".into())).unwrap();
        assert_eq!(kept.url, "HTTP://Example.com/Live");
        let (_, message) = validate(&entered(|s| s.url = "http://[x".into())).unwrap_err();
        assert!(message.contains("http://"), "{message}");
    }

    #[test]
    fn only_a_web_address_with_a_server_is_opened() {
        assert_eq!(web_address(" https://rio.example/a ").as_deref(), Some("https://rio.example/a"));
        for refused in
            ["", "  ", "ftp://x.example", "mailto:a@b.c", "javascript:alert(1)", "http://", "file:///C:/x.html"]
        {
            assert_eq!(web_address(refused), None, "{refused}");
        }
    }

    #[test]
    fn the_country_is_blank_or_two_letters() {
        for code in ["", "BR", "br", "bR"] {
            let submission = validate(&entered(|s| s.country_code = code.into())).unwrap();
            assert_eq!(submission.country_code, code.to_uppercase());
        }
        for code in ["B", "BRA", "B1", "12"] {
            assert_eq!(field_of(|s| s.country_code = code.into()), Some(Field::CountryCode), "{code}");
        }
    }

    #[test]
    fn optional_pages_must_be_http_when_filled() {
        assert_eq!(field_of(|s| s.homepage = "ftp://example.com/a".into()), Some(Field::Homepage));
        assert_eq!(field_of(|s| s.favicon = "ftp://example.com/a".into()), Some(Field::Favicon));
        assert_eq!(field_of(|s| s.homepage = "http://[x".into()), Some(Field::Homepage));
        assert_eq!(field_of(|s| s.homepage = "https://example.com/a".into()), None);
        assert_eq!(field_of(|s| s.favicon = String::new()), None);
    }

    #[test]
    fn the_first_invalid_field_is_the_one_reported() {
        let first = field_of(|s| {
            s.name = String::new();
            s.url = "notaurl".into();
            s.country_code = "BRASIL".into();
        });
        assert_eq!(first, Some(Field::Name));
    }

    #[test]
    fn the_preview_lists_each_filled_field_and_the_public_warning() {
        let submission = Submission {
            name: "Rádio Nova".into(),
            url: "https://stream.example/a".into(),
            country_code: "BR".into(),
            language_codes: "pt,en".into(),
            tags: "rock,jazz".into(),
            homepage: "https://example.com".into(),
            favicon: "https://example.com/icon.png".into(),
        };
        let lines: Vec<String> = preview(&submission).lines().map(str::to_owned).collect();
        assert_eq!(
            lines,
            [
                "Nome: Rádio Nova",
                "Endereço do stream: https://stream.example/a",
                "Código do país: BR",
                "Códigos de idioma: pt,en",
                "Gêneros: rock,jazz",
                "Site: https://example.com",
                "Endereço do ícone: https://example.com/icon.png",
                "",
                "O cadastro é público e o KeyTune não pode desfazê-lo.",
            ]
        );
        let bare =
            Submission { name: "Rádio Nova".into(), url: "https://stream.example/a".into(), ..Submission::default() };
        assert_eq!(preview(&bare).lines().count(), 4);
    }

    #[test]
    fn only_one_unlisted_station_is_prefilled() {
        let custom =
            Station { name: "Minha FM".into(), stream_url: "https://mine.example/live".into(), ..Station::default() };
        let listed = Station { station_uuid: "u1".into(), ..custom.clone() };
        let found = initial("br", &[Some(&custom)]);
        assert_eq!(
            (found.name.as_str(), found.url.as_str(), found.country_code.as_str()),
            ("Minha FM", "https://mine.example/live", "BR")
        );
        let empty = initial("BR", &[Some(&listed)]);
        assert_eq!((empty.name.as_str(), empty.url.as_str(), empty.country_code.as_str()), ("", "", "BR"));
        assert_eq!(initial("BR", &[Some(&custom), Some(&custom)]).name, "");
        assert_eq!(initial("", &[None]).country_code, "");
        assert_eq!(initial("BR", &[]).name, "");
    }

    #[test]
    fn the_directory_answer_is_read_loosely() {
        assert_eq!(
            read_answer(&json!({"ok": true, "message": " added ", "uuid": "u"})),
            (true, "added".into(), "u".into())
        );
        assert_eq!(read_answer(&json!({"ok": "True"})).0, true);
        assert_eq!(
            read_answer(&json!({"ok": "false", "message": "invalid url"})),
            (false, "invalid url".into(), String::new())
        );
        assert_eq!(read_answer(&json!({})).0, false);
        assert_eq!(read_answer(&json!([])).0, false);
    }

    #[test]
    fn a_duplicate_names_the_first_station_that_has_a_name() {
        let found = [json!({"name": "", "url": "u"}), json!({"name": "Já existe", "url": "u"})];
        assert_eq!(existing_name(&found), "Já existe");
        assert_eq!(existing_name(&[json!({"url": "u"})]), "");
    }
}
