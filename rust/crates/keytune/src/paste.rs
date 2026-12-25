//! Colar: confere o que veio da área de transferência antes de abrir, como o
//! Python (`_classify_clipboard_sources`). A conferência olha o disco, então roda
//! fora da janela.

use std::path::Path;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::media::{is_playlist, is_remote};

use crate::app::{App, Notice};
use crate::files::OpenMode;

/// O que há no disco para um caminho colado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Folder,
    File,
    Missing,
}

fn on_disk(path: &str) -> Found {
    let path = Path::new(path);
    if path.is_dir() {
        Found::Folder
    } else if path.is_file() {
        Found::File
    } else {
        Found::Missing
    }
}

/// O que impede de abrir o que foi colado, dito para a pessoa; `None` se está tudo certo.
/// Os itens são conferidos na ordem, e o primeiro que não serve decide a mensagem.
fn problem(sources: &[String], found: impl Fn(&str) -> Found) -> Option<String> {
    let mixed = || {
        tr("A área de transferência contém playlists misturadas com múltiplos itens. Use apenas mídias ou links.")
    };
    for source in sources {
        if is_remote(source) {
            // Uma playlist de link sozinha abre como playlist: o `read_sources` cuida dela.
            if is_playlist(source) && sources.len() > 1 {
                return Some(mixed());
            }
            continue;
        }
        match found(source) {
            Found::Folder => {}
            Found::File if is_playlist(source) && sources.len() > 1 => return Some(mixed()),
            Found::File => {}
            Found::Missing if sources.len() == 1 => {
                return Some(tr("Conteúdo da área de transferência não suportado."));
            }
            Found::Missing => {
                return Some(tr("A área de transferência contém itens não suportados para colagem em lote."));
            }
        }
    }
    None
}

impl App {
    /// Abre o que foi colado se der; senão diz por que não dá. Só olha o disco se
    /// houver caminhos locais, e o faz em outra thread.
    pub fn open_pasted(self: &Rc<Self>, paths: Vec<String>, mode: OpenMode) {
        if paths.iter().all(|path| is_remote(path)) {
            match problem(&paths, on_disk) {
                Some(text) => self.announce(text, Notice::Errors),
                None => self.open_paths(paths, mode),
            }
            return;
        }
        let checked = paths.clone();
        self.in_background(
            "colar",
            move || problem(&checked, on_disk),
            move |app, found| match found {
                Some(text) => app.announce(text, Notice::Errors),
                None => app.open_paths(paths, mode),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    /// Pastas e arquivos de mentira: o que termina em `/` é pasta, e `ausente` não existe.
    fn disk(path: &str) -> Found {
        if path.contains("ausente") {
            Found::Missing
        } else if path.ends_with('/') {
            Found::Folder
        } else {
            Found::File
        }
    }

    #[test]
    fn one_missing_item_is_not_supported() {
        let text = problem(&sources(&["C:/ausente.mp3"]), disk);
        assert_eq!(text.as_deref(), Some("Conteúdo da área de transferência não suportado."));
    }

    #[test]
    fn several_items_with_a_missing_one_are_not_supported_for_batch() {
        let text = problem(&sources(&["C:/a.mp3", "C:/ausente.mp3", "C:/b.mp3"]), disk);
        assert_eq!(
            text.as_deref(),
            Some("A área de transferência contém itens não suportados para colagem em lote.")
        );
    }

    #[test]
    fn playlists_do_not_mix_with_other_items() {
        let mixed = "A área de transferência contém playlists misturadas com múltiplos itens. Use apenas mídias ou links.";
        assert_eq!(problem(&sources(&["C:/a.mp3", "C:/lista.m3u"]), disk).as_deref(), Some(mixed));
        assert_eq!(problem(&sources(&["https://x.com/lista.m3u", "C:/a.mp3"]), disk).as_deref(), Some(mixed));
        // O primeiro item que não serve é o que decide a mensagem.
        let first = problem(&sources(&["C:/ausente.mp3", "C:/lista.m3u"]), disk);
        assert_eq!(first.as_deref(), Some("A área de transferência contém itens não suportados para colagem em lote."));
    }

    #[test]
    fn a_single_playlist_or_a_mix_of_media_and_folders_is_fine() {
        assert_eq!(problem(&sources(&["C:/lista.m3u"]), disk), None);
        assert_eq!(problem(&sources(&["https://x.com/lista.m3u"]), disk), None);
        assert_eq!(problem(&sources(&["C:/a.mp3", "C:/pasta/", "https://x.com/b.mp3"]), disk), None);
    }

    #[test]
    fn disk_lookup_tells_files_folders_and_missing_apart() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.mp3");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(on_disk(folder.path().to_str().unwrap()), Found::Folder);
        assert_eq!(on_disk(file.to_str().unwrap()), Found::File);
        assert_eq!(on_disk(folder.path().join("nada.mp3").to_str().unwrap()), Found::Missing);
    }
}
