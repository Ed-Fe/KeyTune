//! Plugins e marketplace do KeyTune, sem tela.
//!
//! Repete o comportamento de `src/player/plugins` da versão em Python: os
//! mesmos manifestos, a mesma pasta de plugins, o mesmo `registry.json`, as
//! mesmas verificações de pacote e o mesmo protocolo com o processo do plugin.

pub mod contract;
pub mod host_api;
pub mod installer;
pub mod manifest;
pub mod marketplace;
mod net;
pub mod portable_archive;
pub mod portable_capabilities;
pub mod portable_marketplace;
pub mod portable_runtime;
pub mod portable_session;
pub mod portable_views;
pub mod python;
pub mod registry;
pub mod service;
mod strict_json;
pub mod summary;
mod url;
mod util;
pub mod workflow;

pub use util::sha256_hex;

#[cfg(test)]
mod texts_check;
