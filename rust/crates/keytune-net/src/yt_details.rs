//! Detalhes de um vídeo ou música do YouTube: descrição, canal, números e data.
//!
//! O YouTube.js traz tudo já escrito no idioma do conteúdo. Sem ele, o yt-dlp
//! entrega os mesmos dados, mais devagar e com os números crus.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::youtube;
use crate::yt_request::{Access, flag, format_count, format_duration, integer, text};

/// O que a pessoa lê sobre um vídeo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub title: String,
    pub channel: String,
    pub channel_id: String,
    pub subscribers: String,
    pub description: String,
    pub duration: String,
    pub views: String,
    pub likes: String,
    pub published: String,
    pub is_live: bool,
}

/// Os detalhes de `media_url`. Com o YouTube.js ligado ele vai primeiro; se falhar, o yt-dlp.
pub fn fetch(media_url: &str, access: &Access) -> Result<Details, String> {
    let media_url = media_url.trim();
    if access.youtubejs {
        match access.call_anonymous("details", json!({ "media_url": media_url })) {
            Ok(answer) => return Ok(from_youtubejs(&answer)),
            Err(error) => eprintln!("O YouTube.js não trouxe os detalhes; usando o yt-dlp: {error}"),
        }
    }
    let answer =
        youtube::run(&["--no-playlist", "--ignore-no-formats-error", "--socket-timeout", "30", "--", media_url])
            .map_err(|error| error.to_string())?;
    Ok(from_yt_dlp(&answer))
}

fn likes_text(count: i64) -> String {
    let count = format_count(count, "");
    if count.is_empty() { count } else { tr!("{count} curtidas", count = count) }
}

/// A resposta do YouTube.js.
pub fn from_youtubejs(data: &Value) -> Details {
    let mut published = text(data, "published");
    let relative = text(data, "relative_date");
    if !published.is_empty() && !relative.is_empty() {
        published = format!("{published} ({relative})");
    }
    let views = match text(data, "view_count_text") {
        shown if !shown.is_empty() => shown,
        _ => format_count(integer(data, "view_count"), &tr(" visualizações")),
    };
    Details {
        title: text(data, "title"),
        channel: text(data, "channel"),
        channel_id: text(data, "channel_id"),
        subscribers: text(data, "subscribers"),
        description: text(data, "description"),
        duration: format_duration(integer(data, "duration")),
        views,
        likes: likes_text(integer(data, "like_count")),
        published: if published.is_empty() { relative } else { published },
        is_live: flag(data, "is_live"),
    }
}

/// A resposta do yt-dlp: os números vêm crus e a data como `20091025`.
pub fn from_yt_dlp(data: &Value) -> Details {
    let upload = text(data, "upload_date");
    let published = if upload.len() == 8 && upload.bytes().all(|byte| byte.is_ascii_digit()) {
        format!("{}/{}/{}", &upload[6..], &upload[4..6], &upload[..4])
    } else {
        upload
    };
    let channel = match text(data, "channel") {
        name if !name.is_empty() => name,
        _ => text(data, "uploader"),
    };
    Details {
        title: text(data, "title"),
        channel,
        channel_id: text(data, "channel_id"),
        subscribers: format_count(integer(data, "channel_follower_count"), &tr(" inscritos")),
        description: text(data, "description"),
        duration: format_duration(integer(data, "duration")),
        views: format_count(integer(data, "view_count"), &tr(" visualizações")),
        likes: likes_text(integer(data, "like_count")),
        published,
        is_live: flag(data, "is_live"),
    }
}

impl Details {
    /// Os detalhes em texto corrido, uma informação por linha, para a caixa de leitura.
    pub fn reading_text(&self) -> String {
        let mut lines = vec![self.title.clone()];
        if !self.channel.is_empty() {
            let channel = tr!("Canal: {name}", name = self.channel);
            lines.push(if self.subscribers.is_empty() { channel } else { format!("{channel} ({})", self.subscribers) });
        }
        if self.is_live {
            lines.push(tr("Transmissão ao vivo"));
        } else if !self.duration.is_empty() {
            lines.push(tr!("Duração: {duration}", duration = self.duration));
        }
        lines.extend([&self.views, &self.likes].into_iter().filter(|value| !value.is_empty()).cloned());
        if !self.published.is_empty() {
            lines.push(tr!("Publicado: {date}", date = self.published));
        }
        lines.push(String::new());
        if self.description.is_empty() {
            lines.push(tr("Sem descrição."));
        } else {
            lines.push(tr("Descrição:"));
            lines.push(self.description.clone());
        }
        lines.join("\n")
    }

    /// O título da janela.
    pub fn window_title(&self) -> String {
        if self.title.is_empty() { tr("Detalhes") } else { tr!("Detalhes de {title}", title = self.title) }
    }

    /// Faixa de música: o canal é "Artista - Topic".
    pub fn artist(&self) -> Option<String> {
        let name = self.channel.strip_suffix(" - Topic")?.trim();
        (!name.is_empty()).then(|| name.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtubejs_details_come_written_in_the_content_language() {
        let data = json!({
            "title": "Clipe",
            "channel": "Canal",
            "subscribers": "4,55 mi de inscritos",
            "description": "Linha um\nlinha dois",
            "duration": 213,
            "view_count_text": "1.823 visualizações",
            "like_count": 19458,
            "published": "25 de out. de 2009",
            "relative_date": "há 16 anos",
        });
        assert_eq!(
            from_youtubejs(&data).reading_text(),
            "Clipe\nCanal: Canal (4,55 mi de inscritos)\nDuração: 3:33\n1.823 visualizações\n19.458 curtidas\n\
             Publicado: 25 de out. de 2009 (há 16 anos)\n\nDescrição:\nLinha um\nlinha dois"
        );
    }

    #[test]
    fn yt_dlp_brings_raw_numbers_and_the_date_is_rewritten() {
        let data = json!({
            "title": "Clipe",
            "uploader": "Canal",
            "channel_follower_count": 1500,
            "duration": 61,
            "view_count": 2000,
            "upload_date": "20091025",
            "is_live": true,
        });
        assert_eq!(
            from_yt_dlp(&data).reading_text(),
            "Clipe\nCanal: Canal (1.500 inscritos)\nTransmissão ao vivo\n2.000 visualizações\nPublicado: 25/10/2009\n\nSem descrição."
        );
    }

    #[test]
    fn the_date_falls_back_to_the_relative_one_and_the_views_to_the_number() {
        let data = json!({ "title": "A", "relative_date": "há 2 dias", "view_count": 1234 });
        let details = from_youtubejs(&data);
        assert_eq!(details.published, "há 2 dias");
        assert_eq!(details.views, "1.234 visualizações");
        assert_eq!(from_youtubejs(&json!({ "title": "A" })).reading_text(), "A\n\nSem descrição.");
    }

    #[test]
    fn the_window_title_and_the_artist_of_a_topic_channel() {
        assert_eq!(from_youtubejs(&json!({ "title": "Clipe" })).window_title(), "Detalhes de Clipe");
        assert_eq!(Details::default().window_title(), "Detalhes");
        let track = Details { channel: "Ana - Topic".into(), ..Details::default() };
        assert_eq!(track.artist().as_deref(), Some("Ana"));
        assert_eq!(Details { channel: "Canal".into(), ..Details::default() }.artist(), None);
    }
}
