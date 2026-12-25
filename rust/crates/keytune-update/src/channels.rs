//! Versões e canais de atualização, sem depender da janela nem do resto do app.
//!
//! O canal estável recebe só as releases normais (`vX.Y.Z`). O canal alfa recebe
//! também as pré-releases, com versões como `2.7.0-alpha.12`. A comparação segue
//! o SemVer: uma alfa vem antes da estável de mesmo número (`2.7.0-alpha.12` <
//! `2.7.0`), e alfas do mesmo número se ordenam pelo contador (`alpha.9` <
//! `alpha.10`).

use std::fmt;

use serde_json::Value;

pub const STABLE: &str = "stable";
pub const ALPHA: &str = "alpha";
pub const CHANNELS: [&str; 2] = [STABLE, ALPHA];

const ALPHA_LABEL: &str = "alpha";
/// Cada campo do VersionInfo do Windows vai até 65535.
const VERSION_FIELD_MAX: u64 = 65535;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub core: Vec<u64>,
    pub prerelease: Vec<String>,
}

impl Version {
    fn from_core(core: Vec<u64>) -> Self {
        Self { core, prerelease: Vec::new() }
    }

    pub fn is_prerelease(&self) -> bool {
        !self.prerelease.is_empty()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let core: Vec<String> = self.core.iter().map(u64::to_string).collect();
        write!(formatter, "{}", core.join("."))?;
        if self.is_prerelease() {
            write!(formatter, "-{}", self.prerelease.join("."))?;
        }
        Ok(())
    }
}

/// Os pedaços que o texto de uma versão tem: `2.7.0`, `alpha.3`.
struct Pieces<'a> {
    core: &'a str,
    prerelease: Option<&'a str>,
}

/// O que o texto tem depois do `v` opcional. Procura o primeiro número, como a
/// versão em Python: `KeyTune 2.6.0` vira `2.6.0` e o `+build` é ignorado.
fn pieces(value: &str) -> Option<Pieces<'_>> {
    let text = value.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let start = text.find(|letter: char| letter.is_ascii_digit())?;
    let bytes = text.as_bytes();
    let mut end = start;
    loop {
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let more = end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit();
        if !more {
            break;
        }
        end += 1;
    }
    let core = &text[start..end];
    let allowed = |letter: u8| letter.is_ascii_alphanumeric() || letter == b'.' || letter == b'-';
    let prerelease = text[end..].strip_prefix('-').and_then(|rest| {
        let length = rest.bytes().take_while(|letter| allowed(*letter)).count();
        (length > 0).then(|| &rest[..length])
    });
    Some(Pieces { core, prerelease })
}

fn number(text: &str) -> u64 {
    text.parse().unwrap_or(u64::MAX)
}

pub fn normalize_channel(value: &str) -> &'static str {
    if value.trim().to_lowercase() == ALPHA { ALPHA } else { STABLE }
}

/// Lê `v2.7.0-alpha.3`, `2.6.0` ou `KeyTune 2.6`; o que não tiver número vira 0.
pub fn parse_version(value: &str) -> Version {
    let Some(found) = pieces(value) else {
        return Version::from_core(vec![0]);
    };
    let core = found.core.split('.').map(number).collect();
    let prerelease = found.prerelease.unwrap_or_default().split('.').filter(|item| !item.is_empty());
    Version { core, prerelease: prerelease.map(str::to_owned).collect() }
}

/// A versão sem o `v` nem texto em volta, com a parte de pré-release
/// (`2.7.0-alpha.3`).
pub fn normalize_version(value: &str) -> String {
    match pieces(value) {
        Some(Pieces { core, prerelease: Some(prerelease) }) => format!("{core}-{prerelease}"),
        Some(Pieces { core, prerelease: None }) => core.to_owned(),
        None => {
            let text = value.trim();
            text.strip_prefix(['v', 'V']).unwrap_or(text).to_owned()
        }
    }
}

type Identifier = (u8, u64, String);

/// A ordem do SemVer: sem pré-release vem depois de qualquer pré-release do
/// mesmo número, e número vem antes de texto.
fn sort_key(version: &Version) -> (Vec<u64>, u8, Vec<Identifier>) {
    let mut core = version.core.clone();
    while core.len() > 1 && core.last() == Some(&0) {
        core.pop();
    }
    if version.prerelease.is_empty() {
        return (core, 1, Vec::new());
    }
    let identifiers = version.prerelease.iter().map(|item| {
        if item.bytes().all(|letter| letter.is_ascii_digit()) {
            (0, number(item), String::new())
        } else {
            (1, 0, item.to_lowercase())
        }
    });
    (core, 0, identifiers.collect())
}

/// -1, 0 ou 1, como no SemVer; `2.6` e `2.6.0` são iguais.
pub fn compare_versions(left: &str, right: &str) -> i32 {
    compare(&parse_version(left), &parse_version(right))
}

fn compare(left: &Version, right: &Version) -> i32 {
    match sort_key(left).cmp(&sort_key(right)) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    compare_versions(candidate, current) > 0
}

pub fn is_prerelease_version(value: &str) -> bool {
    parse_version(value).is_prerelease()
}

/// A versão que a release diz ter: a etiqueta, ou o nome.
pub fn release_version(payload: &Value) -> String {
    let text = |key: &str| payload.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    normalize_version(text("tag_name").or_else(|| text("name")).unwrap_or_default())
}

/// A release mais nova que o canal aceita, entre as que trazem os arquivos certos.
///
/// O canal estável nunca escolhe uma pré-release, nem uma release cujo número
/// tenha parte de pré-release (`-alpha`), mesmo que alguém esqueça de marcá-la.
/// O alfa escolhe a mais nova de todas, estável ou alfa. Rascunhos ficam de fora.
pub fn pick_release<'a>(
    releases: &'a [Value],
    channel: &str,
    has_required_assets: impl Fn(&Value) -> bool,
) -> Option<&'a Value> {
    let channel = normalize_channel(channel);
    let flag = |payload: &Value, key: &str| payload.get(key).and_then(Value::as_bool).unwrap_or(false);
    let mut best: Option<(&Value, (Vec<u64>, u8, Vec<Identifier>))> = None;
    for payload in releases {
        if !payload.is_object() || flag(payload, "draft") {
            continue;
        }
        let version_text = release_version(payload);
        if !version_text.starts_with(|letter: char| letter.is_ascii_digit()) {
            continue;
        }
        let version = parse_version(&version_text);
        if channel == STABLE && (flag(payload, "prerelease") || version.is_prerelease()) {
            continue;
        }
        if !has_required_assets(payload) {
            continue;
        }
        let key = sort_key(&version);
        if best.as_ref().is_none_or(|(_, best_key)| key > *best_key) {
            best = Some((payload, key));
        }
    }
    best.map(|(payload, _)| payload)
}

/// O número de uma alfa: `<base>-alpha.<build_number>`.
///
/// A base é a versão do código. Se já existe uma estável com esse número ou
/// maior, a alfa fica logo acima da maior estável (sobe o último número), para
/// que quem está no canal alfa sempre veja a alfa como novidade.
pub fn alpha_version(app_version: &str, published: &[&str], build_number: u64) -> Result<String, String> {
    if build_number < 1 {
        return Err("build_number must be positive".to_owned());
    }
    let mut base = parse_version(app_version).core;
    let is_release_tag = |text: &str| {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        text.starts_with(|letter: char| letter.is_ascii_digit())
    };
    let stable = published.iter().filter(|text| is_release_tag(text)).map(|text| parse_version(text));
    let newest = stable.filter(|version| !version.is_prerelease()).max_by_key(sort_key);
    if let Some(newest) = newest {
        if compare(&Version::from_core(base.clone()), &Version::from_core(newest.core.clone())) <= 0 {
            base = newest.core;
            while base.len() < 3 {
                base.push(0);
            }
            if let Some(last) = base.last_mut() {
                *last += 1;
            }
        }
    }
    let base: Vec<String> = base.iter().map(u64::to_string).collect();
    Ok(format!("{}-{ALPHA_LABEL}.{build_number}", base.join(".")))
}

/// Quatro números para o Windows (`2.7.0-alpha.12` -> `2.7.0.12`). Um número
/// maior que o campo aceita ficaria recusado pelo Inno Setup, então fica no limite.
pub fn numeric_version(version_text: &str) -> String {
    let version = parse_version(version_text);
    let mut core: Vec<u64> = version.core.iter().take(3).copied().collect();
    core.resize(3, 0);
    let build = version.prerelease.iter().rev().find(|item| item.bytes().all(|letter| letter.is_ascii_digit()));
    core.push(build.map_or(0, |item| number(item)));
    let fields: Vec<String> = core.iter().map(|part| (*part).min(VERSION_FIELD_MAX).to_string()).collect();
    fields.join(".")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn release(tag: &str, prerelease: bool, draft: bool, assets: &[&str]) -> Value {
        let assets: Vec<Value> = assets
            .iter()
            .map(|name| json!({"name": name, "browser_download_url": format!("https://example.invalid/{tag}/{name}"), "size": 10}))
            .collect();
        json!({
            "tag_name": tag, "name": format!("KeyTune {tag}"), "prerelease": prerelease, "draft": draft,
            "html_url": format!("https://example.invalid/{tag}"), "body": format!("Notas {tag}"), "assets": assets,
        })
    }

    const FILES: [&str; 2] = ["KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256"];

    fn assert_ordered(versions: &[&str]) {
        for pair in versions.windows(2) {
            let (older, newer) = (pair[0], pair[1]);
            assert!(is_newer_version(newer, older), "{newer} deveria ser maior que {older}");
            assert!(!is_newer_version(older, newer), "{older} não deveria ser maior que {newer}");
        }
    }

    fn tags(picked: Option<&Value>) -> Option<&str> {
        picked.and_then(|payload| payload["tag_name"].as_str())
    }

    #[test]
    fn strips_prefix_and_keeps_prerelease() {
        assert_eq!(normalize_version("v2.7.0-alpha.3"), "2.7.0-alpha.3");
        assert_eq!(normalize_version("v2.6.0"), "2.6.0");
        assert_eq!(normalize_version(" V2.6 "), "2.6");
    }

    #[test]
    fn ignores_text_around_and_build_metadata() {
        assert_eq!(normalize_version("KeyTune 2.6.0"), "2.6.0");
        assert_eq!(normalize_version("2.7.0-alpha.3+abc123"), "2.7.0-alpha.3");
        assert_eq!(normalize_version("sem versão"), "sem versão");
    }

    #[test]
    fn stable_versions_compare_numerically() {
        assert_ordered(&["2.5.0", "2.6.0", "2.9.0", "2.10.0", "10.0.0"]);
    }

    #[test]
    fn alpha_comes_before_stable_of_the_same_number() {
        assert_ordered(&["2.6.0", "2.7.0-alpha.1", "2.7.0-alpha.2", "2.7.0"]);
    }

    #[test]
    fn alpha_counter_is_numeric() {
        assert_ordered(&["2.7.0-alpha.9", "2.7.0-alpha.10", "2.7.0-alpha.100"]);
    }

    #[test]
    fn alpha_after_a_stable_patch_bump_is_newer_than_the_stable() {
        assert_ordered(&["2.6.0", "2.6.1-alpha.1", "2.6.1"]);
    }

    #[test]
    fn semver_prerelease_precedence() {
        assert_ordered(&[
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ]);
    }

    #[test]
    fn trailing_zeros_and_prefix_do_not_matter() {
        assert_eq!(compare_versions("2.6", "v2.6.0"), 0);
        assert!(!is_newer_version("2.6.0", "2.6"));
    }

    #[test]
    fn same_alpha_is_not_newer() {
        assert!(!is_newer_version("v2.7.0-alpha.4", "2.7.0-alpha.4"));
    }

    #[test]
    fn garbage_is_oldest() {
        assert!(is_newer_version("0.0.1", "sem versão"));
    }

    #[test]
    fn is_prerelease_version_reads_the_suffix() {
        assert!(is_prerelease_version("v2.7.0-alpha.3"));
        assert!(!is_prerelease_version("2.7.0"));
    }

    #[test]
    fn a_dash_without_letters_is_not_a_prerelease() {
        assert!(!is_prerelease_version("2.7.0- "));
        assert_eq!(parse_version("2.7.0-").to_string(), "2.7.0");
    }

    #[test]
    fn parsing_prints_back_the_same_version() {
        assert_eq!(parse_version("v2.7.0-alpha.3+x").to_string(), "2.7.0-alpha.3");
        assert_eq!(parse_version("").to_string(), "0");
    }

    fn sample() -> Vec<Value> {
        vec![
            release("v2.7.0-alpha.5", true, false, &FILES),
            release("v2.6.0", false, false, &FILES),
            release("v2.7.0-alpha.4", true, false, &FILES),
            release("v2.5.0", false, false, &FILES),
        ]
    }

    fn pick<'a>(releases: &'a [Value], channel: &str) -> Option<&'a Value> {
        pick_release(releases, channel, |_| true)
    }

    #[test]
    fn stable_never_picks_a_prerelease() {
        assert_eq!(tags(pick(&sample(), STABLE)), Some("v2.6.0"));
    }

    #[test]
    fn stable_ignores_an_alpha_tag_not_marked_as_prerelease() {
        let releases = [release("v2.7.0-alpha.6", false, false, &FILES), release("v2.6.0", false, false, &FILES)];
        assert_eq!(tags(pick(&releases, STABLE)), Some("v2.6.0"));
    }

    #[test]
    fn alpha_picks_the_newest_alpha() {
        assert_eq!(tags(pick(&sample(), ALPHA)), Some("v2.7.0-alpha.5"));
    }

    #[test]
    fn alpha_picks_a_newer_stable() {
        let mut releases = sample();
        releases.insert(0, release("v2.7.0", false, false, &FILES));
        assert_eq!(tags(pick(&releases, ALPHA)), Some("v2.7.0"));
    }

    #[test]
    fn order_of_the_list_does_not_matter() {
        let mut releases = sample();
        releases.reverse();
        assert_eq!(tags(pick(&releases, ALPHA)), Some("v2.7.0-alpha.5"));
    }

    #[test]
    fn drafts_are_skipped() {
        let mut releases = sample();
        releases.insert(0, release("v2.8.0", false, true, &FILES));
        assert_eq!(tags(pick(&releases, STABLE)), Some("v2.6.0"));
        assert_eq!(tags(pick(&releases, ALPHA)), Some("v2.7.0-alpha.5"));
    }

    #[test]
    fn releases_without_the_needed_files_are_skipped() {
        let mut releases = sample();
        releases.insert(0, release("v2.7.0-alpha.6", true, false, &["notes.md"]));
        let has_installer = |payload: &Value| {
            payload["assets"].as_array().is_some_and(|assets| assets.iter().any(|a| a["name"] == "KeyTune-Setup.exe"))
        };
        assert_eq!(tags(pick_release(&releases, ALPHA, has_installer)), Some("v2.7.0-alpha.5"));
    }

    #[test]
    fn unknown_channel_falls_back_to_stable() {
        assert_eq!(normalize_channel("nightly"), STABLE);
        assert_eq!(normalize_channel(" Alpha "), ALPHA);
        assert_eq!(tags(pick(&sample(), "nightly")), Some("v2.6.0"));
    }

    #[test]
    fn nothing_to_pick() {
        assert!(pick(&[], ALPHA).is_none());
        assert!(pick(&[release("v2.7.0-alpha.1", true, false, &FILES)], STABLE).is_none());
    }

    #[test]
    fn a_tag_without_a_number_is_not_a_release() {
        assert!(pick(&[release("latest", false, false, &FILES)], ALPHA).is_none());
    }

    #[test]
    fn the_release_name_stands_in_for_a_missing_tag() {
        assert_eq!(release_version(&json!({"tag_name": "", "name": "KeyTune 2.6.0"})), "2.6.0");
        assert_eq!(release_version(&json!({})), "");
    }

    #[test]
    fn the_channel_ids_match_the_settings() {
        assert_eq!(CHANNELS, ["stable", "alpha"]);
    }

    #[test]
    fn alpha_base_above_the_newest_stable_is_kept() {
        assert_eq!(alpha_version("2.7.0", &["v2.6.0", "v2.5.0"], 12).unwrap(), "2.7.0-alpha.12");
    }

    #[test]
    fn alpha_base_already_released_moves_past_the_newest_stable() {
        assert_eq!(alpha_version("2.6.0", &["v2.6.0", "v2.5.0"], 3).unwrap(), "2.6.1-alpha.3");
        assert_eq!(alpha_version("2.5.0", &["v2.6.0"], 3).unwrap(), "2.6.1-alpha.3");
        assert_eq!(alpha_version("2.6", &["v2.6"], 1).unwrap(), "2.6.1-alpha.1");
    }

    #[test]
    fn alpha_tags_and_other_tags_do_not_count_as_stable() {
        let published = ["v2.6.0", "v2.7.0-alpha.4", "v2.8.0-alpha.1", "latest", ""];
        assert_eq!(alpha_version("2.7.0", &published, 5).unwrap(), "2.7.0-alpha.5");
        assert_eq!(alpha_version("2.7.0", &[], 1).unwrap(), "2.7.0-alpha.1");
    }

    #[test]
    fn alpha_is_always_newer_than_every_stable() {
        let stable = ["v2.4.0", "v2.5.0", "v2.6.0"];
        for app_version in ["2.4.0", "2.6.0", "2.7.0"] {
            let version = alpha_version(app_version, &stable, 1).unwrap();
            for tag in stable {
                assert!(is_newer_version(&version, tag), "{version} deveria ser maior que {tag}");
            }
        }
        let first = alpha_version("2.7.0", &["v2.6.0"], 41).unwrap();
        let second = alpha_version("2.7.0", &["v2.6.0"], 42).unwrap();
        assert!(is_newer_version(&second, &first));
    }

    #[test]
    fn the_build_number_must_be_positive() {
        assert!(alpha_version("2.7.0", &[], 0).is_err());
    }

    #[test]
    fn numeric_version_has_four_fields() {
        assert_eq!(numeric_version("2.7.0-alpha.12"), "2.7.0.12");
        assert_eq!(numeric_version("2.7"), "2.7.0.0");
        assert_eq!(numeric_version("2.7.0-alpha.70000"), "2.7.0.65535");
    }
}
