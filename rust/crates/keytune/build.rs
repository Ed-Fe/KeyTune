//! Os recursos do Windows do `KeyTune.exe`: o manifesto (controles atuais, sem ele o
//! wxWidgets avisa e trava na abertura; nitidez em telas de alta resolução; caminhos
//! longos), o ícone (`assets/keytune.ico`, gerado por `tools/make_icon.py`) e a versão que
//! o Windows mostra em Propriedades > Detalhes.

use std::path::PathBuf;
use std::{env, fs};

use embed_manifest::manifest::ActiveCodePage;
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/keytune.ico");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let manifest = new_manifest("EdFe.KeyTune").active_code_page(ActiveCodePage::Legacy);
    embed_manifest(manifest).expect("manifesto do Windows");

    let variable = |name: &str| env::var(name).unwrap_or_else(|_| panic!("{name} não definida pelo Cargo"));
    let folder = PathBuf::from(variable("CARGO_MANIFEST_DIR"));
    let icon = folder.join("assets").join("keytune.ico").to_string_lossy().replace('\\', "/");
    let (major, minor, patch) =
        (variable("CARGO_PKG_VERSION_MAJOR"), variable("CARGO_PKG_VERSION_MINOR"), variable("CARGO_PKG_VERSION_PATCH"));
    let version = format!("{major}.{minor}.{patch}");
    // O ícone de menor número é o do arquivo (o instalador usa `KeyTune.exe,0`); o da janela e o da bandeja o
    // programa desenha sozinho (`src/icon.rs`). Língua 0416 (português do Brasil) com a página de código 04B0.
    let resource = format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "041604B0"
        BEGIN
            VALUE "CompanyName", "Eduardo Ferreira"
            VALUE "FileDescription", "KeyTune"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "KeyTune"
            VALUE "LegalCopyright", "Copyright (c) 2026 Eduardo Ferreira"
            VALUE "OriginalFilename", "KeyTune.exe"
            VALUE "ProductName", "KeyTune"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0416, 1200
    END
END
"#
    );
    let path = PathBuf::from(variable("OUT_DIR")).join("keytune.rc");
    fs::write(&path, resource).expect("recursos do Windows");
    embed_resource::compile(&path, embed_resource::NONE).manifest_required().expect("ícone e versão do Windows");
}
