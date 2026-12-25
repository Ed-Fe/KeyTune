//! A lista "Sons que tocam" e os botões dela: ouvir, escolher um arquivo e voltar ao original.
//!
//! O arquivo que a pessoa escolhe para cada som fica na memória da janela e só vale ao
//! salvar, como na versão em Python; cancelar deixa tudo como estava.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::settings::Settings;
use keytune_core::tr;
use serde_json::{Map, Value};

use super::Shown;
use crate::app::{App, Notice};
use crate::dialogs;
use crate::form::{CheckList, Form};
use crate::preferences::pages::{SOUND_CHOOSE, SOUND_PLAY, SOUND_RESET, SOUNDS, SOUNDS_CUSTOM};
use crate::sounds::{self, ITEMS};

/// O arquivo escolhido para cada som, o que a janela guardou e o que está em andamento.
#[derive(Default)]
pub struct Custom {
    /// O nome do som e o caminho do arquivo escolhido para ele.
    files: RefCell<BTreeMap<String, String>>,
    /// Os arquivos que esta janela criou na pasta do KeyTune.
    imported: RefCell<Vec<String>>,
    /// Enquanto um arquivo é preparado, não se escolhe outro.
    importing: Cell<bool>,
}

impl Custom {
    pub fn from_settings(settings: &Settings) -> Self {
        let files = settings.object(SOUNDS_CUSTOM);
        let files = files.iter().filter_map(|(id, path)| Some((id.clone(), path.as_str()?.to_owned())));
        Self { files: RefCell::new(files.collect()), ..Self::default() }
    }

    pub fn has(&self, id: &str) -> bool {
        self.files.borrow().contains_key(id)
    }

    /// O arquivo do som, ou vazio se ele toca o original.
    pub fn path(&self, id: &str) -> String {
        self.files.borrow().get(id).cloned().unwrap_or_default()
    }

    fn choose(&self, id: &str, path: String) {
        self.imported.borrow_mut().push(path.clone());
        self.files.borrow_mut().insert(id.to_owned(), path);
    }

    /// Volta ao som original. `false` se ele já era o original.
    fn reset(&self, id: &str) -> bool {
        self.files.borrow_mut().remove(id).is_some()
    }

    /// O que vai para as preferências ao salvar.
    pub fn object(&self) -> Map<String, Value> {
        self.files.borrow().iter().map(|(id, path)| (id.clone(), Value::from(path.as_str()))).collect()
    }

    /// Os arquivos que esta janela criou.
    pub fn imported(&self) -> Vec<String> {
        self.imported.borrow().clone()
    }

    pub fn importing(&self) -> bool {
        self.importing.get()
    }
}

/// O texto de um item da lista: o nome do som, e que há um arquivo escolhido se for o caso.
pub fn item_label(sound: &str, custom: bool) -> String {
    if custom { tr!("{sound} (arquivo escolhido)", sound = sound) } else { sound.to_owned() }
}

/// O texto do item `index`, já traduzido.
fn label_at(index: usize, custom: bool) -> String {
    item_label(&tr(ITEMS[index].1), custom)
}

/// Liga os botões à lista de sons, que acabou de ser criada em `form`.
pub fn attach(app: &Rc<App>, shown: &Rc<Shown>, form: &Form) {
    let Some(list) = form.list(SOUNDS) else { return };
    for (index, (id, _)) in ITEMS.iter().enumerate() {
        if shown.custom.has(id) {
            list.set_label(index, &label_at(index, true));
        }
    }
    let on_selected = shown.clone();
    list.on_selected(Rc::new(move || on_selected.refresh_sound_buttons()));
    let (play, choose, reset) = (shown.clone(), shown.clone(), shown.clone());
    let (choose_app, reset_app, list_choose, list_reset) = (app.clone(), app.clone(), list.clone(), list.clone());
    let list_play = list.clone();
    form.on_click(SOUND_PLAY, Rc::new(move || hear(&play, &list_play)));
    form.on_click(SOUND_CHOOSE, Rc::new(move || pick_file(&choose_app, &choose, &list_choose)));
    form.on_click(SOUND_RESET, Rc::new(move || back_to_original(&reset_app, &reset, &list_reset)));
    shown.refresh_sound_buttons();
}

/// O volume que está na tela, ou o gravado se a página ainda não foi aberta.
fn volume(shown: &Shown) -> i64 {
    shown.value(&shown.snapshot(), "interface_sounds_volume").as_i64().unwrap_or(100)
}

/// Toca o som `id`, no volume da tela e com o arquivo que a pessoa escolheu para ele.
pub fn preview(shown: &Shown, id: &str) {
    sounds::preview_sound(id, volume(shown), &shown.custom.path(id));
}

fn hear(shown: &Shown, list: &CheckList) {
    if let Some(index) = list.selected() {
        preview(shown, ITEMS[index].0);
    }
}

/// O que a janela de escolher o arquivo mostra: áudios primeiro, depois qualquer arquivo.
fn wildcard() -> String {
    let kinds = "*.wav;*.mp3;*.ogg;*.oga;*.opus;*.flac;*.m4a;*.aac;*.wma";
    format!("{}|{kinds}|{}|*.*", tr("Arquivos de áudio"), tr("Todos os arquivos"))
}

fn pick_file(app: &Rc<App>, shown: &Rc<Shown>, list: &CheckList) {
    let Some(index) = list.selected() else { return };
    if shown.custom.importing() {
        return;
    }
    let (id, label) = (ITEMS[index].0, tr(ITEMS[index].1));
    let title = tr!("Escolher o som de: {sound}", sound = label);
    let Some(source) = dialogs::open_file(list.control(), &title, &wildcard()) else { return };
    shown.custom.importing.set(true);
    shown.refresh_sound_buttons();
    let (storage, shown, list) = (app.storage.clone(), shown.clone(), list.clone());
    let work = move || sounds::import(&storage, id, Path::new(&source));
    app.in_background("som", work, move |app, result| {
        shown.custom.importing.set(false);
        let path = match result {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(problem) => {
                if !shown.closed.get() {
                    shown.refresh_sound_buttons();
                    app.announce(problem.clone(), Notice::Errors);
                    dialogs::warn(list.control(), &tr("Sons de aviso"), &problem);
                }
                return;
            }
        };
        if shown.closed.get() {
            // A janela fechou enquanto o arquivo era preparado: ele não serve a ninguém.
            app.in_background("som", move || drop(std::fs::remove_file(path)), |_, ()| {});
            return;
        }
        shown.custom.choose(id, path);
        list.set_label(index, &label_at(index, true));
        shown.refresh_sound_buttons();
        preview(&shown, id);
        app.announce(tr("Arquivo escolhido para o som."), Notice::Confirmations);
    });
}

fn back_to_original(app: &Rc<App>, shown: &Rc<Shown>, list: &CheckList) {
    let Some(index) = list.selected() else { return };
    if !shown.custom.reset(ITEMS[index].0) {
        return;
    }
    list.set_label(index, &label_at(index, false));
    shown.refresh_sound_buttons();
    list.focus();
    preview(shown, ITEMS[index].0);
    app.announce(tr("O som voltou ao original."), Notice::Confirmations);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_file_shows_in_the_item_text() {
        assert_eq!(item_label("Curtir", false), "Curtir");
        assert_eq!(item_label("Curtir", true), "Curtir (arquivo escolhido)");
    }

    #[test]
    fn the_window_remembers_the_files_until_it_saves() {
        let settings = Settings::default();
        let custom = Custom::from_settings(&settings);
        assert!(!custom.has("like") && custom.path("like").is_empty() && custom.object().is_empty());
        custom.choose("like", "C:/sons/like-1.wav".to_owned());
        assert!(custom.has("like"));
        assert_eq!(custom.path("like"), "C:/sons/like-1.wav");
        assert_eq!(custom.object()["like"], "C:/sons/like-1.wav");
        assert_eq!(custom.imported(), ["C:/sons/like-1.wav"]);
        assert!(custom.reset("like"));
        assert!(!custom.reset("like"));
        assert!(!custom.has("like"));
        // O arquivo continua na lista do que a janela criou: quem limpa a pasta decide.
        assert_eq!(custom.imported().len(), 1);
    }

    #[test]
    fn the_saved_files_are_the_starting_point() {
        let mut settings = Settings::default();
        settings.set(SOUNDS_CUSTOM, serde_json::json!({"like": "C:/sons/a.wav", "desconhecido": "x.wav"}));
        let custom = Custom::from_settings(&settings);
        assert_eq!(custom.path("like"), "C:/sons/a.wav");
        // O que não é um som do KeyTune já foi descartado ao ler as preferências.
        assert!(!custom.has("desconhecido"));
        assert!(custom.imported().is_empty());
    }
}
