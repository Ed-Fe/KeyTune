//! A ponte entre o KeyTune e o MPV.
//!
//! Cada [`Player`] tem uma thread só dele, a única que fala com o MPV. Quem
//! chama envia um pedido e segue em frente; as respostas chegam como
//! [`Event`]. Assim a tela nunca espera o som.

mod ffi;
mod player;
mod silence;

pub use ffi::{LoadError, Mpv, find_library};
pub use player::{Event, Media, OutputDevice, Player, PlayerOptions, State, Track};
