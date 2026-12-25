//! A barra de menus, com os mesmos nomes e a mesma ordem da versão em Python.

use keytune_core::i18n::tr;
use keytune_core::tr;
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

const FILE: &[Item] = &[
    Action("open_file", "&Abrir...\tCtrl+O"),
    Action("open_without_playing", "Abrir sem &tocar...\tCtrl+Shift+O"),
    Action("open_folder", "&Explorador de Pastas\tCtrl+E"),
    Separator,
    Action("copy_selection", "&Copiar seleção (Ctrl+C)"),
    Action("paste", "Co&lar (Ctrl+V)"),
    Action("paste_without_playing", "Colar se&m tocar (Ctrl+Shift+V)"),
    Separator,
    Sub(
        "&Recentes",
        &[
            Action("recent_media_files", "Arquivos recentes"),
            Action("recent_folders", "Pastas recentes"),
            Action("recent_playlists", "Playlists recentes"),
        ],
    ),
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
    Check("toggle_lyrics", "Pain&el de letras\tCtrl+Alt+L"),
    Separator,
    Action("open_youtube_music", "&KeyTube por aba\tCtrl+Shift+Y"),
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

/// O texto do menu com o atalho em vigor. O que está entre parênteses é só
/// informativo: teclas simples não podem ser aceleradores, senão deixariam de
/// funcionar nos campos de texto.
fn label(command: &str, text: &str, shortcut: &impl Fn(&str) -> Option<String>) -> String {
    let mut translated = tr(text);
    // O nome pode estar no catálogo sem o atalho, por não ser de um menu no Python.
    if let Some((name, keys)) = text.split_once('\t').filter(|_| translated == text) {
        let plain = name.replace('&', "");
        let found = tr(&plain);
        translated = format!("{}\t{keys}", if found == plain { name } else { &found });
    }
    match (translated.split_once('\t'), shortcut(command)) {
        (Some((name, _)), Some(custom)) if custom.is_empty() => name.to_owned(),
        (Some((name, _)), Some(custom)) => format!("{name}\t{custom}"),
        _ => translated,
    }
}

fn build_menu(items: &'static [Item], next_id: &mut i32, shortcut: &impl Fn(&str) -> Option<String>) -> Menu {
    let menu = Menu::builder().build();
    for item in items {
        match item {
            Action(command, text) | Check(command, text) => {
                let kind = if matches!(item, Check(..)) { ItemKind::Check } else { ItemKind::Normal };
                menu.append(*next_id, &label(command, text, shortcut), "", kind);
                *next_id += 1;
            }
            Minutes(_, minutes) => {
                menu.append(*next_id, &tr!("{minutes} minutos", minutes = minutes), "", ItemKind::Normal);
                *next_id += 1;
            }
            Sub(text, items) => {
                let submenu = build_menu(items, next_id, shortcut);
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
