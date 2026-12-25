//! A aba do equalizador, campo a campo como a do Python (`equalizer/panel.py`).
//!
//! Tudo vale na hora: marcar uma caixa, escolher um preset ou um efeito já muda o som e fala o
//! que mudou. Não há botão OK; a aba fecha como as outras (Ctrl+W ou Esc). A tela se atualiza
//! depois de cada ação, sem tirar o foco de onde a pessoa está, e a aba não vai para a sessão.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use keytune_core::constants::DEFAULT_EQUALIZER_PRESET_ID;
use keytune_core::i18n::tr;
use keytune_core::playlist::Playlist;
use keytune_core::sound::{self, Choice as Sound, Preset, catalog};
use keytune_core::tr;
use wxdragon::prelude::*;

use super::{REPLAYGAIN, free_name, frequency, is_builtin, renamed, shown_name};
use crate::app::{App, Notice, Page, Rows, Tab, current};
use crate::keys::Key;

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
    /// Se há uma playlist para ter o equalizador só dela.
    can_use_own: bool,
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
        can_use_own: state.tabs.iter().any(Tab::is_playlist),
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

// A aba.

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

/// Para onde o fechar da aba leva a pessoa: a aba de onde ela veio e, se estava na lista dela, a lista.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Return {
    tab: Option<usize>,
    in_list: bool,
}

impl Return {
    /// De onde se abriu a aba. Numa playlist, é ela, e a lista se tinha o foco; numa tela, é a
    /// playlist que toca, e o foco de antes continua valendo.
    fn at(visible: usize, is_playlist: bool, list_focused: bool, playing: usize, before: Return) -> Self {
        if is_playlist {
            Self { tab: Some(visible), in_list: list_focused }
        } else {
            Self { tab: Some(playing), in_list: before.in_list }
        }
    }

    /// A aba que fica à vista quando `closing` fecha e sobram `left` abas.
    pub fn target(self, closing: usize, left: usize) -> usize {
        // Sem de onde voltar, vale a aba que ocupa o lugar da fechada, ou a última.
        let fallback = closing.min(left.saturating_sub(1));
        let Some(tab) = self.tab.filter(|tab| *tab != closing) else { return fallback };
        let adjusted = if tab > closing { tab - 1 } else { tab };
        if adjusted < left { adjusted } else { fallback }
    }
}

/// O próximo controle da volta do Tab, entre `count`. `None` é o nome da aba, que fecha a volta.
fn next_stop(focused: Option<usize>, count: usize, backward: bool) -> Option<usize> {
    match (focused, backward) {
        (None, false) => (count > 0).then_some(0),
        (None, true) => count.checked_sub(1),
        (Some(index), false) => Some(index + 1).filter(|next| *next < count),
        (Some(index), true) => index.checked_sub(1),
    }
}

/// Se o equalizador existe nesta instalação: o catálogo embutido tem presets e bandas.
pub(super) fn is_available() -> bool {
    !catalog().presets.is_empty() && !catalog().frequencies_hz.is_empty()
}

/// A aba do equalizador: os controles e o que é preciso para pô-los em dia.
pub struct EqualizerTab {
    panel: Panel,
    widgets: Widgets,
    /// Enquanto a tela se atualiza, os controles não contam como mudança da pessoa.
    updating: Cell<bool>,
    /// O id de cada linha da lista de presets.
    ids: RefCell<Vec<String>>,
    /// O texto de cada linha, para só refazer a lista se ela mudou.
    shown: RefCell<Vec<String>>,
    back: Cell<Return>,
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
fn group(scroll: &ScrolledWindow, sizer: &BoxSizer, title: &str) -> Option<(StaticBox, StaticBoxSizer)> {
    let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, scroll, title).build();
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

/// Monta a página no caderno. Os valores só entram em `refresh`.
fn build(notebook: &Notebook) -> (Rc<EqualizerTab>, Page) {
    let side = SizerFlag::All | SizerFlag::Expand;
    let panel = Panel::builder(notebook).build();
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let intro = StaticText::builder(&panel)
        .with_label(&tr("O equalizador vale para todas as abas. Uma aba só tem um ajuste diferente se você marcar a caixa para usar um equalizador só nela."))
        .build();
    intro.wrap(620);
    root.add(&intro, 0, side, MARGIN);
    let scroll = ScrolledWindow::builder(&panel).build();
    scroll.set_scroll_rate(0, 12);
    let body = BoxSizer::builder(Orientation::Vertical).build();

    // Onde vale
    let (inside, section) = group(&scroll, &body, &tr("Onde vale")).expect("grupo");
    let shown = target_text(&tr("nenhuma aba de mídia"));
    let target = StaticText::builder(&inside).with_label(&shown).build();
    target.set_accessibility_label(&tr("Aba de mídia alvo do equalizador"));
    target.set_accessibility_value(&shown);
    section.add(&target, 0, side, 6);
    let own = check_row(
        &inside,
        &section,
        "Usar um equalizador só para esta a&ba",
        "Usar um equalizador só para esta aba",
        "Desmarcada, a aba segue o equalizador de todas as abas.",
    );

    // Preset ativo
    let (inside, section) = group(&scroll, &body, &tr("Preset ativo")).expect("grupo");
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
    let (inside, section) = group(&scroll, &body, &tr("Efeitos")).expect("grupo");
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
    let (inside, section) = group(&scroll, &body, &tr("Resumo do preset")).expect("grupo");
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
    preamp.set_accessibility_label(&tr("Pré-amplificação atual do preset"));
    preamp.set_accessibility_value(&gain_text(None));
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

    scroll.set_sizer(body, true);
    root.add(&scroll, 1, SizerFlag::Expand, 0);
    panel.set_sizer(root, true);

    // A lista que as playlists têm e esta aba não: escondida, só para a página ter a mesma forma.
    let list = ListCtrl::builder(&panel)
        .with_style(ListCtrlStyle::Report | ListCtrlStyle::Virtual | ListCtrlStyle::NoHeader)
        .build();
    list.show(false);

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
    let screen = Rc::new(EqualizerTab {
        panel,
        widgets,
        updating: Cell::new(false),
        ids: RefCell::default(),
        shown: RefCell::default(),
        back: Cell::default(),
    });
    bind(&screen);
    (screen, Page { panel, header: intro, list, surface: panel, side: None })
}

/// Chama `action` quando a pessoa mexe no controle, e não quando a tela se atualiza.
fn on<Event: 'static>(screen: &Rc<EqualizerTab>, action: fn(&EqualizerTab, &Rc<App>)) -> impl FnMut(Event) + 'static {
    let screen = screen.clone();
    move |_| {
        if !screen.updating.get()
            && let Some(app) = current()
        {
            action(&screen, &app);
        }
    }
}

fn bind(screen: &Rc<EqualizerTab>) {
    let widgets = &screen.widgets;
    widgets.own.on_toggled(on(screen, EqualizerTab::toggle_own));
    widgets.enabled.on_toggled(on(screen, EqualizerTab::toggle_enabled));
    widgets.preset.on_selection_changed(on(screen, EqualizerTab::choose_preset));
    widgets.new.on_click(on(screen, EqualizerTab::create));
    widgets.edit.on_click(on(screen, EqualizerTab::edit));
    widgets.duplicate.on_click(on(screen, EqualizerTab::duplicate));
    widgets.delete.on_click(on(screen, EqualizerTab::delete));
    widgets.effect.on_selection_changed(on(screen, EqualizerTab::choose_effect));
    widgets.compressor.on_selection_changed(on(screen, EqualizerTab::choose_compressor));
    widgets.normalization.on_toggled(on(screen, EqualizerTab::toggle_normalization));
    widgets.replaygain.on_selection_changed(on(screen, EqualizerTab::choose_replaygain));
    widgets.skip_silence.on_toggled(on(screen, EqualizerTab::toggle_skip_silence));
}

/// Troca o texto só se mudou, e diz se mudou: o leitor de tela não precisa ler de novo o que
/// ficou igual.
fn put(label: &StaticText, text: &str) -> bool {
    let changed = label.get_label() != text;
    if changed {
        label.set_label(text);
    }
    changed
}

fn presets_of(app: &App) -> Vec<Preset> {
    sound::presets(&app.state.borrow().settings)
}

/// O preset em uso e a lista inteira.
fn chosen(app: &App) -> (Vec<Preset>, Option<Preset>) {
    let presets = presets_of(app);
    let id = snapshot(app).preset_id;
    let selected = presets.get(selected_row(&presets, &id)).cloned();
    (presets, selected)
}

/// A aba que toca, se ela tem um equalizador só dela.
fn own_tab(app: &App) -> Option<String> {
    let state = app.state.borrow();
    state.playing().equalizer_custom.then(|| state.playing().title.clone())
}

impl EqualizerTab {
    /// Leva o foco ao primeiro campo útil: o preset.
    pub fn focus(&self) {
        self.widgets.preset.set_focus();
    }

    /// Os controles que o Tab visita, na ordem da tela. Os desligados ficam de fora.
    fn stops(&self) -> Vec<&dyn WxWidget> {
        let widgets = &self.widgets;
        let all: [&dyn WxWidget; 13] = [
            &widgets.own,
            &widgets.enabled,
            &widgets.preset,
            &widgets.description,
            &widgets.new,
            &widgets.edit,
            &widgets.duplicate,
            &widgets.delete,
            &widgets.effect,
            &widgets.compressor,
            &widgets.normalization,
            &widgets.replaygain,
            &widgets.skip_silence,
        ];
        all.into_iter().filter(|control| control.is_enabled()).collect()
    }

    /// Tab e Shift+Tab: os campos, um depois do outro, e depois o nome da aba.
    fn move_focus(&self, app: &App, backward: bool) {
        let stops = self.stops();
        let focused = stops.iter().position(|control| control.has_focus());
        match next_stop(focused, stops.len(), backward) {
            Some(index) => stops[index].set_focus(),
            None => app.ui.notebook.set_focus(),
        }
    }

    /// Põe na tela o que está valendo.
    pub fn refresh(&self, app: &App) {
        self.updating.set(true);
        let widgets = &self.widgets;
        let now = snapshot(app);
        let presets = presets_of(app);
        let row = selected_row(&presets, &now.preset_id);
        let selected = presets.get(row);
        let mut moved = false;

        let target = target_text(&now.title);
        if put(&widgets.target, &target) {
            widgets.target.set_accessibility_value(&target);
            moved = true;
        }
        // Sem playlist não há aba alvo: a caixa fica desligada.
        widgets.own.enable(now.can_use_own);
        widgets.own.set_value(now.uses_own);
        widgets.enabled.set_value(now.enabled);

        let names = preset_names(&presets);
        if *self.shown.borrow() != names {
            widgets.preset.clear();
            names.iter().for_each(|name| widgets.preset.append(name));
            *self.shown.borrow_mut() = names;
            moved = true;
        }
        *self.ids.borrow_mut() = presets.iter().map(|preset| preset.id.clone()).collect();
        if widgets.preset.get_selection() != Some(row as u32) {
            widgets.preset.set_selection(row as u32);
        }
        let description = description_text(selected);
        if widgets.description.get_value() != description {
            widgets.description.change_value(&description);
            widgets.description.set_insertion_point(0);
            moved = true;
        }
        let help = tr!("Escolha o preset do equalizador. Descrição do preset atual: {desc}", desc = description);
        widgets.preset.set_tooltip(&help);
        widgets.preset.set_accessibility_description(&help);

        let preamp = gain_text(selected.map(|preset| preset.preamp_db));
        if put(&widgets.preamp, &preamp) {
            widgets.preamp.set_accessibility_value(&preamp);
            moved = true;
        }
        for (label, text) in widgets.bands.iter().zip(band_texts(selected, widgets.bands.len())) {
            moved |= put(label, &text);
        }

        let Buttons { edit_label, edit_name, edit, duplicate, delete } = buttons(selected);
        if widgets.edit.get_label() != edit_label {
            widgets.edit.set_label(&edit_label);
            widgets.edit.set_accessibility_label(&edit_name);
            moved = true;
        }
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
        if moved {
            self.panel.layout();
        }
        self.updating.set(false);
    }

    fn toggle_own(&self, app: &Rc<App>) {
        if snapshot(app).can_use_own {
            app.set_own_equalizer(self.widgets.own.get_value());
        } else {
            app.announce(tr("Nenhuma aba de mídia ativa para configurar o equalizador."), Notice::Errors);
        }
        self.refresh(app);
    }

    fn toggle_enabled(&self, app: &Rc<App>) {
        if self.widgets.enabled.get_value() {
            let (_, selected) = chosen(app);
            if let Some(preset) = selected {
                app.select_preset(&preset.id);
                let text = enabled_message(own_tab(app).as_deref(), &shown_name(&preset), None);
                app.announce(text, Notice::State);
                app.status(&tr!("Equalizador: {name}.", name = shown_name(&preset)));
            }
        } else {
            app.disable_equalizer();
            app.status(&tr("Equalizador desativado."));
        }
        self.refresh(app);
    }

    fn choose_preset(&self, app: &Rc<App>) {
        let id = self.widgets.preset.get_selection().and_then(|row| self.ids.borrow().get(row as usize).cloned());
        let preset = id.and_then(|id| presets_of(app).into_iter().find(|preset| preset.id == id));
        if let Some(preset) = preset {
            app.select_preset(&preset.id);
            let text =
                enabled_message(own_tab(app).as_deref(), &shown_name(&preset), Some(&spoken_description(&preset)));
            app.announce(text, Notice::State);
            app.status(&tr!("Equalizador: {name}.", name = shown_name(&preset)));
        }
        self.refresh(app);
    }

    fn choose_effect(&self, app: &Rc<App>) {
        let row = self.widgets.effect.get_selection().unwrap_or(0) as usize;
        app.set_sound_choice("audio_effect", &catalog().effects, row, true);
        self.refresh(app);
    }

    fn choose_compressor(&self, app: &Rc<App>) {
        let row = self.widgets.compressor.get_selection().unwrap_or(0) as usize;
        app.set_sound_choice("audio_compressor_mode", &catalog().compressors, row, false);
        self.refresh(app);
    }

    fn toggle_normalization(&self, app: &Rc<App>) {
        app.set_sound_flag("audio_normalization_enabled", self.widgets.normalization.get_value());
        self.refresh(app);
    }

    fn toggle_skip_silence(&self, app: &Rc<App>) {
        app.set_sound_flag("audio_skip_silence_enabled", self.widgets.skip_silence.get_value());
        self.refresh(app);
    }

    fn choose_replaygain(&self, app: &Rc<App>) {
        let row = self.widgets.replaygain.get_selection().unwrap_or(0) as usize;
        app.set_replaygain(row);
        self.refresh(app);
    }

    fn create(&self, app: &Rc<App>) {
        let presets = presets_of(app);
        let seed = presets.iter().find(|preset| preset.id == DEFAULT_EQUALIZER_PRESET_ID).or(presets.first());
        let Some(seed) = seed else {
            app.announce(tr("Nenhum preset base está disponível para criar um preset novo."), Notice::Errors);
            return;
        };
        let title = tr("Novo preset do equalizador");
        let intro = tr("Crie um preset personalizado. Ele fica salvo nas preferências.");
        let name = free_name(&tr("Preset personalizado"), &presets);
        app.create_preset(&app.ui.frame, title, intro, renamed(seed, name), &presets);
        self.refresh(app);
    }

    fn edit(&self, app: &Rc<App>) {
        let (presets, selected) = chosen(app);
        let Some(preset) = selected else {
            app.announce(tr("Nenhum preset selecionado para editar."), Notice::Errors);
            return;
        };
        if is_builtin(&preset) {
            // Um embutido não muda: o que se edita é uma cópia dele.
            let title = tr("Salvar cópia do preset embutido");
            let intro =
                tr("Presets embutidos são somente leitura. Ajuste os valores abaixo e salve uma cópia personalizada.");
            copy(app, &preset, &presets, title, intro);
        } else {
            app.edit_preset(&app.ui.frame, preset, &presets);
        }
        self.refresh(app);
    }

    fn duplicate(&self, app: &Rc<App>) {
        let (presets, selected) = chosen(app);
        let Some(preset) = selected else {
            app.announce(tr("Nenhum preset selecionado para duplicar."), Notice::Errors);
            return;
        };
        let title = tr!("Duplicar preset: {name}", name = shown_name(&preset));
        let intro = tr("Crie uma cópia editável do preset selecionado.");
        copy(app, &preset, &presets, title, intro);
        self.refresh(app);
    }

    fn delete(&self, app: &Rc<App>) {
        let (_, selected) = chosen(app);
        let Some(preset) = selected else {
            app.announce(tr("Nenhum preset selecionado para excluir."), Notice::Errors);
            return;
        };
        app.delete_preset(&app.ui.frame, &preset);
        self.refresh(app);
        // O botão Excluir fica desligado com o preset embutido que sobrou: o foco não pode ficar nele.
        if !self.widgets.delete.is_enabled() {
            self.widgets.preset.set_focus();
        }
    }
}

fn copy(app: &Rc<App>, preset: &Preset, presets: &[Preset], title: String, intro: String) {
    let name = free_name(&tr!("{name} personalizado", name = shown_name(preset)), presets);
    app.create_preset(&app.ui.frame, title, intro, renamed(preset, name), presets);
}

impl App {
    /// A aba do equalizador que está em `tab`, se é ela.
    pub fn equalizer_tab(&self, tab: usize) -> Option<Rc<EqualizerTab>> {
        self.state.borrow().tabs.get(tab)?.equalizer.clone()
    }

    /// Abre a aba do equalizador, ou vai para ela se já está aberta.
    pub fn show_equalizer(self: &Rc<Self>) {
        if !is_available() {
            self.announce(tr("O equalizador não está disponível nesta instalação."), Notice::Errors);
            return;
        }
        let open = self.state.borrow().tabs.iter().position(|tab| tab.equalizer.is_some());
        let before = open.and_then(|tab| self.equalizer_tab(tab)).map(|screen| screen.back.get()).unwrap_or_default();
        let back = self.coming_from(before);
        if let Some(screen) = open.and_then(|tab| self.equalizer_tab(tab)) {
            screen.back.set(back);
        }
        if let Some(index) = open {
            self.show_tab(index, true);
            return;
        }
        let (screen, page) = build(&self.ui.notebook);
        screen.back.set(back);
        self.ui.notebook.add_page(&page.panel, &tr("Equalizador"), false, None);
        let rows = Rc::new(RefCell::new(Rows::default()));
        let tab = Tab { equalizer: Some(screen), ..Tab::new(Playlist::new(tr("Equalizador")), page, rows) };
        let index = {
            let mut state = self.state.borrow_mut();
            state.tabs.push(tab);
            state.tabs.len() - 1
        };
        self.play_sound(crate::sounds::Sound::TabOpened);
        self.show_tab(index, true);
    }

    /// De onde a pessoa está abrindo a aba, para o fechar levá-la de volta.
    fn coming_from(&self, before: Return) -> Return {
        let visible = self.visible_tab();
        let state = self.state.borrow();
        let tab = &state.tabs[visible];
        Return::at(visible, tab.is_playlist(), tab.page.list.has_focus(), state.playing_tab, before)
    }

    /// O que fechar a aba `tab` pede: para onde ir depois e, se é o equalizador, a página dele, que
    /// o caderno só solta e alguém precisa destruir.
    pub fn equalizer_closing(&self, tab: usize) -> (Return, Option<Panel>) {
        match self.equalizer_tab(tab) {
            Some(screen) => (screen.back.get(), Some(screen.panel)),
            None => (Return::default(), None),
        }
    }

    /// Depois de fechar uma aba do equalizador: a lista volta a ter o foco se era onde a pessoa estava.
    pub fn restore_focus_after(&self, back: Return, tab: usize) {
        let is_playlist = self.state.borrow().tabs.get(tab).is_some_and(Tab::is_playlist);
        if let Some(page) = self.page(tab).filter(|_| back.in_list && is_playlist) {
            page.list.set_focus();
        }
    }

    /// Põe o foco na aba do equalizador, se `tab` é ela. Diz se era.
    pub fn focus_equalizer(&self, tab: usize) -> bool {
        let Some(screen) = self.equalizer_tab(tab) else { return false };
        screen.focus();
        true
    }

    /// Atualiza a aba do equalizador, se ela está à vista: o som mudou por outro caminho.
    pub fn refresh_equalizer(&self) {
        if let Some(screen) = self.equalizer_tab(self.visible_tab()) {
            screen.refresh(self);
        }
    }

    /// As teclas da aba do equalizador. `None` deixa o resto do programa tratar.
    pub fn on_equalizer_key(self: &Rc<Self>, tab: usize, key: Key) -> Option<bool> {
        let screen = self.equalizer_tab(tab)?;
        let shortcut = key.shortcut()?;
        match shortcut.as_str() {
            "Escape" => {
                self.run("close_tab");
                Some(true)
            }
            "Tab" | "Shift+Tab" => {
                screen.move_focus(self, shortcut == "Shift+Tab");
                Some(true)
            }
            // Copiar e selecionar tudo são da caixa de leitura, não da lista de itens.
            "Ctrl+C" | "Ctrl+A" if screen.widgets.description.has_focus() => Some(false),
            _ => None,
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
    fn closing_goes_back_to_the_tab_the_person_came_from() {
        // Playlists 0 e 1, o equalizador em 2, aberto a partir da 0.
        let back = Return::at(0, true, false, 1, Return::default());
        assert_eq!(back, Return { tab: Some(0), in_list: false });
        assert_eq!(back.target(2, 2), 0);
        // Se uma aba antes dela fechou, o número andou uma casa.
        assert_eq!(Return { tab: Some(2), in_list: false }.target(1, 3), 1);
        // Sem de onde voltar, vale a vizinha de antes, ou a última.
        assert_eq!(Return::default().target(2, 2), 1);
        assert_eq!(Return::default().target(0, 2), 0);
        assert_eq!(Return::default().target(0, 1), 0);
    }

    #[test]
    fn opening_from_a_screen_returns_to_the_playing_playlist_and_keeps_the_focus() {
        let before = Return { tab: Some(0), in_list: true };
        let back = Return::at(3, false, false, 1, before);
        assert_eq!(back, Return { tab: Some(1), in_list: true });
        // De uma playlist, vale onde estava o foco naquela hora.
        assert_eq!(Return::at(0, true, true, 1, before), Return { tab: Some(0), in_list: true });
        assert_eq!(Return::at(0, true, false, 1, before), Return { tab: Some(0), in_list: false });
    }

    #[test]
    fn a_return_that_no_longer_exists_falls_back_to_the_neighbour() {
        assert_eq!(Return { tab: Some(2), in_list: false }.target(2, 2), 1);
        assert_eq!(Return { tab: Some(7), in_list: false }.target(1, 3), 1);
    }

    #[test]
    fn the_tab_key_walks_the_fields_and_then_the_tab_name() {
        assert_eq!(next_stop(None, 4, false), Some(0));
        assert_eq!(next_stop(None, 4, true), Some(3));
        assert_eq!(next_stop(Some(1), 4, false), Some(2));
        assert_eq!(next_stop(Some(1), 4, true), Some(0));
        // Nos dois cabos, a volta fecha no nome da aba.
        assert_eq!(next_stop(Some(3), 4, false), None);
        assert_eq!(next_stop(Some(0), 4, true), None);
        // Sem nenhum campo ligado, só resta o nome da aba.
        assert_eq!(next_stop(None, 0, false), None);
        assert_eq!(next_stop(None, 0, true), None);
    }

    #[test]
    fn the_built_in_catalog_makes_the_equalizer_available() {
        assert!(is_available());
    }

    #[test]
    fn effects_and_compressors_are_found_by_their_stored_id() {
        let effects = &catalog().effects;
        assert_eq!(sound_row(effects, &effects[1].id), 1);
        assert_eq!(sound_row(effects, "inexistente"), 0);
    }
}
