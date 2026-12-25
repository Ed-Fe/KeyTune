//! O ícone do KeyTune na janela e na bandeja. O do arquivo `KeyTune.exe` vem do recurso
//! do Windows (ver `build.rs`); estes são os mesmos desenhos (`tools/make_icon.py`) em
//! pixels crus, para valerem também onde não há recurso.

use wxdragon::prelude::*;

const SIZES: [(u32, &[u8]); 4] = [
    (16, include_bytes!("../assets/keytune-16.rgba")),
    (24, include_bytes!("../assets/keytune-24.rgba")),
    (32, include_bytes!("../assets/keytune-32.rgba")),
    (48, include_bytes!("../assets/keytune-48.rgba")),
];

fn picture(size: u32) -> Option<Bitmap> {
    let (_, pixels) = SIZES.iter().find(|(width, _)| *width == size)?;
    Bitmap::from_rgba(pixels, size, size)
}

/// Põe o ícone na janela (barra de título, Alt+Tab e barra de tarefas).
pub fn set_window_icon(frame: &Frame) {
    if let Some(picture) = picture(32) {
        frame.set_icon(&picture);
    }
}

/// Os tamanhos do ícone da bandeja: o Windows escolhe o que serve à escala da tela.
pub fn tray_icons() -> Option<BitmapBundle> {
    let pictures: Vec<Bitmap> = SIZES.iter().filter_map(|(size, _)| picture(*size)).collect();
    (!pictures.is_empty()).then(|| BitmapBundle::from_bitmaps(&pictures))
}
