//! A janela de preferências.
//!
//! Só mostra o que já vale nesta versão. O que ainda não foi migrado continua
//! no `settings.json` como estava e volta a valer no programa em Python.

use std::path::PathBuf;
use std::rc::Rc;

use keytune_core::i18n::tr;
use serde_json::Value;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;

enum Field {
    Check {
        key: &'static str,
        label: &'static str,
        help: &'static str,
    },
    Number {
        key: &'static str,
        label: &'static str,
        help: &'static str,
        range: (i32, i32),
    },
    /// O valor gravado e o texto de cada opção.
    Choice {
        key: &'static str,
        label: &'static str,
        help: &'static str,
        options: fn() -> Vec<(Value, String)>,
    },
    /// Um aviso da lista de avisos que falam. Marcado quer dizer ligado.
    Notice {
        id: &'static str,
        label: &'static str,
    },
}
use Field::{Check, Choice as Pick, Notice as Speaks, Number};

struct Group {
    title: &'static str,
    fields: &'static [Field],
}

const fn check(key: &'static str, label: &'static str, help: &'static str) -> Field {
    Check { key, label, help }
}

const fn number(key: &'static str, label: &'static str, help: &'static str, range: (i32, i32)) -> Field {
    Number { key, label, help, range }
}

const PAGES: &[(&str, &[Group])] = &[
    (
        "Geral",
        &[
            Group {
                title: "Idioma",
                fields: &[Pick {
                    key: "language",
                    label: "Idio&ma da interface",
                    help: "Vale quando o KeyTune é aberto de novo; ao confirmar, ele oferece reiniciar.",
                    options: languages,
                }],
            },
            Group {
                title: "Inicialização e sessão",
                fields: &[
                    check(
                        "restore_session_on_startup",
                        "&Restaurar sessão ao iniciar",
                        "Reabre as abas da última sessão.",
                    ),
                    check(
                        "open_keytube_on_startup",
                        "Abrir o &KeyTube ao iniciar",
                        "A aba KeyTube abre junto com o app.",
                    ),
                    check(
                        "remember_window_size",
                        "Lembrar tamanho da &janela",
                        "Restaura o tamanho da janela principal.",
                    ),
                    check(
                        "remember_last_folder",
                        "Lembrar última &pasta usada",
                        "Abre os diálogos de arquivo na última pasta usada.",
                    ),
                    check("confirm_on_exit", "Con&firmar ao sair", "Pede confirmação antes de fechar."),
                ],
            },
        ],
    ),
    (
        "Reprodução",
        &[
            Group {
                title: "Volume",
                fields: &[
                    number("default_volume", "Volume &padrão", "Volume inicial, de 0 a 100.", (0, 100)),
                    number(
                        "volume_step",
                        "Passo de vo&lume",
                        "Quanto o volume muda a cada seta para cima ou para baixo.",
                        (1, 25),
                    ),
                ],
            },
            Group {
                title: "Avanço e transição entre faixas",
                fields: &[
                    number(
                        "seek_step_seconds",
                        "Passo de &busca (segundos)",
                        "Quanto a mídia avança ou volta a cada seta esquerda ou direita.",
                        (1, 120),
                    ),
                    number(
                        "crossfade_seconds",
                        "Cr&ossfade (segundos, 0 desativa)",
                        "Sobreposição entre duas faixas de áudio.",
                        (0, 12),
                    ),
                    check(
                        "crossfade_on_manual_track_change",
                        "Aplicar crossfade ao trocar de fai&xa manualmente",
                        "Usa o crossfade também ao avançar ou voltar pelos controles.",
                    ),
                ],
            },
            Group {
                title: "Reprodução automática",
                fields: &[check(
                    "autoplay_next",
                    "Passar &sozinho para a próxima faixa ou vídeo",
                    "Desmarcada, o que você escolhe toca até o fim e para, sem tocar mais nada em seguida.",
                )],
            },
            Group {
                title: "Playlists novas",
                fields: &[
                    Pick {
                        key: "repeat_mode_new_playlists",
                        label: "&Repetição padrão",
                        help: "Modo de repetição das playlists novas.",
                        options: repeat_modes,
                    },
                    check(
                        "shuffle_new_playlists",
                        "Ativar e&mbaralhamento em novas playlists",
                        "Playlists novas já começam em modo aleatório.",
                    ),
                ],
            },
            Group {
                title: "Saída de áudio e vídeo",
                fields: &[
                    check(
                        "disable_video_output",
                        "Desativar saída de &vídeo (tocar só o áudio)",
                        "Toca só o áudio, mesmo em vídeos e transmissões ao vivo. Ctrl+Alt+V alterna.",
                    ),
                    check(
                        "read_subtitles",
                        "Ler &legendas",
                        "Fala cada fala da legenda de um arquivo local. Ctrl+Alt+G alterna durante a reprodução.",
                    ),
                    check(
                        "subtitle_speech_interrupt",
                        "Uma fala nova &interrompe a anterior",
                        "Desligado, a fala nova espera o leitor terminar a anterior.",
                    ),
                ],
            },
        ],
    ),
    (
        "Acessibilidade",
        &[
            Group {
                title: "Leitor de tela",
                fields: &[
                    check(
                        "announcements_enabled",
                        "Ativar a&núncios de acessibilidade",
                        "Desligado, nada é falado. Ligado, vale a escolha de cada aviso na lista abaixo.",
                    ),
                    check(
                        "announcements_interrupt",
                        "&Interromper a fala do leitor de tela",
                        "Desligado, o aviso espera o leitor terminar o que está dizendo.",
                    ),
                    check(
                        "announcements_in_window",
                        "Falar os avisos de &eventos com o KeyTune ativo",
                        "Chat, notificações, download e temporizador. Desligado, só falam com o KeyTune em segundo plano.",
                    ),
                ],
            },
            Group {
                title: "&Avisos que falam:",
                fields: &[
                    Speaks {
                        id: "playback",
                        label: "Reprodução: pausa, retomada, início e fim do arquivo, dispositivo de áudio",
                    },
                    Speaks {
                        id: "track_change",
                        label: "Troca de faixa e SponsorBlock: faixa que começou e trechos pulados",
                    },
                    Speaks { id: "speed_pitch", label: "Velocidade e tom ao mudar" },
                    Speaks {
                        id: "state",
                        label: "Modos ligados ou desligados: aleatório, repetição, equalizador, AutoDJ",
                    },
                    Speaks { id: "navigation", label: "Navegação: abas, início e fim de listas, abertura de itens" },
                    Speaks { id: "progress", label: "Progresso: carregando, pesquisando, iniciando" },
                    Speaks { id: "confirmations", label: "Confirmações: copiado, salvo, adicionado, removido" },
                    Speaks { id: "errors", label: "Erros e ações indisponíveis" },
                    Speaks { id: "chapters", label: "Capítulo que começou durante a reprodução" },
                    Speaks { id: "downloads", label: "Download concluído" },
                    Speaks { id: "timer", label: "Avisos do temporizador" },
                ],
            },
        ],
    ),
    (
        "Biblioteca",
        &[
            Group {
                title: "Índice da biblioteca",
                fields: &[check(
                    "smart_library_enabled",
                    "Ativar a &biblioteca inteligente",
                    "Busca global (Ctrl+G), favoritos, avaliações, histórico e retomada. Tudo fica no seu computador.",
                )],
            },
            Group {
                title: "Histórico de reprodução",
                fields: &[
                    check(
                        "smart_library_history_enabled",
                        "Guardar um &histórico local de reprodução",
                        "Registra as faixas ouvidas.",
                    ),
                    number(
                        "smart_library_history_limit",
                        "&Reproduções guardadas no histórico",
                        "Acima desse número, as mais antigas saem.",
                        (50, 20_000),
                    ),
                ],
            },
            Group {
                title: "Retomar de onde parou",
                fields: &[
                    check(
                        "smart_library_resume_enabled",
                        "&Lembrar a posição de mídias longas",
                        "Podcasts, audiolivros e vídeos longos voltam do ponto onde pararam.",
                    ),
                    number(
                        "smart_library_resume_minimum_minutes",
                        "&Duração mínima para lembrar a posição (minutos)",
                        "Mídias mais curtas sempre recomeçam do início.",
                        (1, 240),
                    ),
                    number(
                        "smart_library_resume_edge_seconds",
                        "&Margem ignorada no início e no fim (segundos)",
                        "Parar dentro dessa margem não cria ponto de retomada.",
                        (5, 300),
                    ),
                ],
            },
        ],
    ),
    (
        "Download",
        &[Group {
            title: "Opções de download",
            fields: &[Pick {
                key: "download_kind",
                label: "&Tipo de download padrão",
                help: "",
                options: download_kinds,
            }],
        }],
    ),
];

fn options(pairs: &[(&str, &str)]) -> Vec<(Value, String)> {
    pairs.iter().map(|(value, label)| (Value::from(*value), tr(label))).collect()
}

fn languages() -> Vec<(Value, String)> {
    let mut found = options(&[("", "Automático (seguir o sistema)")]);
    // Cada idioma com o nome dele, para quem não lê o idioma atual.
    found.extend(
        [("pt_BR", "Português (Brasil)"), ("en", "English"), ("es", "Español")]
            .map(|(code, name)| (Value::from(code), name.to_owned())),
    );
    found
}

fn repeat_modes() -> Vec<(Value, String)> {
    options(&[
        ("off", "Repetição desligada"),
        ("one", "Repetir faixa atual"),
        ("all", "Repetir playlist"),
        ("stop", "Tocar apenas esta faixa"),
    ])
}

fn download_kinds() -> Vec<(Value, String)> {
    options(&[("audio", "Áudio"), ("video", "Vídeo")])
}

/// Um controle na tela e como ler o valor dele.
enum Control {
    Check(&'static str, CheckBox),
    Number(&'static str, SpinCtrl),
    Choice(&'static str, Choice, Vec<Value>),
    Notice(&'static str, CheckBox),
}

fn add_field(field: &Field, parent: &StaticBox, sizer: &StaticBoxSizer, app: &App) -> Control {
    let state = app.state.borrow();
    let settings = &state.settings;
    let side = SizerFlag::All | SizerFlag::Expand;
    let describe = |widget: &dyn WxWidget, label: &str, help: &str| {
        if !help.is_empty() {
            widget.set_tooltip(&tr(help));
            widget.set_accessibility_description(&tr(help));
        }
        widget.set_accessibility_label(&tr(label).replace('&', ""));
    };
    match field {
        Check { key, label, help } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            control.set_value(settings.bool(key));
            describe(&control, label, help);
            sizer.add(&control, 0, side, 6);
            Control::Check(key, control)
        }
        Speaks { id, label } => {
            let control = CheckBox::builder(parent).with_label(&tr(label)).build();
            control.set_value(!settings.list("announcements_disabled").iter().any(|name| name == id));
            describe(&control, label, "");
            sizer.add(&control, 0, side, 4);
            Control::Notice(id, control)
        }
        Number { key, label, help, range } => {
            let caption = StaticText::builder(parent).with_label(&tr(label)).build();
            let control = SpinCtrl::builder(parent)
                .with_min_value(range.0)
                .with_max_value(range.1)
                .with_initial_value(settings.int(key) as i32)
                .build();
            describe(&control, label, help);
            sizer.add(&caption, 0, side, 6);
            sizer.add(&control, 0, side, 6);
            Control::Number(key, control)
        }
        Pick { key, label, help, options } => {
            let (values, labels): (Vec<Value>, Vec<String>) = options().into_iter().unzip();
            let caption = StaticText::builder(parent).with_label(&tr(label)).build();
            let control = Choice::builder(parent).with_choices(labels).build();
            let current = settings.value(key);
            control.set_selection(values.iter().position(|value| value == current).unwrap_or(0) as u32);
            describe(&control, label, help);
            sizer.add(&caption, 0, side, 6);
            sizer.add(&control, 0, side, 6);
            Control::Choice(key, control, values)
        }
    }
}

impl App {
    pub fn show_preferences(self: &Rc<Self>) {
        let title = tr("Preferências");
        let dialog = dialogs::new_dialog(&self.ui.frame, &title, 720, 600);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let notebook = Notebook::builder(&dialog).build();
        notebook.set_accessibility_label(&tr("Categorias de preferências"));
        let mut controls = Vec::new();
        for (title, groups) in PAGES {
            let page = ScrolledWindow::builder(&notebook).build();
            page.set_scroll_rate(0, 12);
            let page_sizer = BoxSizer::builder(Orientation::Vertical).build();
            for group in *groups {
                let section = StaticBoxSizerBuilder::new_with_label(
                    Orientation::Vertical,
                    &page,
                    &tr(group.title).replace('&', ""),
                )
                .build();
                // Os controles são filhos do grupo: é assim que o leitor de tela fala o nome dele.
                let Some(parent) = section.get_static_box() else { continue };
                controls.extend(group.fields.iter().map(|field| add_field(field, &parent, &section, self)));
                page_sizer.add_sizer(&section, 0, SizerFlag::All | SizerFlag::Expand, 8);
            }
            page.set_sizer(page_sizer, true);
            notebook.add_page(&page, &tr(title), false, None);
        }
        sizer.add(&notebook, 1, SizerFlag::All | SizerFlag::Expand, 10);
        dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Salvar")), (ID_CANCEL, &tr("&Cancelar"))]);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);
        notebook.set_focus();
        dialog.centre();
        let saved = dialog.show_modal() == ID_OK;
        let mut changes: Vec<(&str, Value)> = Vec::new();
        let mut silenced = Vec::new();
        if saved {
            for control in &controls {
                match control {
                    Control::Check(key, control) => changes.push((key, control.get_value().into())),
                    Control::Number(key, control) => changes.push((key, control.value().into())),
                    Control::Choice(key, control, values) => {
                        let index = control.get_selection().unwrap_or(0) as usize;
                        changes.push((key, values[index].clone()));
                    }
                    Control::Notice(id, control) if !control.get_value() => silenced.push((*id).to_owned()),
                    Control::Notice(..) => {}
                }
            }
        }
        dialog.destroy();
        if saved {
            self.apply_preferences(changes, silenced);
        }
    }

    fn apply_preferences(self: &Rc<Self>, changes: Vec<(&str, Value)>, mut silenced: Vec<String>) {
        let (had_library, had_video, language) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            // Avisos que esta janela não mostra ficam como estavam.
            let shown: Vec<&str> = PAGES
                .iter()
                .flat_map(|(_, groups)| groups.iter().flat_map(|group| group.fields))
                .filter_map(|field| if let Speaks { id, .. } = field { Some(*id) } else { None })
                .collect();
            let hidden = settings.list("announcements_disabled").into_iter().filter(|id| !shown.contains(&id.as_str()));
            silenced.extend(hidden);
            (
                settings.bool("smart_library_enabled"),
                !settings.bool("disable_video_output"),
                settings.text("language").to_owned(),
            )
        };
        {
            let mut state = self.state.borrow_mut();
            for (key, value) in changes {
                state.settings.set(key, value);
            }
            state.settings.set("announcements_disabled", silenced);
        }
        self.save_settings();
        self.rebuild_menu();
        self.apply_filters();
        let (library, video, new_language) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            (
                settings.bool("smart_library_enabled"),
                !settings.bool("disable_video_output"),
                settings.text("language").to_owned(),
            )
        };
        match (had_library, library) {
            (false, true) => self.start_library(),
            (true, false) => self.close_library(),
            _ => {}
        }
        if had_video != video {
            self.apply_video_output();
        }
        self.announce(tr("Preferências salvas."), Notice::Confirmations);
        if language != new_language {
            let text = tr("Vale quando o KeyTune é aberto de novo; ao confirmar, ele oferece reiniciar.");
            let text = text.split(';').next().unwrap_or_default().to_owned();
            dialogs::warn(&self.ui.frame, &tr("Idioma"), &format!("{text}."));
        }
    }

    /// Mostra ou esconde a imagem do que está tocando.
    pub fn apply_video_output(&self) {
        let enabled = !self.state.borrow().settings.bool("disable_video_output");
        if let Some(deck) = &self.state.borrow().deck {
            deck.active().set_video(enabled);
        }
    }

    pub fn toggle_video_output(&self) {
        let disable = !self.state.borrow().settings.bool("disable_video_output");
        self.set_setting("disable_video_output", disable);
        self.apply_video_output();
        let text = if disable { "Saída de vídeo desativada." } else { "Saída de vídeo ativada." };
        self.announce(tr(text), Notice::State);
    }

    /// Tela cheia: some tudo o que não é o vídeo. `false` se já estava desligada.
    pub fn leave_fullscreen(&self) -> bool {
        let tab = self.playlist_tab();
        if !self.ui.frame.is_full_screen() {
            return false;
        }
        self.ui.frame.show_full_screen(false);
        self.ui.progress.show(true);
        let sides: Vec<Panel> = self.state.borrow().tabs.iter().filter_map(|tab| tab.page.side).collect();
        for side in sides {
            side.show(true);
        }
        self.relayout(tab);
        self.announce(tr("Tela cheia desativada."), Notice::State);
        true
    }

    pub fn toggle_fullscreen(&self) {
        if self.leave_fullscreen() {
            return;
        }
        let tab = self.visible_tab();
        let Some((page, side)) = self.page(tab).and_then(|page| Some((page, page.side?))) else {
            self.announce(tr("Esta aba não tem área de vídeo."), Notice::Errors);
            return;
        };
        side.show(false);
        self.ui.progress.show(false);
        self.ui.frame.show_full_screen(true);
        self.relayout(tab);
        page.surface.set_focus();
        self.announce(tr("Tela cheia ativada. Esc ou Alt+Enter para sair."), Notice::State);
    }

    fn relayout(&self, tab: usize) {
        if let Some(page) = self.page(tab) {
            page.panel.layout();
        }
        self.ui.root.layout();
    }

    /// As notas de cada versão.
    pub fn show_changelog(&self) {
        let title = tr("&Histórico de mudanças").replace('&', "");
        let versions = versions();
        let mut selected = 0;
        while let Some(index) = dialogs::choose(&self.ui.frame, &title, &tr("&Conteúdo:"), &versions, selected) {
            selected = index;
            let sections = load_document(&format!("changelog/{}", versions[index])).unwrap_or_default();
            let text: Vec<String> = sections.iter().map(|(name, text)| format!("{name}\n{text}")).collect();
            dialogs::read_text(&self.ui.frame, &versions[index], &title, &text.join("\n\n"));
        }
    }

    /// O manual, uma seção de cada vez, numa janela de leitura.
    pub fn show_manual(&self) {
        let Some(sections) = load_document("manual") else {
            let text = tr("Não foi possível localizar o manual do KeyTune. Verifique a pasta docs da instalação.");
            dialogs::warn(&self.ui.frame, &tr("Manual do KeyTune"), &text);
            return;
        };
        let names: Vec<String> = sections.iter().map(|(title, _)| title.clone()).collect();
        let mut selected = 0;
        let title = tr("Manual do KeyTune");
        while let Some(index) = dialogs::choose(&self.ui.frame, &title, &tr("&Conteúdo:"), &names, selected) {
            let (name, text) = &sections[index];
            dialogs::read_text(&self.ui.frame, name, name, text);
            selected = index;
        }
    }
}

/// Onde os documentos podem estar: ao lado do programa ou no repositório.
fn document_folders() -> Vec<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("docs")));
    beside.into_iter().chain([PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs"))]).collect()
}

/// As versões com notas, da mais nova para a mais antiga.
fn versions() -> Vec<String> {
    let folder = document_folders().into_iter().map(|folder| folder.join("changelog")).find(|folder| folder.is_dir());
    let files = folder.and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    let mut found: Vec<(Vec<u32>, String)> = files
        .filter_map(|file| {
            let name = file.file_name().to_string_lossy().strip_suffix(".md")?.to_owned();
            // "2.1.0.en" é uma tradução; ela é escolhida na leitura.
            let numbers: Vec<u32> = name.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
            Some((numbers, name))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, name)| name).collect()
}

/// As seções de um documento de `docs`, no idioma da interface.
fn load_document(name: &str) -> Option<Vec<(String, String)>> {
    let folders = document_folders();
    let suffix = match keytune_core::i18n::language().get(..2) {
        Some(code @ ("en" | "es")) => format!(".{code}"),
        _ => String::new(),
    };
    let read = |file: String| folders.iter().find_map(|folder| std::fs::read_to_string(folder.join(&file)).ok());
    let text = read(format!("{name}{suffix}.md")).or_else(|| read(format!("{name}.md")))?;
    Some(split_sections(&text))
}

/// Separa um Markdown pelos títulos e tira as marcas que atrapalham a leitura.
fn split_sections(markdown: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut in_code = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        let level = line.chars().take_while(|c| *c == '#').count();
        if !in_code && (1..=2).contains(&level) && line[level..].starts_with(' ') {
            sections.push((plain(line[level..].trim()), String::new()));
            continue;
        }
        let line = if in_code { line.to_owned() } else { plain(line.trim_start_matches('#').trim_end()) };
        if sections.is_empty() {
            sections.push((String::new(), String::new()));
        }
        if let Some((_, text)) = sections.last_mut() {
            text.push_str(line.trim_start_matches(' '));
            text.push('\n');
        }
    }
    sections.retain(|(title, text)| !title.is_empty() && !text.trim().is_empty());
    for (_, text) in &mut sections {
        *text = text.trim().to_owned();
    }
    sections
}

/// "**`Ctrl+F`** abre [a busca](#busca)" vira "Ctrl+F abre a busca".
fn plain(line: &str) -> String {
    let mut text = line.replace("**", "").replace('`', "");
    let mut from = 0;
    while let Some(middle) = text[from..].find("](").map(|position| position + from) {
        let (Some(start), Some(end)) = (text[..middle].rfind('['), text[middle..].find(')')) else {
            from = middle + 2;
            continue;
        };
        let label = text[start + 1..middle].to_owned();
        let length = start + label.len();
        text.replace_range(start..=middle + end, &label);
        from = length;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_has_a_setting() {
        let settings = keytune_core::settings::Settings::default();
        for field in PAGES.iter().flat_map(|(_, groups)| groups.iter().flat_map(|group| group.fields)) {
            match field {
                Check { key, .. } => assert!(settings.value(key).is_boolean(), "{key}"),
                Number { key, .. } => assert!(settings.value(key).is_number(), "{key}"),
                Pick { key, options, .. } => {
                    assert!(options().iter().any(|(value, _)| value == settings.value(key)), "{key}");
                }
                Speaks { .. } => {}
            }
        }
    }

    #[test]
    fn reads_the_manual() {
        let sections =
            split_sections("# Título\n\nUm **`Ctrl+F`** e [a busca](#x), [b](y).\n## Vazia\n## Outra\n- item\n");
        assert_eq!(
            sections,
            [("Título".to_owned(), "Um Ctrl+F e a busca, b.".to_owned()), ("Outra".to_owned(), "- item".to_owned())]
        );
        assert!(load_document(&format!("changelog/{}", versions()[0])).is_some());
        assert!(load_document("manual").unwrap().len() > 10);
    }
}
