//! As legendas de uma mídia: a escolha da faixa, o arquivo de legenda e o aviso de que uma legenda
//! é de imagem e não tem texto para ler (`playback/subtitles.py`).

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use keytune_audio::Track;
use keytune_core::i18n::{fill, tr};
use keytune_core::paths::same_media;
use keytune_core::tr;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::subtitle_speech::{Source, source_of, unavailable_message};

thread_local! {
    /// A carga e a faixa de imagem de que já se avisou, para não repetir o aviso.
    static WARNED: Cell<Option<(u64, i64)>> = const { Cell::new(None) };
}

/// A legenda que está escolhida, se há uma.
pub fn selected_subtitle(tracks: &[Track]) -> Option<&Track> {
    tracks.iter().find(|track| track.kind == "sub" && track.selected)
}

/// O nome de uma legenda na lista: "Português (por), embutida" ou "Legenda 2, arquivo, imagem".
pub fn track_label(track: &Track) -> String {
    let (title, language) = (track.title.trim(), track.language.trim());
    let name = if !title.is_empty() && !language.is_empty() && !title.to_lowercase().contains(&language.to_lowercase())
    {
        tr!("{title} ({lang})", title = title, lang = language)
    } else if !title.is_empty() {
        title.to_owned()
    } else if !language.is_empty() {
        language.to_owned()
    } else {
        tr!("Legenda {number}", number = track.id)
    };
    let place = tr(if track.external { "arquivo" } else { "embutida" });
    let template = if track.is_image_subtitle() { tr("{name}, {where}, imagem") } else { tr("{name}, {where}") };
    fill(&template, &[("name", &name), ("where", &place)])
}

/// Se a legenda escolhida desta carga é de imagem e ainda não foi avisada: avisa uma vez só por
/// carga e por faixa (`_warn_image_subtitle_once`).
pub fn image_warning_due(warned: &mut Option<(u64, i64)>, load: u64, tracks: &[Track]) -> bool {
    let Some(track) = selected_subtitle(tracks).filter(|track| track.is_image_subtitle()) else { return false };
    let key = (load, track.id);
    if *warned == Some(key) {
        return false;
    }
    *warned = Some(key);
    true
}

/// Onde a pessoa provavelmente guarda as legendas: a pasta da mídia, se ainda existe.
fn dialog_folder(current: &str, fallback: &str) -> String {
    let folder = Path::new(current).parent().filter(|folder| folder.is_dir());
    folder.map_or_else(|| fallback.to_owned(), |folder| folder.to_string_lossy().into_owned())
}

impl App {
    /// O aviso de legenda de imagem, dito como erro, e anotado para o vigia não repetir.
    fn warn_image_subtitle(&self, load: u64, id: i64) {
        WARNED.set(Some((load, id)));
        self.announce(tr("Esta legenda é de imagem e não tem texto para ler."), Notice::Errors);
    }

    /// Avisa se a legenda escolhida agora é de imagem. `true` se avisou.
    pub fn warn_if_selected_subtitle_is_image(&self) -> bool {
        let found = {
            let player = self.state.borrow().player();
            selected_subtitle(&player.tracks)
                .filter(|track| track.is_image_subtitle())
                .map(|track| (player.load, track.id))
        };
        found.inspect(|(load, id)| self.warn_image_subtitle(*load, *id)).is_some()
    }

    /// A cada meio segundo: avisa uma vez quando a legenda ativa de uma mídia local, com a leitura
    /// ligada, é de imagem. Só olha o estado: não fala nada fora desse caso e não mexe no foco.
    pub fn watch_image_subtitle(&self) {
        let Ok(state) = self.state.try_borrow() else { return };
        let settings = &state.settings;
        if !(settings.bool("read_subtitles") && settings.bool("announcements_enabled")) {
            return;
        }
        let player = state.player();
        let (Some(loaded), Some(current)) = (player.path.as_deref(), state.playing().current_path()) else { return };
        if source_of(loaded) != Source::Local || !same_media(loaded, current) {
            return;
        }
        let due = WARNED.with(|warned| {
            let mut value = warned.get();
            let due = image_warning_due(&mut value, player.load, &player.tracks);
            warned.set(value);
            due
        });
        drop(state);
        if due {
            self.announce(tr("Esta legenda é de imagem e não tem texto para ler."), Notice::Errors);
        }
    }

    /// Antes de mexer nas legendas: a mídia atual precisa ser um arquivo local já aberto no player.
    /// Se não for, diz o motivo e devolve `false`.
    fn local_subtitle_ready(&self) -> bool {
        let (current, loaded) = {
            let state = self.state.borrow();
            let current = state.playing().current_path().unwrap_or_default().to_owned();
            (current, state.player().path.unwrap_or_default())
        };
        let source = source_of(&current);
        if source != Source::Local {
            self.announce(unavailable_message(source), Notice::Errors);
            return false;
        }
        if loaded.trim().is_empty() || !same_media(&loaded, &current) {
            self.announce(unavailable_message(Source::None), Notice::Errors);
            return false;
        }
        true
    }

    /// "Escolher legenda...": "Nenhuma" e as legendas da mídia.
    pub fn choose_subtitle(&self) {
        if !self.local_subtitle_ready() {
            return;
        }
        let player = self.state.borrow().player();
        let tracks: Vec<&Track> = player.tracks.iter().filter(|track| track.kind == "sub").collect();
        if tracks.is_empty() {
            return self.announce(tr("Não há legendas nesta mídia."), Notice::Errors);
        }
        let mut names = vec![tr("Nenhuma")];
        names.extend(tracks.iter().map(|track| track_label(track)));
        let selected = tracks.iter().position(|track| track.selected).map_or(0, |index| index + 1);
        let Some(choice) =
            dialogs::choose(&self.ui.frame, &tr("Escolher legenda"), &tr("Legenda desta mídia:"), &names, selected)
        else {
            return;
        };
        let track = choice.checked_sub(1).and_then(|index| tracks.get(index));
        let changed =
            self.state.borrow().deck.as_ref().map(|deck| deck.active().set_subtitle_track(track.map(|track| track.id)));
        if changed.is_none() {
            return self.announce(tr("Não foi possível trocar a legenda."), Notice::Errors);
        }
        let Some(track) = track else {
            return self.announce(tr("Nenhuma legenda selecionada."), Notice::Confirmations);
        };
        self.announce(tr!("Legenda: {name}.", name = names[choice]), Notice::Confirmations);
        if track.is_image_subtitle() {
            self.warn_image_subtitle(player.load, track.id);
        } else {
            self.note_subtitle_seek();
        }
    }

    /// "Carregar arquivo de legenda...": abre o arquivo escolhido na mídia que toca.
    pub fn load_subtitle(&self) {
        if !self.local_subtitle_ready() {
            return;
        }
        let (current, last) = {
            let state = self.state.borrow();
            (
                state.playing().current_path().unwrap_or_default().to_owned(),
                state.settings.text("last_open_dir").to_owned(),
            )
        };
        let Some(path) = dialogs::open_subtitle(&self.ui.frame, &dialog_folder(&current, &last)) else { return };
        if !Path::new(&path).is_file() {
            return self.announce(tr("O arquivo de legenda não foi encontrado."), Notice::Errors);
        }
        let added = self.state.borrow().deck.as_ref().map(|deck| deck.active().add_subtitle(&path, true));
        if added.is_none() {
            return self.announce(tr("Não foi possível carregar o arquivo de legenda."), Notice::Errors);
        }
        let name = keytune_core::paths::basename(&path);
        self.announce(tr!("Legenda carregada: {name}.", name = name), Notice::Confirmations);
        // Um arquivo das extensões do diálogo é de texto; se vier uma imagem, o vigia avisa.
        self.note_subtitle_seek();
    }

    /// Liga o vigia da legenda de imagem. Chamada uma vez, depois que a janela já responde.
    pub fn start_subtitle_watch(self: &Rc<Self>) {
        self.every(500, |app| app.watch_image_subtitle());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, title: &str, language: &str) -> Track {
        Track {
            id,
            kind: "sub".to_owned(),
            title: title.to_owned(),
            language: language.to_owned(),
            selected: false,
            album_art: false,
            image: false,
            external: false,
            codec: "subrip".to_owned(),
        }
    }

    #[test]
    fn labels_follow_the_python_catalog() {
        let label = |track: &Track| track_label(track);
        assert_eq!(label(&track(1, "Brasileiro", "por")), "Brasileiro (por), embutida");
        // O idioma que o título já diz não se repete.
        assert_eq!(label(&track(1, "Português", "por")), "Português, embutida");
        assert_eq!(label(&track(1, "Portuguese (POR)", "por")), "Portuguese (POR), embutida");
        assert_eq!(label(&track(2, "Comentários", "")), "Comentários, embutida");
        assert_eq!(label(&track(3, "", "eng")), "eng, embutida");
        assert_eq!(label(&track(4, "  ", " ")), "Legenda 4, embutida");
        let external = Track { external: true, ..track(5, "Legendas.pt", "") };
        assert_eq!(label(&external), "Legendas.pt, arquivo");
        let picture = Track { codec: "hdmv_pgs_subtitle".to_owned(), ..track(6, "", "eng") };
        assert_eq!(label(&picture), "eng, embutida, imagem");
        let marked = Track { image: true, external: true, ..track(7, "", "") };
        assert_eq!(label(&marked), "Legenda 7, arquivo, imagem");
    }

    #[test]
    fn the_warning_comes_once_per_load_and_track() {
        let picture =
            |id: i64, selected: bool| Track { selected, codec: "dvd_subtitle".to_owned(), ..track(id, "", "eng") };
        let text = Track { selected: true, ..track(9, "", "por") };
        let mut warned = None;
        // Sem legenda escolhida, ou escolhida de texto, não há o que avisar.
        assert!(!image_warning_due(&mut warned, 1, &[]));
        assert!(!image_warning_due(&mut warned, 1, &[picture(1, false), text.clone()]));
        assert!(image_warning_due(&mut warned, 1, &[picture(1, true), text.clone()]));
        assert!(!image_warning_due(&mut warned, 1, &[picture(1, true)]));
        // Outra faixa de imagem, ou a mesma em outra carga, avisa de novo.
        assert!(image_warning_due(&mut warned, 1, &[picture(2, true)]));
        assert!(image_warning_due(&mut warned, 2, &[picture(2, true)]));
        // Uma faixa de áudio escolhida não conta como legenda.
        let audio = Track { kind: "audio".to_owned(), ..picture(3, true) };
        assert!(!image_warning_due(&mut warned, 3, &[audio]));
    }

    #[test]
    fn the_dialog_opens_where_the_media_is_when_that_folder_exists() {
        let folder = std::env::temp_dir();
        let media = folder.join("filme.mkv").to_string_lossy().into_owned();
        assert_eq!(Path::new(&dialog_folder(&media, "outra")), folder);
        assert_eq!(dialog_folder("", "outra"), "outra");
        assert_eq!(dialog_folder("/nao/existe/a.mkv", "outra"), "outra");
    }
}
