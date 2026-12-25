//! KeyTube: detalhes, comentários, posts, canal, transcrição, capítulos e faixas de áudio.
//!
//! Cada assunto tem a sua janela, aberta por cima do player e fechada com Esc. A rede
//! fica sempre fora da thread da tela, e a resposta de um pedido que já foi trocado por
//! outro é jogada fora.

mod about;
mod actions;
mod audio;
mod chapters;
mod details;
mod owner;
mod playing;
mod reading;
mod transcript;
mod window;

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::{fill, tr, trn};
use keytune_core::settings::Settings;
use keytune_core::tr;
use keytune_net::yt_request::{Access, Locale};
use wxdragon::prelude::WxWidget;

use crate::app::{App, Notice};
use crate::dialogs;
use crate::sounds::Sound;

pub use audio::choose_audio;
pub use chapters::choose_chapter;
pub use owner::{go_to_video, menu_text};

const TITLE: &str = "KeyTube";

/// Trata um comando desta parte. `false` se o comando não é dela.
pub fn run(app: &Rc<App>, command: &str) -> bool {
    match command {
        "media_details" => details::show_current(app),
        "media_comments" => window::show_current_comments(app),
        "media_transcript" => transcript::show_current(app),
        _ => return false,
    }
    true
}

/// Chamada uma vez, depois que a janela já responde às teclas.
pub fn start(_app: &Rc<App>) {}

/// Chamada ao fechar o programa, antes de o som ser solto.
pub fn stop(_app: &App) {}

/// O que um menu de vídeo do KeyTube oferece: o texto e o que fazer.
pub type VideoAction = (String, Box<dyn Fn(&Rc<App>)>);

/// As ações do menu de um vídeo do YouTube: comentários, detalhes, capítulos e transcrição.
pub fn video_actions(url: &str, title: &str) -> Vec<VideoAction> {
    let entry = |text: &str, open: fn(&Rc<App>, &str, &str)| -> VideoAction {
        let (url, title) = (url.to_owned(), title.to_owned());
        (tr(text), Box::new(move |app| open(app, &url, &title)))
    };
    vec![
        entry("Ver comentários", window::open_comments),
        entry("Ver detalhes", details::open),
        entry("Ver capítulos", chapters::open),
        entry("Ver transcrição", transcript::open),
    ]
}

/// Para quem mostra canais no KeyTube: a página "Sobre" do canal `channel_id`.
#[allow(dead_code)]
pub fn open_channel_about(app: &Rc<App>, channel_id: &str, channel: &str) {
    about::open(app, channel_id, channel);
}

/// Para quem mostra canais no KeyTube: os posts do canal `channel_id`, com votação nas enquetes.
#[allow(dead_code)]
pub fn open_channel_posts(app: &Rc<App>, channel_id: &str, channel: &str) {
    window::open_posts(app, channel_id, channel);
}

/// Para quem mostra notificações: os comentários do vídeo, com a conversa de `linked` na frente.
#[allow(dead_code)]
pub fn open_comments_linked(app: &Rc<App>, url: &str, title: &str, linked: &str) {
    window::open_comments_linked(app, url, title, linked);
}

/// As ações do menu de um item da playlist, se ele é um vídeo do YouTube: detalhes e comentários.
pub fn playlist_actions(app: &App, path: &str) -> Vec<VideoAction> {
    if youtube_video_id(path).is_none() {
        return Vec::new();
    }
    let title = {
        let state = app.state.borrow();
        let playlist = &state.tabs[app.playlist_tab()].playlist;
        playlist.index_of(path).and_then(|index| playlist.labels().get(index)).cloned().unwrap_or_default()
    };
    // As duas primeiras: "Ver comentários" e "Ver detalhes".
    video_actions(path, &title).into_iter().take(2).collect()
}

/// A mídia do YouTube que está tocando.
pub(crate) struct Media {
    pub url: String,
    pub title: String,
}

/// A mídia da playlist que toca, se for do YouTube.
pub(crate) fn current_media(app: &App) -> Option<Media> {
    let state = app.state.borrow();
    let playlist = state.playing();
    let url = playlist.current_path()?.trim().to_owned();
    youtube_video_id(&url)?;
    Some(Media { title: playlist.current_label().unwrap_or_default().to_owned(), url })
}

/// O idioma e a região do conteúdo, das preferências.
pub(crate) fn locale(settings: &Settings) -> Locale {
    Locale::new(
        settings.text("youtube_content_language"),
        settings.text("youtube_content_region"),
        keytune_core::i18n::language(),
    )
}

/// Como falar com o YouTube agora: com a conta, se houver uma conectada.
pub(crate) fn access(app: &App) -> Access {
    let (youtubejs, locale) = {
        let state = app.state.borrow();
        (state.settings.bool("youtube_music_use_youtubejs"), locale(&state.settings))
    };
    Access { youtubejs, locale, account: app.account() }
}

thread_local! {
    static LATEST: Cell<u64> = const { Cell::new(0) };
}

/// O número de um pedido que abre uma janela: só o último vale.
pub(crate) fn new_request() -> u64 {
    LATEST.with(|latest| {
        latest.set(latest.get() + 1);
        latest.get()
    })
}

pub(crate) fn is_latest(request: u64) -> bool {
    LATEST.with(|latest| latest.get() == request)
}

/// O texto de um aviso de erro: a frase e, abaixo, o motivo.
pub(crate) fn with_detail(message: &str, detail: &str) -> String {
    match detail.trim() {
        "" => message.to_owned(),
        detail => format!("{message}\n\n{}", tr!("Detalhes: {detail}", detail = detail)),
    }
}

/// Um erro desta parte: o som de falha e uma caixa com o motivo.
pub(crate) fn fail(app: &App, parent: &dyn WxWidget, message: &str, detail: &str) {
    app.play_sound(Sound::Failure);
    dialogs::warn(parent, TITLE, &with_detail(message, detail));
}

/// A conta é necessária: diz isso, sem sair da janela em que a pessoa está.
pub(crate) fn require_account(app: &App) -> bool {
    if app.account().is_some() {
        return true;
    }
    app.announce(tr("Conecte a conta do YouTube para fazer isto."), Notice::Errors);
    false
}

/// "Mais 25 itens. Total: 50."
pub(crate) fn more_text(new: usize, total: usize) -> String {
    match new {
        0 => tr("Fim da lista: não há mais itens."),
        new => {
            let text = trn("Mais {count} item. Total: {total}.", "Mais {count} itens. Total: {total}.", new as i64);
            fill(&text, &[("count", &new.to_string()), ("total", &total.to_string())])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_request_counts() {
        let first = new_request();
        assert!(is_latest(first));
        let second = new_request();
        assert!(!is_latest(first));
        assert!(is_latest(second));
    }

    #[test]
    fn errors_carry_their_reason() {
        assert_eq!(with_detail("Falhou.", ""), "Falhou.");
        assert_eq!(with_detail("Falhou.", "  "), "Falhou.");
        assert_eq!(with_detail("Falhou.", "sem rede"), "Falhou.\n\nDetalhes: sem rede");
    }

    #[test]
    fn counts_of_new_items() {
        assert_eq!(more_text(0, 10), "Fim da lista: não há mais itens.");
        assert_eq!(more_text(1, 11), "Mais 1 item. Total: 11.");
        assert_eq!(more_text(25, 50), "Mais 25 itens. Total: 50.");
    }
}
