//! A janela das preferências: as páginas, o que liga e desliga cada campo, a
//! conferência ao salvar e o que muda no programa depois.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::settings::Settings;
use serde_json::Value;
use wxdragon::prelude::*;

use super::pages::{self, MONITOR_VOLUME, PAGES, SOUND_CHOOSE, SOUND_PLAY, SOUND_RESET, SOUNDS, SOUNDS_CUSTOM};
use super::rules;
use crate::app::{App, Notice};
use crate::dialogs;
use crate::form::{Field, Form, Stores};

mod sound_list;

use sound_list::Custom;

/// Todos os campos das páginas, na ordem em que aparecem.
fn all_fields() -> impl Iterator<Item = &'static Field<'static>> {
    PAGES.iter().flat_map(|page| page.parts.iter()).flat_map(|part| part.groups).flat_map(|group| group.fields)
}

/// Os itens da lista de caixas `list`, na ordem da tela.
fn ids_of(list: &str) -> Vec<&'static str> {
    all_fields()
        .filter_map(|field| match field {
            Field::CheckList { key, items, .. } if *key == list => Some(items.iter().map(|(id, _)| *id)),
            _ => None,
        })
        .flatten()
        .collect()
}

/// O que a janela mostra agora.
struct Shown {
    settings: Settings,
    monitor_volume: i64,
    /// Um formulário por página; o de uma página que não foi aberta fica vazio.
    forms: RefCell<Vec<Form>>,
    /// O arquivo que a pessoa escolheu para cada som, até ela salvar.
    custom: Custom,
    /// A janela já fechou: o que ainda chega de outra thread não mexe mais nela.
    closed: Cell<bool>,
}

impl Shown {
    /// O valor de um campo: o da tela, e o gravado se a página ainda não foi aberta.
    fn value(&self, shown: &HashMap<&'static str, Value>, key: &str) -> Value {
        shown.get(key).cloned().unwrap_or_else(|| self.saved(key))
    }

    /// O valor gravado, como a tela o mostra.
    fn saved(&self, key: &str) -> Value {
        match key {
            MONITOR_VOLUME => self.monitor_volume.into(),
            "download_directory" => match self.settings.text("download_directory") {
                "" => crate::downloads::default_folder().into(),
                folder => folder.into(),
            },
            key => self.settings.value(key).clone(),
        }
    }

    fn snapshot(&self) -> HashMap<&'static str, Value> {
        self.forms.borrow().iter().flat_map(Form::values).collect()
    }

    /// Liga e desliga os campos conforme o que está marcado.
    fn refresh(&self) {
        let snapshot = self.snapshot();
        let read = |key: &str| self.value(&snapshot, key);
        let found = rules::availability(&read);
        for form in self.forms.borrow().iter() {
            for (key, enabled) in &found {
                form.enable(key, *enabled);
            }
        }
        self.refresh_sound_buttons();
    }

    /// Os botões da lista de sons valem conforme o som em foco e se há arquivo escolhido.
    fn refresh_sound_buttons(&self) {
        let snapshot = self.snapshot();
        let sounds_on = self.value(&snapshot, "interface_sounds_enabled").as_bool().unwrap_or(false);
        for form in self.forms.borrow().iter() {
            let Some(list) = form.list(SOUNDS) else { continue };
            let selected = list.selected();
            let has_custom = selected.is_some_and(|index| self.custom.has(crate::sounds::ITEMS[index].0));
            let found = rules::sound_buttons(sounds_on, selected.is_some(), has_custom, self.custom.importing());
            for (key, enabled) in [SOUND_PLAY, SOUND_CHOOSE, SOUND_RESET].into_iter().zip(found) {
                form.enable(key, enabled);
            }
        }
    }

    /// As vozes do motor escolhido, mantendo a voz de agora se ela serve.
    fn refresh_voices(&self) {
        let snapshot = self.snapshot();
        let engine = self.value(&snapshot, "announcer_engine");
        let voice = self.value(&snapshot, "announcer_voice_id");
        let voices = voices_of(engine.as_str().unwrap_or("onecore"), crate::announcer::voices());
        for form in self.forms.borrow().iter() {
            form.set_choices("announcer_voice_id", voices.clone(), &voice);
        }
    }

    /// O que a pessoa escolheu em todas as páginas já abertas.
    fn chosen(&self) -> Chosen {
        let forms = self.forms.borrow();
        Chosen {
            values: forms.iter().flat_map(Form::values).collect(),
            lists: forms.iter().flat_map(Form::lists).collect(),
            custom: self.custom.object(),
        }
    }
}

/// O que sai da janela ao salvar.
struct Chosen {
    values: Vec<(&'static str, Value)>,
    /// Das listas de caixas, o que cada uma guarda: os itens desmarcados ou os marcados.
    lists: Vec<(&'static str, Stores, Vec<String>)>,
    /// O arquivo escolhido para cada som.
    custom: serde_json::Map<String, Value>,
}

/// O motor a que uma voz pertence.
fn engine_of(voice: &str) -> &'static str {
    if voice.contains("Speech_OneCore") { "onecore" } else { "sapi5" }
}

/// A automática e as vozes do motor `engine`.
fn voices_of(engine: &str, all: Vec<(Value, String)>) -> Vec<(Value, String)> {
    let belongs = |(id, _): &(Value, String)| id.as_str().is_some_and(|id| id.is_empty() || engine_of(id) == engine);
    all.into_iter().filter(belongs).collect()
}

/// Se o FFmpeg não está no computador, o aviso da página de download fica à vista.
fn note_ffmpeg(form: &Form, storage: &std::path::Path) {
    form.show(pages::FFMPEG_NOTE, keytune_tasks::ffmpeg::Ffmpeg::find(storage).is_none());
}

impl App {
    pub fn show_preferences(self: &Rc<Self>) {
        let title = tr("Preferências");
        let dialog = dialogs::new_dialog(&self.ui.frame, &title, 720, 600);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let notebook = Notebook::builder(&dialog).build();
        notebook.set_accessibility_label(&tr("Categorias de preferências"));
        let (settings, monitor_volume) = {
            let state = self.state.borrow();
            (state.settings.clone(), state.monitor_volume)
        };
        let shown = Rc::new(Shown {
            custom: Custom::from_settings(&settings),
            settings,
            monitor_volume,
            forms: RefCell::new(vec![Form::default(); PAGES.len()]),
            closed: Cell::new(false),
        });
        let pages: Vec<ScrolledWindow> = PAGES.iter().map(|_| ScrolledWindow::builder(&notebook).build()).collect();
        for (page, definition) in pages.iter().zip(PAGES) {
            page.set_scroll_rate(0, 12);
            notebook.add_page(page, &tr(definition.title), false, None);
        }
        // Cada página só é montada ao ser aberta: todas de uma vez travariam o leitor de tela.
        let built = RefCell::new(HashSet::new());
        let build = {
            let (shown, app) = (shown.clone(), self.clone());
            move |index: usize| {
                if index >= PAGES.len() || !built.borrow_mut().insert(index) {
                    return;
                }
                let initial = |key: &str| shown.saved(key);
                let sizer = BoxSizer::builder(Orientation::Vertical).build();
                let mut form = Form::default();
                for groups in PAGES[index].shown() {
                    form.add_groups(&pages[index], &sizer, groups, &initial);
                }
                note_ffmpeg(&form, &app.storage);
                let on_change = {
                    let (shown, app) = (shown.clone(), app.clone());
                    move |key: &str| changed(&app, &shown, key)
                };
                form.on_changed(Rc::new(on_change));
                sound_list::attach(&app, &shown, &form);
                shown.forms.borrow_mut()[index] = form;
                shown.refresh_voices();
                shown.refresh();
                pages[index].set_sizer(sizer, true);
                // A mudança de tamanho é o que faz a página medir o conteúdo e rolar.
                let size = pages[index].get_size();
                pages[index].set_size(Size::new(size.width, size.height + 1));
                pages[index].set_size(size);
            }
        };
        build(0);
        notebook.on_page_changed(move |event| {
            if let Some(index) = event.get_selection().and_then(|index| usize::try_from(index).ok()) {
                build(index);
            }
        });
        sizer.add(&notebook, 1, SizerFlag::All | SizerFlag::Expand, 10);
        self.add_save_buttons(&dialog, &sizer, &shown);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);
        notebook.set_focus();
        dialog.centre();
        let saved = dialog.show_modal() == ID_OK;
        let chosen = saved.then(|| shown.chosen());
        let previous = shown.settings.clone();
        shown.closed.set(true);
        dialog.destroy();
        match chosen {
            Some(chosen) => {
                self.apply_preferences(previous, chosen);
                self.remove_unused_sounds();
            }
            // Cancelar deixa os sons como estavam: o que a janela preparou não serve a ninguém.
            None if !shown.custom.imported().is_empty() => self.remove_unused_sounds(),
            None => {}
        }
    }

    /// Apaga da pasta dos sons os arquivos que nenhum aviso usa mais, sem travar a tela.
    fn remove_unused_sounds(&self) {
        let kept: Vec<String> = {
            let state = self.state.borrow();
            state.settings.object(SOUNDS_CUSTOM).values().filter_map(|path| path.as_str().map(str::to_owned)).collect()
        };
        let storage = self.storage.clone();
        self.in_background("sons", move || crate::sounds::remove_unused_custom_sounds(&storage, &kept), |_, ()| {});
    }

    /// Os botões Salvar e Cancelar. Salvar só fecha a janela se tudo estiver em ordem.
    fn add_save_buttons(self: &Rc<Self>, dialog: &Dialog, sizer: &BoxSizer, shown: &Rc<Shown>) {
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        row.add_stretch_spacer(1);
        let save = Button::builder(dialog).with_id(ID_OK).with_label(&tr("&Salvar")).build();
        let cancel = Button::builder(dialog).with_id(ID_CANCEL).with_label(&tr("&Cancelar")).build();
        save.set_default();
        let (app, shown, window) = (self.clone(), shown.clone(), *dialog);
        save.on_click(move |_| {
            if app.may_save(&window, &shown) {
                window.end_modal(ID_OK);
            }
        });
        let window = *dialog;
        cancel.on_click(move |_| window.end_modal(ID_CANCEL));
        row.add(&save, 0, SizerFlag::Left, 8);
        row.add(&cancel, 0, SizerFlag::Left, 8);
        sizer.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::All, 8);
        dialog.set_affirmative_id(ID_OK);
    }

    /// As conferências do botão Salvar. `false` deixa a janela aberta.
    fn may_save(&self, window: &Dialog, shown: &Shown) -> bool {
        let snapshot = shown.snapshot();
        let after = |key: &str| shown.value(&snapshot, key);
        let before = |key: &str| shown.saved(key);
        let text = |key: &str| after(key).as_str().unwrap_or_default().to_owned();
        let monitor = cfg!(windows).then(|| after("monitor_output_enabled").as_bool().unwrap_or(false));
        let problem = rules::monitor_problem(
            monitor.unwrap_or(false),
            &text("monitor_output_device_id"),
            &text("audio_output_device_id"),
            crate::monitor::default_endpoint,
        );
        if let Some(problem) = problem {
            self.announce(problem.clone(), Notice::Errors);
            dialogs::warn(window, &tr("Saída de monitoração"), &problem);
            return false;
        }
        if rules::needs_alpha_warning(shown.settings.text("update_channel"), &text("update_channel"))
            && !dialogs::confirm_no(window, &tr("Canal de atualização"), &rules::alpha_warning())
        {
            return false;
        }
        let components = rules::new_components(&before, &after);
        if components.is_empty() {
            return true;
        }
        dialogs::confirm_no(window, &tr("Preparar recursos adicionais"), &rules::components_question(&components))
    }

    fn apply_preferences(self: &Rc<Self>, previous: Settings, chosen: Chosen) {
        let Chosen { values, lists, custom } = chosen;
        {
            let mut state = self.state.borrow_mut();
            // O AutoDJ só liga com o aviso de recursos já confirmado.
            if values.iter().any(|(key, value)| *key == "autodj_enabled" && *value == true) {
                state.settings.set("autodj_optional_resources_confirmed", true);
            }
            for (key, value) in values {
                match key {
                    MONITOR_VOLUME => state.monitor_volume = value.as_i64().unwrap_or(100).clamp(0, 100),
                    "download_directory" => {
                        let default = crate::downloads::default_folder();
                        let folder = rules::download_directory(value.as_str().unwrap_or_default(), &default);
                        state.settings.set(key, folder);
                    }
                    "radio_country_code" => {
                        let code = value.as_str().unwrap_or_default().to_uppercase();
                        // Sem mudança de país, o nome escolhido na aba de rádios fica como está.
                        if code != previous.text("radio_country_code") {
                            let name = pages::country_name(
                                &code,
                                previous.text("radio_country_code"),
                                previous.text("radio_country_name"),
                            );
                            state.settings.set("radio_country_name", name);
                            state.settings.set(key, code);
                        }
                    }
                    key => state.settings.set(key, value),
                }
            }
            for (list, stores, mut items) in lists {
                if stores == Stores::Unchecked {
                    // O que esta janela não mostra fica como estava.
                    let shown = ids_of(list);
                    items.extend(state.settings.list(list).into_iter().filter(|id| !shown.contains(&id.as_str())));
                }
                state.settings.set(list, items);
            }
            state.settings.set(SOUNDS_CUSTOM, custom);
            if !state.settings.bool("remember_last_folder") {
                state.settings.set("last_open_dir", "");
            }
            let (before, now) = (previous.int("default_volume"), state.settings.int("default_volume"));
            if state.volume == before {
                state.volume = now;
            }
        }
        self.after_preferences(&previous);
    }

    /// Faz valer o que mudou, como o programa em Python faz depois de salvar.
    fn after_preferences(self: &Rc<Self>, previous: &Settings) {
        let now = self.state.borrow().settings.clone();
        let changed = |key: &str| now.value(key) != previous.value(key);
        if changed("audio_output_device_id") {
            self.use_audio_output(now.text("audio_output_device_id"));
        }
        self.save_settings();
        self.rebuild_menu();
        self.apply_filters();
        self.apply_volume();
        self.refresh_monitor();
        self.refresh_tray();
        if changed("disable_video_output") {
            self.apply_video_output();
        }
        if changed("smart_library_enabled") {
            if now.bool("smart_library_enabled") {
                self.start_library();
                self.announce(tr("Biblioteca inteligente ativada."), Notice::State);
            } else {
                self.close_library();
                self.announce(tr("Biblioteca inteligente desativada."), Notice::State);
            }
        }
        self.components_after_save(previous);
        // A consulta das notificações do YouTube relê o intervalo a cada segundo: ligar,
        // desligar ou mudar o tempo já vale na próxima volta, sem nada a refazer aqui.
        self.follow_region_preferences(previous);
        self.follow_subtitle_preferences(previous);
        let was_monitoring = cfg!(windows) && previous.bool("monitor_output_enabled");
        let volume = self.state.borrow().volume;
        match rules::monitor_off_message(was_monitoring, crate::monitor::is_on(&self.state.borrow()), volume) {
            Some(text) => self.announce(text, Notice::Playback),
            None => self.announce(tr("Preferências salvas."), Notice::Confirmations),
        }
        if changed("language") {
            self.offer_restart_for_language();
        }
    }

    /// Passa a tocar no dispositivo escolhido e diz qual é.
    pub(super) fn use_audio_output(&self, id: &str) {
        let name = {
            let mut state = self.state.borrow_mut();
            let name = state.player().devices.iter().find(|device| device.id == id).map(|device| device.name.clone());
            if let Some(deck) = &mut state.deck {
                deck.set_output_device(id);
            }
            name
        };
        let text = match name {
            Some(name) if !id.is_empty() => {
                keytune_core::tr!("Dispositivo de áudio alterado para {label}.", label = name)
            }
            _ => tr("Dispositivo de áudio alterado para o padrão do sistema."),
        };
        self.announce(text, Notice::Playback);
    }
}

/// O que acontece quando a pessoa muda um campo: libera ou trava os outros e fala.
fn changed(app: &Rc<App>, shown: &Rc<Shown>, key: &str) {
    shown.refresh();
    if key == "announcer_engine" {
        shown.refresh_voices();
    }
    let forms = shown.forms.borrow();
    let checked = forms.iter().find_map(|form| form.is_checked(key));
    let Some(checked) = checked else { return };
    if let Some(text) = rules::toggle_message(key, checked) {
        app.announce(text, Notice::State);
    }
    // Ligar um som toca o som, no volume escolhido, para saber qual é.
    if checked && crate::sounds::ITEMS.iter().any(|(id, _)| *id == key) {
        sound_list::preview(shown, key);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_voice_belongs_to_one_engine() {
        assert_eq!(engine_of("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices\\Tokens\\X"), "onecore");
        assert_eq!(engine_of("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices\\Tokens\\Y"), "sapi5");
        let all = vec![
            (json!(""), "Automática".to_owned()),
            (json!("a\\Speech_OneCore\\x"), "Um".to_owned()),
            (json!("a\\Speech\\y"), "Dois".to_owned()),
        ];
        let names = |engine: &str| voices_of(engine, all.clone()).into_iter().map(|(_, name)| name).collect::<Vec<_>>();
        assert_eq!(names("onecore"), ["Automática", "Um"]);
        assert_eq!(names("sapi5"), ["Automática", "Dois"]);
    }

    #[test]
    fn every_list_item_is_on_some_page() {
        let count = |list: &str| ids_of(list).len();
        assert_eq!((count(pages::ANNOUNCEMENTS), count(SOUNDS), count(pages::CATEGORIES)), (14, 26, 9));
    }

    #[test]
    fn the_names_of_list_items_never_repeat_a_field_or_each_other() {
        let mut names: Vec<&str> =
            [pages::ANNOUNCEMENTS, SOUNDS, pages::CATEGORIES].iter().flat_map(|list| ids_of(list)).collect();
        let items = names.len();
        names.extend(all_fields().filter_map(|field| match field {
            Field::Check { key, .. } => Some(*key),
            _ => None,
        }));
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "um nome de item repete outro ({items} itens)");
    }
}
