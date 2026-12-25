//! A página "Sobre" de um canal do YouTube: descrição, números, país e links.
//!
//! Só o YouTube.js a lê; não precisa da conta.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::yt_request::{Access, text};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    pub title: String,
    pub description: String,
    pub subscribers: String,
    pub video_count: String,
    pub view_count: String,
    pub joined: String,
    pub country: String,
    pub url: String,
    pub links: Vec<String>,
}

/// O "Sobre" do canal.
pub fn about(channel_id: &str, access: &Access) -> Result<About, String> {
    if !access.youtubejs {
        return Err(tr("Os dados do canal precisam do YouTube.js, ativado em Preferências > Recursos adicionais."));
    }
    let answer = access.call_anonymous("channel_about", json!({ "channel_id": channel_id.trim() }))?;
    Ok(from_answer(&answer))
}

pub fn from_answer(data: &Value) -> About {
    let links = data.get("links").and_then(Value::as_array).into_iter().flatten();
    About {
        title: text(data, "title"),
        description: text(data, "description"),
        subscribers: text(data, "subscribers"),
        video_count: text(data, "video_count"),
        view_count: text(data, "view_count"),
        joined: text(data, "joined"),
        country: text(data, "country"),
        url: text(data, "url"),
        links: links
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|link| !link.is_empty())
            .map(str::to_owned)
            .collect(),
    }
}

impl About {
    /// O "Sobre" em texto, para a caixa de leitura.
    pub fn reading_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.title.is_empty() {
            lines.push(self.title.clone());
        }
        let numbers: Vec<&str> = [&self.subscribers, &self.video_count, &self.view_count]
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(String::as_str)
            .collect();
        if !numbers.is_empty() {
            lines.push(numbers.join(" · "));
        }
        if !self.joined.is_empty() {
            lines.push(self.joined.clone());
        }
        if !self.country.is_empty() {
            lines.push(tr!("País: {country}", country = self.country));
        }
        if !self.description.is_empty() {
            lines.extend([String::new(), self.description.clone()]);
        }
        if !self.links.is_empty() {
            lines.extend([String::new(), tr("Links:")]);
            lines.extend(self.links.iter().cloned());
        }
        if !self.url.is_empty() {
            lines.extend([String::new(), self.url.clone()]);
        }
        lines.join("\n")
    }

    /// O título da janela: "Sobre {canal}".
    pub fn window_title(&self, channel: &str) -> String {
        let name = if channel.trim().is_empty() { &self.title } else { channel.trim() };
        tr!("Sobre {channel}", channel = name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yt_request::Locale;

    #[test]
    fn the_about_page_becomes_reading_text() {
        let data = json!({
            "title": "Canal",
            "description": "Vídeos toda semana.",
            "subscribers": "434 mil inscritos",
            "video_count": "2.037 vídeos",
            "joined": "Inscreveu-se em 1 de jan. de 2012",
            "country": "Brasil",
            "url": "https://www.youtube.com/@canal",
            "links": ["Site: canal.example", " "],
        });
        let about = from_answer(&data);
        assert_eq!(about.links, ["Site: canal.example"]);
        assert_eq!(
            about.reading_text(),
            "Canal\n434 mil inscritos · 2.037 vídeos\nInscreveu-se em 1 de jan. de 2012\nPaís: Brasil\n\n\
             Vídeos toda semana.\n\nLinks:\nSite: canal.example\n\nhttps://www.youtube.com/@canal"
        );
        assert_eq!(about.window_title(""), "Sobre Canal");
        assert_eq!(about.window_title("Outro"), "Sobre Outro");
    }

    #[test]
    fn the_about_page_needs_youtubejs() {
        let access = Access { youtubejs: false, locale: Locale::default(), account: None };
        assert!(about("UCaaaaaaaaaaaaaaaaaaaaaa", &access).unwrap_err().contains("YouTube.js"));
    }

    #[test]
    fn a_nearly_empty_page_reads_without_blank_sections() {
        assert_eq!(from_answer(&json!({ "title": "Canal" })).reading_text(), "Canal");
    }
}
