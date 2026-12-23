//! A janela de preferências.
//!
//! Só mostra o que já vale nesta versão. O que ainda não foi migrado continua
//! no `settings.json` como estava e volta a valer no programa em Python.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use keytune_core::i18n::tr;
use serde_json::Value;
use wxdragon::prelude::*;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::form::{Field, Form, Group, check, number};
use Field::Choice as Pick;

/// Fica na sessão, como o volume principal, e não nas preferências.
const MONITOR_VOLUME: &str = "monitor_volume";

/// Um aviso que fala.
const fn speaks(id: &'static str, label: &'static str) -> Field<'static> {
    Field::Switch { list: "announcements_disabled", id, label }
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
                    check(
                        "quick_player_enabled",
                        "Usar o player rápido ao abrir arqui&vos pelo Windows",
                        "Toca numa janela pequena, sem carregar as playlists.",
                    ),
                ],
            },
            Group {
                title: "Bandeja do sistema",
                fields: &[
                    check(
                        "minimize_to_tray",
                        "Ao m&inimizar, ocultar na bandeja do sistema",
                        "A janela sai da barra de tarefas e fica um ícone perto do relógio.",
                    ),
                    check(
                        "close_to_tray",
                        "Ao fechar, ocultar na band&eja do sistema",
                        "Fechar a janela só a esconde; para sair, use Arquivo > Sair ou o menu do ícone.",
                    ),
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
                title: "Locutor",
                fields: &[
                    check(
                        "announcer_mode_enabled",
                        "Modo locutor: anunciar cada música por cima do com&eço",
                        "Abaixa a música enquanto a voz fala o nome da faixa.",
                    ),
                    Pick {
                        key: "announcer_engine",
                        label: "Motor de &fala",
                        help: "Cada motor tem as próprias vozes.",
                        options: crate::announcer::engines,
                    },
                    Pick {
                        key: "announcer_voice_id",
                        label: "Vo&z do locutor",
                        help: "A automática segue o idioma do KeyTune.",
                        options: crate::announcer::voices,
                    },
                    number(
                        "announcer_rate",
                        "Velocidade da fala",
                        "De -10, a mais lenta, a 10, a mais rápida.",
                        (-10, 10),
                    ),
                    number(
                        "announcer_volume",
                        "Volume da fala",
                        "De 10 a 100, independente do volume da música.",
                        (10, 100),
                    ),
                    Field::Action { label: "Ouvir um exemplo a&gora", help: "", run: |app, _| app.preview_announcer() },
                ],
            },
            Group {
                title: "Saída de monitoração",
                fields: &[
                    check(
                        "monitor_output_enabled",
                        "Ativar mo&nitoração",
                        "Copia o som da saída de áudio para um fone ou caixas em outro dispositivo.",
                    ),
                    Pick {
                        key: "monitor_output_device_id",
                        label: "Dispositivo da mon&itoração",
                        help: "Saída do fone ou das caixas, diferente da saída de transmissão.",
                        options: crate::monitor::devices,
                    },
                    number(
                        MONITOR_VOLUME,
                        "Vol&ume da monitoração",
                        "Nível do fone ou das caixas, de 0 a 100. As setas mudam este volume.",
                        (0, 100),
                    ),
                    number(
                        "broadcast_volume",
                        "Volume da tr&ansmissão",
                        "Nível da saída principal enquanto a monitoração estiver ligada, de 0 a 100.",
                        (0, 100),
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
                title: "Arquivos abertos",
                fields: &[check(
                    "play_opened_files_alone",
                    "&Tocar arquivos abertos sem pôr na playlist",
                    "O Enter no explorador de pastas e os arquivos abertos pelo Windows tocam na aba Fora da playlist.",
                )],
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
                    speaks("playback", "Reprodução: pausa, retomada, início e fim do arquivo, dispositivo de áudio"),
                    speaks("track_change", "Troca de faixa e SponsorBlock: faixa que começou e trechos pulados"),
                    speaks("speed_pitch", "Velocidade e tom ao mudar"),
                    speaks("state", "Modos ligados ou desligados: aleatório, repetição, equalizador, AutoDJ"),
                    speaks("navigation", "Navegação: abas, início e fim de listas, abertura de itens"),
                    speaks("progress", "Progresso: carregando, pesquisando, iniciando"),
                    speaks("confirmations", "Confirmações: copiado, salvo, adicionado, removido"),
                    speaks("errors", "Erros e ações indisponíveis"),
                    speaks("chapters", "Capítulo que começou durante a reprodução"),
                    speaks("downloads", "Download concluído"),
                    speaks("timer", "Avisos do temporizador"),
                ],
            },
        ],
    ),
    (
        "Sons de aviso",
        &[
            Group {
                title: "Sons de aviso",
                fields: &[
                    check(
                        "interface_sounds_enabled",
                        "T&ocar sons de aviso",
                        "Sons curtos para o chat, as notificações, as listas, a fila e os avisos do player.",
                    ),
                    number(
                        "interface_sounds_volume",
                        "Vo&lume dos sons de aviso",
                        "De 1 a 100, sem depender do volume da mídia.",
                        (1, 100),
                    ),
                    Field::Action {
                        label: "Escolher um a&rquivo para o som...",
                        help: "Um áudio do computador toca no lugar do som do item selecionado.",
                        run: |app, parent| app.customize_sounds(parent),
                    },
                ],
            },
            Group { title: "Sons que &tocam:", fields: crate::sounds::FIELDS },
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
            fields: &[
                Pick {
                    key: "download_kind",
                    label: "&Tipo de download padrão",
                    help: "Só o áudio ou o vídeo completo.",
                    options: crate::tasks::download_kinds,
                },
                crate::tasks::AUDIO_QUALITY,
                crate::tasks::SAMPLE_RATE,
                crate::tasks::VIDEO_QUALITY,
                crate::tasks::DOWNLOAD_FOLDER,
                check(
                    "download_always_ask",
                    "Sempre &mostrar este diálogo ao baixar",
                    "Desmarcado, o download começa direto com as opções da guia Download das Preferências, sem perguntar.",
                ),
            ],
        }],
    ),
];

/// As listas que guardam o que está desligado.
const SWITCH_LISTS: [&str; 2] = ["announcements_disabled", "interface_sounds_disabled"];

pub fn options(pairs: &[(&str, &str)]) -> Vec<(Value, String)> {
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

impl App {
    pub fn show_preferences(self: &Rc<Self>) {
        let title = tr("Preferências");
        let dialog = dialogs::new_dialog(&self.ui.frame, &title, 720, 600);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let notebook = Notebook::builder(&dialog).build();
        notebook.set_accessibility_label(&tr("Categorias de preferências"));
        let form = Rc::new(RefCell::new(Form::default()));
        let settings = self.state.borrow().settings.clone();
        let monitor_volume = self.state.borrow().monitor_volume;
        let pages: Vec<ScrolledWindow> = PAGES.iter().map(|_| ScrolledWindow::builder(&notebook).build()).collect();
        for (page, (title, _)) in pages.iter().zip(PAGES) {
            page.set_scroll_rate(0, 12);
            notebook.add_page(page, &tr(title), false, None);
        }
        // Cada página só é montada ao ser aberta: todas de uma vez travariam o leitor de tela.
        let built = RefCell::new(HashSet::new());
        let build = {
            let form = form.clone();
            move |index: usize| {
                if index >= PAGES.len() || !built.borrow_mut().insert(index) {
                    return;
                }
                let read = |key: &str| match key {
                    MONITOR_VOLUME => monitor_volume.into(),
                    key => settings.value(key).clone(),
                };
                let sizer = BoxSizer::builder(Orientation::Vertical).build();
                form.borrow_mut().add_groups(&pages[index], &sizer, PAGES[index].1, &read);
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
        dialogs::add_buttons(&dialog, &sizer, &[(ID_OK, &tr("&Salvar")), (ID_CANCEL, &tr("&Cancelar"))]);
        dialog.set_sizer(sizer, true);
        dialog.set_escape_id(ID_CANCEL);
        notebook.set_focus();
        dialog.centre();
        let saved = dialog.show_modal() == ID_OK;
        let (changes, lists) = {
            let form = form.borrow();
            let changes = if saved { form.values() } else { Vec::new() };
            // Uma lista que não chegou a ser mostrada fica como estava.
            let shown = SWITCH_LISTS.into_iter().filter(|list| form.has_switches(list));
            (changes, shown.map(|list| (list, form.switched_off(list))).collect::<Vec<_>>())
        };
        dialog.destroy();
        if saved {
            self.apply_preferences(changes, lists);
        }
    }

    fn apply_preferences(self: &Rc<Self>, changes: Vec<(&str, Value)>, lists: Vec<(&'static str, Vec<String>)>) {
        let (had_library, had_video, language) = {
            let state = self.state.borrow();
            let settings = &state.settings;
            (
                settings.bool("smart_library_enabled"),
                !settings.bool("disable_video_output"),
                settings.text("language").to_owned(),
            )
        };
        {
            let mut state = self.state.borrow_mut();
            for (key, value) in changes {
                if key == MONITOR_VOLUME {
                    state.monitor_volume = value.as_i64().unwrap_or(100).clamp(0, 100);
                    continue;
                }
                // A voz escolhida diz de que motor ela é.
                if key == "announcer_voice_id"
                    && let Some(voice) = value.as_str().filter(|voice| !voice.is_empty())
                {
                    let engine = if voice.contains("Speech_OneCore") { "onecore" } else { "sapi5" };
                    state.settings.set("announcer_engine", engine);
                }
                state.settings.set(key, value);
            }
            for (list, mut off) in lists {
                // O que esta janela não mostra fica como estava.
                let shown: Vec<&str> = PAGES
                    .iter()
                    .flat_map(|(_, groups)| groups.iter().flat_map(|group| group.fields))
                    .filter_map(|field| match field {
                        Field::Switch { list: name, id, .. } if *name == list => Some(*id),
                        _ => None,
                    })
                    .collect();
                off.extend(state.settings.list(list).into_iter().filter(|id| !shown.contains(&id.as_str())));
                state.settings.set(list, off);
            }
        }
        self.save_settings();
        self.rebuild_menu();
        self.apply_filters();
        self.apply_volume();
        self.refresh_monitor();
        self.refresh_tray();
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
        if let Some(deck) = &mut self.state.borrow_mut().deck {
            deck.set_video(enabled);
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
        let [explorer, lyrics] = self.docked.take();
        self.ui.explorer.panel.show(explorer);
        self.ui.lyrics.panel().show(lyrics);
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
        let panels = [self.ui.explorer.panel, self.ui.lyrics.panel()];
        self.docked.set(panels.map(|panel| panel.is_shown()));
        panels.iter().for_each(|panel| panel.show(false));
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
        let groups = PAGES.iter().flat_map(|(_, groups)| groups.iter());
        let groups = groups.chain(crate::tasks::CONVERT.into_iter().flatten()).chain(crate::downloads::OPTIONS);
        for field in groups.flat_map(|group| group.fields) {
            match field {
                Field::Check { key, .. } => assert!(settings.value(key).is_boolean(), "{key}"),
                Field::Number { key: MONITOR_VOLUME, .. } => {}
                Field::Number { key, .. } => assert!(settings.value(key).is_number(), "{key}"),
                Pick { key, options, .. } => {
                    assert!(options().iter().any(|(value, _)| value == settings.value(key)), "{key}");
                }
                Field::Text { key, .. } | Field::Folder { key, .. } => {
                    assert!(settings.value(key).is_string(), "{key}");
                }
                Field::Switch { list, .. } => assert!(settings.value(list).is_array(), "{list}"),
                Field::Gain { .. } | Field::Action { .. } => {}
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
