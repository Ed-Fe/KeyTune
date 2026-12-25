//! O painel com a letra da música atual, que acompanha o canto.

use std::rc::Rc;
use std::time::{Duration, Instant};

use keytune_core::i18n::tr;
use keytune_core::lrc::{self, Line};
use keytune_core::tr;
use keytune_net::lyrics::{self, HEADER_LINES, Lyrics};
use wxdragon::prelude::*;

use crate::app::{App, Notice, post};

/// O artista e a música de um nome como "Ana - Canção.mp3".
fn split_name(name: &str) -> (String, String) {
    let is_file = keytune_core::media::is_media(name);
    let name = if is_file { keytune_core::paths::file_stem(name) } else { name };
    match name.split_once(" - ") {
        // "03 - Canção": o número da faixa não é um artista.
        Some((artist, title)) if !artist.trim().chars().all(|c| c.is_ascii_digit() || c == '.') => {
            (artist.trim().to_owned(), title.trim().to_owned())
        }
        Some((_, title)) => (String::new(), title.trim().to_owned()),
        None => (String::new(), name.trim().to_owned()),
    }
}

/// Os controles do painel, ao lado das abas.
#[derive(Clone, Copy)]
pub struct Panels {
    panel: Panel,
    text: TextCtrl,
    current: StaticText,
    read_line: CheckBox,
    copy: Button,
    /// A caixa ao lado do tempo, que abre e fecha o painel.
    switch: CheckBox,
}

/// A letra que está no painel.
#[derive(Default)]
pub struct Shown {
    /// A mídia e o nome com que a letra foi pedida.
    track: Option<(String, String)>,
    lines: Vec<Line>,
    /// O verso já mostrado. `None` por fora: nenhum ainda.
    at: Option<Option<usize>>,
    asked: bool,
    /// O pedido mais novo. Uma resposta antiga é descartada.
    ticket: u64,
    /// Depois de uma falha de rede, só tenta de novo a partir daqui.
    retry_at: Option<Instant>,
    /// Se o foco estava na lista quando o painel abriu.
    from_list: bool,
}

/// O verso aparece um pouco antes, para a fala começar junto com o canto.
const LEAD_MS: i64 = 200;
const RETRY: Duration = Duration::from_secs(30);

pub fn build_switch(parent: &Panel) -> CheckBox {
    let switch = CheckBox::builder(parent).with_label(&tr("Letras")).build();
    switch.set_accessibility_label(&tr("Painel de letras"));
    switch.on_toggled(|_| {
        if let Some(app) = crate::app::current() {
            app.toggle_lyrics();
        }
    });
    switch
}

pub fn build(parent: &Panel, switch: CheckBox) -> Panels {
    let panel = Panel::builder(parent).build();
    panel.set_name(&tr("Painel de letras"));
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&panel).with_label(&tr("Letra da música")).build();
    let text = TextCtrl::builder(&panel)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    // Vem depois do campo de propósito: um texto logo antes dele viraria o nome
    // dele no Windows, e este muda a cada verso.
    let current = StaticText::builder(&panel).with_label(&line_text(&[], None)).build();
    let read_line = CheckBox::builder(&panel).with_label(&tr("Ler a &linha atual")).build();
    let help = tr("Com a letra sincronizada, o leitor de tela fala cada linha quando ela começa.");
    read_line.set_tooltip(&help);
    read_line.set_accessibility_description(&help);
    let copy = Button::builder(&panel).with_label(&tr("&Copiar letra completa")).build();
    let side = SizerFlag::All | SizerFlag::Expand;
    sizer.add(&caption, 0, side, 6);
    sizer.add(&text, 1, side, 6);
    sizer.add(&current, 0, side, 6);
    sizer.add(&read_line, 0, side, 6);
    sizer.add(&copy, 0, side, 6);
    panel.set_sizer(sizer, true);
    panel.show(false);
    read_line.on_toggled(move |_| {
        if let Some(app) = crate::app::current() {
            app.set_setting("lyrics_read_current_line", read_line.get_value());
        }
    });
    copy.on_click(move |_| {
        if let Some(app) = crate::app::current() {
            app.copy_lyrics(&text.get_value(), "Letra completa copiada.");
        }
    });
    Panels { panel, text, current, read_line, copy, switch }
}

impl Panels {
    pub fn panel(&self) -> Panel {
        self.panel
    }
}

fn line_text(lines: &[Line], at: Option<usize>) -> String {
    match at.and_then(|at| lines.get(at)) {
        _ if lines.is_empty() => tr("Linha atual: esta letra não acompanha a música."),
        None => tr("Linha atual: a letra ainda não começou."),
        Some(line) if line.text.is_empty() => tr("Linha atual: trecho sem letra."),
        Some(line) => tr!("Linha atual: {line}", line = line.text),
    }
}

impl App {
    /// Abre o painel com o foco na letra, ou fecha e volta para onde se estava.
    pub fn toggle_lyrics(self: &Rc<Self>) {
        let ui = self.ui.lyrics;
        let open = !ui.panel.is_shown();
        let page = self.page(self.visible_tab());
        if open {
            let from_list = page.is_some_and(|page| page.list.has_focus());
            {
                let mut shown = self.lyrics.borrow_mut();
                shown.from_list = from_list;
                // Reabrir o painel tenta de novo na hora o que falhou por falta de rede.
                if shown.retry_at.take().is_some() {
                    shown.asked = false;
                }
                shown.at = None;
            }
            ui.read_line.set_value(self.state.borrow().settings.bool("lyrics_read_current_line"));
            self.refresh_lyrics();
            self.follow_lyrics(false);
        }
        ui.panel.show(open);
        ui.switch.set_value(open);
        self.ui.root.layout();
        if open {
            ui.text.set_focus();
        } else if let Some(page) = page {
            if self.lyrics.borrow().from_list { page.list.set_focus() } else { page.surface.set_focus() }
        }
    }

    /// Busca a letra se a mídia mudou desde a última busca.
    fn refresh_lyrics(self: &Rc<Self>) {
        let (player, name) = {
            let state = self.state.borrow();
            (state.player(), state.playing().current_label().unwrap_or_default().to_owned())
        };
        // Numa rádio, quem diz a música é a própria transmissão.
        let name = if player.stream_title.is_empty() { name } else { player.stream_title };
        let track = player.path.map(|path| (path, name.clone()));
        {
            let shown = self.lyrics.borrow();
            let waiting = shown.retry_at.is_some_and(|at| Instant::now() < at);
            if shown.track == track && (waiting || shown.retry_at.is_none()) && shown.asked {
                return;
            }
        }
        // Sem a duração viria a letra de outra versão: espera a mídia abrir.
        if player.loading && track.is_some() {
            let is_new = {
                let mut shown = self.lyrics.borrow_mut();
                let is_new = shown.track != track;
                if is_new {
                    shown.ticket += 1;
                    shown.track = track;
                    shown.retry_at = None;
                }
                shown.asked = false;
                is_new
            };
            if is_new {
                self.ui.lyrics.text.set_accessibility_label(&tr!("Letra da música {info}", info = name));
                self.put_lyrics(&tr("Buscando letra..."), Vec::new());
            }
            return;
        }
        let ticket = {
            let mut shown = self.lyrics.borrow_mut();
            shown.ticket += 1;
            shown.asked = true;
            shown.track = track.clone();
            shown.retry_at = None;
            shown.ticket
        };
        if track.is_none() {
            return self.put_lyrics(&tr("Nenhuma mídia carregada."), Vec::new());
        }
        let (artist, title) = split_name(&name);
        if title.is_empty() {
            return self.put_lyrics(&tr("Informações da faixa incompletas para buscar a letra."), Vec::new());
        }
        self.ui.lyrics.text.set_accessibility_label(&tr!("Letra da música {info}", info = name));
        self.put_lyrics(&tr("Buscando letra..."), Vec::new());
        let duration = player.duration_ms.unwrap_or(0);
        let query = format!("{artist} {title}").trim().to_owned();
        // A busca passa para o YouTube Music quando o LRCLIB não tem a letra: a tela mostra a espera.
        let work = move || {
            lyrics::find_with_progress(&artist, &title, duration, || {
                post(move |app| {
                    if app.lyrics.borrow().ticket == ticket {
                        app.put_lyrics(&tr("Buscando letra no YouTube Music..."), Vec::new());
                    }
                });
            })
        };
        self.in_background("letra", work, move |app, found| {
            // Outra mídia começou: a letra não é mais a dela.
            if app.lyrics.borrow().ticket != ticket {
                return;
            }
            let (text, lines) = match found {
                Ok(Some(Lyrics::Text(text, lines))) => (text, lines),
                Ok(Some(Lyrics::Instrumental)) => {
                    (tr("Segundo o LRCLIB, esta faixa é instrumental: não tem letra."), Vec::new())
                }
                Ok(None) => {
                    (tr!("Letra não encontrada em nenhum banco de dados para: {query}", query = query), Vec::new())
                }
                Err(_) => {
                    app.lyrics.borrow_mut().retry_at = Some(Instant::now() + RETRY);
                    let text = tr!("Sem conexão para buscar a letra de: {query}. O KeyTune tenta de novo quando você reabrir o painel de letras.", query = query);
                    (text, Vec::new())
                }
            };
            app.put_lyrics(&text, lines);
            app.follow_lyrics(false);
        });
    }

    fn put_lyrics(&self, text: &str, lines: Vec<Line>) {
        let ui = self.ui.lyrics;
        ui.text.change_value(text);
        ui.text.set_insertion_point(0);
        ui.current.set_label(&line_text(&lines, None));
        let mut shown = self.lyrics.borrow_mut();
        shown.lines = lines;
        shown.at = None;
    }

    /// Chamada algumas vezes por segundo; com o painel fechado não faz nada.
    pub fn tick_lyrics(self: &Rc<Self>) {
        if self.ui.lyrics.panel.is_shown() {
            self.refresh_lyrics();
            self.follow_lyrics(true);
        }
    }

    /// Mostra o verso de agora e, se for pedido, lê.
    fn follow_lyrics(&self, speak: bool) {
        let Some(position) = self.state.borrow().player().position_ms else { return };
        let ui = self.ui.lyrics;
        let (at, line) = {
            let mut shown = self.lyrics.borrow_mut();
            let at = lrc::line_at(&shown.lines, position + LEAD_MS);
            if shown.lines.is_empty() || shown.at == Some(at) {
                return;
            }
            shown.at = Some(at);
            ui.current.set_label(&line_text(&shown.lines, at));
            (at.unwrap_or(0), at.map(|at| shown.lines[at].text.clone()).unwrap_or_default())
        };
        // Com a pessoa lendo linha a linha, o cursor é dela.
        if !ui.text.has_focus() || !speak {
            // O texto começa pelo cabeçalho de origem, e os versos só depois dele.
            let start = ui.text.xy_to_position(0, (HEADER_LINES + at) as i64);
            if start >= 0 {
                ui.text.set_insertion_point(start);
            }
        }
        if speak && !line.is_empty() && self.state.borrow().settings.bool("lyrics_read_current_line") {
            self.announce(line, Notice::Answer);
        }
    }

    fn copy_lyrics(&self, text: &str, done: &str) {
        if self.lyrics.borrow().track.is_some() && !text.is_empty() && Clipboard::get().set_text(text) {
            self.announce(tr(done), Notice::Confirmations);
        } else {
            self.announce(tr("Não há letra para copiar."), Notice::Errors);
        }
    }

    /// As teclas com o foco no painel. `None` deixa o resto do programa decidir.
    pub fn on_lyrics_key(self: &Rc<Self>, shortcut: &str) -> Option<bool> {
        let ui = self.ui.lyrics;
        let (text, check, copy) = (ui.text.has_focus(), ui.read_line.has_focus(), ui.copy.has_focus());
        if !(text || check || copy) {
            return None;
        }
        match shortcut {
            "Escape" => self.toggle_lyrics(),
            "Ctrl+C" if text => {
                let part = ui.text.get_string_selection();
                if part.is_empty() {
                    self.copy_lyrics(&ui.text.get_value(), "Letra copiada.");
                } else {
                    self.copy_lyrics(&part, "Trecho da letra copiado.");
                }
            }
            // No fim da letra, a seta segue para os controles de baixo.
            "Down" if text && ui.text.get_insertion_point() >= ui.text.get_last_position() => ui.read_line.set_focus(),
            "Down" if check => ui.copy.set_focus(),
            "Up" if copy => ui.read_line.set_focus(),
            "Up" if check => {
                ui.text.set_focus();
                ui.text.set_insertion_point_end();
            }
            "Tab" | "Shift+Tab" | "Ctrl+A" | "Ctrl+Left" | "Ctrl+Right" | "Ctrl+Home" | "Ctrl+End" => {
                return Some(false);
            }
            _ => return None,
        }
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::split_name;

    #[test]
    fn splits_artist_and_title() {
        let split = |name| split_name(name);
        assert_eq!(split("Ana - Canção.mp3"), ("Ana".into(), "Canção".into()));
        assert_eq!(split("03 - Canção.flac"), (String::new(), "Canção".into()));
        assert_eq!(split("Canção vol. 2"), (String::new(), "Canção vol. 2".into()));
    }
}
