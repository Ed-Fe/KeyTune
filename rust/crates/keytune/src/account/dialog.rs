//! A janela "Conectar ao YouTube", uma só, como na versão em Python: os três modos de
//! conexão numa caixa de opções, um painel para cada modo, o botão que explica como
//! exportar os cookies e os botões Conectar e Cancelar.
//!
//! Aqui fica só a janela e a conferência do que a pessoa pediu; a conexão em si, que
//! usa a rede e o navegador, roda fora da thread da tela, em `account.rs`.

use keytune_core::i18n::tr;
use keytune_net::youtube;
use wxdragon::prelude::*;

use crate::dialogs;

/// Os modos de conexão, na ordem da caixa de opções: o manual vem primeiro por ser o que dura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Manual,
    SignIn,
    Browser,
}

/// Cada modo e o texto dele, com a tecla de atalho.
const MODES: [(Mode, &str); 3] = [
    (Mode::Manual, "&Informar manualmente (arquivo ou texto)"),
    (Mode::SignIn, "Entrar pelo navegador do &KeyTune"),
    (Mode::Browser, "&Exportar do navegador instalado"),
];

/// O que se diz quando não há texto nem arquivo que sirva.
pub const NO_DATA: &str = "Cole os dados de conexão do navegador ou selecione um arquivo válido de browser.json, JSON de cookies ou cookies.txt.";
const HEADERS_LABEL: &str = "&Dados copiados do navegador (opcional):";
const FILE_LABEL: &str = "&Arquivo de conexão:";
const BROWSE: &str = "&Procurar...";
const STEPS_LABEL: &str = "Como &funciona";
const BROWSER_LABEL: &str = "&Navegador:";
const HELP_BUTTON: &str = "Co&mo exportar os cookies...";
const CONNECT: &str = "&Conectar";
/// Sem atalho: o C já é do Conectar, e Esc cancela.
const CANCEL: &str = "Cancelar";

/// Os textos da janela que têm tecla de atalho, para conferir que nenhuma se repete.
#[cfg(test)]
pub(crate) fn shortcut_texts() -> Vec<&'static str> {
    let modes = MODES.iter().map(|(_, text)| *text);
    modes.chain([HEADERS_LABEL, FILE_LABEL, BROWSE, STEPS_LABEL, BROWSER_LABEL, HELP_BUTTON, CONNECT, CANCEL]).collect()
}

/// O que a pessoa deixou na janela ao apertar Conectar.
pub struct Answer {
    pub mode: Mode,
    /// A posição do navegador escolhido na lista, se há um.
    pub browser: Option<usize>,
    /// O texto colado, sem os espaços das pontas.
    pub text: String,
    /// O caminho do arquivo de conexão, sem os espaços das pontas.
    pub file: String,
}

/// O que conectar, depois de conferir a resposta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Exporta os cookies do navegador instalado, pelo nome que o yt-dlp usa.
    Browser(&'static str),
    /// Abre o navegador do KeyTune para a pessoa entrar na conta.
    SignIn,
    /// Um texto colado, um arquivo, ou os dois: o arquivo, se existir, vale mais que o texto.
    Manual { text: String, file: String },
}

/// Confere o que a pessoa pediu, como o Python faz depois de fechar a janela. O problema vem
/// já na língua da pessoa, para mostrar numa caixa de aviso.
pub fn request(answer: &Answer) -> Result<Request, String> {
    match answer.mode {
        Mode::SignIn => Ok(Request::SignIn),
        Mode::Browser => match answer.browser.and_then(|index| youtube::BROWSERS.get(index)) {
            Some((browser, _)) => Ok(Request::Browser(browser)),
            None => Err(tr("Selecione um navegador na lista antes de conectar.")),
        },
        Mode::Manual if answer.text.is_empty() && answer.file.is_empty() => Err(tr(NO_DATA)),
        Mode::Manual => Ok(Request::Manual { text: answer.text.clone(), file: answer.file.clone() }),
    }
}

/// Os passos do login pelo navegador do KeyTune, um por linha no campo de leitura.
pub fn keytune_login_steps_text() -> String {
    tr("1. Ative Conectar. O KeyTune abre o Chrome, o Brave ou o Edge num perfil separado, já em music.youtube.com.\n\
        2. Entre na sua conta do YouTube nessa janela.\n\
        3. Feche a janela do navegador para concluir, com Alt+F4, por exemplo.\n\
        4. O KeyTune guarda só os cookies do YouTube, apaga o perfil e volta para a frente.\n\
        Se você fechar a janela sem entrar na conta, a conexão é cancelada.")
}

/// O que são os cookies, como exportá-los e por que a conexão cai; lido numa caixa de leitura.
pub fn cookie_export_help_text() -> String {
    [
        tr("O que o KeyTune precisa"),
        tr("O KeyTune não pede a sua senha do Google. Para abrir a sua biblioteca, ele usa os cookies do \
            YouTube: pequenos arquivos em que o navegador guarda o seu login. Conectar a conta é entregar ao \
            KeyTune uma cópia desses cookies, em um arquivo cookies.txt. Este texto explica como gerar esse \
            arquivo e por que o jeito de gerar importa."),
        tr("Como exportar cookies que duram"),
        tr("Use uma sessão que o navegador nunca mais vai abrir:\n\
            1. Instale no navegador uma extensão que exporta o cookies.txt e permita que ela funcione \
            em janelas anônimas.\n\
            2. Abra uma janela anônima e entre na sua conta em music.youtube.com.\n\
            3. Exporte os cookies com a extensão.\n\
            4. Feche a janela anônima sem abrir mais nada nela.\n\
            5. No KeyTune, escolha o arquivo exportado e ative Conectar."),
        tr("Isso costuma bastar. Se a conta cair mesmo assim, repita com um passo a mais, recomendado pelo \
            yt-dlp: depois de entrar na conta e antes de exportar, pressione Ctrl+L, digite \
            youtube.com/robots.txt e pressione Enter. Abre uma página só de texto; exporte os cookies com \
            ela aberta."),
        tr("Por que a conexão cai"),
        tr("Por segurança, o YouTube troca os cookies da conta com frequência enquanto você usa o site. \
            Quando o navegador recebe os cookies novos, os que o KeyTune guardou deixam de valer e a conta \
            aparece como desconectada. Não é defeito do KeyTune nem da sua conta."),
        tr("Entrar pelo navegador do KeyTune"),
        tr("Não precisa de extensão nem de arquivo. O KeyTune abre o Chrome, o Brave ou o Edge num perfil \
            separado, em music.youtube.com. Entre na sua conta e feche a janela do navegador para concluir. \
            O KeyTune guarda só os cookies do YouTube e apaga o perfil; como nenhum navegador volta a usar essa \
            sessão, a conexão dura como a de uma janela anônima, mas ainda pode cair quando o YouTube trocar \
            os cookies. Fechar a janela sem entrar na conta cancela a conexão. Funciona no Windows, onde a \
            exportação direta do Chrome, do Edge e do Brave costuma falhar."),
        tr("Exportar do navegador instalado"),
        tr("É mais rápido, mas copia a sessão normal do navegador. A conexão dura enquanto você não usar o \
            YouTube nesse navegador; depois os cookies são trocados e é preciso conectar de novo. Funciona \
            melhor com um navegador em que você não assiste YouTube. No Windows, Chrome, Edge e Brave \
            protegem os cookies e a exportação costuma falhar; prefira o Firefox ou use Entrar pelo \
            navegador do KeyTune."),
        tr("Mais de uma conta Google"),
        tr("Se a sessão tiver mais de uma conta Google, o KeyTune pergunta qual usar logo depois de conectar."),
        tr("O passo a passo completo está no manual, na seção Conectar a conta."),
    ]
    .join("\n\n")
}

/// Os tipos de arquivo da janela de procurar: os de autenticação primeiro.
fn wildcard() -> String {
    format!(
        "{}|*.json;*.txt|{}|*.json|{}|*.txt|{}|*.*",
        tr("Arquivos de autenticação (*.json;*.txt)"),
        tr("Arquivos JSON (*.json)"),
        tr("Arquivos de texto (*.txt)"),
        tr("Todos os arquivos"),
    )
}

/// Põe a ajuda e o nome acessível num controle.
fn describe(widget: &dyn WxWidget, name: &str, help: &str) {
    if !help.is_empty() {
        widget.set_tooltip(&tr(help));
        widget.set_accessibility_description(&tr(help));
    }
    widget.set_accessibility_label(&tr(name));
}

/// Os controles de um painel e o painel.
struct Pane {
    panel: Panel,
    sizer: BoxSizer,
}

impl Pane {
    fn new(dialog: &Dialog) -> Self {
        Self { panel: Panel::builder(dialog).build(), sizer: BoxSizer::builder(Orientation::Vertical).build() }
    }

    fn finish(&self, root: &BoxSizer) {
        self.panel.set_sizer(self.sizer, true);
        root.add(&self.panel, 1, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 12);
    }
}

/// O painel do modo manual: o texto colado, o arquivo e o aviso sobre os cookies.
fn manual_pane(dialog: &Dialog, root: &BoxSizer) -> (Pane, TextCtrl, TextCtrl) {
    let pane = Pane::new(dialog);
    let caption = StaticText::builder(&pane.panel).with_label(&tr(HEADERS_LABEL)).build();
    let headers = TextCtrl::builder(&pane.panel).with_style(TextCtrlStyle::MultiLine).build();
    describe(&headers, "Dados de conexão do YouTube Music", "");
    let row = BoxSizer::builder(Orientation::Horizontal).build();
    let file_caption = StaticText::builder(&pane.panel).with_label(&tr(FILE_LABEL)).build();
    let file = TextCtrl::builder(&pane.panel).build();
    describe(&file, "Caminho do arquivo de conexão", "");
    let browse = Button::builder(&pane.panel).with_label(&tr(BROWSE)).build();
    describe(
        &browse,
        "Procurar arquivo de conexão",
        "Abre a janela para escolher um arquivo de conexão exportado do navegador.",
    );
    let owner = *dialog;
    browse.on_click(move |_| {
        let title = tr("Procurar arquivo de conexão");
        if let Some(path) = dialogs::open_file(&owner, &title, &wildcard()) {
            file.set_value(&path);
        }
    });
    row.add(&file_caption, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, 8);
    row.add(&file, 1, SizerFlag::Expand | SizerFlag::Right, 8);
    row.add(&browse, 0, SizerFlag::AlignCenterVertical, 0);
    let warning = StaticText::builder(&pane.panel)
        .with_label(&tr("Para a conexão durar, exporte os cookies de uma janela anônima e feche-a em seguida."))
        .build();
    warning.wrap(700);
    warning.set_accessibility_label(&tr("Aviso sobre validade dos cookies do YouTube Music"));
    pane.sizer.add(&caption, 0, SizerFlag::Bottom, 4);
    pane.sizer.add(&headers, 1, SizerFlag::Expand | SizerFlag::Bottom, 8);
    pane.sizer.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::Bottom, 8);
    pane.sizer.add(&warning, 0, SizerFlag::Expand, 0);
    pane.finish(root);
    (pane, headers, file)
}

/// O painel do navegador do KeyTune: só os passos, num campo de leitura, para ler linha a linha
/// com as setas em vez de ouvir um parágrafo inteiro ao trocar de modo.
fn sign_in_pane(dialog: &Dialog, root: &BoxSizer) -> Pane {
    let pane = Pane::new(dialog);
    let caption = StaticText::builder(&pane.panel).with_label(&format!("{}:", tr(STEPS_LABEL))).build();
    let steps = TextCtrl::builder(&pane.panel)
        .with_value(&keytune_login_steps_text())
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
        .build();
    steps.set_accessibility_label(&tr(STEPS_LABEL).replace('&', ""));
    steps.set_insertion_point(0);
    pane.sizer.add(&caption, 0, SizerFlag::Bottom, 4);
    pane.sizer.add(&steps, 1, SizerFlag::Expand, 0);
    pane.finish(root);
    pane
}

/// O painel do navegador instalado: a lista de navegadores e o aviso de que os cookies caem.
fn browser_pane(dialog: &Dialog, root: &BoxSizer) -> (Pane, ListBox) {
    let pane = Pane::new(dialog);
    let caption = StaticText::builder(&pane.panel).with_label(&tr(BROWSER_LABEL)).build();
    let names: Vec<String> = youtube::BROWSERS.iter().map(|(_, name)| tr(name)).collect();
    let browsers = ListBox::builder(&pane.panel).with_choices(names).build();
    browsers.set_selection(0, true);
    describe(
        &browsers,
        "Navegador para exportar cookies do YouTube Music",
        "Selecione o navegador instalado do qual os cookies do YouTube Music serão exportados. \
         Certifique-se de estar logado em music.youtube.com nesse navegador.",
    );
    let hint = StaticText::builder(&pane.panel)
        .with_label(&tr("Estes cookies deixam de valer quando você volta a usar o YouTube nesse navegador. \
                         Feche o navegador antes de conectar."))
        .build();
    hint.wrap(700);
    pane.sizer.add(&caption, 0, SizerFlag::Bottom, 4);
    pane.sizer.add(&browsers, 1, SizerFlag::Expand | SizerFlag::Bottom, 8);
    pane.sizer.add(&hint, 0, SizerFlag::Expand, 0);
    pane.finish(root);
    (pane, browsers)
}

/// Mostra a janela. `None` se a pessoa desistir (Cancelar ou Esc).
pub fn ask(parent: &dyn WxWidget) -> Option<Answer> {
    let dialog = dialogs::new_dialog(parent, &tr("Conectar ao YouTube"), 780, 600);
    dialog.set_min_size(Size::new(640, 500));
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let intro = StaticText::builder(&dialog)
        .with_label(&tr("O KeyTune conecta a conta com os cookies do navegador em que você entrou no YouTube."))
        .build();
    intro.wrap(720);
    root.add(&intro, 0, SizerFlag::All | SizerFlag::Expand, 12);

    // A escolha do modo é a decisão principal: a caixa de opções é um grupo para o leitor de tela.
    let labels: Vec<String> = MODES.iter().map(|(_, text)| tr(text)).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let modes = RadioBox::builder(&dialog, &refs)
        .with_label(&tr("Modo de conexão"))
        .with_major_dimension(1)
        .with_style(RadioBoxStyle::SpecifyCols)
        .build();
    modes.set_selection(0);
    describe(
        &modes,
        "Modo de conexão com o YouTube Music",
        "Como entregar os cookies da conta ao KeyTune: por arquivo ou texto, entrando na conta \
         pelo navegador do KeyTune ou exportando de um navegador instalado.",
    );
    root.add(&modes, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 12);

    // A ordem em que os painéis entram é a dos modos.
    let (manual, headers, file) = manual_pane(&dialog, &root);
    let sign_in = sign_in_pane(&dialog, &root);
    let (browser, browsers) = browser_pane(&dialog, &root);
    let panels = [manual.panel, sign_in.panel, browser.panel];
    let show = move |mode: usize| {
        for (index, panel) in panels.iter().enumerate() {
            panel.show(index == mode);
        }
        dialog.layout();
    };
    show(0);
    modes.on_selected(move |_| show(usize::try_from(modes.get_selection()).unwrap_or(0)));

    let help = Button::builder(&dialog).with_label(&tr(HELP_BUTTON)).build();
    help.on_click(move |_| {
        let (title, label) = (tr("Como exportar os cookies"), tr("Instruções"));
        dialogs::read_text(&dialog, &title, &label, &cookie_export_help_text());
    });
    root.add(&help, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, 12);

    let row = BoxSizer::builder(Orientation::Horizontal).build();
    row.add_stretch_spacer(1);
    let connect = Button::builder(&dialog).with_id(ID_OK).with_label(&tr(CONNECT)).build();
    describe(&connect, "Conectar ao YouTube", "Conecta a conta do YouTube pelo modo escolhido.");
    let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr(CANCEL)).build();
    connect.set_default();
    connect.on_click(move |_| dialog.end_modal(ID_OK));
    cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));
    row.add(&connect, 0, SizerFlag::Left, 8);
    row.add(&cancel, 0, SizerFlag::Left, 8);
    root.add_sizer(&row, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom | SizerFlag::Expand, 12);

    dialog.set_sizer(root, true);
    dialog.set_affirmative_id(ID_OK);
    dialog.set_escape_id(ID_CANCEL);
    modes.set_focus();
    dialog.centre();
    let accepted = dialog.show_modal() == ID_OK;
    let answer = accepted.then(|| Answer {
        mode: usize::try_from(modes.get_selection())
            .ok()
            .and_then(|index| MODES.get(index))
            .map_or(Mode::Manual, |(mode, _)| *mode),
        browser: browsers.get_selection().map(|index| index as usize),
        text: headers.get_value().trim().to_owned(),
        file: file.get_value().trim().to_owned(),
    });
    dialog.destroy();
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(mode: Mode, browser: Option<usize>, text: &str, file: &str) -> Answer {
        Answer { mode, browser, text: text.into(), file: file.into() }
    }

    #[test]
    fn the_modes_come_in_the_python_order_with_their_shortcuts() {
        let texts: Vec<&str> = MODES.iter().map(|(_, text)| *text).collect();
        assert_eq!(
            texts,
            [
                "&Informar manualmente (arquivo ou texto)",
                "Entrar pelo navegador do &KeyTune",
                "&Exportar do navegador instalado"
            ]
        );
        let modes: Vec<Mode> = MODES.iter().map(|(mode, _)| *mode).collect();
        assert_eq!(modes, [Mode::Manual, Mode::SignIn, Mode::Browser]);
    }

    #[test]
    fn the_sign_in_mode_needs_nothing_else() {
        assert_eq!(request(&answer(Mode::SignIn, None, "", "")), Ok(Request::SignIn));
    }

    #[test]
    fn the_browser_mode_needs_a_browser_from_the_list() {
        let found = request(&answer(Mode::Browser, Some(0), "", ""));
        assert_eq!(found, Ok(Request::Browser(youtube::BROWSERS[0].0)));
        let last = youtube::BROWSERS.len() - 1;
        assert_eq!(
            request(&answer(Mode::Browser, Some(last), "", "")),
            Ok(Request::Browser(youtube::BROWSERS[last].0))
        );
        let problem = "Selecione um navegador na lista antes de conectar.";
        assert_eq!(request(&answer(Mode::Browser, None, "texto", "arquivo")), Err(problem.into()));
        assert_eq!(request(&answer(Mode::Browser, Some(99), "", "")), Err(problem.into()));
    }

    #[test]
    fn the_manual_mode_needs_text_or_a_file() {
        let problem = request(&answer(Mode::Manual, None, "", "")).unwrap_err();
        assert!(problem.starts_with("Cole os dados de conexão do navegador"), "{problem}");
        let text = request(&answer(Mode::Manual, None, "cookie", "")).unwrap();
        assert_eq!(text, Request::Manual { text: "cookie".into(), file: String::new() });
        let both = request(&answer(Mode::Manual, Some(2), "cookie", "C:/a/cookies.txt")).unwrap();
        assert_eq!(both, Request::Manual { text: "cookie".into(), file: "C:/a/cookies.txt".into() });
        assert!(request(&answer(Mode::Manual, None, "", "C:/a/cookies.txt")).is_ok());
    }

    #[test]
    fn the_help_text_has_every_paragraph_of_the_python_version() {
        let text = cookie_export_help_text();
        let paragraphs: Vec<&str> = text.split("\n\n").collect();
        assert_eq!(paragraphs.len(), 14);
        let titles = [0, 2, 5, 7, 9, 11];
        let found: Vec<&str> = titles.iter().map(|index| paragraphs[*index]).collect();
        assert_eq!(
            found,
            [
                "O que o KeyTune precisa",
                "Como exportar cookies que duram",
                "Por que a conexão cai",
                "Entrar pelo navegador do KeyTune",
                "Exportar do navegador instalado",
                "Mais de uma conta Google"
            ]
        );
        assert!(paragraphs[4].starts_with("Isso costuma bastar."));
        assert!(paragraphs[8].starts_with("Não precisa de extensão nem de arquivo."));
        assert_eq!(paragraphs[13], "O passo a passo completo está no manual, na seção Conectar a conta.");
    }

    #[test]
    fn the_sign_in_steps_are_one_per_line() {
        let steps = keytune_login_steps_text();
        let lines: Vec<&str> = steps.lines().collect();
        assert_eq!(lines.len(), 5);
        assert!(lines[0].starts_with("1. Ative Conectar."));
        assert_eq!(lines[4], "Se você fechar a janela sem entrar na conta, a conexão é cancelada.");
    }
}
