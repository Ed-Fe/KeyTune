//! A conta do YouTube na janela: conectar, desconectar, avaliar e pôr faixas
//! numa playlist. A rede e o navegador ficam sempre fora da thread da tela.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use keytune_core::bookmarks::youtube_video_id;
use keytune_core::i18n::{fill, tr, trn};
use keytune_core::playlist::Direction;
use keytune_core::tr;
use keytune_net::account::Account;
use keytune_net::browser_login::{self, Cancel};
use keytune_net::http::Error;
use keytune_net::music::{self, Rating};
use keytune_net::youtube;
use wxdragon::prelude::WxWidget;

use crate::app::{App, Notice};
use crate::dialogs::{self, ListAnswer, LongText};
use crate::sounds::Sound;

const TITLE: &str = "KeyTube";
/// Por quanto tempo vale a avaliação lembrada, mesmo que o YouTube ainda não a mostre.
const JUST_RATED: Duration = Duration::from_secs(60);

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

fn with_details(text: &str, error: &dyn std::fmt::Display) -> String {
    format!("{}\n\n{}", tr(text), tr!("Detalhes: {detail}", detail = error))
}

fn help_text() -> String {
    [
        tr("O que o KeyTune precisa"),
        tr("O KeyTune não pede a sua senha do Google. Para abrir a sua biblioteca, ele usa os cookies do YouTube: pequenos arquivos em que o navegador guarda o seu login. Conectar a conta é entregar ao KeyTune uma cópia desses cookies, em um arquivo cookies.txt. Este texto explica como gerar esse arquivo e por que o jeito de gerar importa."),
        tr("Como exportar cookies que duram"),
        tr("Use uma sessão que o navegador nunca mais vai abrir:\n1. Instale no navegador uma extensão que exporta o cookies.txt e permita que ela funcione em janelas anônimas.\n2. Abra uma janela anônima e entre na sua conta em music.youtube.com.\n3. Exporte os cookies com a extensão.\n4. Feche a janela anônima sem abrir mais nada nela.\n5. No KeyTune, escolha o arquivo exportado e ative Conectar."),
        tr("Entrar pelo navegador do KeyTune"),
        tr("1. Ative Conectar. O KeyTune abre o Chrome, o Brave ou o Edge num perfil separado, já em music.youtube.com.\n2. Entre na sua conta do YouTube nessa janela.\n3. Feche a janela do navegador para concluir, com Alt+F4, por exemplo.\n4. O KeyTune guarda só os cookies do YouTube, apaga o perfil e volta para a frente.\nSe você fechar a janela sem entrar na conta, a conexão é cancelada."),
        tr("Por que a conexão cai"),
        tr("Por segurança, o YouTube troca os cookies da conta com frequência enquanto você usa o site. Quando o navegador recebe os cookies novos, os que o KeyTune guardou deixam de valer e a conta aparece como desconectada. Não é defeito do KeyTune nem da sua conta."),
    ]
    .join("\n\n")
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
        let modes = [
            "&Informar manualmente (arquivo ou texto)",
            "Entrar pelo navegador do &KeyTune",
            "&Exportar do navegador instalado",
        ]
        .map(|mode| tr(mode).replace('&', ""));
        let help = [tr("Co&mo exportar os cookies...")];
        let title = tr("Conectar ao YouTube");
        let mut selected = 0;
        loop {
            match dialogs::list(&self.ui.frame, &title, &tr("Modo de conexão"), &modes, selected, &help) {
                ListAnswer::Chosen(0) => self.connect_by_hand(),
                ListAnswer::Chosen(1) => self.connect_by_sign_in(),
                ListAnswer::Chosen(_) => self.connect_from_browser(),
                ListAnswer::Action(_, row) => {
                    selected = row.unwrap_or(0);
                    let (title, label) = (tr("Como exportar os cookies"), tr("Instruções"));
                    dialogs::read_text(&self.ui.frame, &title, &label, &help_text());
                    continue;
                }
                ListAnswer::Cancelled => self.announce(tr("Conexão com o YouTube Music cancelada."), Notice::Errors),
            }
            return;
        }
    }

    fn connect_by_hand(self: &Rc<Self>) {
        let label = tr("&Dados copiados do navegador (opcional):");
        let answer = dialogs::ask_long_text(
            &self.ui.frame,
            &tr("Conectar ao YouTube"),
            &label,
            &tr("&Conectar"),
            &tr("&Procurar..."),
        );
        let text = match answer {
            LongText::Cancelled => {
                self.announce(tr("Conexão com o YouTube Music cancelada."), Notice::Errors);
                return;
            }
            LongText::Typed(text) => Ok(text),
            LongText::Extra => {
                let wildcard = format!(
                    "{}|*.json;*.txt|{}|*.*",
                    tr("Arquivos de autenticação (*.json;*.txt)"),
                    tr("Todos os arquivos")
                );
                let title = tr("Procurar arquivo de conexão");
                match dialogs::open_file(&self.ui.frame, &title, &wildcard) {
                    Some(path) => Err(path),
                    None => return,
                }
            }
        };
        self.announce(tr("Conectando a conta do YouTube..."), Notice::Progress);
        let work = move || {
            let text = match text {
                Ok(text) => text,
                Err(path) => {
                    let bytes = std::fs::read(path).map_err(|error| Error::Refused(error.to_string()))?;
                    String::from_utf8_lossy(&bytes).into_owned()
                }
            };
            Account::parse(&text).and_then(connect)
        };
        self.in_background("conta", work, |app, result| app.finish_connection(result));
    }

    fn connect_from_browser(self: &Rc<Self>) {
        let names: Vec<String> = youtube::BROWSERS.iter().map(|(_, name)| tr(name)).collect();
        let (title, label) = (tr("Conectar ao YouTube"), tr("&Navegador:"));
        let Some(row) = dialogs::choose(&self.ui.frame, &title, &label, &names, 0) else {
            self.announce(tr("Conexão com o YouTube Music cancelada."), Notice::Errors);
            return;
        };
        self.announce(tr("Conectando a conta do YouTube..."), Notice::Progress);
        let browser = youtube::BROWSERS[row].0;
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
        self.refresh_youtube();
        self.announce(tr("Conta do YouTube desconectada."), Notice::Confirmations);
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
        let known = self.ratings.borrow().get(&id).map(|(known, when)| (*known, when.elapsed() < JUST_RATED));
        let rated = id.clone();
        let work = move || music::change_rating(&id, rating, known, &account);
        self.in_background("avaliar", work, move |app, done| {
            app.is_rating.set(false);
            let changed = match done {
                Ok(changed) => changed,
                Err(error) => {
                    app.play_sound(Sound::Failure);
                    let text = with_details("Não foi possível avaliar a mídia atual no YouTube.", &error);
                    return dialogs::warn(&app.ui.frame, TITLE, &text);
                }
            };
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
        let title = tr("Criar playlist do YouTube Music");
        let Some(name) = dialogs::ask_text(&self.ui.frame, &title, &tr("&Nome da playlist:"), "") else { return };
        let name = name.trim().to_owned();
        if name.is_empty() {
            self.announce(tr("Informe um nome para a nova playlist."), Notice::Errors);
            return;
        }
        self.announce(tr!("Criando a playlist \"{name}\" no YouTube Music...", name = name), Notice::Progress);
        let (count, wanted) = (ids.len(), name.clone());
        let work = move || music::create_playlist(&wanted, &ids, &account);
        self.in_background("playlists", work, move |app, created| match created {
            Ok(()) => {
                let text = trn(
                    "Playlist \"{name}\" ({privacy}) criada no YouTube Music com {count} faixa.",
                    "Playlist \"{name}\" ({privacy}) criada no YouTube Music com {count} faixas.",
                    count as i64,
                );
                let fields = [("name", name.as_str()), ("privacy", &tr("privada")), ("count", &count.to_string())];
                app.announce(fill(&text, &fields), Notice::Confirmations);
            }
            Err(error) => {
                let text = with_details("Não foi possível criar a playlist no YouTube Music.", &error);
                dialogs::warn(&app.ui.frame, "YouTube Music", &text);
            }
        });
    }
}
