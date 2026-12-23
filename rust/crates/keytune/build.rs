//! O manifesto do Windows: controles atuais (sem ele o wxWidgets avisa e trava
//! na abertura), nitidez em telas de alta resolução e caminhos longos.

use embed_manifest::manifest::ActiveCodePage;
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let manifest = new_manifest("EdFe.KeyTune").active_code_page(ActiveCodePage::Legacy);
        embed_manifest(manifest).expect("manifesto do Windows");
    }
}
