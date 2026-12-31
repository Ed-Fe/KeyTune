//! A conta do YouTube na janela: conectar, desconectar, avaliar e pôr faixas
//! numa playlist. A rede e o navegador ficam sempre fora da thread da tela.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::feedback::Feedback;
use keytune_core::i18n::{fill, tr, trn};
use keytune_core::playlist::Direction;
use keytune_core::tr;
use keytune_net::account::Account;
use keytune_net::browser_login::{self, Cancel};
use keytune_net::http::Error;
use keytune_net::music::{self, Outcome, Rating};
use keytune_net::youtube;
use wxdragon::prelude::{MessageDialogStyle, WxWidget};

use crate::app::{App, Notice};
use crate::background::Release;
use crate::dialogs;
use crate::sounds::Sound;

pub(crate) mod dialog;

use dialog::Request;

const TITLE: &str = "KeyTube";
/// Por quanto tempo vale a avaliação lembrada, mesmo que o YouTube ainda não a mostre.
const JUST_RATED: Duration = Duration::from_secs(60);
const FEEDBACK_SYNC: Duration = Duration::from_secs(300);

/// Uma sessão conferida: o nome da conta e as outras contas Google dela.
struct Connected {
    account: Account,
    name: String,
    accounts: Vec<(u32, String)>,
}

fn connect(account: Account) -> Result<Connected, Error> {
    let name = music::check(&account)?;
    let accounts = music::session_accounts(&account);
    Ok(Connected { account, name, accounts })
}

fn save_feedback(feedback: &Feedback) {
    if let Err(error) = feedback.save() {
        log::warn!("Could not save the YouTube ratings: {error}");
    }
}

pub(crate) fn with_details(text: &str, error: &dyn std::fmt::Display) -> String {
    format!("{}\n\n{}", tr(text), tr!("Detalhes: {detail}", detail = error))
}

impl App {
    /// A conta em uso. O arquivo só é lido na primeira vez.
    pub fn account(&self) -> Option<Arc<Account>> {
        let mut known = self.account.borrow_mut();
        known.get_or_insert_with(|| Account::load(&self.storage).map(Arc::new)).clone()
    }

    pub fn connect_account(self: &Rc<Self>) {
        if self.signing_in.borrow().is_some() {
            let text = "O navegador do KeyTune já está aberto para você entrar na conta. Termine o login e feche a janela do navegador.";
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let Some(answer) = dialog::ask(&self.ui.frame) else {
            self.announce(tr("Conexão com o YouTube Music cancelada."), Notice::Errors);
            return;
        };
        match dialog::request(&answer) {
            Ok(Request::Manual { text, file }) => self.connect_by_hand(text, file),
            Ok(Request::SignIn) => self.connect_by_sign_in(),
            Ok(Request::Browser(browser)) => self.connect_from_browser(browser),
            Err(problem) => dialogs::message(&self.ui.frame, TITLE, &problem, MessageDialogStyle::IconInformation),
        }
    }

    /// Conecta com o texto colado ou com o arquivo, que vale mais se existir.
    fn connect_by_hand(self: &Rc<Self>, text: String, file: String) {
        self.announce(tr("Conectando a conta do YouTube..."), Notice::Progress);
        let work = move || {
            // Só aqui, fora da tela, se olha o disco: o arquivo que não existe deixa o texto valer.
            let text = if !file.is_empty() && std::path::Path::new(&file).is_file() {
                let bytes = std::fs::read(&file).map_err(|error| Error::Refused(error.to_string()))?;
                String::from_utf8_lossy(&bytes).into_owned()
            } else {
                text
            };
            if text.is_empty() {
                return Err(Error::Refused(tr(dialog::NO_DATA)));
            }
            Account::parse(&text).and_then(connect)
        };
        self.in_background("conta", work, |app, result| app.finish_connection(result));
    }

    /// Copia a sessão do navegador instalado, pelo nome que o yt-dlp dá a ele.
    fn connect_from_browser(self: &Rc<Self>, browser: &'static str) {
        self.announce(tr("Conectando a conta do YouTube..."), Notice::Progress);
        let work = move || youtube::account_from_browser(browser).and_then(connect);
        self.in_background("conta", work, |app, result| app.finish_connection(result));
    }

    fn connect_by_sign_in(self: &Rc<Self>) {
        let cancel = Cancel::default();
        self.signing_in.replace(Some(cancel.clone()));
        let text = "Abrindo o navegador. Entre na sua conta e feche a janela para concluir.";
        self.announce(tr(text), Notice::Progress);
        let work = move || {
            browser_login::clean_leftovers();
            browser_login::sign_in(&cancel)?.map(connect).transpose()
        };
        self.in_background("login", work, |app, result| {
            app.signing_in.replace(None);
            // O navegador estava na frente.
            app.ui.frame.raise();
            match result.transpose() {
                Some(result) => app.finish_connection(result),
                None => app.announce(tr("Conexão com o YouTube Music cancelada."), Notice::Errors),
            }
        });
    }

    fn finish_connection(self: &Rc<Self>, result: Result<Connected, Error>) {
        let connected = match result {
            Ok(connected) => connected,
            Err(error) => {
                let text = with_details("Não foi possível conectar a conta do YouTube.", &error);
                return dialogs::warn(&self.ui.frame, TITLE, &text);
            }
        };
        let Connected { mut account, mut name, accounts } = connected;
        if accounts.len() > 1 {
            let names: Vec<String> = accounts
                .iter()
                .map(
                    |(index, name)| {
                        if name.is_empty() { tr!("Conta {number}", number = index + 1) } else { name.clone() }
                    },
                )
                .collect();
            let current = accounts.iter().position(|(index, _)| *index == account.index()).unwrap_or(0);
            let label = tr("Esta sessão do navegador tem mais de uma conta Google. Qual delas o KeyTune deve usar?");
            let title = tr("Escolher a conta do YouTube");
            // Desistir aqui fica com a conta que já respondeu.
            if let Some(row) =
                dialogs::choose(&self.ui.frame, &title, &label, &names, current).filter(|row| *row != current)
            {
                account = account.with_index(accounts[row].0);
                name.clone_from(&names[row]);
            }
        }
        if let Err(error) = account.save(&self.storage) {
            let text = with_details("Não foi possível conectar a conta do YouTube.", &error);
            return dialogs::warn(&self.ui.frame, TITLE, &text);
        }
        if name.is_empty() {
            name = tr("Conta do YouTube Music");
        }
        let complete = account.has_login_info();
        self.account.replace(Some(Some(Arc::new(account))));
        self.feedback_synced.set(None);
        self.sync_feedback();
        self.refresh_youtube();
        self.announce(tr!("Conta do YouTube conectada: {name}.", name = name), Notice::Confirmations);
        if !complete {
            let text = "Atenção: os cookies não trazem o LOGIN_INFO. A biblioteca funciona, mas faixas que exigem a conta podem não tocar. Se isso acontecer, exporte todos os cookies de youtube.com em um arquivo cookies.txt e conecte de novo.";
            dialogs::warn(&self.ui.frame, TITLE, &tr(text));
        }
    }

    pub fn disconnect_account(self: &Rc<Self>) {
        if self.account().is_none() && !Account::is_saved(&self.storage) {
            self.announce(tr("Nenhuma conta do YouTube está conectada."), Notice::Errors);
            return;
        }
        let question = tr("Deseja remover a autenticação salva do YouTube neste computador?");
        if !dialogs::confirm(&self.ui.frame, TITLE, &question) {
            return;
        }
        if let Err(error) = Account::forget(&self.storage) {
            return dialogs::warn(&self.ui.frame, TITLE, &error.to_string());
        }
        self.account.replace(Some(None));
        self.forget_feedback_account();
        self.refresh_youtube();
        self.announce(tr("Conta do YouTube desconectada."), Notice::Confirmations);
    }

    /// Guarda os "não gostei" vistos: `true` é não gostei, `false` é curtida.
    pub(crate) fn record_feedback<'a>(&self, ratings: impl IntoIterator<Item = (&'a str, bool)>) {
        let mut feedback = Feedback::load(&self.storage);
        if feedback.record(ratings) {
            save_feedback(&feedback);
        }
    }

    fn forget_feedback_account(&self) {
        let mut feedback = Feedback::load(&self.storage);
        if feedback.clear_account() {
            save_feedback(&feedback);
        }
    }

    /// Traz da conta o que ela mostra de avaliações, no máximo uma vez a cada cinco minutos.
    pub(crate) fn sync_feedback(self: &Rc<Self>) {
        let Some(account) = self.account() else { return };
        if self.feedback_synced.get().is_some_and(|when| when.elapsed() < FEEDBACK_SYNC) {
            return;
        }
        self.feedback_synced.set(Some(Instant::now()));
        let work = move || (music::account_key(&account), music::seen_ratings(&account));
        self.in_background("avaliacoes", work, |app, (key, seen)| {
            let mut feedback = Feedback::load(&app.storage);
            let mut changed = false;
            match key {
                Ok(key) => changed |= feedback.set_account(&key),
                // Sem saber de quem são, não entram na lista de outra conta.
                Err(error) => return log::warn!("Could not identify the YouTube account: {error}"),
            }
            match seen {
                Ok(seen) => changed |= feedback.record(seen.iter().map(|(id, disliked)| (id.as_str(), *disliked))),
                Err(error) => log::warn!("Could not read the ratings of the YouTube account: {error}"),
            }
            if changed {
                save_feedback(&feedback);
            }
        });
    }

    /// A avaliação que esta sessão já fez para o vídeo, e se foi agora há pouco.
    pub(crate) fn known_rating(&self, id: &str) -> Option<(Rating, bool)> {
        self.ratings.borrow().get(id).map(|(known, when)| (*known, when.elapsed() < JUST_RATED))
    }

    /// Gostei ou não gostei, para o que está tocando.
    pub fn rate_on_youtube(self: &Rc<Self>, rating: Rating) {
        // A da playlist, e não a do player: ela já vale enquanto a faixa ainda carrega.
        let path = self.state.borrow().playing().current_path().map(str::to_owned);
        let Some(path) = path else {
            self.announce(tr("Nenhuma mídia está carregada para avaliar."), Notice::Errors);
            return;
        };
        let Some(id) = youtube_video_id(&path).map(str::to_owned) else {
            self.announce(tr("A mídia atual não veio do YouTube Music ou do YouTube."), Notice::Errors);
            return;
        };
        let Some(account) = self.account() else { return self.connect_account() };
        if self.is_rating.replace(true) {
            return;
        }
        let known = self.known_rating(&id);
        let rated = id.clone();
        let work = move || music::change_rating(&id, rating, known, &account);
        let release = Release::app(|app| app.is_rating.set(false));
        self.in_background("avaliar", work, move |app, done| {
            release.now();
            let outcome = match done {
                Ok(outcome) => outcome,
                Err(error) => {
                    app.play_sound(Sound::Failure);
                    let text = with_details("Não foi possível avaliar a mídia atual no YouTube.", &error);
                    return dialogs::warn(&app.ui.frame, TITLE, &text);
                }
            };
            let changed = outcome != Outcome::Already;
            let music = path.contains("music.youtube.com");
            app.record_feedback([(rated.as_str(), rating == Rating::Dislike)]);
            let text = match (rating, changed, path.contains("music.youtube.com")) {
                (Rating::Like, true, true) => "Mídia atual curtida no YouTube Music.",
                (Rating::Like, true, false) => "Mídia atual curtida no YouTube.",
                (Rating::Like, false, true) => "A mídia atual já está curtida no YouTube Music.",
                (Rating::Like, false, false) => "A mídia atual já está curtida no YouTube.",
                (Rating::Dislike, true, true) => "Mídia atual marcada como não gostei no YouTube Music.",
                (Rating::Dislike, true, false) => "Mídia atual marcada como não gostei no YouTube.",
                (Rating::Dislike, false, true) => "A mídia atual já está marcada como não gostei no YouTube Music.",
                (Rating::Dislike, false, false) => "A mídia atual já está marcada como não gostei no YouTube.",
            };
            let text = if let Outcome::Unchecked(reason) = &outcome {
                log::warn!("Rating sent without checking the previous one: {reason}");
                match (rating, music) {
                    (Rating::Like, true) => "Curtida enviada ao YouTube Music, mas não foi possível conferir se a música já estava curtida.",
                    (Rating::Like, false) => "Curtida enviada ao YouTube, mas não foi possível conferir se o vídeo já estava curtido.",
                    _ => text,
                }
            } else {
                text
            };
            if changed {
                app.ratings.borrow_mut().insert(rated, (rating, Instant::now()));
                app.play_sound(if rating == Rating::Like { Sound::Like } else { Sound::Unlike });
                app.refresh_liked();
            }
            app.announce(tr(text), Notice::Confirmations);
            let still_playing = app.state.borrow().playing().current_path() == Some(path.as_str());
            if rating == Rating::Dislike && still_playing {
                app.play_adjacent(Direction::Next);
            }
        });
    }

    pub fn add_current_to_youtube_playlist(self: &Rc<Self>) {
        let path = self.state.borrow().player().path;
        match path {
            Some(path) => self.add_to_youtube_playlist(&[path]),
            None => self.announce(tr("Nenhuma mídia está tocando para ser adicionada."), Notice::Errors),
        }
    }

    pub fn add_to_youtube_playlist(self: &Rc<Self>, paths: &[String]) {
        let mut seen = HashSet::new();
        let ids: Vec<String> = paths
            .iter()
            .filter_map(|path| youtube_video_id(path).map(str::to_owned))
            .filter(|id| seen.insert(id.clone()))
            .collect();
        if ids.is_empty() {
            self.announce(tr("A seleção não contém faixas do YouTube Music para adicionar."), Notice::Errors);
            return;
        }
        let Some(account) = self.account() else { return self.connect_account() };
        self.announce(tr("Carregando todas as playlists do YouTube Music."), Notice::Progress);
        let reader = account.clone();
        self.in_background(
            "playlists",
            move || music::all_playlists(&reader),
            move |app, found| {
                let playlists: Vec<music::Playlist> = match found {
                    Ok(found) => found.into_iter().filter(music::Playlist::is_editable).collect(),
                    Err(error) => {
                        let text = with_details("Não foi possível listar as playlists do YouTube Music.", &error);
                        return dialogs::warn(&app.ui.frame, "YouTube Music", &text);
                    }
                };
                let mut names = vec![tr("Criar nova playlist...")];
                names.extend(playlists.iter().map(|playlist| match playlist.detail.as_str() {
                    "" => playlist.title.clone(),
                    detail => format!("{} — {detail}", playlist.title),
                }));
                let count = ids.len();
                let unit = tr(if count == 1 { "faixa" } else { "faixas" });
                let label = tr!("Selecione a playlist para adicionar {count} {label}:", count = count, label = unit);
                let title = tr("Playlists do YouTube Music");
                match dialogs::choose(&app.ui.frame, &title, &label, &names, 0) {
                    None => {}
                    Some(0) => app.create_youtube_playlist(account, ids),
                    Some(row) => app.send_to_youtube_playlist(account, ids, playlists[row - 1].clone(), &unit),
                }
            },
        );
    }

    fn send_to_youtube_playlist(
        self: &Rc<Self>,
        account: Arc<Account>,
        ids: Vec<String>,
        playlist: music::Playlist,
        unit: &str,
    ) {
        let title = playlist.title.clone();
        let text = "Adicionando {count} {label} à playlist {title}...";
        self.announce(tr!(text, count = ids.len(), label = unit, title = title), Notice::Progress);
        let work = move || music::add_to_playlist(&playlist.id, &ids, &account);
        self.in_background("playlists", work, move |app, added| match added {
            Ok(added) => {
                let text = trn(
                    "{count} faixa adicionada à playlist {title} no YouTube Music.",
                    "{count} faixas adicionadas à playlist {title} no YouTube Music.",
                    added as i64,
                );
                app.announce(fill(&text, &[("count", &added.to_string()), ("title", &title)]), Notice::Confirmations);
            }
            Err(error) => {
                let text = with_details("Não foi possível adicionar à playlist do YouTube Music.", &error);
                dialogs::warn(&app.ui.frame, "YouTube Music", &text);
            }
        });
    }

    /// Cria uma playlist privada com as faixas.
    fn create_youtube_playlist(self: &Rc<Self>, account: Arc<Account>, ids: Vec<String>) {
        // O nome e a privacidade são pedidos pelo módulo das playlists da conta.
        crate::yt_sponsor::playlists::create(self, account, ids);
    }
}
