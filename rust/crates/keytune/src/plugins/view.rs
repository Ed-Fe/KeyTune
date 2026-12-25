//! A tela de um plugin portátil instalado (`portable_view_dialog.py` do Python).
//!
//! O plugin só descreve a tela; quem desenha os controles é o KeyTune, e é ele que dá nome
//! a cada um. Cada ação (botão) manda o plugin ser rodado de novo, em segundo plano, e a
//! tela é refeita com o que ele devolver.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use keytune_core::i18n::tr;
use keytune_plugins::portable_archive::InactivePackage;
use keytune_plugins::portable_runtime::PortableRuntime;
use keytune_plugins::portable_session::render_installed_view;
use keytune_plugins::portable_views::{Control, ControlKind, ControlValue, PortableView, parse_view};
use serde_json::{Map, Value, json};
use wxdragon::prelude::*;

use super::message;
use crate::app::App;
use crate::background::Release;

const MARGIN: i32 = 12;
/// Quanto cabe num campo de texto do plugin.
const MAX_TEXT: usize = 512;

/// O controle que o KeyTune desenhou para um controle da tela do plugin.
#[derive(Clone, Copy)]
enum Widget {
    Field(TextCtrl),
    Button(Button),
    Check(CheckBox),
    Choice(Choice),
    List(ListBox),
}

impl Widget {
    fn each<R>(&self, action: impl FnOnce(&dyn WxWidget) -> R) -> R {
        match self {
            Self::Field(widget) => action(widget),
            Self::Button(widget) => action(widget),
            Self::Check(widget) => action(widget),
            Self::Choice(widget) => action(widget),
            Self::List(widget) => action(widget),
        }
    }

    fn is_enabled(&self) -> bool {
        self.each(|widget| widget.is_enabled())
    }

    fn focus(&self) {
        self.each(|widget| widget.set_focus());
    }

    fn enable(&self, enabled: bool) {
        self.each(|widget| widget.enable(enabled));
    }

    fn name(&self, label: &str) {
        self.each(|widget| widget.set_accessibility_label(label));
    }

    fn add_to(&self, column: &BoxSizer) {
        let flags = SizerFlag::Expand | SizerFlag::Bottom;
        match self {
            Self::Field(widget) => column.add(widget, 0, flags, 8),
            Self::Button(widget) => column.add(widget, 0, flags, 8),
            Self::Check(widget) => column.add(widget, 0, flags, 8),
            Self::Choice(widget) => column.add(widget, 0, flags, 8),
            Self::List(widget) => column.add(widget, 0, flags, 8),
        };
    }
}

/// Um controle da tela, com o que o foco precisa saber dele.
struct Built {
    id: String,
    widget: Widget,
}

struct Viewer {
    dialog: Dialog,
    status: StaticText,
    close: Button,
    runtime: PortableRuntime,
    store: PathBuf,
    package: InactivePackage,
    playback_allowed: bool,
    stopped: Arc<AtomicBool>,
    busy: Cell<bool>,
    generation: Cell<u64>,
    scroll: RefCell<Option<ScrolledWindow>>,
    view: RefCell<Option<PortableView>>,
    values: RefCell<Map<String, Value>>,
    /// Os textos de títulos e rótulos da última tela: o que mudou recebe o foco.
    labels: RefCell<HashMap<String, String>>,
}

/// O que o plugin pode saber da reprodução: só título, artista e se está tocando.
fn playback_snapshot(app: &App) -> Value {
    let tab = app.playlist_tab();
    let state = app.state.borrow();
    let playlist = &state.tabs[tab].playlist;
    if playlist.current_path().is_none() {
        return Value::Null;
    }
    let (title, artist) = super::events::title_and_artist(playlist.current_label().unwrap_or_default());
    json!({"title": title, "artist": artist, "playing": state.player().playing && !state.player().paused})
}

/// O id do primeiro título ou rótulo cujo texto mudou desde a tela anterior.
fn changed_label(previous: &HashMap<String, String>, view: &PortableView) -> Option<String> {
    view.controls
        .iter()
        .filter(|control| matches!(control.kind, ControlKind::Heading | ControlKind::Label))
        .find(|control| previous.get(&control.id).is_some_and(|before| *before != control.label))
        .map(|control| control.id.clone())
}

/// Quem recebe o foco: o `preferred` se estiver ligado; senão o primeiro ligado; senão ninguém.
fn focus_choice(controls: &[(String, bool)], preferred: Option<&str>) -> Option<usize> {
    let preferred = preferred.and_then(|id| controls.iter().position(|(name, enabled)| name == id && *enabled));
    preferred.or_else(|| controls.iter().position(|(_, enabled)| *enabled))
}

/// O `&` de um plugin é texto, nunca atalho.
fn literal(text: &str) -> String {
    text.replace('&', "&&")
}

fn initial_text(control: &Control) -> &str {
    match &control.value {
        ControlValue::Text(text) => text,
        _ => "",
    }
}

fn selected_position(control: &Control) -> Option<u32> {
    let ControlValue::Choice(Some(chosen)) = &control.value else { return None };
    control.options.iter().position(|option| option.id == *chosen).map(|position| position as u32)
}

/// Abre a tela do plugin e só volta quando a pessoa a fecha.
pub fn open(
    parent: &dyn WxWidget,
    runtime: PortableRuntime,
    store: PathBuf,
    package: InactivePackage,
    playback_allowed: bool,
) {
    let dialog = Dialog::builder(parent, &package.manifest.name)
        .with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
        .with_size(630, 450)
        .build();
    crate::window::tell_reader_on_return(&dialog);
    let status = StaticText::builder(&dialog).with_label(&tr("Abrindo plugin…")).build();
    let close = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Fechar")).build();
    close.set_default();
    let stopped = Arc::new(AtomicBool::new(false));
    let end = stopped.clone();
    close.on_click(move |_| {
        end.store(true, Ordering::SeqCst);
        dialog.end_modal(ID_CANCEL);
    });
    dialog.set_escape_id(ID_CANCEL);
    let viewer = Rc::new(Viewer {
        dialog,
        status,
        close,
        runtime,
        store,
        package,
        playback_allowed,
        stopped: stopped.clone(),
        busy: Cell::new(false),
        generation: Cell::new(0),
        scroll: RefCell::new(None),
        view: RefCell::new(None),
        values: RefCell::new(Map::new()),
        labels: RefCell::new(HashMap::new()),
    });
    viewer.arrange(None);
    close.set_focus();
    dialog.centre();
    viewer.render(None);
    dialog.show_modal();
    stopped.store(true, Ordering::SeqCst);
    dialog.destroy();
}

impl Viewer {
    fn alive(&self) -> bool {
        !self.stopped.load(Ordering::SeqCst)
    }

    /// Refaz a disposição da janela: aviso, a área rolável (se houver) e o botão de fechar.
    fn arrange(&self, scroll: Option<&ScrolledWindow>) {
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&self.status, 0, SizerFlag::Expand | SizerFlag::All, MARGIN);
        if let Some(scroll) = scroll {
            sizer.add(scroll, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, MARGIN);
        }
        sizer.add(&self.close, 0, SizerFlag::All | SizerFlag::AlignRight, MARGIN);
        self.dialog.set_sizer(sizer, true);
        self.dialog.layout();
    }

    /// Roda o plugin em segundo plano. `event` é a ação que pediu a nova tela.
    fn render(self: &Rc<Self>, event: Option<Value>) {
        if !self.alive() || self.busy.get() {
            return;
        }
        let Some(app) = crate::app::current() else { return };
        self.busy.set(true);
        self.status.set_label(&if event.is_some() { tr("Atualizando plugin…") } else { tr("Abrindo plugin…") });
        self.status.show(true);
        if let Some(scroll) = self.scroll.borrow().as_ref() {
            // O foco sai da tela que vai ser refeita, para nunca ficar num controle que some.
            self.close.set_focus();
            scroll.enable(false);
        }
        self.dialog.layout();
        let playback = if self.playback_allowed { playback_snapshot(&app) } else { Value::Null };
        let focus = event.as_ref().and_then(|event| event["controlId"].as_str()).map(str::to_owned);
        let input =
            json!({"event": event, "values": Value::Object(self.values.borrow().clone()), "playback": playback});
        let (runtime, store, package) = (self.runtime.clone(), self.store.clone(), self.package.clone());
        let (allowed, stopped) = (self.playback_allowed, self.stopped.clone());
        let weak = Rc::downgrade(self);
        // Se o plugin quebrar a thread, a tela mostra a falha em vez de ficar em "Abrindo plugin…".
        let release = Release::new({
            let weak = weak.clone();
            move || {
                if let Some(viewer) = weak.upgrade() {
                    viewer.finish(Err(String::new()), None);
                }
            }
        });
        app.in_background(
            "plugin-view",
            move || render_installed_view(&runtime, &store, &package, &input, allowed, &stopped),
            move |_, result| {
                release.cancel();
                if let Some(viewer) = weak.upgrade() {
                    viewer.finish(result, focus);
                }
            },
        );
    }

    fn finish(self: &Rc<Self>, result: Result<Option<Value>, String>, focus: Option<String>) {
        if !self.alive() {
            return;
        }
        self.busy.set(false);
        let view = match result {
            Ok(Some(raw)) => parse_view(&raw).ok(),
            Ok(None) => return,
            Err(_) => None,
        };
        let Some(view) = view else { return self.show_failure() };
        let scroll = ScrolledWindow::builder(&self.dialog).build();
        scroll.set_scroll_rate(0, 12);
        // O Tab passa pelos controles do plugin antes do botão Fechar, como na tela.
        scroll.move_before_in_tab_order(&self.close);
        let column = BoxSizer::builder(Orientation::Vertical).build();
        let built = self.build_controls(&scroll, &column, &view);
        scroll.set_sizer(column, true);
        self.generation.set(self.generation.get() + 1);
        let old = self.scroll.borrow_mut().replace(scroll);
        self.arrange(Some(&scroll));
        if let Some(old) = old {
            old.destroy();
        }
        self.status.show(false);
        self.dialog.layout();
        *self.values.borrow_mut() = initial_values(&view);
        self.dialog.set_label(&view.title);
        let labels: HashMap<String, String> = view
            .controls
            .iter()
            .filter(|control| matches!(control.kind, ControlKind::Heading | ControlKind::Label))
            .map(|control| (control.id.clone(), control.label.clone()))
            .collect();
        let preferred = changed_label(&self.labels.borrow(), &view).or(focus);
        *self.labels.borrow_mut() = labels;
        *self.view.borrow_mut() = Some(view);
        let states: Vec<(String, bool)> =
            built.iter().map(|item| (item.id.clone(), item.widget.is_enabled())).collect();
        match focus_choice(&states, preferred.as_deref()) {
            Some(index) => built[index].widget.focus(),
            None => self.close.set_focus(),
        }
    }

    fn show_failure(&self) {
        let text = tr(
            "Não foi possível abrir o plugin. O pacote pode ter mudado ou o runtime isolado pode estar indisponível.",
        );
        self.status.set_label(&text);
        self.dialog.layout();
        self.close.set_focus();
        message::warning(&self.dialog, &text);
    }

    /// Uma ação ou mudança de um controle da tela `generation`.
    fn dispatch(self: &Rc<Self>, generation: u64, kind: &str, control_id: &str, value: Option<Value>) {
        if self.busy.get() || !self.alive() || generation != self.generation.get() {
            return;
        }
        let event = self.view.borrow().as_ref().and_then(|view| view.event(control_id, kind, value.as_ref()).ok());
        // Um valor que o contrato recusa (por exemplo, texto colado com caracteres de controle) é ignorado.
        let Some(event) = event else { return };
        if kind == "activate" {
            return self.render(Some(event));
        }
        if let Some(value) = event.get("value") {
            self.values.borrow_mut().insert(control_id.to_owned(), value.clone());
        }
    }

    fn build_controls(self: &Rc<Self>, scroll: &ScrolledWindow, column: &BoxSizer, view: &PortableView) -> Vec<Built> {
        let generation = self.generation.get() + 1;
        let add = |text: StaticText| {
            column.add(&text, 0, SizerFlag::Expand | SizerFlag::Bottom, 8);
        };
        let mut built = Vec::new();
        for control in &view.controls {
            let id = control.id.clone();
            let caption = literal(&control.label);
            let weak: Weak<Viewer> = Rc::downgrade(self);
            let send = move |kind: &'static str, value: Option<Value>| {
                let (weak, id) = (weak.clone(), id.clone());
                move || {
                    if let Some(viewer) = weak.upgrade() {
                        viewer.dispatch(generation, kind, &id, value.clone());
                    }
                }
            };
            let widget = match control.kind {
                ControlKind::Heading | ControlKind::Label => {
                    // Um campo de leitura, para reler com as setas sem o modo de revisão do leitor de tela.
                    let name = if control.kind == ControlKind::Heading {
                        tr("Título da seção")
                    } else {
                        tr("Texto do plugin")
                    };
                    let field = TextCtrl::builder(scroll)
                        .with_value(&control.label)
                        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
                        .build();
                    field.set_accessibility_label(&name);
                    field.set_name(&name);
                    field.set_min_size(Size::new(-1, field.get_char_height() + 20));
                    if control.kind == ControlKind::Heading
                        && let Some(mut font) = field.get_font()
                    {
                        font.make_bold();
                        field.set_font(&font);
                    }
                    field.set_insertion_point(0);
                    Widget::Field(field)
                }
                ControlKind::Button => {
                    let button = Button::builder(scroll).with_label(&caption).build();
                    let activate = send("activate", None);
                    button.on_click(move |_| activate());
                    Widget::Button(button)
                }
                ControlKind::Checkbox => {
                    let check = CheckBox::builder(scroll).with_label(&caption).build();
                    check.set_value(matches!(control.value, ControlValue::Checked(true)));
                    let handle = check;
                    let weak = Rc::downgrade(self);
                    let id = control.id.clone();
                    check.on_toggled(move |_| {
                        if let Some(viewer) = weak.upgrade() {
                            viewer.dispatch(generation, "change", &id, Some(Value::Bool(handle.get_value())));
                        }
                    });
                    Widget::Check(check)
                }
                ControlKind::Text => {
                    // O rótulo vem logo antes do campo: é dele que o leitor de tela tira o nome.
                    add(StaticText::builder(scroll).with_label(&caption).build());
                    let field = TextCtrl::builder(scroll).with_value(initial_text(control)).build();
                    field.set_max_length(MAX_TEXT);
                    let (weak, id) = (Rc::downgrade(self), control.id.clone());
                    field.on_text_updated(move |_| {
                        if let Some(viewer) = weak.upgrade() {
                            viewer.dispatch(generation, "change", &id, Some(Value::String(field.get_value())));
                        }
                    });
                    Widget::Field(field)
                }
                ControlKind::Select => {
                    add(StaticText::builder(scroll).with_label(&caption).build());
                    let choices = control.options.iter().map(|option| option.label.clone()).collect();
                    let choice = Choice::builder(scroll).with_choices(choices).build();
                    if let Some(position) = selected_position(control) {
                        choice.set_selection(position);
                    }
                    let options: Vec<String> = control.options.iter().map(|option| option.id.clone()).collect();
                    let (weak, id) = (Rc::downgrade(self), control.id.clone());
                    choice.on_selection_changed(move |_| {
                        let chosen = choice.get_selection().and_then(|position| options.get(position as usize));
                        if let (Some(viewer), Some(option)) = (weak.upgrade(), chosen) {
                            viewer.dispatch(generation, "change", &id, Some(Value::String(option.clone())));
                        }
                    });
                    Widget::Choice(choice)
                }
                ControlKind::List => {
                    add(StaticText::builder(scroll).with_label(&caption).build());
                    let list = ListBox::builder(scroll).build();
                    let labels: Vec<&str> = control.options.iter().map(|option| option.label.as_str()).collect();
                    list.set_items(&labels);
                    if let Some(position) = selected_position(control) {
                        list.set_selection(position, true);
                    }
                    let options: Vec<String> = control.options.iter().map(|option| option.id.clone()).collect();
                    let (weak, id) = (Rc::downgrade(self), control.id.clone());
                    list.on_selection_changed(move |_| {
                        let chosen = list.get_selection().and_then(|position| options.get(position as usize));
                        if let (Some(viewer), Some(option)) = (weak.upgrade(), chosen) {
                            viewer.dispatch(generation, "change", &id, Some(Value::String(option.clone())));
                        }
                    });
                    Widget::List(list)
                }
            };
            widget.enable(control.enabled);
            if !matches!(control.kind, ControlKind::Heading | ControlKind::Label) {
                widget.name(&control.label);
            }
            widget.add_to(column);
            built.push(Built { id: control.id.clone(), widget });
        }
        built
    }
}

/// Os valores que a tela mostra agora, por id: texto, marca ou opção escolhida.
fn initial_values(view: &PortableView) -> Map<String, Value> {
    let mut values = Map::new();
    for control in &view.controls {
        let value = match &control.value {
            ControlValue::None | ControlValue::Choice(None) => continue,
            ControlValue::Text(text) => Value::String(text.clone()),
            ControlValue::Checked(checked) => Value::Bool(*checked),
            ControlValue::Choice(Some(chosen)) => Value::String(chosen.clone()),
        };
        values.insert(control.id.clone(), value);
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(controls: serde_json::Value) -> PortableView {
        parse_view(&json!({"version": 1, "id": "tela", "title": "Tela", "controls": controls})).unwrap()
    }

    #[test]
    fn the_ampersand_of_a_plugin_is_never_a_shortcut() {
        assert_eq!(literal("Salvar & sair"), "Salvar && sair");
        assert_eq!(literal("Sem nada"), "Sem nada");
    }

    #[test]
    fn the_first_enabled_control_gets_the_focus_when_the_preferred_one_is_off() {
        let controls = [("a".to_owned(), false), ("b".to_owned(), true), ("c".to_owned(), true)];
        assert_eq!(focus_choice(&controls, Some("c")), Some(2));
        assert_eq!(focus_choice(&controls, Some("a")), Some(1));
        assert_eq!(focus_choice(&controls, Some("não existe")), Some(1));
        assert_eq!(focus_choice(&controls, None), Some(1));
        assert_eq!(focus_choice(&[("a".to_owned(), false)], None), None);
        assert_eq!(focus_choice(&[], Some("a")), None);
    }

    #[test]
    fn a_changed_title_or_label_takes_the_focus_but_a_new_one_does_not() {
        let before = view(json!([
            {"id": "titulo", "kind": "heading", "label": "Agora"},
            {"id": "texto", "kind": "label", "label": "Um"},
            {"id": "ir", "kind": "button", "label": "Ir"},
        ]));
        let mut previous = HashMap::new();
        assert_eq!(changed_label(&previous, &before), None);
        previous = before.controls.iter().map(|control| (control.id.clone(), control.label.clone())).collect();
        assert_eq!(changed_label(&previous, &before), None);
        let after = view(json!([
            {"id": "titulo", "kind": "heading", "label": "Agora"},
            {"id": "texto", "kind": "label", "label": "Dois"},
            {"id": "novo", "kind": "label", "label": "Novo"},
            {"id": "ir", "kind": "button", "label": "Ir agora"},
        ]));
        assert_eq!(changed_label(&previous, &after).as_deref(), Some("texto"));
    }

    #[test]
    fn the_values_come_from_text_boxes_checkboxes_and_choices() {
        let shown = view(json!([
            {"id": "titulo", "kind": "heading", "label": "Título"},
            {"id": "nome", "kind": "text", "label": "Nome", "value": "Ana"},
            {"id": "ligado", "kind": "checkbox", "label": "Ligado", "value": true},
            {"id": "modo", "kind": "select", "label": "Modo", "value": "b",
             "options": [{"id": "a", "label": "A"}, {"id": "b", "label": "B"}]},
            {"id": "itens", "kind": "list", "label": "Itens",
             "options": [{"id": "x", "label": "X"}]},
            {"id": "ir", "kind": "button", "label": "Ir"},
        ]));
        let values = initial_values(&shown);
        assert_eq!(values.len(), 3);
        assert_eq!(values["nome"], "Ana");
        assert_eq!(values["ligado"], true);
        assert_eq!(values["modo"], "b");
        assert_eq!(selected_position(&shown.controls[3]), Some(1));
        assert_eq!(selected_position(&shown.controls[4]), None);
        assert_eq!(initial_text(&shown.controls[1]), "Ana");
    }
}
