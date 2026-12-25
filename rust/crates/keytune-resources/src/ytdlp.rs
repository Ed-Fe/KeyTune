//! O yt-dlp: um executável que sai das releases oficiais, com a soma publicada junto.

use std::fs;
use std::path::Path;

use keytune_core::hash::sha256_file;
use keytune_core::i18n::tr;
use keytune_net::http;
use keytune_net::youtube::{Stop, command};

use crate::Result;
use crate::package::checksum;

pub const FILE: &str = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
const STABLE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const NIGHTLY: &str = "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download";
const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// De onde baixar: a versão estável ou a de teste.
pub fn base_url(nightly: bool) -> &'static str {
    if nightly { NIGHTLY } else { STABLE }
}

/// Baixa o programa para `target`, confere a soma e põe no lugar. Devolve a versão.
pub fn install(target: &Path, nightly: bool, stop: &Stop, progress: &mut dyn FnMut(i64)) -> Result<String> {
    let parent = target.parent().ok_or_else(|| tr("Não foi possível baixar os arquivos oficiais do yt-dlp."))?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let partial = target.with_extension("baixando");
    let result = download(&partial, nightly, stop, progress).and_then(|()| put(&partial, target));
    let _ = fs::remove_file(&partial);
    result?;
    Ok(version(target).unwrap_or_default())
}

fn download(partial: &Path, nightly: bool, stop: &Stop, progress: &mut dyn FnMut(i64)) -> Result<()> {
    let failed = || tr("Não foi possível baixar os arquivos oficiais do yt-dlp.");
    let base = base_url(nightly);
    http::download(&format!("{base}/{FILE}"), partial, MAX_BYTES, || stop.is_cancelled(), &mut *progress)
        .map_err(|_| failed())?;
    let sums = http::get_bytes(&format!("{base}/SHA2-256SUMS"), "*/*", 1024 * 1024).map_err(|_| failed())?;
    let expected = checksum(&String::from_utf8_lossy(&sums), FILE)
        .ok_or_else(|| tr("Não foi possível localizar o checksum oficial do yt-dlp baixado."))?;
    let actual = sha256_file(partial).map_err(|error| error.to_string())?;
    if actual.eq_ignore_ascii_case(&expected) {
        Ok(())
    } else {
        Err(tr("O executável yt-dlp baixado não passou na validação de integridade."))
    }
}

/// Troca o programa antigo pelo novo. Um programa em uso não deixa ser trocado.
fn put(partial: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        fs::remove_file(target)
            .map_err(|_| tr("O yt-dlp está em uso agora. Tente de novo quando nada estiver baixando."))?;
    }
    fs::rename(partial, target).map_err(|error| error.to_string())
}

/// O que `yt-dlp --version` diz, se o programa roda.
pub fn version(program: &Path) -> Option<String> {
    let output = command(program).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nightly_comes_from_its_own_repository() {
        assert!(base_url(true).contains("yt-dlp-nightly-builds"));
        assert!(!base_url(false).contains("nightly"));
    }

    #[test]
    fn a_new_program_replaces_the_old_one() {
        let folder = tempfile::tempdir().unwrap();
        let (partial, target) = (folder.path().join("novo"), folder.path().join(FILE));
        fs::write(&target, b"velho").unwrap();
        fs::write(&partial, b"novo").unwrap();
        put(&partial, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"novo");
        assert!(!partial.exists());
    }
}
