//! O que cada página das preferências mostra: grupos, controles, rótulos e ajudas,
//! na mesma ordem e com os mesmos textos da versão em Python.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::Value;

use super::options;
use crate::form::Field::{Action, Button, Buttons, CheckList, Choice as Pick, Folder, Note};
use crate::form::{Group, Stores, check, number};

/// Um pedaço de página. Os de `windows_only` só aparecem no Windows.
pub struct Part {
    pub windows_only: bool,
    pub groups: &'static [Group<'static>],
}

pub struct Page {
    pub title: &'static str,
    pub parts: &'static [Part],
}

impl Page {
    /// Os pedaços que valem neste sistema, na ordem em que aparecem.
    pub fn shown(&self) -> impl Iterator<Item = &'static [Group<'static>]> + use<'_> {
        self.parts.iter().filter(|part| !part.windows_only || cfg!(windows)).map(|part| part.groups)
    }
}

const fn part(groups: &'static [Group<'static>]) -> Part {
    Part { windows_only: false, groups }
}

const fn windows(groups: &'static [Group<'static>]) -> Part {
    Part { windows_only: true, groups }
}

/// As listas de caixas, pela chave das preferências em que cada uma guarda os itens.
pub const ANNOUNCEMENTS: &str = "announcements_disabled";
pub const SOUNDS: &str = "interface_sounds_disabled";
pub const CATEGORIES: &str = "sponsorblock_categories";
/// A lista de sons também guarda o arquivo que a pessoa escolheu para cada um.
pub const SOUNDS_CUSTOM: &str = "interface_sounds_custom";

/// Os botões de baixo da lista de sons: ouvir, escolher um arquivo e voltar ao original.
pub const SOUND_PLAY: &str = "interface_sound_play";
pub const SOUND_CHOOSE: &str = "interface_sound_choose";
pub const SOUND_RESET: &str = "interface_sound_reset";

/// Os avisos que falam, na ordem da tela: o nome gravado e o texto.
const ANNOUNCEMENT_ITEMS: &[(&str, &str)] = &[
    ("playback", "Reprodução: pausa, retomada, início e fim do arquivo, dispositivo de áudio"),
    ("track_change", "Troca de faixa e SponsorBlock: faixa que começou e trechos pulados"),
    ("speed_pitch", "Velocidade e tom ao mudar"),
    ("state", "Modos ligados ou desligados: aleatório, repetição, equalizador, AutoDJ"),
    ("navigation", "Navegação: abas, início e fim de listas, abertura de itens"),
    ("progress", "Progresso: carregando, pesquisando, iniciando"),
    ("confirmations", "Confirmações: copiado, salvo, adicionado, removido"),
    ("errors", "Erros e ações indisponíveis"),
    ("chapters", "Capítulo que começou durante a reprodução"),
    ("chat_messages", "Chat ao vivo: mensagens novas"),
    ("chat_status", "Chat ao vivo: mensagem enviada ou chat encerrado"),
    ("notifications", "Notificações novas do YouTube"),
    ("downloads", "Download concluído"),
    ("timer", "Avisos do temporizador"),
];

/// As categorias do SponsorBlock que o KeyTune pula, na ordem da tela.
const CATEGORY_ITEMS: &[(&str, &str)] = &[
    ("sponsor", "Patrocínio"),
    ("selfpromo", "Autopromoção"),
    ("interaction", "Pedido de interação (curtir, inscrever-se)"),
    ("intro", "Abertura"),
    ("outro", "Encerramento"),
    ("preview", "Prévia ou resumo"),
    ("hook", "Gancho ou saudação"),
    ("filler", "Enrolação fora do assunto"),
    ("music_offtopic", "Trecho sem música em clipe"),
];

/// Fica na sessão, como o volume principal, e não nas preferências.
pub const MONITOR_VOLUME: &str = "monitor_volume";

pub const PAGES: &[Page] = &[GENERAL, PLAYBACK, ACCESSIBILITY, LIBRARY, DOWNLOAD, KEYTUBE, RADIO, RESOURCES];

const GENERAL: Page = Page {
    title: "Geral",
    parts: &[
        part(&[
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
        ]),
        windows(&[
            Group {
                title: "Associação de arquivos",
                fields: &[
                    Action {
                        label: "Re&gistrar como player padrão",
                        help: "Põe o KeyTune no menu de contexto do Explorador para áudio, vídeo e playlists, para abrir o arquivo ou adicionar à playlist.",
                        run: |app, parent| app.register_associations(parent),
                    },
                    Action {
                        label: "&Desregistrar associações",
                        help: "",
                        run: |app, parent| app.unregister_associations(parent),
                    },
                ],
            },
            Group {
                title: "Links do YouTube",
                fields: &[
                    Pick {
                        key: "link_browser",
                        label: "Navegador para os ou&tros links",
                        help: "Recebe os links que não são do YouTube quando o KeyTune é o navegador padrão.",
                        options: link_browsers,
                    },
                    Action {
                        label: "Definir o KeyT&une como navegador padrão...",
                        help: "Abre os Aplicativos padrão do Windows para escolher o KeyTune em HTTP e HTTPS.",
                        run: |app, parent| app.set_default_browser(parent),
                    },
                    Action {
                        label: "Parar de rece&ber links",
                        help: "Tira o KeyTune da lista de navegadores do Windows.",
                        run: |app, parent| app.unregister_link_handler(parent),
                    },
                ],
            },
        ]),
        part(&[Group {
            title: "Atualizações",
            fields: &[Pick {
                key: "update_channel",
                label: "C&anal de atualização",
                help: "O alfa recebe versões de teste a cada mudança, que podem ter erros.",
                options: update_channels,
            }],
        }]),
    ],
};

const PLAYBACK: Page = Page {
    title: "Reprodução",
    parts: &[
        part(&[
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
                    Button {
                        key: "announcer_preview",
                        label: "Ouvir um exemplo a&gora",
                        help: "",
                        run: |app, _| app.preview_announcer(),
                    },
                ],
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
                    Pick {
                        key: "audio_output_device_id",
                        label: "&Dispositivo de áudio",
                        help: "Saída de áudio usada na reprodução.",
                        options: audio_devices,
                    },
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
        ]),
        windows(&[Group {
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
        }]),
        part(&[Group {
            title: "AutoDJ",
            fields: &[
                Pick {
                    key: "autodj_profile",
                    label: "Perfil do AutoD&J",
                    help: "Estilo da sequência e das transições. Ative o AutoDJ em Recursos adicionais.",
                    options: autodj_profiles,
                },
                Pick {
                    key: "autodj_beats",
                    label: "Duração da transição do AutoDJ",
                    help: "Batidas de sobreposição entre duas faixas.",
                    options: autodj_beats,
                },
                check(
                    "autodj_transition_sounds_enabled",
                    "Tocar efeitos de DJ nas transições",
                    "Um efeito curto no início de cada transição.",
                ),
            ],
        }]),
    ],
};

const ACCESSIBILITY: Page = Page {
    title: "Acessibilidade",
    parts: &[part(&[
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
                CheckList {
                    key: ANNOUNCEMENTS,
                    label: "&Avisos que falam:",
                    items: ANNOUNCEMENT_ITEMS,
                    stores: Stores::Unchecked,
                    height: 260,
                },
            ],
        },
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
                CheckList {
                    key: SOUNDS,
                    label: "Sons que &tocam:",
                    items: crate::sounds::ITEMS,
                    stores: Stores::Unchecked,
                    height: 190,
                },
                Buttons {
                    buttons: &[
                        (SOUND_PLAY, "O&uvir o som", ""),
                        (
                            SOUND_CHOOSE,
                            "Escolher um a&rquivo para o som...",
                            "Um áudio do computador toca no lugar do som do item selecionado.",
                        ),
                        (SOUND_RESET, "&Voltar ao som original", ""),
                    ],
                },
            ],
        },
    ])],
};

const LIBRARY: Page = Page {
    title: "Biblioteca",
    parts: &[part(&[
        Group {
            title: "Índice da biblioteca",
            fields: &[
                check(
                    "smart_library_enabled",
                    "Ativar a &biblioteca inteligente",
                    "Busca global (Ctrl+G), favoritos, avaliações, histórico e retomada. Tudo fica no seu computador.",
                ),
                check(
                    "smart_library_index_opened_folders",
                    "Indexar automaticamente as &pastas abertas no navegador",
                    "As mídias da pasta entram no índice em segundo plano.",
                ),
            ],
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
        Group {
            title: "Cache de metadados e análises",
            fields: &[number(
                "smart_library_cache_limit",
                "&Entradas guardadas no cache",
                "Ao atingir o limite, as mais antigas saem.",
                (100, 100_000),
            )],
        },
    ])],
};

/// Avisa que converter e baixar em alta resolução precisam do FFmpeg.
pub const FFMPEG_NOTE: &str = "ffmpeg_note";

const DOWNLOAD: Page = Page {
    title: "Download",
    parts: &[part(&[Group {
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
            Folder {
                key: "download_directory",
                label: "Pasta de &download",
                help: "Pasta onde os arquivos baixados serão salvos.",
                choose: "Escolha a pasta de download",
                browse: "Escolher &pasta...",
            },
            check(
                "download_always_ask",
                "Sempre &mostrar o diálogo ao baixar",
                "Confirma formato e qualidade a cada download (Ctrl+Shift+B).",
            ),
            Note {
                key: FFMPEG_NOTE,
                text: "Converter o áudio e baixar vídeo em alta resolução exigem o FFmpeg; o KeyTune oferece instalá-lo quando precisar.",
            },
        ],
    }])],
};

const KEYTUBE: Page = Page {
    title: "KeyTube",
    parts: &[part(&[
        Group {
            title: "Biblioteca",
            fields: &[
                number(
                    "youtube_music_library_page_size",
                    "&Itens carregados por vez",
                    "Vale para as listas da aba: playlists, resultados e faixas. Valores menores abrem mais rápido.",
                    (5, 200),
                ),
                number(
                    "youtube_music_home_discovery_limit",
                    "&Mixes personalizadas para descobrir",
                    "Itens da página inicial varridos em busca de mixes.",
                    (5, 200),
                ),
            ],
        },
        Group {
            title: "Reprodução",
            fields: &[
                check(
                    "youtube_music_autoplay_related",
                    "Tocar faixas relacionadas ao fim da &playlist",
                    "A rádio automática do YouTube Music. A tecla A alterna.",
                ),
                check(
                    "youtube_music_save_history",
                    "Salvar o que ouvi e assisti no &histórico do YouTube",
                    "Marca as faixas e os vídeos no histórico da sua conta.",
                ),
            ],
        },
        Group {
            title: "Conta do YouTube",
            fields: &[
                Pick {
                    key: "youtube_notification_check_minutes",
                    label: "&Avisar das notificações novas",
                    help: "O KeyTune consulta a caixa da conta e fala as notificações que chegaram.",
                    options: notification_checks,
                },
                check(
                    "youtube_notification_windows_toast",
                    "Usar a notificação do &Windows com o KeyTune em segundo plano",
                    "O aviso fica na central de notificações em vez de ser falado pelo KeyTune.",
                ),
            ],
        },
        Group {
            title: "Idioma e região",
            fields: &[
                Pick {
                    key: "youtube_content_language",
                    label: "I&dioma do conteúdo",
                    help: "Usado nas buscas, nos comentários e nos nomes das faixas de áudio.",
                    options: content_languages,
                },
                Pick {
                    key: "youtube_content_region",
                    label: "&Região do conteúdo",
                    help: "País usado nas buscas do YouTube e do YouTube Music.",
                    options: content_regions,
                },
                Pick {
                    key: "youtube_audio_language",
                    label: "Áudio dos &vídeos dublados",
                    help: "Faixa tocada nos vídeos com mais de um áudio.",
                    options: audio_languages,
                },
            ],
        },
        Group {
            title: "SponsorBlock",
            fields: &[
                check(
                    "sponsorblock_enabled",
                    "Pu&lar trechos marcados pela comunidade SponsorBlock",
                    "Patrocínios, pedidos de inscrição e trechos sem música nos vídeos do YouTube.",
                ),
                Pick {
                    key: "sponsorblock_mode",
                    label: "Ao chegar num &trecho",
                    help: "Pular sozinho ou só avisar; o comando Pular trecho do SponsorBlock pula quando avisado.",
                    options: sponsorblock_modes,
                },
                CheckList {
                    key: CATEGORIES,
                    label: "Cat&egorias de trecho:",
                    items: CATEGORY_ITEMS,
                    stores: Stores::Checked,
                    height: 130,
                },
                check(
                    "sponsorblock_contribute",
                    "A&judar o SponsorBlock: enviar trechos novos e votar",
                    "Libera os comandos de marcar, enviar e votar; o SponsorBlock conta os trechos pulados.",
                ),
            ],
        },
    ])],
};

const RADIO: Page = Page {
    title: "Rádios e podcasts",
    parts: &[part(&[
        Group {
            title: "Rádios online",
            fields: &[Pick {
                key: "radio_country_code",
                label: "País das &rádios",
                help: "País do início da aba e da busca. Outros países: menu de ações do país, na aba.",
                options: radio_countries,
            }],
        },
        Group {
            title: "Podcasts",
            fields: &[Pick {
                key: "podcast_country_code",
                label: "País dos &podcasts",
                help: "Define o país da busca e da lista de podcasts mais populares.",
                options: podcast_countries,
            }],
        },
    ])],
};

const RESOURCES: Page = Page {
    title: "Recursos adicionais",
    parts: &[part(&[
        Group {
            title: "Componentes do YouTube",
            fields: &[
                check(
                    "youtube_music_manage_dependencies",
                    "Ativar a integração com &YouTube e YouTube Music",
                    "Baixa e mantém o yt-dlp, o Node.js e o YouTube.js. Necessário para o KeyTube.",
                ),
                check(
                    "youtube_music_use_nightly_yt_dlp",
                    "Usar versão &nightly do yt-dlp (recomendado)",
                    "Recebe correções do YouTube antes da versão estável.",
                ),
                check(
                    "youtube_music_use_youtubejs",
                    "Usar YouTube.&js (recomendado)",
                    "Melhora a resolução e a reprodução.",
                ),
                check(
                    "youtube_music_auto_update_dependencies",
                    "Atualizar os componentes a&utomaticamente",
                    "Verifica atualizações ao abrir o KeyTube, no intervalo a seguir.",
                ),
                number(
                    "youtube_music_dependency_update_interval_hours",
                    "&Intervalo de atualização (horas)",
                    "Horas entre as verificações.",
                    (1, 720),
                ),
            ],
        },
        Group {
            title: "AutoDJ",
            fields: &[check(
                "autodj_enabled",
                "Baixar recursos e ativar &AutoDJ",
                "Liga o AutoDJ, que analisa o áudio para misturar as faixas.",
            )],
        },
        Group {
            title: "Componentes instalados",
            fields: &[Action {
                label: "&Gerenciar componentes...",
                help: "Mostra o que está instalado e baixa, atualiza ou remove o FFmpeg, o yt-dlp, o Node.js e o YouTube.js.",
                run: |app, parent| app.manage_components(parent),
            }],
        },
    ])],
};

fn languages() -> Vec<(Value, String)> {
    let mut found = options(&[("", "Automático (seguir o sistema)")]);
    // Cada idioma com o nome dele, para quem não lê o idioma atual.
    found.extend(
        [("pt_BR", "Português (Brasil)"), ("en", "English"), ("es", "Español")]
            .map(|(code, name)| (Value::from(code), name.to_owned())),
    );
    found
}

fn update_channels() -> Vec<(Value, String)> {
    options(&[("stable", "Estável"), ("alpha", "Alfa (versões de teste)")])
}

fn repeat_modes() -> Vec<(Value, String)> {
    options(&[
        ("off", "Repetição desligada"),
        ("one", "Repetir faixa atual"),
        ("all", "Repetir playlist"),
        ("stop", "Tocar apenas esta faixa"),
    ])
}

fn autodj_profiles() -> Vec<(Value, String)> {
    options(&[("smooth", "Suave"), ("party", "Festa"), ("electronic", "Eletrônica")])
}

fn autodj_beats() -> Vec<(Value, String)> {
    keytune_core::constants::AUTODJ_BEAT_COUNTS
        .map(|count| (Value::from(count), tr!("{count} batidas", count = count)))
        .to_vec()
}

fn sponsorblock_modes() -> Vec<(Value, String)> {
    options(&[("skip", "Pular e avisar"), ("notify", "Só avisar")])
}

/// Nunca, ou a cada tantos minutos.
fn notification_checks() -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(0), tr("Nunca"))];
    found.extend(
        [5, 15, 30, 60].map(|minutes| (Value::from(minutes), tr!("A cada {minutes} minutos", minutes = minutes))),
    );
    found
}

/// Os idiomas do conteúdo, cada um com o nome dele.
pub const CONTENT_LANGUAGES: [(&str, &str); 16] = [
    ("pt", "Português (Brasil)"),
    ("pt-PT", "Português (Portugal)"),
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("tr", "Türkçe"),
    ("ru", "Русский"),
    ("ar", "العربية"),
    ("hi", "हिन्दी"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("zh-CN", "中文 (简体)"),
];

/// Os países das buscas e das rádios, em ordem alfabética dos nomes.
pub const COUNTRIES: [(&str, &str); 56] = [
    ("BR", "Brasil"),
    ("ZA", "África do Sul"),
    ("DE", "Alemanha"),
    ("SA", "Arábia Saudita"),
    ("AR", "Argentina"),
    ("AU", "Austrália"),
    ("AT", "Áustria"),
    ("BE", "Bélgica"),
    ("BO", "Bolívia"),
    ("CA", "Canadá"),
    ("CL", "Chile"),
    ("CO", "Colômbia"),
    ("KR", "Coreia do Sul"),
    ("CR", "Costa Rica"),
    ("DK", "Dinamarca"),
    ("EG", "Egito"),
    ("SV", "El Salvador"),
    ("AE", "Emirados Árabes Unidos"),
    ("EC", "Equador"),
    ("ES", "Espanha"),
    ("US", "Estados Unidos"),
    ("EE", "Estônia"),
    ("FI", "Finlândia"),
    ("FR", "França"),
    ("GT", "Guatemala"),
    ("NL", "Holanda"),
    ("HN", "Honduras"),
    ("HU", "Hungria"),
    ("IN", "Índia"),
    ("ID", "Indonésia"),
    ("IE", "Irlanda"),
    ("IS", "Islândia"),
    ("IL", "Israel"),
    ("IT", "Itália"),
    ("JP", "Japão"),
    ("LU", "Luxemburgo"),
    ("MX", "México"),
    ("NI", "Nicarágua"),
    ("NG", "Nigéria"),
    ("NO", "Noruega"),
    ("NZ", "Nova Zelândia"),
    ("PA", "Panamá"),
    ("PY", "Paraguai"),
    ("PE", "Peru"),
    ("PL", "Polônia"),
    ("PT", "Portugal"),
    ("KE", "Quênia"),
    ("GB", "Reino Unido"),
    ("CZ", "República Tcheca"),
    ("DO", "República Dominicana"),
    ("RO", "Romênia"),
    ("RU", "Rússia"),
    ("SE", "Suécia"),
    ("CH", "Suíça"),
    ("TR", "Turquia"),
    ("UA", "Ucrânia"),
];

fn content_languages() -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(""), tr("O mesmo do KeyTune"))];
    found.extend(CONTENT_LANGUAGES.map(|(code, name)| (Value::from(code), name.to_owned())));
    found
}

fn country_options() -> Vec<(Value, String)> {
    COUNTRIES.map(|(code, name)| (Value::from(code), tr(name))).to_vec()
}

fn content_regions() -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(""), tr("Automática"))];
    found.extend(country_options());
    found
}

/// Os idiomas que o áudio dublado oferece: o código sem a região, sem repetir o português.
fn audio_languages() -> Vec<(Value, String)> {
    let mut found =
        vec![(Value::from(""), tr("A que o YouTube entregar")), (Value::from("original"), tr("Original do vídeo"))];
    let languages = CONTENT_LANGUAGES.iter().filter(|(code, _)| *code != "pt-PT");
    found.extend(
        languages.map(|(code, name)| (Value::from(code.split('-').next().unwrap_or(code)), (*name).to_owned())),
    );
    found
}

fn radio_countries() -> Vec<(Value, String)> {
    let mut found = options(&[("", "Automático (seguir o sistema)")]);
    found.extend(country_options());
    // Um país escolhido na própria aba de rádios fica na lista, com o nome que ele tem lá.
    if let Some(app) = crate::app::current() {
        let state = app.state.borrow();
        let (code, name) = (state.settings.text("radio_country_code"), state.settings.text("radio_country_name"));
        if !code.is_empty() && !found.iter().any(|(value, _)| value == code) {
            found.push((Value::from(code), if name.is_empty() { code.to_owned() } else { name.to_owned() }));
        }
    }
    found
}

fn podcast_countries() -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(""), tr("Seguir as rádios online"))];
    found.extend(country_options());
    found
}

/// O nome do país escolhido, para a página de rádios guardar junto do código.
pub fn country_name(code: &str, saved_code: &str, saved_name: &str) -> String {
    if code.is_empty() {
        return String::new();
    }
    match COUNTRIES.iter().find(|(known, _)| *known == code) {
        Some((_, name)) => tr(name),
        None if code == saved_code => saved_name.to_owned(),
        None => code.to_owned(),
    }
}

/// Os dispositivos de áudio, com o padrão do sistema primeiro.
fn audio_devices() -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(""), tr("Padrão do sistema"))];
    let Some(app) = crate::app::current() else { return found };
    let state = app.state.borrow();
    found.extend(state.player().devices.iter().map(|device| (Value::from(device.id.as_str()), device.name.clone())));
    let saved = state.settings.text("audio_output_device_id");
    if !saved.is_empty() && !found.iter().any(|(id, _)| id == saved) {
        found.push((saved.into(), tr!("Dispositivo salvo indisponível — {device}", device = saved)));
    }
    found
}

/// Os navegadores que o Windows conhece, para onde vão os outros links.
fn link_browsers() -> Vec<(Value, String)> {
    let mut found = vec![(Value::from(""), tr("O navegador padrão anterior"))];
    let mut names = super::associations::registered_browsers();
    names.sort_by_key(|name| name.to_lowercase());
    let saved = crate::app::current().map(|app| app.state.borrow().settings.text("link_browser").to_owned());
    // Um navegador desinstalado continua visível até a pessoa trocar.
    if let Some(saved) = saved.filter(|saved| !saved.is_empty() && !names.contains(saved)) {
        names.push(saved);
    }
    found.extend(names.into_iter().map(|name| (Value::from(name.as_str()), name)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countries_are_known_by_code() {
        assert_eq!(country_name("BR", "", ""), tr("Brasil"));
        assert_eq!(country_name("", "BR", "Brasil"), "");
        // Fora da lista curta: o nome escolhido na aba, e o código se ele sumiu.
        assert_eq!(country_name("JO", "JO", "Jordânia"), "Jordânia");
        assert_eq!(country_name("JO", "BR", "Brasil"), "JO");
    }

    #[test]
    fn audio_languages_drop_the_region() {
        let codes: Vec<Value> = audio_languages().into_iter().map(|(code, _)| code).collect();
        assert_eq!(&codes[..4], [Value::from(""), "original".into(), "pt".into(), "en".into()]);
        assert!(codes.contains(&Value::from("zh")) && !codes.contains(&Value::from("pt-PT")));
        assert_eq!(codes.len(), 17);
    }

    #[test]
    fn notifications_start_with_never() {
        let found = notification_checks();
        assert_eq!(found[0].0, Value::from(0));
        assert_eq!(found.len(), 5);
    }
}
