//! Os argumentos que o player passa ao atualizador e o idioma que ele usa.

use std::path::{Path, PathBuf};

/// O que o player pede: quem esperar, onde trocar os arquivos e com o quê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub parent_pid: u32,
    pub app_dir: PathBuf,
    pub package: PathBuf,
    pub restart_executable: String,
}

const REQUIRED: [&str; 4] = ["--parent-pid", "--app-dir", "--package", "--restart-executable"];

/// Lê `--nome valor` e `--nome=valor`, como o `argparse` do Python.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut values: Vec<(String, String)> = Vec::new();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let (name, value) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name.to_owned(), value.to_owned()),
            _ if REQUIRED.contains(&argument.as_str()) => {
                let value = arguments.next().ok_or_else(|| format!("falta o valor de {argument}"))?;
                (argument, value)
            }
            _ => return Err(format!("argumento desconhecido: {argument}")),
        };
        if !REQUIRED.contains(&name.as_str()) {
            return Err(format!("argumento desconhecido: {name}"));
        }
        values.push((name, value));
    }
    let find = |name: &str| {
        values
            .iter()
            .rev()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.clone())
            .ok_or_else(|| format!("falta {name}"))
    };
    let parent_pid =
        find("--parent-pid")?.trim().parse().map_err(|_| "--parent-pid precisa ser um número".to_owned())?;
    Ok(Args {
        parent_pid,
        app_dir: PathBuf::from(find("--app-dir")?),
        package: PathBuf::from(find("--package")?),
        restart_executable: find("--restart-executable")?,
    })
}

/// O idioma que a pessoa escolheu, em `data/settings.json`. Vazio segue o do Windows.
pub fn read_language(app_dir: &Path) -> String {
    let text = std::fs::read_to_string(app_dir.join("data").join("settings.json")).unwrap_or_default();
    let payload: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    payload.get("language").and_then(serde_json::Value::as_str).unwrap_or_default().trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn every_argument_the_player_passes_is_read() {
        let parsed = parse(arguments(&[
            "--parent-pid",
            "1234",
            "--app-dir",
            r"C:\KeyTune",
            "--package=C:\\Temp\\KeyTune-Portable.zip",
            "--restart-executable",
            "KeyTune.exe",
        ]))
        .unwrap();
        assert_eq!(parsed.parent_pid, 1234);
        assert_eq!(parsed.app_dir, PathBuf::from(r"C:\KeyTune"));
        assert_eq!(parsed.package, PathBuf::from(r"C:\Temp\KeyTune-Portable.zip"));
        assert_eq!(parsed.restart_executable, "KeyTune.exe");
    }

    #[test]
    fn a_missing_or_unknown_argument_is_an_error() {
        assert!(parse(arguments(&["--parent-pid", "1"])).is_err());
        assert!(
            parse(arguments(&["--parent-pid", "x", "--app-dir", "a", "--package", "p", "--restart-executable", "k"]))
                .is_err()
        );
        assert!(parse(arguments(&["--surpresa", "1"])).is_err());
        assert!(parse(arguments(&["--app-dir"])).is_err());
    }

    #[test]
    fn the_language_comes_from_the_settings_file_beside_the_program() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(read_language(folder.path()), "");
        std::fs::create_dir_all(folder.path().join("data")).unwrap();
        std::fs::write(folder.path().join("data").join("settings.json"), r#"{"language": " en "}"#).unwrap();
        assert_eq!(read_language(folder.path()), "en");
        std::fs::write(folder.path().join("data").join("settings.json"), "não é json").unwrap();
        assert_eq!(read_language(folder.path()), "");
    }
}
