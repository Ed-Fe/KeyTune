//! Atualizar e instalar o KeyTune: o que não depende da janela.
//!
//! Aqui ficam as versões e os canais (`channels`), o texto das notas (`notes`), a
//! leitura das releases do GitHub e o download (`release` e `service`), a troca
//! dos arquivos da versão portátil (`portable`), o instalador (`install`) e o
//! registro do Windows (`registry`). A janela e os diálogos ficam no programa.

pub mod associations;
pub mod channels;
mod clock;
mod http;
pub mod install;
#[cfg(test)]
mod installer_script;
pub mod links;
pub mod notes;
pub mod pending;
pub mod portable;
pub mod registry;
pub mod release;
pub mod service;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Por que uma atualização não andou. O texto já está pronto para a pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// A pessoa pediu para parar.
    Cancelled,
    Failed(String),
}

impl UpdateError {
    pub fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => formatter.write_str("Download cancelado pelo usuário."),
            Self::Failed(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for UpdateError {}

pub type Result<T> = std::result::Result<T, UpdateError>;

/// O pedido de parar um download, que qualquer cópia pode fazer.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Falha com `Cancelled` se alguém já pediu para parar.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() { Err(UpdateError::Cancelled) } else { Ok(()) }
    }
}

/// O caminho completo, sem o prefixo `\\?\` que o Windows põe ao resolver: ele
/// apareceria nas mensagens e o leitor de tela o leria.
pub(crate) fn resolve(path: &Path) -> PathBuf {
    let full = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = full.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => full,
    }
}
