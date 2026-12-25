//! As regras das preferências, sem tela: o que fica ligado conforme a escolha dos
//! outros campos, o que se fala ao ligar um deles e o que se confere ao salvar.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::Value;

use super::pages::{ANNOUNCEMENTS, CATEGORIES, SOUNDS};

/// Lê o valor que está na tela, ou o gravado quando a página ainda não foi aberta.
pub type Read<'a> = &'a dyn Fn(&str) -> Value;

fn on(read: Read, key: &str) -> bool {
    read(key).as_bool().unwrap_or(false)
}

/// Para cada campo que depende de outro, se ele vale agora. Os botões Ouvir e Voltar ao som
/// original da lista de sons dependem também do item em foco: ver [`sound_buttons`].
pub fn availability(read: Read) -> Vec<(&'static str, bool)> {
    let mut found: Vec<(&'static str, bool)> = Vec::new();
    let mut follow = |keys: &[&'static str], enabled: bool| found.extend(keys.iter().map(|key| (*key, enabled)));

    follow(
        &["announcer_engine", "announcer_voice_id", "announcer_rate", "announcer_volume", "announcer_preview"],
        on(read, "announcer_mode_enabled"),
    );
    follow(&["monitor_output_device_id", "monitor_volume", "broadcast_volume"], on(read, "monitor_output_enabled"));

    let announcements = on(read, "announcements_enabled");
    follow(&["announcements_interrupt", "announcements_in_window"], announcements);
    follow(&[ANNOUNCEMENTS], announcements);
    follow(&["subtitle_speech_interrupt"], on(read, "read_subtitles") && announcements);

    let sounds = on(read, "interface_sounds_enabled");
    follow(&["interface_sounds_volume", SOUNDS], sounds);

    let library = on(read, "smart_library_enabled");
    let history = library && on(read, "smart_library_history_enabled");
    let resume = library && on(read, "smart_library_resume_enabled");
    follow(
        &[
            "smart_library_index_opened_folders",
            "smart_library_history_enabled",
            "smart_library_resume_enabled",
            "smart_library_cache_limit",
        ],
        library,
    );
    follow(&["smart_library_history_limit"], history);
    follow(&["smart_library_resume_minimum_minutes", "smart_library_resume_edge_seconds"], resume);

    let audio = read("download_kind") != "video";
    let converts =
        keytune_tasks::download::Choice::resamples(read("download_audio_quality").as_str().unwrap_or_default());
    follow(&["download_audio_quality"], audio);
    follow(&["download_sample_rate"], audio && converts);
    follow(&["download_video_quality"], !audio);

    let sponsorblock = on(read, "sponsorblock_enabled");
    follow(&["sponsorblock_mode", CATEGORIES], sponsorblock);

    // As opções da guia KeyTube ficam ao alcance mesmo antes de ativar a integração;
    // abrir o KeyTube ao iniciar é que só faz sentido com ela ligada.
    let managed = on(read, "youtube_music_manage_dependencies");
    follow(
        &[
            "open_keytube_on_startup",
            "youtube_music_use_nightly_yt_dlp",
            "youtube_music_use_youtubejs",
            "youtube_music_auto_update_dependencies",
        ],
        managed,
    );
    follow(
        &["youtube_music_dependency_update_interval_hours"],
        managed && on(read, "youtube_music_auto_update_dependencies"),
    );
    found
}

/// Se os botões Ouvir o som, Escolher um arquivo e Voltar ao som original valem: os dois
/// primeiros com os sons ligados e um item em foco; o terceiro, só se o item tem um arquivo
/// escolhido. Enquanto um arquivo é preparado, o de escolher espera.
pub fn sound_buttons(sounds_on: bool, selected: bool, has_custom: bool, importing: bool) -> [bool; 3] {
    let item = sounds_on && selected;
    [item, item && !importing, item && has_custom]
}

/// O que se fala quando a pessoa liga ou desliga um campo que libera outros.
pub fn toggle_message(key: &str, enabled: bool) -> Option<String> {
    let text = match (key, enabled) {
        ("announcer_mode_enabled", true) => "Opções do locutor disponíveis.",
        ("announcer_mode_enabled", false) => "Opções do locutor indisponíveis.",
        ("monitor_output_enabled", true) => "Opções de monitoração disponíveis.",
        ("monitor_output_enabled", false) => "Opções de monitoração indisponíveis.",
        ("smart_library_enabled", true) => "Biblioteca inteligente ativada. Opções disponíveis.",
        ("smart_library_enabled", false) => "Biblioteca inteligente desativada. Opções indisponíveis.",
        ("youtube_music_manage_dependencies", true) => {
            "Integração com o YouTube ativada. Opções dos componentes disponíveis."
        }
        ("youtube_music_manage_dependencies", false) => {
            "Integração com o YouTube desativada. Opções dos componentes indisponíveis."
        }
        ("autodj_enabled", true) => "AutoDJ selecionado. As bibliotecas serão baixadas após a confirmação.",
        ("autodj_enabled", false) => "AutoDJ desativado.",
        ("youtube_music_auto_update_dependencies", true) => {
            "Atualização automática ativada. Intervalo de atualização disponível."
        }
        ("youtube_music_auto_update_dependencies", false) => {
            "Atualização automática desativada. Intervalo de atualização indisponível."
        }
        _ => return None,
    };
    Some(tr(text))
}

/// O que impede de salvar a monitoração, dito para a pessoa. Com a transmissão no
/// padrão do sistema (`source` vazio), vale o dispositivo que `default` diz ser o padrão.
pub fn monitor_problem(
    enabled: bool,
    monitor: &str,
    source: &str,
    default: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if !enabled {
        return None;
    }
    if monitor.is_empty() {
        return Some(tr("Escolha um dispositivo para a monitoração."));
    }
    if !source.is_empty() && crate::monitor::endpoint(source).is_none() {
        return Some(tr("A monitoração precisa de uma saída de áudio WASAPI para a transmissão."));
    }
    let source = if source.is_empty() { default() } else { crate::monitor::endpoint(source) };
    let same = source.is_some() && source == crate::monitor::endpoint(monitor);
    same.then(|| tr("A monitoração e a transmissão precisam usar dispositivos diferentes."))
}

/// Ao desligar a monitoração nas preferências: o aviso de que o volume da saída voltou ao normal.
pub fn monitor_off_message(was_on: bool, is_on: bool, volume: i64) -> Option<String> {
    (was_on && !is_on)
        .then(|| tr!("Monitoração desativada. A saída de áudio voltou ao volume de {volume}%.", volume = volume))
}

/// O que será instalado ao salvar, para a pessoa confirmar.
pub fn new_components(before: Read, after: Read) -> Vec<String> {
    let was = |key: &str| on(before, key);
    let now = |key: &str| on(after, key);
    let managed = now("youtube_music_manage_dependencies");
    let node = tr("Node.js portátil (se não houver um compatível)");
    let mut found = Vec::new();
    if managed && !was("youtube_music_manage_dependencies") {
        found.push("yt-dlp".to_owned());
        found.push(node);
        if now("youtube_music_use_youtubejs") {
            found.push("YouTube.js".to_owned());
        }
    } else if managed && now("youtube_music_use_youtubejs") && !was("youtube_music_use_youtubejs") {
        found.push(node);
        found.push("YouTube.js".to_owned());
    }
    found
}

/// A pergunta que lista o que será instalado.
pub fn components_question(components: &[String]) -> String {
    let list: Vec<String> = components.iter().map(|component| format!("• {component}")).collect();
    tr!(
        "Para melhorar a reprodução e habilitar os recursos selecionados, o KeyTune instalará:\n\n{components}\n\nOs arquivos ficarão apenas na pasta de recursos do KeyTune. Deseja instalar e ativar agora?",
        components = list.join("\n")
    )
}

/// Se passar para o canal alfa pede confirmação.
pub fn needs_alpha_warning(before: &str, after: &str) -> bool {
    after == "alpha" && before != "alpha"
}

pub fn alpha_warning() -> String {
    tr(
        "No canal alfa, o KeyTune oferece versões de teste, geradas a cada mudança no código. Elas podem ter erros e funcionar pior que a versão estável. Para voltar ao estável, troque o canal; você fica na alfa instalada até sair uma versão estável mais nova. Deseja mudar para o canal alfa?",
    )
}

/// A pasta de download só é gravada quando não é a padrão.
pub fn download_directory(chosen: &str, default: &str) -> String {
    let chosen = chosen.trim();
    if chosen == default { String::new() } else { chosen.to_owned() }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use serde_json::json;

    use super::*;

    fn values(pairs: &[(&str, Value)]) -> impl Fn(&str) -> Value + use<> {
        let map: HashMap<String, Value> = pairs.iter().map(|(key, value)| ((*key).to_owned(), value.clone())).collect();
        move |key| map.get(key).cloned().unwrap_or_default()
    }

    fn state(found: &[(&'static str, bool)], key: &str) -> bool {
        found.iter().rev().find(|(name, _)| *name == key).map(|(_, enabled)| *enabled).expect("a regra existe")
    }

    #[test]
    fn announcements_off_disable_the_list_and_the_subtitle_option() {
        let read = values(&[("announcements_enabled", json!(false)), ("read_subtitles", json!(true))]);
        let found = availability(&read);
        assert!(!state(&found, "announcements_interrupt"));
        assert!(!state(&found, ANNOUNCEMENTS));
        assert!(!state(&found, "subtitle_speech_interrupt"));
        let read = values(&[("announcements_enabled", json!(true)), ("read_subtitles", json!(true))]);
        assert!(state(&availability(&read), "subtitle_speech_interrupt"));
        let read = values(&[("announcements_enabled", json!(true)), ("read_subtitles", json!(false))]);
        assert!(!state(&availability(&read), "subtitle_speech_interrupt"));
    }

    #[test]
    fn the_sound_lists_follow_the_sounds_and_sponsorblock_switches() {
        let read = values(&[("interface_sounds_enabled", json!(false)), ("sponsorblock_enabled", json!(false))]);
        let found = availability(&read);
        assert!(!state(&found, SOUNDS) && !state(&found, "interface_sounds_volume"));
        assert!(!state(&found, CATEGORIES) && !state(&found, "sponsorblock_mode"));
        let read = values(&[("interface_sounds_enabled", json!(true)), ("sponsorblock_enabled", json!(true))]);
        let found = availability(&read);
        assert!(state(&found, SOUNDS) && state(&found, CATEGORIES));
    }

    #[test]
    fn the_sound_buttons_need_a_sound_in_focus_and_the_sounds_on() {
        // Ouvir e Escolher valem com os sons ligados e um item em foco.
        assert_eq!(sound_buttons(true, true, false, false), [true, true, false]);
        // Voltar ao original só vale se o som tem um arquivo escolhido.
        assert_eq!(sound_buttons(true, true, true, false), [true, true, true]);
        // Sem som em foco ou com os sons desligados, nada vale.
        assert_eq!(sound_buttons(true, false, true, false), [false; 3]);
        assert_eq!(sound_buttons(false, true, true, false), [false; 3]);
        // Enquanto um arquivo é preparado, não se escolhe outro.
        assert_eq!(sound_buttons(true, true, true, true), [true, false, true]);
    }

    #[test]
    fn library_options_follow_their_switches() {
        let read = values(&[
            ("smart_library_enabled", json!(true)),
            ("smart_library_history_enabled", json!(false)),
            ("smart_library_resume_enabled", json!(true)),
        ]);
        let found = availability(&read);
        assert!(state(&found, "smart_library_history_enabled"));
        assert!(!state(&found, "smart_library_history_limit"));
        assert!(state(&found, "smart_library_resume_edge_seconds"));
        let off = values(&[("smart_library_enabled", json!(false)), ("smart_library_history_enabled", json!(true))]);
        let found = availability(&off);
        assert!(!state(&found, "smart_library_history_limit") && !state(&found, "smart_library_cache_limit"));
    }

    #[test]
    fn components_need_the_integration() {
        let read = values(&[
            ("youtube_music_manage_dependencies", json!(false)),
            ("youtube_music_auto_update_dependencies", json!(true)),
        ]);
        let found = availability(&read);
        assert!(!state(&found, "open_keytube_on_startup"));
        assert!(!state(&found, "youtube_music_dependency_update_interval_hours"));
        let read = values(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_auto_update_dependencies", json!(false)),
        ]);
        let found = availability(&read);
        assert!(state(&found, "youtube_music_use_nightly_yt_dlp"));
        assert!(!state(&found, "youtube_music_dependency_update_interval_hours"));
    }

    #[test]
    fn download_options_follow_the_kind() {
        let read = values(&[("download_kind", json!("video")), ("download_audio_quality", json!("original"))]);
        let found = availability(&read);
        assert!(!state(&found, "download_audio_quality") && !state(&found, "download_sample_rate"));
        assert!(state(&found, "download_video_quality"));
        let read = values(&[("download_kind", json!("audio")), ("download_audio_quality", json!("original"))]);
        let found = availability(&read);
        assert!(state(&found, "download_audio_quality") && !state(&found, "download_sample_rate"));
    }

    #[test]
    fn toggles_are_spoken_only_for_the_switches_that_free_others() {
        assert_eq!(toggle_message("announcer_mode_enabled", true).as_deref(), Some("Opções do locutor disponíveis."));
        assert_eq!(toggle_message("autodj_enabled", false).as_deref(), Some("AutoDJ desativado."));
        assert_eq!(toggle_message("confirm_on_exit", true), None);
    }

    #[test]
    fn monitor_needs_another_device() {
        let unknown = || None;
        assert_eq!(monitor_problem(false, "", "", unknown), None);
        assert!(monitor_problem(true, "", "", unknown).is_some());
        assert!(monitor_problem(true, "wasapi/{a}", "mpv/x", unknown).is_some());
        assert!(monitor_problem(true, "wasapi/{a}", "wasapi/{A}", unknown).is_some());
        assert_eq!(monitor_problem(true, "wasapi/{a}", "wasapi/{b}", unknown), None);
        assert_eq!(monitor_problem(true, "wasapi/{a}", "", unknown), None);
    }

    #[test]
    fn the_system_default_counts_as_the_broadcast_device() {
        let default = || Some("{b}".to_owned());
        let same = monitor_problem(true, "wasapi/{0.0.0.00000000}.{B}", "", default);
        assert_eq!(same.as_deref(), Some("A monitoração e a transmissão precisam usar dispositivos diferentes."));
        assert_eq!(monitor_problem(true, "wasapi/{a}", "", default), None);
        // Escolhida uma saída própria, o padrão do sistema não entra na conta.
        assert_eq!(monitor_problem(true, "wasapi/{b}", "wasapi/{c}", default), None);
    }

    #[test]
    fn turning_the_monitor_off_says_the_volume_came_back() {
        let text = monitor_off_message(true, false, 70);
        assert_eq!(text.as_deref(), Some("Monitoração desativada. A saída de áudio voltou ao volume de 70%."));
        assert_eq!(monitor_off_message(true, true, 70), None);
        assert_eq!(monitor_off_message(false, false, 70), None);
        assert_eq!(monitor_off_message(false, true, 70), None);
    }

    #[test]
    fn newly_enabled_components_are_listed() {
        let before = values(&[("youtube_music_manage_dependencies", json!(false))]);
        let after =
            values(&[("youtube_music_manage_dependencies", json!(true)), ("youtube_music_use_youtubejs", json!(true))]);
        let found = new_components(&before, &after);
        assert_eq!((found.len(), found[0].as_str(), found[2].as_str()), (3, "yt-dlp", "YouTube.js"));
        let before = values(&[
            ("youtube_music_manage_dependencies", json!(true)),
            ("youtube_music_use_youtubejs", json!(false)),
        ]);
        assert_eq!(new_components(&before, &after).len(), 2);
        let same =
            values(&[("youtube_music_manage_dependencies", json!(true)), ("youtube_music_use_youtubejs", json!(true))]);
        assert!(new_components(&same, &after).is_empty());
        assert!(components_question(&["yt-dlp".into()]).contains("• yt-dlp"));
    }

    #[test]
    fn the_alpha_channel_warns_only_when_entering() {
        assert!(needs_alpha_warning("stable", "alpha"));
        assert!(!needs_alpha_warning("alpha", "alpha"));
        assert!(!needs_alpha_warning("alpha", "stable"));
    }

    #[test]
    fn the_default_download_folder_is_stored_as_empty() {
        assert_eq!(download_directory(" C:/Música ", "C:/Downloads"), "C:/Música");
        assert_eq!(download_directory("C:/Downloads", "C:/Downloads"), "");
    }
}
