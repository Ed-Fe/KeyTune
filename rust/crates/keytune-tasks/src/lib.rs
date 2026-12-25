//! As tarefas demoradas do KeyTune: converter, preparar downloads e editar
//! tags. Tudo aqui espera pelo disco ou por outro programa: quem usa roda isto
//! fora da tela.

pub mod convert;
pub mod download;
pub mod ffmpeg;
pub mod names;
pub mod save_copy;
pub mod tags;

/// O motivo de uma falha, já pronto para a pessoa.
pub type Result<T> = std::result::Result<T, String>;
