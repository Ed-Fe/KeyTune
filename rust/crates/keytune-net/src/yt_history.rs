//! O histórico do YouTube da conta: registrar o que se assistiu e até onde.
//!
//! O registro passa pelo YouTube.js com os cookies da conta, como na versão em Python.
//! Aqui ficam também as regras de quando vale avisar o YouTube, sem janela nem rede,
//! para serem testadas.

use std::time::Duration;

use keytune_core::bookmarks::youtube_video_id;
use serde_json::{Value, json};

use crate::account::Account;
use crate::youtubejs;

/// Uma faixa só entra no histórico depois de tocar este tanto...
const HISTORY_MINIMUM_MS: i64 = 15_000;
const HISTORY_MAXIMUM_MS: i64 = 30_000;
/// ...ou esta fração dela, entre os dois limites.
const HISTORY_FRACTION: f64 = 0.3;
/// De quanto em quanto tempo o YouTube fica sabendo até onde o vídeo foi assistido.
pub const WATCH_TIME_INTERVAL: Duration = Duration::from_secs(30);
/// O quanto a posição precisa ter mudado para valer um aviso novo.
pub const WATCH_TIME_MINIMUM_CHANGE_MS: i64 = 5_000;

/// Quanto da mídia precisa ter tocado para ela entrar no histórico.
/// `total_ms` é a duração dela, ou zero se ainda não se sabe.
pub fn history_threshold_ms(total_ms: i64) -> i64 {
    if total_ms <= 0 {
        return HISTORY_MINIMUM_MS;
    }
    let fraction = (total_ms as f64 * HISTORY_FRACTION).round() as i64;
    fraction.clamp(HISTORY_MINIMUM_MS, HISTORY_MAXIMUM_MS)
}

/// Se o endereço é de um vídeo do YouTube ou do YouTube Music.
pub fn is_youtube_media(path: &str) -> bool {
    youtube_video_id(path.trim()).is_some()
}

/// Se é um vídeo do YouTube comum, e não uma faixa do YouTube Music. Só os
/// vídeos comuns têm barra de progresso para continuar de onde parou.
pub fn is_regular_youtube_media(path: &str) -> bool {
    let path = path.trim();
    let host = path.split_once("://").map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or_default());
    let host = host.unwrap_or_default().rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default();
    is_youtube_media(path) && !host.eq_ignore_ascii_case("music.youtube.com")
}

/// A posição a mandar ao YouTube: a duração inteira quando o vídeo chegou ao fim.
///
/// A última posição medida fica sempre um pouco antes do fim. Dentro da margem final
/// de "Retomar de onde parou" o vídeo conta como assistido até o fim, e a barra de
/// progresso dele fica cheia, como no YouTube.
pub fn watch_time_to_send_ms(position_ms: Option<i64>, length_ms: Option<i64>, edge_ms: i64) -> Option<i64> {
    let position = position_ms?;
    match length_ms {
        Some(length) if length > 0 && length - position <= edge_ms => Some(length),
        _ => Some(position),
    }
}

/// Se uma posição nova (em ms) vale um aviso, dado o último que foi enviado.
pub fn worth_sending(position_ms: i64, sent_ms: Option<i64>) -> bool {
    sent_ms.is_none_or(|sent| (position_ms - sent).abs() >= WATCH_TIME_MINIMUM_CHANGE_MS)
}

fn accepted(answer: Result<Value, String>) -> bool {
    answer.is_ok_and(|answer| answer.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

/// Põe o vídeo no histórico da conta. `false` sem conta, sem YouTube.js ou quando
/// `media_url` não é um vídeo do YouTube.
pub fn add_to_history(media_url: &str, account: Option<&Account>) -> bool {
    let media_url = media_url.trim();
    if account.is_none() || !is_youtube_media(media_url) {
        return false;
    }
    accepted(youtubejs::action("add_to_history", json!({ "media_url": media_url }), account))
}

/// Diz ao YouTube até onde (em segundos) a conta assistiu o vídeo, para continuar
/// em outro aparelho. `false` nas mesmas situações de [`add_to_history`].
pub fn update_watch_time(media_url: &str, position_seconds: f64, account: Option<&Account>) -> bool {
    let media_url = media_url.trim();
    if account.is_none() || !is_youtube_media(media_url) {
        return false;
    }
    let fields = json!({ "media_url": media_url, "position": position_seconds.max(0.0) });
    accepted(youtubejs::action("update_watch_time", fields, account))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_is_a_third_of_the_track_between_fifteen_and_thirty_seconds() {
        assert_eq!(history_threshold_ms(0), 15_000);
        assert_eq!(history_threshold_ms(-5), 15_000);
        // Uma faixa curta: a fração fica abaixo do mínimo.
        assert_eq!(history_threshold_ms(30_000), 15_000);
        assert_eq!(history_threshold_ms(80_000), 24_000);
        // Uma longa: a fração passa do máximo.
        assert_eq!(history_threshold_ms(600_000), 30_000);
    }

    #[test]
    fn music_and_regular_videos_are_told_apart() {
        assert!(is_youtube_media("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(is_youtube_media("https://music.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(is_youtube_media("https://youtu.be/dQw4w9WgXcQ"));
        assert!(!is_youtube_media("C:/musicas/faixa.mp3"));
        assert!(!is_youtube_media("https://exemplo.com/watch?v=dQw4w9WgXcQ"));

        assert!(is_regular_youtube_media("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(is_regular_youtube_media("https://youtu.be/dQw4w9WgXcQ"));
        assert!(!is_regular_youtube_media("https://music.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(!is_regular_youtube_media("C:/musicas/faixa.mp3"));
    }

    #[test]
    fn a_video_near_the_end_counts_as_watched_to_the_end() {
        // Dentro da margem final: a duração inteira.
        assert_eq!(watch_time_to_send_ms(Some(290_000), Some(300_000), 30_000), Some(300_000));
        assert_eq!(watch_time_to_send_ms(Some(270_000), Some(300_000), 30_000), Some(300_000));
        // Longe do fim: a posição como está.
        assert_eq!(watch_time_to_send_ms(Some(100_000), Some(300_000), 30_000), Some(100_000));
        // Sem duração conhecida, também.
        assert_eq!(watch_time_to_send_ms(Some(100_000), None, 30_000), Some(100_000));
        assert_eq!(watch_time_to_send_ms(Some(100_000), Some(0), 30_000), Some(100_000));
        assert_eq!(watch_time_to_send_ms(None, Some(300_000), 30_000), None);
    }

    #[test]
    fn only_a_real_change_is_worth_a_new_notice() {
        assert!(worth_sending(10_000, None));
        assert!(!worth_sending(12_000, Some(10_000)));
        assert!(worth_sending(15_000, Some(10_000)));
        // Voltar na barra também vale.
        assert!(worth_sending(2_000, Some(10_000)));
    }

    #[test]
    fn nothing_is_sent_without_an_account_or_for_other_media() {
        assert!(!add_to_history("https://www.youtube.com/watch?v=dQw4w9WgXcQ", None));
        assert!(!update_watch_time("https://www.youtube.com/watch?v=dQw4w9WgXcQ", 10.0, None));
    }

    #[test]
    fn the_answer_must_say_ok() {
        assert!(accepted(Ok(json!({ "ok": true }))));
        assert!(!accepted(Ok(json!({ "ok": false }))));
        assert!(!accepted(Ok(json!({}))));
        assert!(!accepted(Err("falhou".to_owned())));
    }
}
