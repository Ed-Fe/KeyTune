//! Ajuda do KeyTune sem tela: o histórico de mudanças, o manual, o diagnóstico
//! e o registro de logs.
//!
//! Repete o comportamento da versão em Python (`src/player/changelog`,
//! `manual`, `diagnostics`, `welcome` e `log.py`). A janela fica em
//! `keytune/src/help`; aqui só há o que se testa sem abrir nenhuma.

pub mod about;
pub mod changelog;
pub mod crash;
pub mod docs;
pub mod logging;
pub mod manual;
pub mod mpv_library;
pub mod probe;
pub mod pytext;
pub mod report;
pub mod results;
pub mod shortcuts_help;
pub mod welcome;
