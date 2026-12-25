//! A janela do equalizador, campo a campo como a aba do Python (`equalizer/panel.py`).
//!
//! Tudo vale na hora, como na aba: marcar uma caixa, escolher um preset ou um efeito já muda o
//! som e fala o que mudou. Não há botão OK; "Fechar" só fecha. A tela se atualiza depois de cada
//! ação sem tirar o foco de onde a pessoa está.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use keytune_core::constants::DEFAULT_EQUALIZER_PRESET_ID;
use keytune_core::i18n::tr;
use keytune_core::sound::{self, Choice as Sound, Preset, catalog};
use keytune_core::tr;
use wxdragon::prelude::*;

use super::{REPLAYGAIN, free_name, frequency, is_builtin, renamed, shown_name};
use crate::app::{App, Notice};
use crate::dialogs;

const MARGIN: i32 = 10;

// As partes que dependem só dos dados, para testar sem janela.

/// A linha do rótulo "Aba alvo".
fn target_text(title: &str) -> String {
    tr!("Aba alvo: {title}", title = title)
}

/// A descrição que a caixa de leitura mostra.
fn description_text(preset: Option<&Preset>) -> String {
    let Some(preset) = preset else { return tr("Nenhum preset selecionado.") };
    let own = preset.description.trim();
    match (own.is_empty(), is_builtin(preset)) {
        (false, true) => tr(own),
        (false, false) => own.to_owned(),
        (true, true) => tr("Preset embutido sem descrição adicional."),
        (true, false) => tr("Preset personalizado sem descrição adicional."),
    }
}

/// O que se fala junto do nome ao escolher um preset: a descrição, ou o tipo dele.
fn spoken_description(preset: &Preset) -> String {
    let own = preset.description.trim();
    match (own.is_empty(), is_builtin(preset)) {
        (false, true) => tr(own),
        (false, false) => own.to_owned(),
        (true, true) => tr("Preset embutido do equalizador."),
        (true, false) => tr("Preset personalizado."),
    }
}

/// "Equalizador: Rock." ou, numa aba com equalizador só dela, "Equalizador na aba X: Rock.".
fn enabled_message(own_tab: Option<&str>, name: &str, description: Option<&str>) -> String {
    let message = match own_tab {
        Some(tab) => tr!("Equalizador na aba {tab}: {name}.", tab = tab, name = name),
        None => tr!("Equalizador: {name}.", name = name),
    };
    match description {
        Some(description) => format!("{message} {description}"),
        None => message,
    }
}

/// Como ficam os botões de preset para o preset em uso.
#[derive(Debug, PartialEq, Eq)]
struct Buttons {
    /// "Editar..." num preset personalizado e "Salvar cópia..." num embutido.
    edit_label: String,
    /// O nome que o leitor de tela fala, sem o atalho.
    edit_name: String,
    edit: bool,
    duplicate: bool,
    delete: bool,
}

fn buttons(preset: Option<&Preset>) -> Buttons {
    let selected = preset.is_some();
    let builtin = preset.is_some_and(is_builtin);
    let (edit_label, edit_name) = if builtin {
        (tr("&Salvar cópia..."), tr("Salvar cópia do preset do equalizador"))
    } else {
        (tr("&Editar..."), tr("Editar preset do equalizador"))
    };
    Buttons { edit_label, edit_name, edit: selected, duplicate: selected && !builtin, delete: selected && !builtin }
}

/// "+3.0 dB"; sem preset, "0.0 dB".
fn gain_text(gain: Option<f64>) -> String {
    match gain {
        Some(gain) => format!("{gain:+.1} dB"),
        None => "0.0 dB".to_owned(),
    }
}

fn band_texts(preset: Option<&Preset>, count: usize) -> Vec<String> {
    (0..count).map(|band| gain_text(preset.and_then(|preset| preset.band_gains_db.get(band)).copied())).collect()
}

/// O preset que a lista mostra: o guardado, ou o padrão se ele sumiu (um secreto trancado).
fn selected_row(presets: &[Preset], id: &str) -> usize {
    let find = |wanted: &str| presets.iter().position(|preset| preset.id == wanted);
    find(id).or_else(|| find(DEFAULT_EQUALIZER_PRESET_ID)).unwrap_or(0)
}

/// O texto de cada preset na lista.
fn preset_names(presets: &[Preset]) -> Vec<String> {
    presets
        .iter()
        .map(|preset| {
            let suffix = if is_builtin(preset) { tr(" (embutido)") } else { String::new() };
            format!("{}{suffix}", shown_name(preset))
        })
        .collect()
}

/// O que está valendo para a aba que toca, lido de uma vez.
struct Snapshot {
    title: String,
    uses_own: bool,
    enabled: bool,
    preset_id: String,
    effect: String,
    compressor: String,
    normalization: bool,
    skip_silence: bool,
    replaygain: String,
}

fn snapshot(app: &App) -> Snapshot {
    let state = app.state.borrow();
    let playlist = state.playing();
    let settings = &state.settings;
    let (enabled, preset_id) = if playlist.equalizer_custom {
        (playlist.equalizer_enabled, playlist.equalizer_preset_id.clone())
    } else {
        (settings.bool("equalizer_enabled"), settings.text("equalizer_preset_id").to_owned())
    };
    Snapshot {
        title: playlist.title.clone(),
        uses_own: playlist.equalizer_custom,
        enabled,
        preset_id,
        effect: settings.text("audio_effect").to_owned(),
        compressor: settings.text("audio_compressor_mode").to_owned(),
        normalization: settings.bool("audio_normalization_enabled"),
        skip_silence: settings.bool("audio_skip_silence_enabled"),
        replaygain: settings.text("audio_replaygain_mode").to_owned(),
    }
}

fn sound_row(choices: &[Sound], id: &str) -> usize {
    choices.iter().position(|choice| choice.id == id).unwrap_or(0)
}

// A janela.

/// Os controles que a atualização mexe.
struct Widgets {
    target: StaticText,
    own: CheckBox,
    enabled: CheckBox,
    preset: Choice,
    description: TextCtrl,
    new: Button,
    edit: Button,
    duplicate: Button,
    delete: Button,
    effect: Choice,
    compressor: Choice,
    normalization: CheckBox,
    replaygain: Choice,
    skip_silence: CheckBox,
    preamp: StaticText,
    bands: Vec<StaticText>,
}

struct Screen {
    app: Rc<App>,
    dialog: Dialog,
    widgets: Widgets,
    /// Enquanto a tela se atualiza, os controles não contam como mudança da pessoa.
    updating: Cell<bool>,
    /// O id de cada linha da lista de presets.
    ids: RefCell<Vec<String>>,
    /// O texto de cada linha, para só refazer a lista se ela mudou.
    shown: RefCell<Vec<String>>,
}

pub(super) fn open(app: &Rc<App>) {
    let screen = build(app);
    screen.refresh();
    screen.widgets.preset.set_focus();
    screen.dialog.centre();
    screen.dialog.show_modal();
    screen.dialog.destroy();
}

/// Nome e ajuda acessíveis, como o `describe_control` do Python.
fn describe(widget: &dyn WxWidget, name: &str, help: &str) {
    if !help.is_empty() {
        widget.set_tooltip(help);
        widget.set_accessibility_description(help);
    }
    widget.set_accessibility_label(name);
}

/// O grupo com moldura. Os controles são filhos dele: é assim que o leitor de tela fala o nome.
fn group(page: &ScrolledWindow, sizer: &BoxSizer, title: &str) -> Option<(StaticBox, StaticBoxSizer)> {
    let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, page, title).build();
    let inside = section.get_static_box()?;
    sizer.add_sizer(&section, 0, SizerFlag::All | SizerFlag::Expand, 8);
    Some((inside, section))
}

fn choice_row(inside: &StaticBox, section: &StaticBoxSizer, label: &str, help: &str, names: Vec<String>) -> Choice {
    let side = SizerFlag::All | SizerFlag::Expand;
    let caption = StaticText::builder(inside).with_label(&format!("{}:", tr(label))).build();
    section.add(&caption, 0, side, 6);
    let choice = Choice::builder(inside).with_choices(names).build();
    describe(&choice, &tr(label).replace('&', ""), &tr(help));
    section.add(&choice, 0, side, 6);
    choice
}

fn check_row(inside: &StaticBox, section: &StaticBoxSizer, label: &str, name: &str, help: &str) -> CheckBox {
    let check = CheckBox::builder(inside).with_label(&tr(label)).build();
    describe(&check, &tr(name), &if help.is_empty() { String::new() } else { tr(help) });
    section.add(&check, 0, SizerFlag::All | SizerFlag::Expand, 6);
    check
}

fn build(app: &Rc<App>) -> Rc<Screen> {
    let side = SizerFlag::All | SizerFlag::Expand;
    let dialog = dialogs::new_dialog(&app.ui.frame, &tr("Equalizador"), 680, 740);
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let intro = StaticText::builder(&dialog)
        .with_label(&tr("O equalizador vale para todas as abas. Uma aba só tem um ajuste diferente se você marcar a caixa para usar um equalizador só nela."))
        .build();
    intro.wrap(620);
    root.add(&intro, 0, side, MARGIN);
    let page = ScrolledWindow::builder(&dialog).build();
    page.set_scroll_rate(0, 12);
    let body = BoxSizer::builder(Orientation::Vertical).build();

    // Onde vale
    let (inside, section) = group(&page, &body, &tr("Onde vale")).expect("grupo");
    let target = StaticText::builder(&inside).with_label(&target_text(&tr("nenhuma aba de mídia"))).build();
    section.add(&target, 0, side, 6);
    let own = check_row(
        &inside,
        &section,
        "Usar um equalizador só para esta a&ba",
        "Usar um equalizador só para esta aba",
        "Desmarcada, a aba segue o equalizador de todas as abas.",
    );

    // Preset ativo
    let (inside, section) = group(&page, &body, &tr("Preset ativo")).expect("grupo");
    let enabled = CheckBox::builder(&inside).with_label(&tr("Ativar &equalizador")).build();
    describe(&enabled, &tr("Ativar equalizador"), &tr("Liga ou desliga o equalizador."));
    section.add(&enabled, 0, side, 6);
    let caption = StaticText::builder(&inside).with_label(&tr("Prese&t:")).build();
    section.add(&caption, 0, side, 6);
    let preset = Choice::builder(&inside).build();
    describe(&preset, &tr("Preset do equalizador"), &tr("Escolha o preset do equalizador."));
    section.add(&preset, 0, side, 6);
    let caption = StaticText::builder(&inside).with_label(&tr("Descr&ição do preset:")).build();
    section.add(&caption, 0, side, 6);
    let description = TextCtrl::builder(&inside).with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly).build();
    description.set_min_size(Size::new(-1, 72));
    describe(
        &description,
        &tr("Descrição do preset atual"),
        &tr("Mostra a descrição do preset atualmente selecionado. Campo somente leitura."),
    );
    section.add(&description, 0, side, 6);
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    let button = |label: &str, name: &str| {
        let button = Button::builder(&inside).with_label(label).build();
        button.set_accessibility_label(name);
        row.add(&button, 0, SizerFlag::Right, 8);
        button
    };
    let new = button(&tr("&Novo..."), &tr("Novo preset do equalizador"));
    let edit = button(&tr("&Editar..."), &tr("Editar preset do equalizador"));
    let duplicate = button(&tr("&Duplicar..."), &tr("Duplicar preset do equalizador"));
    let delete = button(&tr("E&xcluir"), &tr("Excluir preset do equalizador"));
    section.add_sizer(&row, 0, side, 6);

    // Efeitos
    let (inside, section) = group(&page, &body, &tr("Efeitos")).expect("grupo");
    let everywhere = "Vale para todas as abas, com ou sem equalizador.";
    let names = |choices: &[Sound]| choices.iter().map(|choice| tr(&choice.name)).collect::<Vec<_>>();
    let effect = choice_row(&inside, &section, "Efeito es&pecial", everywhere, names(&catalog().effects));
    let compressor = choice_row(&inside, &section, "&Compressor", everywhere, names(&catalog().compressors));
    let normalization = check_row(
        &inside,
        &section,
        "Nor&malizar volume",
        "Normalizar volume",
        "Mídias gravadas baixo e alto tocam com volume parecido, em todas as abas.",
    );
    let modes = REPLAYGAIN.iter().map(|(_, name, _)| tr(name)).collect();
    let replaygain = choice_row(
        &inside,
        &section,
        "Replay&Gain",
        "Usa o ganho gravado nas tags dos arquivos; neles, a normalização fica de fora.",
        modes,
    );
    let skip_silence = check_row(
        &inside,
        &section,
        "P&ular silêncio",
        "Pular silêncio",
        "As pausas longas passam rápido, bom para podcasts e audiolivros. Rádios ao vivo tocam normal.",
    );

    // Resumo do preset
    let (inside, section) = group(&page, &body, &tr("Resumo do preset")).expect("grupo");
    let help = StaticText::builder(&inside)
        .with_label(&tr("Os valores abaixo mostram a curva do preset atualmente selecionado."))
        .build();
    help.wrap(600);
    section.add(&help, 0, side, 6);
    let grid = FlexGridSizer::builder(0, 2).with_vgap(8).with_hgap(10).build();
    grid.add_growable_col(1, 1);
    let center = SizerFlag::AlignCenterVertical;
    let caption = StaticText::builder(&inside).with_label(&tr("Pré-amplificação:")).build();
    grid.add(&caption, 0, center, 0);
    let preamp = StaticText::builder(&inside).with_label(&gain_text(None)).build();
    grid.add(&preamp, 0, center, 0);
    let mut bands = Vec::new();
    for hertz in &catalog().frequencies_hz {
        let caption = StaticText::builder(&inside).with_label(&format!("{}:", frequency(*hertz))).build();
        grid.add(&caption, 0, center, 0);
        let value = StaticText::builder(&inside).with_label(&gain_text(None)).build();
        grid.add(&value, 0, center, 0);
        bands.push(value);
    }
    section.add_sizer(&grid, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 6);

    page.set_sizer(body, true);
    root.add(&page, 1, SizerFlag::Expand, 0);
    let close = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Fechar")).build();
    let ended = dialog;
    close.on_click(move |_| ended.end_modal(ID_CANCEL));
    let footer = BoxSizer::builder(Orientation::Horizontal).build();
    footer.add_stretch_spacer(1);
    footer.add(&close, 0, SizerFlag::Left, 8);
    root.add_sizer(&footer, 0, side, MARGIN / 2);
    dialog.set_sizer(root, true);
    dialog.set_escape_id(ID_CANCEL);

    let widgets = Widgets {
        target,
        own,
        enabled,
        preset,
        description,
        new,
        edit,
        duplicate,
        delete,
        effect,
        compressor,
        normalization,
        replaygain,
        skip_silence,
        preamp,
        bands,
    };
    let screen = Rc::new(Screen {
        app: app.clone(),
        dialog,
        widgets,
        updating: Cell::new(false),
        ids: RefCell::default(),
        shown: RefCell::default(),
    });
    bind(&screen);
    screen
}

/// Chama `action` quando a pessoa mexe no controle, e não quando a tela se atualiza.
fn on<Event: 'static>(screen: &Rc<Screen>, action: fn(&Screen)) -> impl FnMut(Event) + 'static {
    let screen = screen.clone();
    move |_| {
        if !screen.updating.get() {
            action(&screen);
        }
    }
}

fn bind(screen: &Rc<Screen>) {
    let widgets = &screen.widgets;
    widgets.own.on_toggled(on(screen, Screen::toggle_own));
    widgets.enabled.on_toggled(on(screen, Screen::toggle_enabled));
    widgets.preset.on_selection_changed(on(screen, Screen::choose_preset));
    widgets.new.on_click(on(screen, Screen::create));
    widgets.edit.on_click(on(screen, Screen::edit));
    widgets.duplicate.on_click(on(screen, Screen::duplicate));
    widgets.delete.on_click(on(screen, Screen::delete));
    widgets.effect.on_selection_changed(on(screen, Screen::choose_effect));
    widgets.compressor.on_selection_changed(on(screen, Screen::choose_compressor));
    widgets.normalization.on_toggled(on(screen, Screen::toggle_normalization));
    widgets.replaygain.on_selection_changed(on(screen, Screen::choose_replaygain));
    widgets.skip_silence.on_toggled(on(screen, Screen::toggle_skip_silence));
}

/// Troca o texto só se mudou: o leitor de tela não precisa ler de novo o que ficou igual.
fn put(label: &StaticText, text: &str) {
    if label.get_label() != text {
        label.set_label(text);
    }
}

impl Screen {
    fn presets(&self) -> Vec<Preset> {
        sound::presets(&self.app.state.borrow().settings)
    }

    /// O preset em uso e a lista inteira.
    fn current(&self) -> (Vec<Preset>, Option<Preset>) {
        let presets = self.presets();
        let id = snapshot(&self.app).preset_id;
        let selected = presets.get(selected_row(&presets, &id)).cloned();
        (presets, selected)
    }

    /// A aba que toca, se ela tem um equalizador só dela.
    fn own_tab(&self) -> Option<String> {
        let state = self.app.state.borrow();
        state.playing().equalizer_custom.then(|| state.playing().title.clone())
    }

    /// Põe na tela o que está valendo.
    fn refresh(&self) {
        self.updating.set(true);
        let widgets = &self.widgets;
        let now = snapshot(&self.app);
        let presets = self.presets();
        let row = selected_row(&presets, &now.preset_id);
        let selected = presets.get(row);

        let target = target_text(&now.title);
        put(&widgets.target, &target);
        widgets.target.set_accessibility_label(&tr("Aba de mídia alvo do equalizador"));
        widgets.target.set_accessibility_value(&target);
        widgets.own.set_value(now.uses_own);
        widgets.enabled.set_value(now.enabled);

        let names = preset_names(&presets);
        if *self.shown.borrow() != names {
            widgets.preset.clear();
            names.iter().for_each(|name| widgets.preset.append(name));
            *self.shown.borrow_mut() = names;
        }
        *self.ids.borrow_mut() = presets.iter().map(|preset| preset.id.clone()).collect();
        if widgets.preset.get_selection() != Some(row as u32) {
            widgets.preset.set_selection(row as u32);
        }
        let description = description_text(selected);
        if widgets.description.get_value() != description {
            widgets.description.change_value(&description);
            widgets.description.set_insertion_point(0);
        }
        let help = tr!("Escolha o preset do equalizador. Descrição do preset atual: {desc}", desc = description);
        widgets.preset.set_tooltip(&help);
        widgets.preset.set_accessibility_description(&help);

        let preamp = gain_text(selected.map(|preset| preset.preamp_db));
        put(&widgets.preamp, &preamp);
        widgets.preamp.set_accessibility_label(&tr("Pré-amplificação atual do preset"));
        widgets.preamp.set_accessibility_value(&preamp);
        for (label, text) in widgets.bands.iter().zip(band_texts(selected, widgets.bands.len())) {
            put(label, &text);
        }

        let Buttons { edit_label, edit_name, edit, duplicate, delete } = buttons(selected);
        if widgets.edit.get_label() != edit_label {
            widgets.edit.set_label(&edit_label);
        }
        widgets.edit.set_accessibility_label(&edit_name);
        widgets.edit.enable(edit);
        widgets.duplicate.enable(duplicate);
        widgets.delete.enable(delete);

        let catalog = catalog();
        widgets.effect.set_selection(sound_row(&catalog.effects, &now.effect) as u32);
        widgets.compressor.set_selection(sound_row(&catalog.compressors, &now.compressor) as u32);
        widgets.normalization.set_value(now.normalization);
        let mode = REPLAYGAIN.iter().position(|(mode, ..)| *mode == now.replaygain).unwrap_or(0);
        widgets.replaygain.set_selection(mode as u32);
        widgets.skip_silence.set_value(now.skip_silence);
        self.dialog.layout();
        self.updating.set(false);
    }

    fn toggle_own(&self) {
        self.app.toggle_own_equalizer();
        self.refresh();
    }

    fn toggle_enabled(&self) {
        if self.widgets.enabled.get_value() {
            let (_, selected) = self.current();
            if let Some(preset) = selected {
                self.app.select_preset(&preset.id);
                let text = enabled_message(self.own_tab().as_deref(), &shown_name(&preset), None);
                self.app.announce(text, Notice::State);
                self.app.status(&tr!("Equalizador: {name}.", name = shown_name(&preset)));
            }
        } else {
            self.app.disable_equalizer();
            self.app.status(&tr("Equalizador desativado."));
        }
        self.refresh();
    }

    fn choose_preset(&self) {
        let id = self.widgets.preset.get_selection().and_then(|row| self.ids.borrow().get(row as usize).cloned());
        let preset = id.and_then(|id| self.presets().into_iter().find(|preset| preset.id == id));
        if let Some(preset) = preset {
            self.app.select_preset(&preset.id);
            let text =
                enabled_message(self.own_tab().as_deref(), &shown_name(&preset), Some(&spoken_description(&preset)));
            self.app.announce(text, Notice::State);
            self.app.status(&tr!("Equalizador: {name}.", name = shown_name(&preset)));
        }
        self.refresh();
    }

    fn choose_effect(&self) {
        let row = self.widgets.effect.get_selection().unwrap_or(0) as usize;
        self.app.set_sound_choice("audio_effect", &catalog().effects, row, true);
        self.refresh();
    }

    fn choose_compressor(&self) {
        let row = self.widgets.compressor.get_selection().unwrap_or(0) as usize;
        self.app.set_sound_choice("audio_compressor_mode", &catalog().compressors, row, false);
        self.refresh();
    }

    fn toggle_normalization(&self) {
        self.app.set_sound_flag("audio_normalization_enabled", self.widgets.normalization.get_value());
        self.refresh();
    }

    fn toggle_skip_silence(&self) {
        self.app.set_sound_flag("audio_skip_silence_enabled", self.widgets.skip_silence.get_value());
        self.refresh();
    }

    fn choose_replaygain(&self) {
        let row = self.widgets.replaygain.get_selection().unwrap_or(0) as usize;
        self.app.set_replaygain(row);
        self.refresh();
    }

    fn create(&self) {
        let presets = self.presets();
        let seed = presets.iter().find(|preset| preset.id == DEFAULT_EQUALIZER_PRESET_ID).or(presets.first());
        let Some(seed) = seed else {
            self.app.announce(tr("Nenhum preset base está disponível para criar um preset novo."), Notice::Errors);
            return;
        };
        let title = tr("Novo preset do equalizador");
        let intro = tr("Crie um preset personalizado. Ele fica salvo nas preferências.");
        let name = free_name(&tr("Preset personalizado"), &presets);
        self.app.create_preset(&self.dialog, title, intro, renamed(seed, name), &presets);
        self.refresh();
    }

    fn edit(&self) {
        let (presets, selected) = self.current();
        let Some(preset) = selected else {
            self.app.announce(tr("Nenhum preset selecionado para editar."), Notice::Errors);
            return;
        };
        if is_builtin(&preset) {
            // Um embutido não muda: o que se edita é uma cópia dele.
            let title = tr("Salvar cópia do preset embutido");
            let intro =
                tr("Presets embutidos são somente leitura. Ajuste os valores abaixo e salve uma cópia personalizada.");
            self.copy(&preset, &presets, title, intro);
        } else {
            self.app.edit_preset(&self.dialog, preset, &presets);
        }
        self.refresh();
    }

    fn duplicate(&self) {
        let (presets, selected) = self.current();
        let Some(preset) = selected else {
            self.app.announce(tr("Nenhum preset selecionado para duplicar."), Notice::Errors);
            return;
        };
        let title = tr!("Duplicar preset: {name}", name = shown_name(&preset));
        let intro = tr("Crie uma cópia editável do preset selecionado.");
        self.copy(&preset, &presets, title, intro);
        self.refresh();
    }

    fn copy(&self, preset: &Preset, presets: &[Preset], title: String, intro: String) {
        let name = free_name(&tr!("{name} personalizado", name = shown_name(preset)), presets);
        self.app.create_preset(&self.dialog, title, intro, renamed(preset, name), presets);
    }

    fn delete(&self) {
        let (_, selected) = self.current();
        let Some(preset) = selected else {
            self.app.announce(tr("Nenhum preset selecionado para excluir."), Notice::Errors);
            return;
        };
        self.app.delete_preset(&self.dialog, &preset);
        self.refresh();
        // O botão Excluir fica desligado com o preset embutido que sobrou: o foco não pode ficar nele.
        if !self.widgets.delete.is_enabled() {
            self.widgets.preset.set_focus();
        }
    }
}

impl App {
    /// Muda o efeito ou o compressor para a opção `row` e diz como ficou. Nada muda se já era ela.
    fn set_sound_choice(&self, key: &str, choices: &[Sound], row: usize, effect: bool) {
        let Some(choice) = choices.get(row) else { return };
        if self.state.borrow().settings.text(key) == choice.id {
            return;
        }
        self.set_setting(key, choice.id.clone());
        self.apply_filters();
        let (name, description) = (tr(&choice.name), tr(&choice.description));
        let text = if effect {
            tr!("Efeito especial: {effect}. {description}", effect = name, description = description)
        } else {
            tr!("Compressor: {mode}. {description}", mode = name, description = description)
        };
        self.announce(text, Notice::State);
    }

    /// O modo do ReplayGain: desligado, por faixa ou por álbum.
    fn set_replaygain(&self, row: usize) {
        let Some((mode, name, description)) = REPLAYGAIN.get(row).copied() else { return };
        if self.state.borrow().settings.text("audio_replaygain_mode") == mode {
            return;
        }
        self.set_setting("audio_replaygain_mode", mode);
        self.apply_filters();
        let mut text = tr!("ReplayGain: {mode}. {description}", mode = tr(name), description = tr(description));
        if mode != "off" && self.state.borrow().settings.bool("audio_normalization_enabled") {
            text = format!("{text} {}", tr("A normalização de volume fica só para os arquivos sem ReplayGain."));
        }
        self.announce(text, Notice::State);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keytune_core::settings::Settings;

    fn presets() -> Vec<Preset> {
        sound::presets(&Settings::default())
    }

    fn custom(presets: &[Preset]) -> Preset {
        let mut preset = presets[0].clone();
        (preset.id, preset.name, preset.description) = ("custom:a".into(), "Meu".into(), String::new());
        preset
    }

    #[test]
    fn a_built_in_preset_offers_a_copy_and_cannot_be_duplicated_or_deleted() {
        let presets = presets();
        let found = buttons(Some(&presets[0]));
        assert_eq!(found.edit_label, "&Salvar cópia...");
        assert_eq!(found.edit_name, "Salvar cópia do preset do equalizador");
        assert_eq!((found.edit, found.duplicate, found.delete), (true, false, false));
    }

    #[test]
    fn a_custom_preset_can_be_edited_duplicated_and_deleted() {
        let found = buttons(Some(&custom(&presets())));
        assert_eq!(
            (found.edit_label.as_str(), found.edit_name.as_str()),
            ("&Editar...", "Editar preset do equalizador")
        );
        assert_eq!((found.edit, found.duplicate, found.delete), (true, true, true));
    }

    #[test]
    fn without_a_preset_every_button_is_off_and_the_label_is_the_edit_one() {
        let found = buttons(None);
        assert_eq!(found.edit_label, "&Editar...");
        assert_eq!((found.edit, found.duplicate, found.delete), (false, false, false));
        assert_eq!(description_text(None), "Nenhum preset selecionado.");
    }

    #[test]
    fn the_description_is_the_presets_own_or_says_what_kind_it_is() {
        let presets = presets();
        let flat = presets.iter().find(|preset| preset.id == "builtin:flat").unwrap();
        assert_eq!(description_text(Some(flat)), "Curva neutra, útil para manter o som original da mídia.");
        let mut plain = flat.clone();
        plain.description = "  ".into();
        assert_eq!(description_text(Some(&plain)), "Preset embutido sem descrição adicional.");
        let mut mine = custom(&presets);
        assert_eq!(description_text(Some(&mine)), "Preset personalizado sem descrição adicional.");
        mine.description = " Grave forte ".into();
        assert_eq!(description_text(Some(&mine)), "Grave forte");
    }

    #[test]
    fn the_spoken_description_falls_back_to_the_kind_of_preset() {
        let presets = presets();
        let mut plain = presets[0].clone();
        plain.description = String::new();
        assert_eq!(spoken_description(&plain), "Preset embutido do equalizador.");
        let mut mine = custom(&presets);
        assert_eq!(spoken_description(&mine), "Preset personalizado.");
        mine.description = "Voz clara".into();
        assert_eq!(spoken_description(&mine), "Voz clara");
    }

    #[test]
    fn the_message_names_the_tab_when_it_has_its_own_equalizer() {
        assert_eq!(enabled_message(None, "Rock", None), "Equalizador: Rock.");
        assert_eq!(enabled_message(Some("Aba 2"), "Rock", None), "Equalizador na aba Aba 2: Rock.");
        assert_eq!(enabled_message(None, "Rock", Some("Mais grave.")), "Equalizador: Rock. Mais grave.");
    }

    #[test]
    fn the_summary_has_the_preamp_and_one_value_per_band() {
        let presets = presets();
        let flat = presets.iter().find(|preset| preset.id == "builtin:flat").unwrap();
        assert_eq!(gain_text(Some(flat.preamp_db)), "+0.0 dB");
        assert_eq!(gain_text(Some(-3.5)), "-3.5 dB");
        assert_eq!(gain_text(None), "0.0 dB");
        let bands = band_texts(Some(flat), catalog().frequencies_hz.len());
        assert_eq!((bands.len(), bands[0].as_str()), (10, "+0.0 dB"));
        // Sem preset, ou com bandas a menos, o resto fica em zero.
        assert!(band_texts(None, 3).iter().all(|text| text == "0.0 dB"));
        let mut short = flat.clone();
        short.band_gains_db = vec![2.0];
        assert_eq!(band_texts(Some(&short), 2), ["+2.0 dB", "0.0 dB"]);
    }

    #[test]
    fn the_list_marks_built_in_presets_and_finds_the_stored_one() {
        let mut presets = presets();
        presets.push(custom(&presets));
        let names = preset_names(&presets);
        assert!(names[0].ends_with(" (embutido)"));
        assert_eq!(names.last().unwrap(), "Meu");
        assert_eq!(selected_row(&presets, "custom:a"), presets.len() - 1);
        // Um id que não existe mais cai no padrão.
        let default = presets.iter().position(|preset| preset.id == DEFAULT_EQUALIZER_PRESET_ID).unwrap();
        assert_eq!(selected_row(&presets, "custom:sumiu"), default);
        assert_eq!(selected_row(&[], "x"), 0);
    }

    #[test]
    fn the_target_line_names_the_tab() {
        assert_eq!(target_text("Músicas"), "Aba alvo: Músicas");
    }

    #[test]
    fn effects_and_compressors_are_found_by_their_stored_id() {
        let effects = &catalog().effects;
        assert_eq!(sound_row(effects, &effects[1].id), 1);
        assert_eq!(sound_row(effects, "inexistente"), 0);
    }
}
