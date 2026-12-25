//! O que só as rádios fazem na lista: cadastrar no diretório, ver os detalhes,
//! abrir o site e favoritar a que está tocando (`frames/radio/actions.py` e
//! `frames/radio/directory.py` do Python).

use std::cell::Cell;
use std::rc::Rc;

use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_net::radio::Station;
use keytune_net::radio_directory::{self, Outcome, Status, Submission};
use keytune_net::radio_languages::describe_station_languages;

use wxdragon::prelude::*;
use wxdragon::utils::{BrowserLaunchFlags, launch_default_browser};

use super::{Item, Local, Screen};
use crate::app::{App, Notice};
use crate::background::Release;
use crate::{dialogs, radio_dialogs};

/// Um item do menu de ações da lista: o texto, se vale agora e o que faz.
pub(super) type Command = Box<dyn Fn(&Rc<App>, &Rc<Screen>)>;

thread_local! {
    /// Um cadastro no diretório em andamento: só um de cada vez.
    static SENDING: Cell<bool> = const { Cell::new(false) };
}

/// O que dizer do resultado, e a categoria do aviso.
fn outcome_message(submission: &Submission, outcome: &Outcome) -> (String, Notice) {
    match outcome.status {
        Status::Added => (tr!("{name} foi adicionada ao diretório.", name = submission.name), Notice::Confirmations),
        Status::Duplicate if outcome.existing_name.is_empty() => {
            (tr("Este endereço já está no diretório."), Notice::Errors)
        }
        Status::Duplicate => {
            (tr!("Este endereço já está no diretório, na rádio {name}.", name = outcome.existing_name), Notice::Errors)
        }
        Status::Rejected if outcome.message.is_empty() => (tr("O diretório não aceitou o cadastro."), Notice::Errors),
        Status::Rejected => {
            (tr!("O diretório não aceitou o cadastro: {detail}", detail = outcome.message), Notice::Errors)
        }
        Status::Uncertain => {
            let text =
                "Não dá para saber se o cadastro de {name} foi gravado. Procure a rádio antes de tentar de novo.";
            (tr!(text, name = submission.name), Notice::Errors)
        }
        Status::CheckFailed => {
            let text = "Não foi possível verificar se este endereço já está no diretório. Nada foi enviado.";
            (tr(text), Notice::Errors)
        }
    }
}

/// O que dizer dos detalhes de uma rádio: uma linha por dado que existe.
fn details_text(station: &Station) -> String {
    let count = |count: i64| if count > 0 { count.to_string() } else { String::new() };
    let line = |template: &str, value: &str| (!value.is_empty()).then(|| tr(template).replace("{value}", value));
    let lines = [
        line("Nome: {value}", &station.name),
        line("País: {value}", &station.country),
        line("Estado ou região: {value}", &station.state),
        line("Idioma: {value}", &describe_station_languages(&station.language)),
        line("Gêneros: {value}", &station.tags.join(", ")),
        line("Qualidade: {value}", &station.quality()),
        line("Votos: {value}", &count(station.votes)),
        line("Ouvintes nas últimas 24 horas: {value}", &count(station.click_count)),
        line("Site: {value}", &station.homepage),
        line("Stream: {value}", &station.stream_url),
    ];
    lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// Os dois botões do cadastro, logo abaixo da busca: o manual e o do diretório.
pub(super) fn add_buttons(panel: &Panel, sizer: &BoxSizer) -> (Button, Button) {
    let button = |label: &str, name: &str, help: &str| {
        let button = Button::builder(panel).with_label(&tr(label)).build();
        button.set_accessibility_label(&tr(name));
        button.set_accessibility_description(&tr(help));
        button.set_tooltip(&tr(help));
        button
    };
    let manual = button(
        "Adicionar rádio &manualmente...",
        "Adicionar rádio manualmente",
        "Cadastra pelo nome e pelo endereço do stream uma rádio que não está no diretório, e a leva às favoritas.",
    );
    let directory = button(
        "Adicionar rádio ao &diretório...",
        "Adicionar rádio ao diretório",
        "Publica a rádio no diretório do Radio Browser.",
    );
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add(&manual, 0, SizerFlag::Right, 8);
    row.add(&directory, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&row, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);
    (manual, directory)
}

/// A dica de teclas, no fim da aba.
pub(super) fn add_help(panel: &Panel, sizer: &BoxSizer) {
    let text = tr(
        "Enter entra no item ou toca a rádio; Shift+Enter adiciona sem tocar. Ctrl+D favorita. Seta para a direita mostra o que há dentro e Backspace volta. Descer além do último item carrega mais. Shift+F10 abre as ações.",
    );
    let help = StaticText::builder(panel).with_label(&text).build();
    help.wrap(620);
    sizer.add(&help, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 10);
}

pub(super) fn wire_buttons(app: &Rc<App>, screen: &Rc<Screen>, (manual, directory): (Button, Button)) {
    let (this, shown) = (app.clone(), screen.clone());
    manual.on_click(move |_| this.add_station_manually(&shown));
    let (this, shown) = (app.clone(), screen.clone());
    directory.on_click(move |_| this.add_station_to_directory(&shown));
}

/// Os comandos que só as rádios têm no menu de ações.
pub(super) fn extend_menu(app: &Rc<App>, commands: &mut Vec<(String, bool, Command)>, local: &Local) {
    commands.push((
        tr("Adicionar rádio manualmente..."),
        true,
        Box::new(|app, screen| app.add_station_manually(screen)),
    ));
    commands.push((
        tr("Adicionar rádio ao &diretório..."),
        true,
        Box::new(|app, screen| app.add_station_to_directory(screen)),
    ));
    // A rádio que está tocando, esteja ou não na lista à vista.
    let current = app.current_station(local);
    let favorite = current.as_ref().is_some_and(|station| local.favorite_keys.contains(&station.key()));
    let text = if favorite {
        tr("Remover das favoritas a rádio que está tocando")
    } else {
        tr("Adicionar às favoritas a rádio que está tocando")
    };
    let toggle: Command = Box::new(move |app, screen| {
        if let Some(station) = &current {
            app.set_station_favorite(screen, station, !favorite);
        } else {
            app.announce(tr("Nenhuma rádio tocando agora."), Notice::Errors);
        }
    });
    commands.push((text, true, toggle));
}

impl App {
    /// A rádio que está na playlist ativa agora, ou `None`.
    pub(super) fn current_station(&self, local: &Local) -> Option<Station> {
        let state = self.state.borrow();
        let path = state.player().path?;
        let (stream, uuid) = path.split_once(keytune_net::radio::MARK)?;
        let found = local.favorites.iter().chain(&local.recent_stations).find(|known| known.media_path() == path);
        if let Some(station) = found {
            return Some(station.clone());
        }
        let stream = keytune_net::radio::stream_url(stream)?;
        let label = state.playing().current_label().unwrap_or(stream).to_owned();
        Some(Station {
            name: label,
            stream_url: stream.to_owned(),
            station_uuid: uuid.to_owned(),
            ..Station::default()
        })
    }

    /// "Adicionar rádio ao diretório...": o cadastro público no Radio Browser.
    pub(super) fn add_station_to_directory(self: &Rc<Self>, screen: &Rc<Screen>) {
        if SENDING.get() {
            self.announce(tr("O cadastro no diretório ainda está sendo enviado."), Notice::Errors);
            return;
        }
        let (country_code, _) = self.region();
        let items = self.selected_items(screen);
        let stations: Vec<Option<&Station>> =
            items.iter().map(|item| if let Item::Station(station) = item { Some(&**station) } else { None }).collect();
        let initial = radio_directory::initial(&country_code, &stations);
        self.directory_form(initial);
    }

    fn directory_form(self: &Rc<Self>, initial: Submission) {
        let Some(submission) = radio_dialogs::ask_directory_submission(&self.ui.frame, &initial) else { return };
        SENDING.set(true);
        self.announce(tr!("Enviando {name} ao diretório.", name = submission.name), Notice::Progress);
        let sent = submission.clone();
        let work = move || radio_directory::add_to_directory(&sent);
        let release = Release::new(|| SENDING.set(false));
        self.in_background("radio-diretorio", work, move |app, outcome| {
            release.now();
            let (text, notice) = outcome_message(&submission, &outcome);
            if matches!(outcome.status, Status::CheckFailed | Status::Rejected | Status::Uncertain) {
                // O formulário volta com o que foi digitado, para corrigir sem digitar tudo de novo.
                let question = tr!("{detail}\n\nVoltar ao formulário?", detail = text);
                if dialogs::confirm_no(&app.ui.frame, &tr("Cadastro no diretório"), &question) {
                    app.directory_form(submission);
                }
                return;
            }
            app.announce(text, notice);
        });
    }

    /// Cadastra pelo nome e pelo endereço uma rádio fora do diretório e a favorita.
    pub(super) fn add_station_manually(self: &Rc<Self>, screen: &Rc<Screen>) {
        let Some((name, address)) = radio_dialogs::ask_manual_station(&self.ui.frame) else { return };
        match Station::custom(&name, &address) {
            Some(station) => self.set_station_favorite(screen, &station, true),
            None => {
                let text = tr("Não foi possível reconhecer este endereço como um stream de rádio válido.");
                dialogs::warn(&self.ui.frame, &tr("Endereço inválido"), &text);
            }
        }
    }

    /// "Ver detalhes da rádio": a mesma caixa de leitura dos detalhes do KeyTube, com um botão para o site.
    pub(super) fn show_station_details(&self, station: &Station) {
        let title = tr!("Detalhes de {title}", title = station.name);
        let actions: Vec<String> = if station.homepage.is_empty() { Vec::new() } else { vec![tr("Abrir o &site")] };
        let text = details_text(station);
        let chosen = radio_dialogs::read_with_actions(&self.ui.frame, &title, &tr("Detalhes"), &text, &actions);
        if chosen.is_some() {
            self.open_station_homepage(station);
        }
    }

    /// O endereço vem do diretório: só um site http(s) vai para o navegador.
    pub(super) fn open_station_homepage(&self, station: &Station) {
        // O endereço vem do diretório, que qualquer um preenche: só um site http(s) vai ao navegador.
        let address = radio_directory::web_address(&station.homepage);
        if address.is_some_and(|address| launch_default_browser(&address, BrowserLaunchFlags::Default)) {
            self.announce(tr!("Abrindo o site de {name} no navegador.", name = station.name), Notice::Navigation);
        } else {
            self.announce(tr("Não foi possível abrir o site desta rádio."), Notice::Errors);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station() -> Station {
        Station {
            name: "Rio FM".into(),
            country: "Brazil".into(),
            language: "brazilian portuguese,english".into(),
            tags: vec!["rock".into(), "pop".into()],
            codec: "MP3".into(),
            bitrate: 128,
            votes: 12,
            click_count: 0,
            stream_url: "https://rio.example/live".into(),
            ..Station::default()
        }
    }

    #[test]
    fn the_details_have_one_line_per_known_value_with_readable_languages() {
        let lines: Vec<String> = details_text(&station()).lines().map(str::to_owned).collect();
        assert_eq!(
            lines,
            [
                "Nome: Rio FM",
                "País: Brazil",
                "Idioma: Português, Inglês",
                "Gêneros: rock, pop",
                "Qualidade: MP3 128 kbps",
                "Votos: 12",
                "Stream: https://rio.example/live",
            ]
        );
    }

    #[test]
    fn each_directory_result_has_its_own_message() {
        let submission = Submission { name: "Nova FM".into(), ..Submission::default() };
        let of = |status, message: &str, existing: &str| Outcome {
            status,
            message: message.into(),
            uuid: String::new(),
            existing_name: existing.into(),
        };
        let say = |outcome| outcome_message(&submission, &outcome);
        assert_eq!(
            say(of(Status::Added, "", "")),
            ("Nova FM foi adicionada ao diretório.".to_owned(), Notice::Confirmations)
        );
        assert_eq!(
            say(of(Status::Duplicate, "", "Já existe")).0,
            "Este endereço já está no diretório, na rádio Já existe."
        );
        assert_eq!(say(of(Status::Duplicate, "", "")).0, "Este endereço já está no diretório.");
        assert_eq!(say(of(Status::Rejected, "invalid url", "")).0, "O diretório não aceitou o cadastro: invalid url");
        assert_eq!(say(of(Status::Rejected, "", "")).0, "O diretório não aceitou o cadastro.");
        assert!(say(of(Status::Uncertain, "", "")).0.starts_with("Não dá para saber se o cadastro de Nova FM"));
        assert!(say(of(Status::CheckFailed, "", "")).0.ends_with("Nada foi enviado."));
        assert_eq!(say(of(Status::CheckFailed, "", "")).1, Notice::Errors);
    }
}
