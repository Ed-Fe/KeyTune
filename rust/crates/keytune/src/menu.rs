//! A barra de menus, com os mesmos nomes e a mesma ordem da versão em Python.

use keytune_core::i18n::tr;
use keytune_core::shortcuts::{Scope, actions, is_bare};
use keytune_core::tr;
use keytune_help::shortcuts_help::format_shortcut;
use wxdragon::prelude::*;

pub enum Item {
    /// Comando e texto do menu.
    Action(&'static str, &'static str),
    /// Como `Action`, com marca de ligado ou desligado.
    Check(&'static str, &'static str),
    Menu(&'static str, &'static [Item]),
    /// Uma duração pronta do temporizador: o comando e os minutos.
    Minutes(&'static str, i64),
    Separator,
}

use Item::{Action, Check, Menu as Sub, Minutes, Separator};

/// O item que abre a aba do KeyTube, e o texto dele enquanto a integração com o YouTube Music está
/// desligada (`_refresh_youtube_music_menu_state`).
const OPEN_YOUTUBE_TAB: &str = "&KeyTube por aba\tCtrl+Shift+Y";
const OPEN_YOUTUBE_TAB_OFF: &str = "&KeyTube por aba (ative em Preferências)\tCtrl+Shift+Y";

const FILE: &[Item] = &[
    Action("open_file", "&Abrir...\tCtrl+O"),
    Action("open_without_playing", "Abrir sem &tocar...\tCtrl+Shift+O"),
    Action("open_folder", "&Explorador de Pastas\tCtrl+E"),
    Separator,
    Action("copy_selection", "&Copiar seleção (Ctrl+C)"),
    Action("paste", "Co&lar (Ctrl+V)"),
    Action("paste_without_playing", "Colar se&m tocar (Ctrl+Shift+V)"),
    Separator,
    Sub("&Recentes", &[Sub("Arquivos recentes", &[]), Sub("Pastas recentes", &[]), Sub("Playlists recentes", &[])]),
    Separator,
    Sub(
        "Con&verter",
        &[
            Action("convert_current", "Converter &mídia atual... (Ctrl+Shift+K no player)"),
            Action("convert_selection", "Converter &seleção... (Ctrl+Shift+K na lista)"),
        ],
    ),
    Sub(
        "&Baixar da internet",
        &[
            Action("download_current", "Baixar &mídia atual... (Ctrl+Shift+B no player)"),
            Action("download_selection", "Baixar &seleção... (Ctrl+Shift+B na lista)"),
            Action("download_playlist", "Baixar &playlist inteira..."),
        ],
    ),
    Action("edit_tags", "Editar ta&gs... (Ctrl+I)"),
    Separator,
    Action("save_playlist", "Salvar &playlist\tCtrl+Shift+S"),
    Action("close_media", "Fechar Mí&dia\tCtrl+Shift+W"),
    Separator,
    Action("hide_to_tray", "&Ocultar na bandeja do sistema"),
    Action("exit", "&Sair\tAlt+F4"),
];

const PLAYBACK: &[Item] = &[
    Action("previous_track", "Faixa &Anterior\tCtrl+PageUp"),
    Action("play_pause", "Reproduzir / Pa&usar (Espaço)"),
    Action("stop", "Para&r\tCtrl+."),
    Action("next_track", "Próxima Fai&xa\tCtrl+PageDown"),
    Separator,
    Action("toggle_shuffle", "Em&baralhar (E)"),
    Action("cycle_repeat", "Modo de Repetiçã&o (R)"),
    Check("autoplay_next", "R&eprodução automática"),
    Separator,
    Sub(
        "Áudio e &legendas",
        &[
            Action("choose_audio_track", "Escolher &faixa de áudio..."),
            Check("toggle_read_subtitles", "Ler &legendas\tCtrl+Alt+G"),
            Action("load_subtitle", "Carregar arqui&vo de legenda..."),
            Action("choose_subtitle", "&Escolher legenda..."),
            Action("cycle_audio_output", "Selecionar dispositivo de á&udio\tAlt+D"),
        ],
    ),
    Sub(
        "Ca&pítulos, marcadores e repetição A-B",
        &[
            Action("previous_chapter", "Capítulo &anterior (Page Up)"),
            Action("next_chapter", "&Próximo capítulo (Page Down)"),
            Action("media_chapters", "&Ver capítulos da mídia atual...\tCtrl+Alt+P"),
            Separator,
            Action("add_bookmark", "&Criar marcador na posição atual\tCtrl+M"),
            Action("previous_bookmark", "&Marcador anterior (Shift+Page Up)"),
            Action("next_bookmark", "Pró&ximo marcador (Shift+Page Down)"),
            Action("bookmarks_list", "Ver &todos os marcadores...\tCtrl+Alt+M"),
            Separator,
            Action("toggle_ab_repeat", "&Repetição A-B: marcar início, fim ou desligar (L)"),
            Action("repeat_between_bookmarks", "Repetir &entre os marcadores (Shift+L)"),
            Action("clear_ab_repeat", "&Desligar a repetição A-B"),
        ],
    ),
    Sub(
        "&Fila de reprodução",
        &[
            Action("enqueue_item", "Adicionar à &Fila de Reprodução\tCtrl+Shift+F"),
            Action("manage_queue", "&Gerenciar Fila de Reprodução\tCtrl+Shift+Q"),
        ],
    ),
    Sub(
        "Auto&DJ",
        &[
            Check("toggle_autodj", "Ativar Auto&DJ"),
            Action("start_autodj", "&Reproduzir playlist com AutoDJ"),
            Action("stop_autodj", "&Encerrar sessão AutoDJ"),
            Action("playlist_autodj", "AutoDJ desta &playlist..."),
        ],
    ),
    Sub(
        "&Velocidade e tom",
        &[
            Action("increase_rate", "Aumentar &Velocidade (])"),
            Action("decrease_rate", "Diminuir Ve&locidade ([)"),
            Action("reset_rate", "Restaurar Velocidade &Normal (\\)"),
            Action("increase_pitch", "Aumentar &Tom (Shift+])"),
            Action("decrease_pitch", "Diminuir T&om (Shift+[)"),
            Action("reset_pitch", "Restaurar Tom Ori&ginal (Shift+\\)"),
            Action("save_copy_with_effects", "Salvar &cópia com os efeitos atuais... (Ctrl+Alt+S)"),
        ],
    ),
    Sub(
        "Te&mporizador",
        &[
            Action("sleep_timer", "&Configurar temporizador...\tCtrl+Shift+D"),
            Separator,
            Minutes("sleep_timer_minutes_5", 5),
            Minutes("sleep_timer_minutes_10", 10),
            Minutes("sleep_timer_minutes_15", 15),
            Minutes("sleep_timer_minutes_30", 30),
            Minutes("sleep_timer_minutes_45", 45),
            Minutes("sleep_timer_minutes_60", 60),
            Minutes("sleep_timer_minutes_90", 90),
            Minutes("sleep_timer_minutes_120", 120),
            Action("sleep_timer_end_of_track", "Ao &fim da faixa atual"),
            Separator,
            Action("sleep_timer_status", "&Tempo restante"),
            Action("sleep_timer_cancel", "Ca&ncelar temporizador"),
        ],
    ),
    Separator,
    Sub(
        "&YouTube",
        &[
            Action("start_radio", "&Iniciar rádio desta faixa\tCtrl+R"),
            Action("add_to_youtube_playlist", "Adicionar à Playlist do &YouTube Music\tCtrl+Shift+A"),
            Action("media_comments", "Ver &comentários da mídia atual\tCtrl+Shift+M"),
            Action("media_details", "Ver &detalhes da mídia atual\tCtrl+Shift+I"),
            Action("media_live_chat", "Ver c&hat ao vivo da mídia atual"),
            Action("media_transcript", "Ver &transcrição da mídia atual"),
            Action("toggle_related_autoplay", "Conteúdo &relacionado do YouTube Music (A)"),
            Sub(
                "&SponsorBlock",
                &[
                    Action("sponsorblock_skip", "&Pular o trecho avisado"),
                    Action("sponsorblock_undo", "&Voltar ao último trecho pulado"),
                    Separator,
                    Action("sponsorblock_mark_start", "&Marcar início de um trecho"),
                    Action("sponsorblock_submit", "Marcar &fim e enviar o trecho..."),
                    Action("sponsorblock_vote_up", "Votar: último trecho está &certo"),
                    Action("sponsorblock_vote_down", "Votar: último trecho está &errado"),
                ],
            ),
        ],
    ),
    Sub(
        "Anun&ciar",
        &[
            Action("announce_time", "Anunciar &Tempo (T)"),
            Action("announce_volume", "Anunciar &Volume (V)"),
            Action("announce_status", "Anunciar &Status (S)"),
        ],
    ),
];

const VIEW: &[Item] = &[
    Action("toggle_item_navigation", "Alternar foco entre &itens e player (Tab)"),
    Action("toggle_video_fullscreen", "&Tela cheia do vídeo (Alt+Enter)"),
    Separator,
    Action("open_equalizer", "Eq&ualizador\tCtrl+Shift+E"),
    Action("next_equalizer_preset", "Pró&ximo preset do equalizador\tCtrl+Alt+."),
    Action("previous_equalizer_preset", "&Preset anterior do equalizador\tCtrl+Alt+,"),
    Separator,
    Action("open_youtube_music", OPEN_YOUTUBE_TAB),
    Action("open_youtube_notifications", "&Notificações do YouTube"),
    Action("open_radio", "&Rádios online por aba\tCtrl+Shift+N"),
    Action("open_podcasts", "Po&dcasts por aba\tCtrl+Shift+P"),
    Separator,
    Action("find_item", "&Localizar item...\tCtrl+F"),
    Action("find_next", "Próximo resultad&o\tF3"),
    Action("find_previous", "Resultado &anterior\tShift+F3"),
];

const LIBRARY: &[Item] = &[
    Action("search_library", "&Buscar na biblioteca...\tCtrl+G"),
    Action("continue_listening", "C&ontinuar ouvindo\tCtrl+Shift+R"),
    Action("open_favorites", "Abrir favoritos em &nova playlist"),
    Action("smart_playlists", "Playlists &inteligentes"),
    Separator,
    Action("toggle_favorite", "&Favoritar ou desfavoritar seleção\tCtrl+D"),
    Sub(
        "&Avaliação",
        &[
            Action("rate_0", "&Sem avaliação\tCtrl+0"),
            Action("rate_1", "&1 estrela\tCtrl+1"),
            Action("rate_2", "&2 estrelas\tCtrl+2"),
            Action("rate_3", "&3 estrelas\tCtrl+3"),
            Action("rate_4", "&4 estrelas\tCtrl+4"),
            Action("rate_5", "&5 estrelas\tCtrl+5"),
        ],
    ),
    Action("announce_library_marks", "Anunciar &marcadores da seleção"),
    Separator,
    Action("playback_history", "&Histórico de reprodução...\tCtrl+Shift+H"),
    Action("retrospective", "R&etrospectiva do ano..."),
    Action("clear_playback_history", "&Limpar histórico de reprodução"),
    Separator,
    Action("index_library_folder", "Inde&xar pasta na biblioteca..."),
    Action("refresh_library_index", "A&tualizar pastas indexadas"),
    Action("clear_resume_positions", "Apagar &posições de retomada"),
    Action("clear_library_index", "Limpar bibliote&ca..."),
    Separator,
    Action("library_statistics", "&Resumo da biblioteca"),
];

const TABS: &[Item] = &[
    Action("new_playlist", "&Nova playlist\tCtrl+T"),
    Separator,
    Action("next_tab", "Próxima A&ba\tCtrl+Tab"),
    Action("previous_tab", "Aba An&terior\tCtrl+Shift+Tab"),
    Separator,
    Action("close_tab", "&Fechar aba / playlist\tCtrl+W"),
];

const SETTINGS: &[Item] =
    &[Action("preferences", "&Preferências\tCtrl+,"), Action("customize_keyboard", "Personalizar &teclado...")];

const PLUGINS: &[Item] = &[Action("manage_plugins", "&Gerenciar plugins..."), Separator, Sub("Ações de p&lugins", &[])];

const HELP: &[Item] = &[
    Action("welcome_screen", "Mostrar tela de &boas-vindas"),
    Action("open_manual", "Abrir &manual do usuário"),
    Action("changelog", "&Histórico de mudanças"),
    Separator,
    Action("keyboard_help", "Ajuda rápida de &atalhos\tF1"),
    Separator,
    Action("check_updates", "Verificar at&ualizações"),
    Sub(
        "&Diagnóstico",
        &[Action("run_diagnostics", "&Executar diagnóstico..."), Action("diagnostic_logs", "Configurar &logs...")],
    ),
    Separator,
    Action("about", "&Sobre o KeyTune"),
];

pub(crate) const BAR: &[(&str, &[Item])] = &[
    ("&Arquivo", FILE),
    ("&Reprodução", PLAYBACK),
    ("&Exibir", VIEW),
    ("&Biblioteca", LIBRARY),
    ("A&bas", TABS),
    ("Con&figurações", SETTINGS),
    ("&Plugins", PLUGINS),
    ("A&juda", HELP),
];

const FIRST_ID: i32 = 6000;

/// Os comandos na ordem dos ids do menu.
fn commands() -> Vec<&'static str> {
    fn walk(items: &'static [Item], found: &mut Vec<&'static str>) {
        for item in items {
            match item {
                Action(command, _) | Check(command, _) | Minutes(command, _) => found.push(command),
                Sub(_, items) => walk(items, found),
                Separator => {}
            }
        }
    }
    let mut found = Vec::new();
    for (_, items) in BAR {
        walk(items, &mut found);
    }
    found
}

pub fn command_for(id: i32) -> Option<&'static str> {
    commands().get(usize::try_from(id - FIRST_ID).ok()?).copied()
}

pub fn id_for(command: &str) -> Option<Id> {
    commands().iter().position(|name| *name == command).map(|index| FIRST_ID + index as i32)
}

/// Onde começa a dica entre parênteses no fim do texto ("Em&baralhar (E)"), com o espaço antes dela.
fn hint_start(text: &str) -> Option<usize> {
    let inner = text.trim_end().strip_suffix(')')?;
    let open = inner.rfind('(')?;
    if inner[open + 1..].contains(')') {
        return None;
    }
    Some(inner[..open].trim_end().len())
}

/// O texto do item com o atalho em vigor, como a versão em Python faz.
///
/// O atalho vira acelerador (depois de um tab) só se o texto já era assim e a tecla
/// tem Ctrl, Alt ou for tecla de função: uma tecla simples deixaria de chegar aos campos
/// de texto, então ela só aparece entre parênteses, como dica. `default` é o atalho
/// padrão da ação e `shortcut` o que vale agora, vazio se a pessoa tirou o atalho.
fn shown_label(translated: &str, default: &str, shortcut: &str) -> String {
    let (base, as_accelerator) = match translated.split_once('\t') {
        Some((name, _)) => (name, true),
        None => match hint_start(translated).filter(|_| !default.is_empty()) {
            Some(start) => (&translated[..start], false),
            None => (translated, true),
        },
    };
    if shortcut.is_empty() {
        base.to_owned()
    } else if as_accelerator && !is_bare(shortcut) {
        format!("{base}\t{shortcut}")
    } else {
        format!("{base} ({})", format_shortcut(shortcut))
    }
}

/// Ações do teclado cujo item de menu o Python deixa como está: o texto fala da tecla Tab,
/// mas o atalho do catálogo é outro.
const LEFT_AS_IS: [&str; 1] = ["toggle_item_navigation"];

/// O texto do menu com o atalho em vigor. `custom` devolve o atalho personalizado de um comando.
fn label(command: &str, text: &str, custom: &impl Fn(&str) -> Option<String>) -> String {
    let mut translated = tr(text);
    // O nome pode estar no catálogo sem o atalho, por não ser de um menu no Python.
    if let Some((name, keys)) = text.split_once('\t').filter(|_| translated == text) {
        let plain = name.replace('&', "");
        let found = tr(&plain);
        translated = format!("{}\t{keys}", if found == plain { name } else { &found });
    }
    // Os comandos que não são ações do teclado ficam como estão.
    let action = actions(Scope::Local).iter().find(|action| action.id == command);
    let Some(action) = action.filter(|_| !LEFT_AS_IS.contains(&command)) else { return translated };
    let shortcut = custom(command).unwrap_or_else(|| action.default.clone());
    shown_label(&translated, &action.default, &shortcut)
}

/// O texto do "KeyTube por aba" com o atalho em vigor. `needs_preferences`: a integração com o
/// YouTube Music está desligada, e o item manda ativá-la.
pub fn youtube_tab_label(needs_preferences: bool, custom: &impl Fn(&str) -> Option<String>) -> String {
    let text = if needs_preferences { OPEN_YOUTUBE_TAB_OFF } else { OPEN_YOUTUBE_TAB };
    label("open_youtube_music", text, custom)
}

fn build_menu(items: &'static [Item], next_id: &mut i32, custom: &impl Fn(&str) -> Option<String>) -> Menu {
    let menu = Menu::builder().build();
    for item in items {
        match item {
            Action(command, text) | Check(command, text) => {
                let kind = if matches!(item, Check(..)) { ItemKind::Check } else { ItemKind::Normal };
                menu.append(*next_id, &label(command, text, custom), "", kind);
                *next_id += 1;
            }
            Minutes(_, minutes) => {
                menu.append(*next_id, &tr!("{minutes} minutos", minutes = minutes), "", ItemKind::Normal);
                *next_id += 1;
            }
            Sub(text, items) => {
                let submenu = build_menu(items, next_id, custom);
                menu.append_submenu(submenu, &tr(text), "");
            }
            Separator => menu.append_separator(),
        }
    }
    menu
}

/// Os títulos dos menus da barra, no idioma em uso, com o `&` da letra de acesso.
pub fn titles() -> Vec<String> {
    BAR.iter().map(|(title, _)| tr(title)).collect()
}

/// `shortcut` devolve o atalho personalizado de um comando, se houver.
pub fn build(shortcut: impl Fn(&str) -> Option<String>) -> MenuBar {
    let mut next_id = FIRST_ID;
    let mut bar = MenuBar::builder();
    for (title, items) in BAR {
        bar = bar.append(build_menu(items, &mut next_id, &shortcut), &tr(title));
    }
    bar.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_and_commands_agree() {
        let all = commands();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "comando repetido");
        for command in &all {
            assert_eq!(command_for(id_for(command).unwrap()), Some(*command));
        }
    }

    #[test]
    fn the_youtube_tab_item_changes_its_text_and_keeps_the_shortcut_in_force() {
        let none = |_: &str| None;
        assert_eq!(youtube_tab_label(false, &none), "&KeyTube por aba\tCtrl+Shift+Y");
        assert_eq!(youtube_tab_label(true, &none), "&KeyTube por aba (ative em Preferências)\tCtrl+Shift+Y");
        let custom = |command: &str| (command == "open_youtube_music").then(|| "Ctrl+Alt+K".to_owned());
        assert_eq!(youtube_tab_label(true, &custom), "&KeyTube por aba (ative em Preferências)\tCtrl+Alt+K");
        // Os dois textos são os do catálogo do Python.
        let pot = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../locale/keytune.pot")).unwrap();
        for text in [OPEN_YOUTUBE_TAB, OPEN_YOUTUBE_TAB_OFF] {
            assert!(pot.contains(&format!("msgid \"{}\"", text.replace('\t', "\\t"))), "{text}");
        }
    }

    #[test]
    fn hints_are_found_only_at_the_end() {
        assert_eq!(hint_start("Em&baralhar (E)"), Some("Em&baralhar".len()));
        assert_eq!(hint_start("Restaurar Velocidade &Normal (\\)"), Some("Restaurar Velocidade &Normal".len()));
        assert_eq!(hint_start("a (b) (c)"), Some("a (b)".len()));
        assert_eq!(hint_start("Ver &capítulos (Ctrl+Alt+P) "), Some("Ver &capítulos".len()));
        assert_eq!(hint_start("(x) y"), None);
        assert_eq!(hint_start("Personalizar &teclado..."), None);
        assert_eq!(hint_start("a (b(c))"), None);
    }

    #[test]
    fn hint_labels_follow_the_shortcut_in_force() {
        // Sem personalizar, o texto fica como o do Python.
        assert_eq!(shown_label("Em&baralhar (E)", "E", "E"), "Em&baralhar (E)");
        // Trocar a tecla troca a dica; uma tecla com Ctrl continua sendo só dica.
        assert_eq!(shown_label("Em&baralhar (E)", "E", "Q"), "Em&baralhar (Q)");
        assert_eq!(shown_label("Em&baralhar (E)", "E", "Ctrl+Q"), "Em&baralhar (Ctrl+Q)");
        // Sem atalho, a dica some.
        assert_eq!(shown_label("Em&baralhar (E)", "E", ""), "Em&baralhar");
        // Um atalho com nome de tecla usa o nome falado.
        assert_eq!(shown_label("Anunciar &Tempo (T)", "T", "Ctrl+Left"), "Anunciar &Tempo (Ctrl+Seta esquerda)");
        // Sem atalho padrão, o que está entre parênteses é parte do nome.
        assert_eq!(shown_label("Nome (parte)", "", "Ctrl+Alt+Q"), "Nome (parte)\tCtrl+Alt+Q");
    }

    #[test]
    fn tab_labels_become_accelerators_only_with_a_real_modifier() {
        assert_eq!(shown_label("Para&r\tCtrl+.", "Ctrl+.", "Ctrl+."), "Para&r\tCtrl+.");
        assert_eq!(shown_label("Para&r\tCtrl+.", "Ctrl+.", "Ctrl+Alt+X"), "Para&r\tCtrl+Alt+X");
        assert_eq!(shown_label("Para&r\tCtrl+.", "Ctrl+.", "F9"), "Para&r\tF9");
        // Uma tecla simples roubaria a tecla dos campos de texto: só aparece como dica.
        assert_eq!(shown_label("Para&r\tCtrl+.", "Ctrl+.", "Space"), "Para&r (Espaço)");
        assert_eq!(shown_label("Para&r\tCtrl+.", "Ctrl+.", "Shift+Right"), "Para&r (Shift+Seta direita)");
        assert_eq!(shown_label("Para&r\tCtrl+.", "Ctrl+.", ""), "Para&r");
    }

    #[test]
    fn items_without_hint_or_tab_show_a_shortcut_once_they_have_one() {
        assert_eq!(shown_label("Personalizar &teclado...", "", ""), "Personalizar &teclado...");
        assert_eq!(shown_label("Personalizar &teclado...", "", "Ctrl+Alt+K"), "Personalizar &teclado...\tCtrl+Alt+K");
        assert_eq!(shown_label("Personalizar &teclado...", "", "K"), "Personalizar &teclado... (K)");
    }

    /// O que a versão em Python mostra na barra: só os atalhos padrão que o texto do menu não traz.
    #[test]
    fn default_labels_match_what_python_shows() {
        let none = |_: &str| None;
        let mut different = Vec::new();
        fn walk(items: &[Item], none: &impl Fn(&str) -> Option<String>, different: &mut Vec<String>) {
            for item in items {
                match item {
                    Action(command, text) | Check(command, text) => {
                        let shown = label(command, text, none);
                        if shown != tr(text) {
                            different.push(format!("{command}: {shown}"));
                        }
                    }
                    Sub(_, items) => walk(items, none, different),
                    Minutes(..) | Separator => {}
                }
            }
        }
        for (_, items) in BAR {
            walk(items, &none, &mut different);
        }
        assert_eq!(
            different,
            [
                "sponsorblock_skip: &Pular o trecho avisado\tCtrl+J",
                "sponsorblock_undo: &Voltar ao último trecho pulado\tCtrl+Shift+J",
                "sponsorblock_mark_start: &Marcar início de um trecho\tCtrl+[",
                "sponsorblock_submit: Marcar &fim e enviar o trecho...\tCtrl+]",
                "sponsorblock_vote_up: Votar: último trecho está &certo\tCtrl+U",
                "sponsorblock_vote_down: Votar: último trecho está &errado\tCtrl+Shift+U",
            ]
        );
    }

    #[test]
    fn a_custom_shortcut_reaches_the_label() {
        let custom = |command: &str| (command == "customize_keyboard").then(|| "Ctrl+Alt+K".to_owned());
        assert_eq!(
            label("customize_keyboard", "Personalizar &teclado...", &custom),
            "Personalizar &teclado...\tCtrl+Alt+K"
        );
        let removed = |command: &str| (command == "toggle_shuffle").then(String::new);
        assert_eq!(label("toggle_shuffle", "Em&baralhar (E)", &removed), "Em&baralhar");
        // Um comando que não é ação do teclado não muda.
        assert_eq!(label("about", "&Sobre o KeyTune", &removed), "&Sobre o KeyTune");
    }

    /// Cada texto do menu é um `_()` do `ui.py`: o que só existe aqui é um item que o Python não tem.
    #[test]
    fn menu_texts_are_the_python_menu_texts() {
        fn walk(items: &[Item], texts: &mut Vec<&'static str>) {
            for item in items {
                match item {
                    Action(_, text) | Check(_, text) => texts.push(text),
                    Sub(text, items) => {
                        texts.push(text);
                        walk(items, texts);
                    }
                    Minutes(..) | Separator => {}
                }
            }
        }
        let mut texts: Vec<&str> = Vec::new();
        for (title, items) in BAR {
            texts.push(title);
            walk(items, &mut texts);
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/player/frames/ui.py");
        let python = std::fs::read_to_string(path).unwrap();
        let missing: Vec<_> = texts
            .into_iter()
            .filter(|text| {
                let quoted = text.replace('\\', "\\\\").replace('\t', "\\t");
                !python.contains(&format!("_(\"{quoted}\")"))
            })
            .collect();
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn menu_texts_have_translations() {
        // Um texto que não existe nos catálogos foi digitado diferente do Python.
        fn walk(items: &[Item], texts: &mut Vec<&'static str>) {
            for item in items {
                match item {
                    Action(_, text) | Check(_, text) => texts.push(text),
                    Sub(text, items) => {
                        texts.push(text);
                        walk(items, texts);
                    }
                    Minutes(..) => texts.push("{minutes} minutos"),
                    Separator => {}
                }
            }
        }
        let mut texts: Vec<&str> = Vec::new();
        for (title, items) in BAR {
            texts.push(title);
            walk(items, &mut texts);
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../locale/keytune.pot");
        let template = std::fs::read_to_string(path).unwrap();
        let missing: Vec<_> = texts
            .into_iter()
            .filter(|text| {
                let known = |text: &str| {
                    let quoted = text.replace('\\', "\\\\").replace('\t', "\\t");
                    template.contains(&format!("msgid \"{quoted}\""))
                };
                !known(text) && !text.split_once('\t').is_some_and(|(name, _)| known(&name.replace('&', "")))
            })
            .collect();
        assert!(missing.is_empty(), "{missing:#?}");
    }
}
