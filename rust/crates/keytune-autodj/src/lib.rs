//! O AutoDJ do KeyTune sem tela: análise das faixas, plano da transição, fila e cache.
//!
//! Porte de `src/player/autodj`. A análise é feita aqui mesmo, sem Python nem
//! librosa; o áudio vem decodificado pelo FFmpeg.

pub mod analysis;
pub mod analyzer;
pub mod cache;
pub mod decode;
pub mod dsp;
pub mod effects;
pub mod mixing;
pub mod planner;
pub mod queue;
pub mod service;

pub use analysis::AudioAnalysis;
pub use cache::AnalysisCache;
pub use planner::{Candidate, Profile, TransitionPlan, choose_next, plan};
pub use queue::{QueueCandidate, QueueSelection, plan_queue};
pub use service::{Error, Remote, Request, Service, Status};
