//! Posts da aba "Posts" (comunidade) de um canal do YouTube e os votos nas enquetes.
//!
//! O YouTube.js lê os posts sem precisar da conta; com ela, as enquetes vêm prontas
//! para votar. Os comentários de um post são comentários como os de um vídeo e
//! passam por `yt_comments`.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::yt_request::{Access, flag, one_line, text};

/// Um post de canal na lista.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Post {
    pub id: String,
    pub channel_id: String,
    pub author: String,
    pub text: String,
    pub published: String,
    pub likes: String,
    pub reply_count: String,
    /// O vídeo ou a enquete que acompanha o post, em texto.
    pub attachment_text: String,
    pub attachment_video_id: String,
    pub has_image: bool,
    pub has_poll: bool,
    pub poll_choices: Vec<String>,
    /// A lista veio pela conta e a enquete aceita o voto dela.
    pub can_vote: bool,
}

impl Post {
    /// Um item da resposta do YouTube.js. Sem id do post ou do canal não é post.
    pub fn from_entry(entry: &Value) -> Option<Self> {
        let (id, channel_id) = (text(entry, "id"), text(entry, "channel_id"));
        if !entry.is_object() || id.is_empty() || channel_id.is_empty() {
            return None;
        }
        let author = match text(entry, "author") {
            author if author.is_empty() => tr("Autor desconhecido"),
            author => author,
        };
        let choices = entry.get("poll_choices").and_then(Value::as_array).into_iter().flatten();
        Some(Self {
            id,
            channel_id,
            author,
            text: text(entry, "text"),
            published: text(entry, "published"),
            likes: text(entry, "likes"),
            reply_count: text(entry, "reply_count"),
            attachment_text: text(entry, "attachment_text"),
            attachment_video_id: text(entry, "attachment_video_id"),
            has_image: flag(entry, "has_image"),
            has_poll: flag(entry, "has_poll"),
            poll_choices: choices.map(|choice| choice.as_str().unwrap_or_default().trim().to_owned()).collect(),
            can_vote: flag(entry, "can_vote"),
        })
    }

    /// O que acompanha o post, em uma frase curta; vazio sem anexo.
    pub fn attachment_label(&self) -> String {
        if !self.attachment_video_id.is_empty() {
            let title = if self.attachment_text.is_empty() { &self.attachment_video_id } else { &self.attachment_text };
            return tr!("vídeo: {title}", title = title);
        }
        if self.has_poll {
            return if self.attachment_text.is_empty() {
                tr("enquete")
            } else {
                tr!("enquete: {choices}", choices = self.attachment_text)
            };
        }
        if self.has_image { tr("com imagem") } else { String::new() }
    }

    fn counts(&self) -> Vec<String> {
        let mut counts = Vec::new();
        if !self.likes.is_empty() && self.likes != "0" {
            counts.push(tr!("{count} curtidas", count = self.likes));
        }
        if !self.reply_count.is_empty() && self.reply_count != "0" {
            counts.push(tr!("{count} comentários", count = self.reply_count));
        }
        counts
    }

    /// As informações depois do texto, separadas por " · ".
    pub fn detail_text(&self) -> String {
        let mut parts = Vec::new();
        if !self.published.is_empty() {
            parts.push(self.published.clone());
        }
        if !self.attachment_label().is_empty() {
            parts.push(self.attachment_label());
        }
        parts.extend(self.counts());
        parts.join(" · ")
    }

    /// A linha da lista: "autor: texto numa linha — detalhes".
    pub fn label(&self) -> String {
        let shown = [one_line(&self.text), self.attachment_label()].into_iter().find(|text| !text.is_empty());
        let label = format!("{}: {}", self.author, shown.unwrap_or_else(|| tr("post sem texto")));
        match self.detail_text() {
            detail if detail.is_empty() => label,
            detail => format!("{label} — {detail}"),
        }
    }

    /// O post inteiro, para a caixa de leitura.
    pub fn reading_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.text.is_empty() {
            lines.push(self.text.clone());
        }
        let attachment = self.attachment_label();
        if !attachment.is_empty() {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(attachment);
        }
        lines.extend([String::new(), self.author.clone()]);
        let mut details = Vec::new();
        if !self.published.is_empty() {
            details.push(self.published.clone());
        }
        details.extend(self.counts());
        if !details.is_empty() {
            lines.push(details.join(" · "));
        }
        lines.join("\n")
    }

    /// O endereço do vídeo que acompanha o post.
    pub fn video_url(&self) -> Option<String> {
        (!self.attachment_video_id.is_empty())
            .then(|| format!("https://www.youtube.com/watch?v={}", self.attachment_video_id))
    }

    /// Dá para votar: a conta está na lista e a enquete aceita.
    pub fn is_votable(&self) -> bool {
        self.has_poll && self.can_vote && !self.poll_choices.is_empty()
    }
}

/// Uma página de posts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PostPage {
    pub posts: Vec<Post>,
    pub has_more: bool,
}

/// Os posts do canal, do mais recente para o mais antigo. Precisam do YouTube.js.
pub fn channel_posts(channel_id: &str, start: usize, count: usize, access: &Access) -> Result<PostPage, String> {
    if !access.youtubejs {
        return Err(tr("Os posts dos canais precisam do YouTube.js, ativado em Preferências > Recursos adicionais."));
    }
    // Com a conta, as enquetes vêm prontas para votar.
    let fields = json!({ "channel_id": channel_id.trim(), "start": start, "count": count });
    Ok(read_page(&access.call("channel_posts", fields)?))
}

fn read_page(answer: &Value) -> PostPage {
    let entries = answer.get("entries").and_then(Value::as_array).into_iter().flatten();
    PostPage { posts: entries.filter_map(Post::from_entry).collect(), has_more: flag(answer, "has_more") }
}

/// Vota na opção `choice` da enquete do post; votar em outra troca o voto.
pub fn vote(post: &Post, choice: usize, access: &Access) -> Result<(), String> {
    let fields = json!({ "post_id": post.id.trim(), "choice": choice, "operation": "vote" });
    access.call("post_vote", fields).map(drop)
}

pub fn view_title(channel_title: &str) -> String {
    tr!("Posts de {channel}", channel = channel_title.trim())
}

pub fn comments_title(post: &Post) -> String {
    tr!("Comentários do post de {author}", author = post.author)
}

/// O texto de um post sem texto, na caixa de leitura: o título dela.
pub fn reading_title(post: &Post) -> String {
    if post.author.is_empty() { tr("Post") } else { tr!("Post de {author}", author = post.author) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yt_request::Locale;

    const CHANNEL: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";

    fn post(extra: Value) -> Post {
        let mut entry = json!({ "id": "p1", "channel_id": CHANNEL, "author": "Canal", "text": "Novidade\nna sexta", "published": "há 2 dias" });
        for (key, value) in extra.as_object().into_iter().flatten() {
            entry[key] = value.clone();
        }
        Post::from_entry(&entry).unwrap()
    }

    #[test]
    fn the_row_shows_author_text_and_details() {
        let post = post(json!({ "likes": "77", "reply_count": "46" }));
        assert_eq!(post.label(), "Canal: Novidade na sexta — há 2 dias · 77 curtidas · 46 comentários");
    }

    #[test]
    fn a_post_with_only_a_video_is_described_by_it() {
        let post = post(
            json!({ "text": "", "published": "", "attachment_text": "Clipe novo", "attachment_video_id": "dQw4w9WgXcQ" }),
        );
        assert_eq!(post.label(), "Canal: vídeo: Clipe novo — vídeo: Clipe novo");
        assert_eq!(post.reading_text(), "vídeo: Clipe novo\n\nCanal");
        assert_eq!(post.video_url().as_deref(), Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
    }

    #[test]
    fn the_reading_text_keeps_the_line_breaks() {
        let post = post(json!({ "likes": "3", "has_poll": true, "attachment_text": "Sim / Não" }));
        assert_eq!(post.reading_text(), "Novidade\nna sexta\n\nenquete: Sim / Não\n\nCanal\nhá 2 dias · 3 curtidas");
    }

    #[test]
    fn a_post_without_anything_to_say_still_has_a_row() {
        let post = post(json!({ "text": "", "published": "" }));
        assert_eq!(post.label(), "Canal: post sem texto");
        assert_eq!(post.attachment_label(), "");
        assert_eq!(post.reading_text(), "\nCanal");
        let image = Post { has_image: true, ..post.clone() };
        assert_eq!(image.label(), "Canal: com imagem — com imagem");
        let poll = Post { has_poll: true, ..post };
        assert_eq!(poll.attachment_label(), "enquete");
    }

    #[test]
    fn a_page_keeps_only_posts_with_both_ids() {
        let answer = json!({ "entries": [
            { "id": "p1", "channel_id": CHANNEL, "author": "Canal", "text": "Oi" },
            { "id": "sem canal" },
            "texto",
        ], "has_more": true });
        let page = read_page(&answer);
        assert_eq!(page.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), ["p1"]);
        assert!(page.has_more);
    }

    #[test]
    fn a_poll_with_the_account_is_ready_to_vote() {
        let post = post(json!({ "text": "Qual?", "has_poll": true, "poll_choices": ["Sim", "Não"], "can_vote": true }));
        assert_eq!(post.poll_choices, ["Sim", "Não"]);
        assert!(post.is_votable());
        let read_only = Post { can_vote: false, ..post };
        assert!(!read_only.is_votable());
    }

    #[test]
    fn posts_need_youtubejs() {
        let access = Access { youtubejs: false, locale: Locale::default(), account: None };
        assert!(channel_posts(CHANNEL, 0, 20, &access).unwrap_err().contains("YouTube.js"));
    }

    #[test]
    fn the_titles_name_the_channel_and_the_author() {
        assert_eq!(view_title(" Canal "), "Posts de Canal");
        assert_eq!(comments_title(&post(json!({}))), "Comentários do post de Canal");
        assert_eq!(reading_title(&post(json!({}))), "Post de Canal");
        assert_eq!(reading_title(&Post::default()), "Post");
    }
}
