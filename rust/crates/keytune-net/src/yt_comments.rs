//! Comentários de um vídeo ou de um post do YouTube, e o que a conta faz com eles:
//! escrever, responder, curtir, não gostar, editar e apagar.
//!
//! O YouTube.js traz os comentários aos poucos e as respostas de cada um. Com a
//! conta conectada eles vêm por ela, prontos para agir: é da lista aberta que o
//! YouTube.js tira o que cada ação precisa. Sem o YouTube.js, o yt-dlp entrega só
//! o primeiro lote, sem respostas.

use keytune_core::i18n::tr;
use keytune_core::tr;
use serde_json::{Value, json};

use crate::youtube;
use crate::yt_request::{Access, flag, one_line, plain, text};

/// Quantos comentários o yt-dlp traz: é tudo o que ele mostra.
const YT_DLP_LIMIT: usize = 20;

/// Um comentário na lista.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub text: String,
    pub media_url: String,
    pub likes: String,
    pub published: String,
    pub reply_count: String,
    pub has_replies: bool,
    pub pinned: bool,
    pub liked: bool,
    pub disliked: bool,
    /// Escrito pela conta conectada.
    pub mine: bool,
    /// O que a conta pode fazer com ele; tudo falso quando a lista veio sem a conta.
    pub can_rate: bool,
    pub can_reply: bool,
    pub can_edit: bool,
    pub can_delete: bool,
}

/// O valor da primeira chave que existir, como texto.
fn first_text(entry: &Value, keys: &[&str]) -> String {
    keys.iter().find_map(|key| entry.get(key)).map(plain).unwrap_or_default()
}

fn first_flag(entry: &Value, keys: &[&str]) -> bool {
    keys.iter().find(|key| entry.get(key).is_some()).is_some_and(|key| flag(entry, key))
}

impl Comment {
    /// Um item da resposta do YouTube.js (ou do yt-dlp). Sem id ou sem texto não é comentário.
    pub fn from_entry(entry: &Value, media_url: &str) -> Option<Self> {
        if !entry.is_object() {
            return None;
        }
        let (id, body) = (text(entry, "id"), text(entry, "text"));
        if id.is_empty() || body.is_empty() {
            return None;
        }
        let author = match text(entry, "author") {
            author if author.is_empty() => tr("Autor desconhecido"),
            author => author,
        };
        Some(Self {
            id,
            author,
            text: body,
            media_url: media_url.to_owned(),
            likes: first_text(entry, &["likes", "like_count"]),
            published: match text(entry, "published") {
                published if published.is_empty() => text(entry, "_time_text"),
                published => published,
            },
            reply_count: text(entry, "reply_count"),
            has_replies: flag(entry, "has_replies"),
            pinned: first_flag(entry, &["pinned", "is_pinned"]),
            liked: flag(entry, "liked"),
            disliked: flag(entry, "disliked"),
            mine: flag(entry, "mine"),
            can_rate: flag(entry, "can_rate"),
            can_reply: flag(entry, "can_reply"),
            can_edit: flag(entry, "can_edit"),
            can_delete: flag(entry, "can_delete"),
        })
    }

    /// As informações depois do texto, separadas por " · ".
    pub fn detail_text(&self) -> String {
        let mut parts = Vec::new();
        if self.mine {
            parts.push(tr("seu comentário"));
        }
        if self.pinned {
            parts.push(tr("fixado"));
        }
        if !self.published.is_empty() {
            parts.push(self.published.clone());
        }
        if !self.likes.is_empty() && self.likes != "0" {
            parts.push(tr!("{count} curtidas", count = self.likes));
        }
        if self.has_replies {
            let count = if self.reply_count.is_empty() { "?" } else { &self.reply_count };
            parts.push(tr!("{count} respostas", count = count));
        }
        if self.liked {
            parts.push(tr("você curtiu"));
        }
        if self.disliked {
            parts.push(tr("você não gostou"));
        }
        parts.join(" · ")
    }

    /// A linha da lista: "autor: texto numa linha — detalhes".
    pub fn label(&self) -> String {
        let label = format!("{}: {}", self.author, one_line(&self.text));
        match self.detail_text() {
            detail if detail.is_empty() => label,
            detail => format!("{label} — {detail}"),
        }
    }

    /// O comentário inteiro, para a caixa de leitura.
    pub fn reading_text(&self) -> String {
        let mut lines = vec![self.text.clone(), String::new(), self.author.clone()];
        let detail = self.detail_text();
        if !detail.is_empty() {
            lines.push(detail);
        }
        lines.join("\n")
    }

    /// O mesmo comentário com o texto de uma edição.
    pub fn with_text(&self, text: &str) -> Self {
        Self { text: text.to_owned(), ..self.clone() }
    }

    /// O mesmo comentário com a avaliação que o YouTube confirmou.
    pub fn rated(&self, liked: bool, disliked: bool) -> Self {
        Self { liked, disliked, ..self.clone() }
    }
}

/// De onde vêm os comentários: um vídeo ou um post de canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Video(String),
    Post { post_id: String, channel_id: String },
}

impl Source {
    fn fields(&self) -> Value {
        match self {
            Self::Video(media_url) => json!({ "media_url": media_url.trim() }),
            Self::Post { post_id, channel_id } => json!({ "post_id": post_id.trim(), "channel_id": channel_id.trim() }),
        }
    }

    /// O endereço que os comentários guardam, vazio nos posts.
    fn media_url(&self) -> &str {
        match self {
            Self::Video(media_url) => media_url.trim(),
            Self::Post { .. } => "",
        }
    }
}

/// Uma página de comentários.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentPage {
    pub comments: Vec<Comment>,
    pub has_more: bool,
    /// A conta pode escrever um comentário novo nesta lista.
    pub can_comment: bool,
}

/// Como pedir a lista: do começo ou de onde parou, e em que ordem.
#[derive(Debug, Clone, Copy, Default)]
pub struct Order<'a> {
    /// Os mais recentes primeiro, em vez dos principais.
    pub newest: bool,
    /// A conversa deste comentário vem na frente (a de uma notificação).
    pub linked: &'a str,
}

fn read_page(answer: &Value, media_url: &str) -> CommentPage {
    let entries = answer.get("entries").and_then(Value::as_array).into_iter().flatten();
    CommentPage {
        comments: entries.filter_map(|entry| Comment::from_entry(entry, media_url)).collect(),
        has_more: flag(answer, "has_more"),
        can_comment: flag(answer, "can_comment"),
    }
}

fn require_youtubejs(access: &Access) -> Result<(), String> {
    if access.youtubejs {
        Ok(())
    } else {
        Err(tr("Os posts dos canais precisam do YouTube.js, ativado em Preferências > Recursos adicionais."))
    }
}

/// A página dos comentários de `source`, de `start` em diante.
pub fn page(source: &Source, start: usize, count: usize, order: Order, access: &Access) -> Result<CommentPage, String> {
    let mut fields = source.fields();
    fields["start"] = json!(start);
    fields["count"] = json!(count);
    fields["sort"] = json!(if order.newest { "newest" } else { "" });
    let media_url = source.media_url();
    if let Source::Post { .. } = source {
        require_youtubejs(access)?;
        return access.call("post_comments", fields).map(|answer| read_page(&answer, media_url));
    }
    fields["linked_comment"] = json!(order.linked.trim());
    if access.youtubejs {
        match access.call("comments", fields.clone()) {
            Ok(answer) => return Ok(read_page(&answer, media_url)),
            Err(error) => eprintln!("O YouTube.js não trouxe os comentários: {error}"),
        }
        if access.account.is_some() {
            // A conta pode ser recusada onde o visitante passa: os comentários vêm só para ler.
            match access.call_anonymous("comments", fields) {
                Ok(answer) => return Ok(read_page(&answer, media_url)),
                Err(error) => eprintln!("O YouTube.js não trouxe os comentários; usando o yt-dlp: {error}"),
            }
        }
    }
    if start > 0 {
        // O yt-dlp não continua de onde parou: o primeiro lote é tudo o que ele mostra.
        return Ok(CommentPage::default());
    }
    page_from_yt_dlp(media_url)
}

fn page_from_yt_dlp(media_url: &str) -> Result<CommentPage, String> {
    let limit = format!("youtube:max_comments={YT_DLP_LIMIT},{YT_DLP_LIMIT},0,0;comment_sort=top");
    let arguments = [
        "--no-playlist",
        "--ignore-no-formats-error",
        "--write-comments",
        "--extractor-args",
        &limit,
        "--socket-timeout",
        "30",
        "--",
        media_url,
    ];
    let answer = youtube::run(&arguments).map_err(|error| match error.to_string() {
        detail if detail.is_empty() => tr("O yt-dlp não conseguiu trazer os comentários."),
        detail => detail,
    })?;
    Ok(from_yt_dlp(&answer, media_url))
}

/// Só os comentários principais do que o yt-dlp devolveu.
pub fn from_yt_dlp(answer: &Value, media_url: &str) -> CommentPage {
    let entries = answer.get("comments").and_then(Value::as_array).into_iter().flatten();
    let main = entries.filter(|entry| {
        let parent = text(entry, "parent");
        parent.is_empty() || parent == "root"
    });
    CommentPage {
        comments: main.filter_map(|entry| Comment::from_entry(entry, media_url)).collect(),
        ..CommentPage::default()
    }
}

/// As respostas a `comment`; só o YouTube.js as traz.
pub fn replies(comment: &Comment, start: usize, count: usize, access: &Access) -> Result<CommentPage, String> {
    if !access.youtubejs {
        return Err(tr(
            "As respostas dos comentários precisam do YouTube.js, ativado em Preferências > Recursos adicionais.",
        ));
    }
    let fields = json!({ "media_url": comment.media_url, "comment_id": comment.id, "start": start, "count": count });
    access.call("comment_replies", fields).map(|answer| read_page(&answer, &comment.media_url))
}

/// O texto de um comentário, uma resposta ou uma edição: vazio não vale.
pub fn clean_text(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() { Err(tr("O comentário está vazio.")) } else { Ok(text.to_owned()) }
}

/// Publica um comentário novo no vídeo ou no post.
pub fn write(source: &Source, text: &str, access: &Access) -> Result<(), String> {
    let mut fields = source.fields();
    fields["text"] = json!(clean_text(text)?);
    access.call("create_comment", fields).map(drop)
}

fn act(comment: &Comment, operation: &str, text: &str, access: &Access) -> Result<Value, String> {
    let fields = json!({ "comment_id": comment.id.trim(), "operation": operation, "text": text });
    access.call("comment_action", fields)
}

pub fn reply(comment: &Comment, text: &str, access: &Access) -> Result<(), String> {
    act(comment, "reply", &clean_text(text)?, access).map(drop)
}

/// Troca o texto de um comentário da conta; devolve o comentário com o texto novo.
pub fn edit(comment: &Comment, text: &str, access: &Access) -> Result<Comment, String> {
    let text = clean_text(text)?;
    act(comment, "edit", &text, access)?;
    Ok(comment.with_text(&text))
}

pub fn delete(comment: &Comment, access: &Access) -> Result<(), String> {
    act(comment, "delete", "", access).map(drop)
}

/// Uma avaliação de comentário.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Like,
    Unlike,
    Dislike,
    Undislike,
}

impl Rating {
    fn operation(self) -> &'static str {
        match self {
            Self::Like => "like",
            Self::Unlike => "unlike",
            Self::Dislike => "dislike",
            Self::Undislike => "undislike",
        }
    }

    /// O que se diz depois de feita.
    pub fn done_message(self) -> String {
        match self {
            Self::Like => tr("Comentário curtido."),
            Self::Unlike => tr("Curtida removida."),
            Self::Dislike => tr("Comentário marcado com não gostei."),
            Self::Undislike => tr("Não gostei removido."),
        }
    }

    /// Se a pessoa passa a ter curtido ou não gostado.
    pub fn is_positive(self) -> bool {
        matches!(self, Self::Like | Self::Dislike)
    }
}

/// As avaliações que cabem agora no comentário, com o texto de cada uma.
pub fn rating_operations(comment: &Comment) -> Vec<(Rating, String)> {
    if !comment.can_rate {
        return Vec::new();
    }
    let like = if comment.liked {
        (Rating::Unlike, tr("Remover a curtida"))
    } else {
        (Rating::Like, tr("Curtir o comentário"))
    };
    let dislike = if comment.disliked {
        (Rating::Undislike, tr("Remover o não gostei"))
    } else {
        (Rating::Dislike, tr("Não gostei do comentário"))
    };
    vec![like, dislike]
}

/// Avalia o comentário e o devolve como o YouTube o deixou.
pub fn rate(comment: &Comment, rating: Rating, access: &Access) -> Result<Comment, String> {
    let answer = act(comment, rating.operation(), "", access)?;
    Ok(comment.rated(flag(&answer, "liked"), flag(&answer, "disliked")))
}

pub fn view_title(media_title: &str) -> String {
    match media_title.trim() {
        "" => tr("Comentários"),
        title => tr!("Comentários de {title}", title = title),
    }
}

/// O título de uma lista de comentários quando ela está pelos mais recentes.
pub fn newest_title(title: &str) -> String {
    tr!("{title}, mais recentes primeiro", title = title)
}

pub fn replies_title(comment: &Comment) -> String {
    tr!("Respostas a {author}", author = comment.author)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yt_request::Locale;

    fn entry(index: u32, extra: Value) -> Value {
        let mut entry = json!({ "id": format!("c{index}"), "author": format!("@pessoa{index}"), "text": format!("Comentário {index}") });
        for (key, value) in extra.as_object().into_iter().flatten() {
            entry[key] = value.clone();
        }
        entry
    }

    const URL: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

    #[test]
    fn the_row_shows_author_text_and_details() {
        let comment = Comment::from_entry(
            &entry(
                1,
                json!({ "text": "Linha um\n\nlinha dois", "likes": "12 mil", "published": "há 1 ano", "reply_count": "9", "has_replies": true, "pinned": true }),
            ),
            URL,
        )
        .unwrap();
        assert_eq!(
            comment.label(),
            "@pessoa1: Linha um linha dois — fixado · há 1 ano · 12 mil curtidas · 9 respostas"
        );
        assert!(comment.has_replies);
    }

    #[test]
    fn a_comment_without_replies_has_nothing_to_open() {
        let comment = Comment::from_entry(&entry(1, json!({ "likes": "0" })), URL).unwrap();
        assert!(!comment.has_replies);
        assert_eq!(comment.label(), "@pessoa1: Comentário 1");
    }

    #[test]
    fn entries_without_text_are_dropped() {
        assert!(Comment::from_entry(&json!({ "id": "c1", "text": " " }), URL).is_none());
        assert!(Comment::from_entry(&json!("texto"), URL).is_none());
        assert_eq!(
            Comment::from_entry(&json!({ "id": "c1", "text": "oi" }), URL).unwrap().author,
            "Autor desconhecido"
        );
    }

    #[test]
    fn the_reading_text_keeps_the_line_breaks() {
        let comment =
            Comment::from_entry(&entry(1, json!({ "text": "Linha um\nlinha dois", "published": "há 2 dias" })), URL)
                .unwrap();
        assert_eq!(comment.reading_text(), "Linha um\nlinha dois\n\n@pessoa1\nhá 2 dias");
    }

    #[test]
    fn the_account_marks_what_can_be_done() {
        let found = entry(
            1,
            json!({ "liked": true, "mine": true, "can_rate": true, "can_reply": true, "can_edit": true, "can_delete": true }),
        );
        let comment = Comment::from_entry(&found, URL).unwrap();
        assert!(comment.can_rate && comment.can_reply && comment.can_edit && comment.can_delete);
        assert_eq!(comment.label(), "@pessoa1: Comentário 1 — seu comentário · você curtiu");
        assert_eq!(comment.rated(false, true).label(), "@pessoa1: Comentário 1 — seu comentário · você não gostou");
    }

    #[test]
    fn a_page_reads_the_entries_and_what_the_account_may_do() {
        let answer = json!({ "entries": [entry(1, json!({})), { "id": "x", "text": "" }, entry(2, json!({}))], "has_more": true, "can_comment": true });
        let page = read_page(&answer, URL);
        assert_eq!(page.comments.iter().map(|comment| comment.id.as_str()).collect::<Vec<_>>(), ["c1", "c2"]);
        assert!(page.has_more && page.can_comment);
        assert_eq!(page.comments[0].media_url, URL);
        assert_eq!(read_page(&json!({}), URL), CommentPage::default());
    }

    #[test]
    fn yt_dlp_brings_only_the_main_comments() {
        let data = json!({ "comments": [
            { "id": "c1", "author": "@a", "text": "Principal", "like_count": 3, "_time_text": "1 year ago", "parent": "root", "is_pinned": true },
            { "id": "c1.r", "author": "@b", "text": "Resposta", "parent": "c1" },
        ] });
        let page = from_yt_dlp(&data, URL);
        assert_eq!(page.comments.len(), 1);
        assert_eq!(page.comments[0].likes, "3");
        assert_eq!(page.comments[0].published, "1 year ago");
        assert!(page.comments[0].pinned);
        assert!(!page.has_more && !page.can_comment);
    }

    #[test]
    fn the_ratings_follow_the_state_of_the_comment() {
        let comment = Comment { can_rate: true, ..Comment::default() };
        let labels =
            |comment: &Comment| rating_operations(comment).into_iter().map(|(_, label)| label).collect::<Vec<_>>();
        assert_eq!(labels(&comment), ["Curtir o comentário", "Não gostei do comentário"]);
        assert_eq!(labels(&comment.rated(true, true)), ["Remover a curtida", "Remover o não gostei"]);
        assert!(rating_operations(&Comment::default()).is_empty());
        assert_eq!(rating_operations(&comment)[0].0, Rating::Like);
        assert_eq!(Rating::Unlike.done_message(), "Curtida removida.");
    }

    #[test]
    fn empty_text_is_refused_before_any_request() {
        assert_eq!(clean_text("  \n "), Err("O comentário está vazio.".to_owned()));
        assert_eq!(clean_text(" oi "), Ok("oi".to_owned()));
        let access = Access { youtubejs: true, locale: Locale::default(), account: None };
        let comment = Comment { id: "c1".into(), ..Comment::default() };
        assert_eq!(edit(&comment, "  ", &access), Err("O comentário está vazio.".to_owned()));
        assert_eq!(reply(&comment, "", &access), Err("O comentário está vazio.".to_owned()));
        assert_eq!(write(&Source::Video(URL.into()), "", &access), Err("O comentário está vazio.".to_owned()));
    }

    #[test]
    fn replies_and_post_comments_need_youtubejs() {
        let access = Access { youtubejs: false, locale: Locale::default(), account: None };
        let comment = Comment { id: "c1".into(), has_replies: true, ..Comment::default() };
        assert!(replies(&comment, 0, 20, &access).unwrap_err().contains("YouTube.js"));
        let post = Source::Post { post_id: "p".into(), channel_id: "UC".into() };
        assert!(page(&post, 0, 20, Order::default(), &access).unwrap_err().contains("YouTube.js"));
    }

    #[test]
    fn the_titles_are_written_for_each_list() {
        assert_eq!(view_title("Clipe"), "Comentários de Clipe");
        assert_eq!(view_title(" "), "Comentários");
        assert_eq!(newest_title("Comentários"), "Comentários, mais recentes primeiro");
        assert_eq!(replies_title(&Comment { author: "Ana".into(), ..Comment::default() }), "Respostas a Ana");
    }

    #[test]
    fn the_request_fields_name_the_video_or_the_post() {
        assert_eq!(Source::Video(format!(" {URL} ")).fields(), json!({ "media_url": URL }));
        let post = Source::Post { post_id: "Ug1".into(), channel_id: "UCx".into() };
        assert_eq!(post.fields(), json!({ "post_id": "Ug1", "channel_id": "UCx" }));
        assert_eq!(post.media_url(), "");
    }
}
