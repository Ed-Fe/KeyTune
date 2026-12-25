//! O atualizador da versão portátil (`KeyTuneUpdater.exe`, `updater_main.py`).
//!
//! O player copia este programa para uma pasta temporária e o abre de lá: a pasta do
//! KeyTune, inclusive o `KeyTuneUpdater.exe` que está nela, será trocada pelo zip.
//! Ele espera o player fechar, troca os arquivos mantendo o `portable.ini` e a pasta
//! `data`, volta tudo se algo falhar e abre o KeyTune de novo. O registro da tentativa
//! fica em `data/portable-update.log`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod args;
mod speech;
mod window;

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use keytune_core::i18n::{self, tr};
use keytune_update::portable::{self, ApplyOptions, RealSteps};

use crate::args::Args;
use crate::speech::Speaker;

fn main() -> ExitCode {
    let args = match args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            show_error(&error);
            return ExitCode::from(2);
        }
    };
    activate_language(&args.app_dir);
    let speaker = Speaker::start();
    let failed = match window::run(args.clone(), speaker.clone()) {
        Ok(failed) => failed,
        Err(error) => {
            // Sem janela, a troca roda do mesmo jeito, só que calada.
            portable::note(&args.app_dir, &format!("Falha ao abrir a janela do atualizador: {error}"));
            run_without_window(&args, &speaker)
        }
    };
    // O processo vai sair: dá tempo de o leitor de tela receber a última frase.
    speaker.flush(Duration::from_secs(3));
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

/// O idioma da pessoa, com o catálogo que está na pasta do programa (a que vai ser trocada).
fn activate_language(app_dir: &Path) {
    let chosen = args::read_language(app_dir);
    let language = if chosen.is_empty() { system_language() } else { chosen };
    i18n::activate(&app_dir.join("locale"), &language);
}

fn system_language() -> String {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .or_else(platform_language)
        .unwrap_or_default()
}

#[cfg(windows)]
fn platform_language() -> Option<String> {
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, size: i32) -> i32;
    }
    let mut name = [0u16; 85];
    // SAFETY: o tamanho passado é o do vetor; a função escreve no máximo isso.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    (length > 1).then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
}

#[cfg(not(windows))]
fn platform_language() -> Option<String> {
    None
}

/// A troca sem janela. `true` se falhou.
fn run_without_window(args: &Args, speaker: &Speaker) -> bool {
    let mut options = ApplyOptions::new(&args.restart_executable);
    options.parent_pid = Some(args.parent_pid);
    match portable::apply_portable_update(&args.app_dir, &args.package, &options, &RealSteps, &mut |_, _| {}) {
        Ok(()) => {
            speaker.speak(tr("Atualização concluída."));
            false
        }
        Err(error) => {
            portable::note(&args.app_dir, &format!("Falha durante a atualização: {error}"));
            let message = format!("{}\n\n{error}", tr("Não foi possível concluir a atualização."));
            speaker.speak(message.clone());
            show_error(&message);
            true
        }
    }
}

/// Uma caixa de erro do Windows, ou a saída de erro fora dele.
fn show_error(message: &str) {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn MessageBoxW(window: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
        let (text, caption) = (wide(message), wide(&tr("Atualização do KeyTune")));
        // SAFETY: os dois textos terminam em zero e valem durante a chamada.
        unsafe { MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10) };
    }
    #[cfg(not(windows))]
    eprintln!("{message}");
}
