import os

import wx

from ..i18n import _, ngettext
from ..reading_dialog import add_reading_field, show_reading_dialog
from .auth import SUPPORTED_BROWSERS

# Constantes de modo para o diálogo de autenticação
AUTH_MODE_BROWSER = "browser"
AUTH_MODE_MANUAL = "manual"
AUTH_MODE_KEYTUNE_LOGIN = "keytune_login"
# A ordem das opções do RadioBox: o modo manual vem primeiro por ser o que dura.
_AUTH_MODES = (AUTH_MODE_MANUAL, AUTH_MODE_KEYTUNE_LOGIN, AUTH_MODE_BROWSER)


def keytune_login_steps_text():
    """Os passos do login pelo navegador do KeyTune, um por linha no campo de leitura."""
    return _(
        "1. Ative Conectar. O KeyTune abre o Chrome, o Brave ou o Edge num perfil separado, já em "
        "music.youtube.com.\n"
        "2. Entre na sua conta do YouTube nessa janela.\n"
        "3. Feche a janela do navegador para concluir, com Alt+F4, por exemplo.\n"
        "4. O KeyTune guarda só os cookies do YouTube, apaga o perfil e volta para a frente.\n"
        "Se você fechar a janela sem entrar na conta, a conexão é cancelada."
    )


def cookie_export_help_text():
    """O que são os cookies, como exportá-los e por que a conexão cai; lido na caixa de leitura."""
    return "\n\n".join(
        (
            _("O que o KeyTune precisa"),
            _(
                "O KeyTune não pede a sua senha do Google. Para abrir a sua biblioteca, ele usa os cookies do "
                "YouTube: pequenos arquivos em que o navegador guarda o seu login. Conectar a conta é entregar ao "
                "KeyTune uma cópia desses cookies, em um arquivo cookies.txt. Este texto explica como gerar esse "
                "arquivo e por que o jeito de gerar importa."
            ),
            _("Como exportar cookies que duram"),
            _(
                "Use uma sessão que o navegador nunca mais vai abrir:\n"
                "1. Instale no navegador uma extensão que exporta o cookies.txt e permita que ela funcione "
                "em janelas anônimas.\n"
                "2. Abra uma janela anônima e entre na sua conta em music.youtube.com.\n"
                "3. Exporte os cookies com a extensão.\n"
                "4. Feche a janela anônima sem abrir mais nada nela.\n"
                "5. No KeyTune, escolha o arquivo exportado e ative Conectar."
            ),
            _(
                "Isso costuma bastar. Se a conta cair mesmo assim, repita com um passo a mais, recomendado pelo "
                "yt-dlp: depois de entrar na conta e antes de exportar, pressione Ctrl+L, digite "
                "youtube.com/robots.txt e pressione Enter. Abre uma página só de texto; exporte os cookies com "
                "ela aberta."
            ),
            _("Por que a conexão cai"),
            _(
                "Por segurança, o YouTube troca os cookies da conta com frequência enquanto você usa o site. "
                "Quando o navegador recebe os cookies novos, os que o KeyTune guardou deixam de valer e a conta "
                "aparece como desconectada. Não é defeito do KeyTune nem da sua conta."
            ),
            _("Entrar pelo navegador do KeyTune"),
            _(
                "Não precisa de extensão nem de arquivo. O KeyTune abre o Chrome, o Brave ou o Edge num perfil "
                "separado, em music.youtube.com. Entre na sua conta e feche a janela do navegador para concluir. "
                "O KeyTune guarda só os cookies do YouTube e apaga o perfil; como nenhum navegador volta a usar essa "
                "sessão, a conexão dura como a de uma janela anônima, mas ainda pode cair quando o YouTube trocar "
                "os cookies. Fechar a janela sem entrar na conta cancela a conexão. Funciona no Windows, onde a "
                "exportação direta do Chrome, do Edge e do Brave costuma falhar."
            ),
            _("Exportar do navegador instalado"),
            _(
                "É mais rápido, mas copia a sessão normal do navegador. A conexão dura enquanto você não usar o "
                "YouTube nesse navegador; depois os cookies são trocados e é preciso conectar de novo. Funciona "
                "melhor com um navegador em que você não assiste YouTube. No Windows, Chrome, Edge e Brave "
                "protegem os cookies e a exportação costuma falhar; prefira o Firefox ou use Entrar pelo "
                "navegador do KeyTune."
            ),
            _("Mais de uma conta Google"),
            _("Se a sessão tiver mais de uma conta Google, o KeyTune pergunta qual usar logo depois de conectar."),
            _("O passo a passo completo está no manual, na seção Conectar a conta."),
        )
    )


class YouTubeMusicBrowserAuthDialog(wx.Dialog):
    """Diálogo de conexão do YouTube Music com três modos:

    - **Manual** (padrão): cola texto ou seleciona um arquivo exportado.
    - **Navegador do KeyTune**: o KeyTune abre um navegador num perfil
      temporário para a pessoa entrar na conta e lê os cookies quando ela
      fecha a janela.
    - **Navegador**: seleciona na ListBox e exporta direto do perfil instalado.
    """

    def __init__(self, parent):
        super().__init__(
            parent,
            title=_("Conectar ao YouTube"),
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )
        self._auth_mode = AUTH_MODE_MANUAL
        self.SetMinSize((640, 500))
        self._build_ui()
        self.SetSize((780, 600))
        self.Layout()
        self.SetEscapeId(wx.ID_CANCEL)
        self.CentreOnParent()

    # ------------------------------------------------------------------
    # Construção da UI
    # ------------------------------------------------------------------

    def _build_ui(self):
        root_sizer = wx.BoxSizer(wx.VERTICAL)

        # Instrução geral no topo
        instructions = wx.StaticText(
            self,
            label=_("O KeyTune conecta a conta com os cookies do navegador em que você entrou no YouTube."),
        )
        instructions.Wrap(720)
        root_sizer.Add(instructions, 0, wx.ALL | wx.EXPAND, 12)

        # RadioBox de seleção de modo — principal ponto de decisão para o NVDA
        self.mode_radio = wx.RadioBox(
            self,
            label=_("Modo de conexão"),
            choices=[
                _("&Informar manualmente (arquivo ou texto)"),
                _("Entrar pelo navegador do &KeyTune"),
                _("&Exportar do navegador instalado"),
            ],
            majorDimension=1,
            style=wx.RA_SPECIFY_COLS,
        )
        self.mode_radio.SetSelection(0)
        self.mode_radio.SetName(_("Modo de conexão com o YouTube Music"))
        self.mode_radio.SetToolTip(
            _("Como entregar os cookies da conta ao KeyTune: por arquivo ou texto, entrando na conta "
              "pelo navegador do KeyTune ou exportando de um navegador instalado.")
        )
        root_sizer.Add(self.mode_radio, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)

        # ── Painel do modo "Navegador" ──────────────────────────────────
        self._browser_panel = wx.Panel(self)
        browser_sizer = wx.BoxSizer(wx.VERTICAL)

        browser_label = wx.StaticText(
            self._browser_panel,
            label=_("&Navegador:"),
        )
        browser_label.SetName(_("Lista de navegadores disponíveis"))

        browser_names = [label for _name, label in SUPPORTED_BROWSERS]
        self.browser_listbox = wx.ListBox(
            self._browser_panel,
            choices=browser_names,
            style=wx.LB_SINGLE,
        )
        self.browser_listbox.SetSelection(0)
        self.browser_listbox.SetName(_("Navegador para exportar cookies do YouTube Music"))
        self.browser_listbox.SetToolTip(
            _("Selecione o navegador instalado do qual os cookies do YouTube Music serão exportados. "
              "Certifique-se de estar logado em music.youtube.com nesse navegador.")
        )

        browser_hint = wx.StaticText(
            self._browser_panel,
            label=_(
                "Estes cookies deixam de valer quando você volta a usar o YouTube nesse navegador. "
                "Feche o navegador antes de conectar."
            ),
        )
        browser_hint.Wrap(700)

        browser_sizer.Add(browser_label, 0, wx.BOTTOM, 4)
        browser_sizer.Add(self.browser_listbox, 1, wx.EXPAND | wx.BOTTOM, 8)
        browser_sizer.Add(browser_hint, 0, wx.EXPAND)
        self._browser_panel.SetSizer(browser_sizer)

        # ── Painel do modo "Manual" ─────────────────────────────────────
        self._manual_panel = wx.Panel(self)
        manual_sizer = wx.BoxSizer(wx.VERTICAL)

        headers_label = wx.StaticText(
            self._manual_panel,
            label=_("&Dados copiados do navegador (opcional):"),
        )
        self.headers_value = wx.TextCtrl(
            self._manual_panel,
            style=wx.TE_MULTILINE,
        )
        self.headers_value.SetName(_("Dados de conexão do YouTube Music"))

        file_row = wx.BoxSizer(wx.HORIZONTAL)
        file_label = wx.StaticText(self._manual_panel, label=_("&Arquivo de conexão:"))
        self.browser_file_picker = wx.FilePickerCtrl(
            self._manual_panel,
            wildcard=(
                _("Arquivos de autenticação (*.json;*.txt)") + "|*.json;*.txt|"
                + _("Arquivos JSON (*.json)") + "|*.json|"
                + _("Arquivos de texto (*.txt)") + "|*.txt|"
                + _("Todos os arquivos") + "|*.*"
            ),
            style=wx.FLP_OPEN | wx.FLP_FILE_MUST_EXIST,
        )
        self._configure_file_picker_accessibility()
        file_row.Add(file_label, 0, wx.ALIGN_CENTER_VERTICAL | wx.RIGHT, 8)
        file_row.Add(self.browser_file_picker, 1, wx.EXPAND)

        rotation_warning = wx.StaticText(
            self._manual_panel,
            label=_("Para a conexão durar, exporte os cookies de uma janela anônima e feche-a em seguida."),
        )
        rotation_warning.Wrap(700)
        rotation_warning.SetName(_("Aviso sobre validade dos cookies do YouTube Music"))

        manual_sizer.Add(headers_label, 0, wx.BOTTOM, 4)
        manual_sizer.Add(self.headers_value, 1, wx.EXPAND | wx.BOTTOM, 8)
        manual_sizer.Add(file_row, 0, wx.EXPAND | wx.BOTTOM, 8)
        manual_sizer.Add(rotation_warning, 0, wx.EXPAND)
        self._manual_panel.SetSizer(manual_sizer)

        # ── Painel do modo "Navegador do KeyTune" ───────────────────────
        # Só os passos, num campo de leitura: lidos linha a linha com as setas,
        # sem virar um parágrafo falado inteiro ao trocar de modo.
        self._keytune_login_panel = wx.Panel(self)
        keytune_login_sizer = wx.BoxSizer(wx.VERTICAL)
        add_reading_field(
            self._keytune_login_panel,
            keytune_login_sizer,
            _("Como &funciona"),
            keytune_login_steps_text(),
            border=0,
        )
        self._keytune_login_panel.SetSizer(keytune_login_sizer)

        root_sizer.Add(self._browser_panel, 1, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)
        root_sizer.Add(self._manual_panel, 1, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)
        root_sizer.Add(self._keytune_login_panel, 1, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)

        help_button = wx.Button(self, label=_("Co&mo exportar os cookies..."))
        help_button.Bind(wx.EVT_BUTTON, self._on_show_export_help)
        root_sizer.Add(help_button, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM, 12)

        # Botões padrão
        button_sizer = self.CreateStdDialogButtonSizer(wx.OK | wx.CANCEL)
        # Use FindWindow (descendant-scoped) para não renomear botões de outros diálogos abertos.
        ok_button = self.FindWindow(wx.ID_OK)
        if ok_button is not None:
            ok_button.SetLabel(_("&Conectar"))
            ok_button.SetName(_("Conectar ao YouTube"))
            ok_button.SetToolTip(
                _("Conecta a conta do YouTube pelo modo escolhido.")
            )
        cancel_button = self.FindWindow(wx.ID_CANCEL)
        if cancel_button is not None:
            # Sem mnemônico: o C já é do Conectar, e Esc cancela.
            cancel_button.SetLabel(_("Cancelar"))

        if button_sizer is not None:
            root_sizer.Add(button_sizer, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.ALIGN_RIGHT, 12)

        self.SetSizer(root_sizer)

        # Estado inicial: modo manual, o primeiro da lista
        self._apply_mode(AUTH_MODE_MANUAL)

        # Ligação de eventos
        self.mode_radio.Bind(wx.EVT_RADIOBOX, self._on_mode_changed)

    def _configure_file_picker_accessibility(self):
        picker_text_ctrl = None
        try:
            picker_text_ctrl = self.browser_file_picker.GetTextCtrl()
        except Exception:
            picker_text_ctrl = None

        if isinstance(picker_text_ctrl, wx.TextCtrl):
            picker_text_ctrl.SetName(_("Caminho do arquivo de conexão"))

        picker_button = None
        try:
            picker_button = self.browser_file_picker.GetPickerCtrl()
        except Exception:
            picker_button = None

        if isinstance(picker_button, wx.Control):
            picker_button.SetLabel(_("&Procurar..."))
            picker_button.SetName(_("Procurar arquivo de conexão"))
            picker_button.SetToolTip(_("Abre a janela para escolher um arquivo de conexão exportado do navegador."))

    # ------------------------------------------------------------------
    # Lógica de alternância de modo
    # ------------------------------------------------------------------

    def _on_show_export_help(self, _event):
        """Lê o resumo de como exportar os cookies numa caixa de leitura."""
        show_reading_dialog(
            self,
            title=_("Como exportar os cookies"),
            label=_("Instruções"),
            text=cookie_export_help_text(),
        )

    def _on_mode_changed(self, _event):
        self._apply_mode(self.get_auth_mode())

    def _apply_mode(self, mode: str):
        self._auth_mode = mode
        self._browser_panel.Show(mode == AUTH_MODE_BROWSER)
        self._manual_panel.Show(mode == AUTH_MODE_MANUAL)
        self._keytune_login_panel.Show(mode == AUTH_MODE_KEYTUNE_LOGIN)
        self.Layout()

    # ------------------------------------------------------------------
    # Accessores públicos
    # ------------------------------------------------------------------

    def get_auth_mode(self) -> str:
        """Retorna ``AUTH_MODE_MANUAL``, ``AUTH_MODE_KEYTUNE_LOGIN`` ou ``AUTH_MODE_BROWSER``."""
        selection = self.mode_radio.GetSelection()
        if 0 <= selection < len(_AUTH_MODES):
            return _AUTH_MODES[selection]
        return self._auth_mode

    def get_selected_browser(self) -> str:
        """Retorna o identificador yt-dlp do navegador selecionado na ListBox.

        Retorna string vazia se nenhum navegador estiver selecionado.
        """
        index = self.browser_listbox.GetSelection()
        if index == wx.NOT_FOUND or index < 0 or index >= len(SUPPORTED_BROWSERS):
            return ""
        return SUPPORTED_BROWSERS[index][0]

    def get_headers_raw(self) -> str:
        """Retrocompatível: retorna o texto colado manualmente."""
        return self.headers_value.GetValue().strip()

    def get_browser_json_path(self) -> str:
        """Retrocompatível: retorna o caminho do arquivo selecionado."""
        path = self.browser_file_picker.GetPath().strip()
        if not path:
            try:
                path = self.browser_file_picker.GetTextCtrl().GetValue().strip()
            except Exception:
                path = ""
        return path if path and os.path.isfile(path) else ""


class YouTubeMusicCreatePlaylistDialog(wx.Dialog):
    """Collect a name and privacy level for a new YouTube Music playlist."""

    # (label, ytmusicapi privacy_status) in the order shown.  Private is first
    # so it is the default selection, matching YouTube Music's own default.
    _PRIVACY_CHOICES = (
        (_("Privada"), "PRIVATE"),
        (_("Não listada"), "UNLISTED"),
        (_("Pública"), "PUBLIC"),
    )

    def __init__(self, parent, *, default_name="", track_count=0):
        super().__init__(parent, title=_("Criar playlist do YouTube Music"))
        self._track_count = max(0, int(track_count or 0))
        self._playlist_name = ""
        self._privacy_status = "PRIVATE"
        self._build_ui(default_name=str(default_name or ""))
        self.Fit()
        self.SetMinSize(self.GetSize())
        self.Layout()
        self.SetEscapeId(wx.ID_CANCEL)
        self.CentreOnParent()

    def _build_ui(self, *, default_name):
        root_sizer = wx.BoxSizer(wx.VERTICAL)

        if self._track_count > 0:
            intro_text = ngettext(
                "A nova playlist será criada com {count} faixa da seleção atual.",
                "A nova playlist será criada com {count} faixas da seleção atual.",
                self._track_count,
            ).format(count=self._track_count)
        else:
            intro_text = _("Informe o nome e a privacidade da nova playlist.")
        intro = wx.StaticText(self, label=intro_text)
        intro.Wrap(440)

        name_label = wx.StaticText(self, label=_("&Nome da playlist:"))
        self.name_value = wx.TextCtrl(self, value=default_name, style=wx.TE_PROCESS_ENTER)
        self.name_value.SetName(_("Nome da nova playlist do YouTube Music"))
        self.name_value.Bind(wx.EVT_TEXT_ENTER, self._on_confirm)

        self.privacy_box = wx.RadioBox(
            self,
            label=_("Privacidade"),
            choices=[label for label, _status in self._PRIVACY_CHOICES],
            majorDimension=1,
            style=wx.RA_SPECIFY_COLS,
        )
        self.privacy_box.SetSelection(0)
        self.privacy_box.SetName(_("Privacidade da nova playlist do YouTube Music"))

        privacy_hint = wx.StaticText(
            self,
            label=_(
                "Privada: só você vê. Não listada: visível para quem tiver o link. "
                "Pública: aparece no seu perfil e pode surgir em buscas."
            ),
        )
        privacy_hint.Hide()
        self.privacy_box.SetToolTip(privacy_hint.GetLabel())

        button_sizer = self.CreateStdDialogButtonSizer(wx.OK | wx.CANCEL)
        # Descendant-scoped FindWindow so we don't rename wx.ID_OK buttons that
        # may exist in other open dialogs.
        ok_button = self.FindWindow(wx.ID_OK)
        if ok_button is not None:
            ok_button.SetLabel(_("&Criar"))
            ok_button.SetName(_("Criar playlist do YouTube Music"))
            ok_button.SetToolTip(_("Cria a playlist com o nome e a privacidade informados."))
            ok_button.Bind(wx.EVT_BUTTON, self._on_confirm)
        cancel_button = self.FindWindow(wx.ID_CANCEL)
        if cancel_button is not None:
            # Sem mnemônico: o C já é do Criar, e Esc cancela.
            cancel_button.SetLabel(_("Cancelar"))

        root_sizer.Add(intro, 0, wx.ALL | wx.EXPAND, 12)
        root_sizer.Add(name_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, 12)
        root_sizer.Add(self.name_value, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)
        root_sizer.Add(self.privacy_box, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)
        root_sizer.Add(privacy_hint, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)
        if button_sizer is not None:
            root_sizer.Add(button_sizer, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.ALIGN_RIGHT, 12)

        self.SetSizer(root_sizer)
        self.name_value.SetFocus()

    def _on_confirm(self, _event):
        name = str(self.name_value.GetValue() or "").strip()
        if not name:
            wx.MessageBox(
                _("Informe um nome para a nova playlist."),
                _("Criar playlist do YouTube Music"),
                wx.OK | wx.ICON_INFORMATION,
                self,
            )
            self.name_value.SetFocus()
            return

        selection = self.privacy_box.GetSelection()
        if not 0 <= selection < len(self._PRIVACY_CHOICES):
            selection = 0
        self._playlist_name = name
        self._privacy_status = self._PRIVACY_CHOICES[selection][1]
        self.EndModal(wx.ID_OK)

    def get_playlist_name(self):
        return self._playlist_name

    def get_privacy_status(self):
        return self._privacy_status


class YouTubeMusicJavascriptRuntimeDialog(wx.Dialog):
    ACTION_INSTALL_NODE = "install-node"
    ACTION_OPEN_NODE = "open-node"
    ACTION_OPEN_GUIDE = "open-guide"

    def __init__(self, parent, *, winget_available):
        super().__init__(
            parent,
            title=_("Runtime JavaScript do YouTube Music"),
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )
        self._winget_available = bool(winget_available)
        self._selected_action = ""
        self.SetMinSize((620, 420))
        self._build_ui()
        self.SetSize((760, 500))
        self.Layout()
        self.SetEscapeId(wx.ID_CANCEL)
        self.CentreOnParent()

    def _set_action(self, action):
        self._selected_action = str(action or "").strip()
        self.EndModal(wx.ID_OK)

    def _bind_action_button(self, button, action, *, help_text):
        button.SetName(button.GetLabelText())
        button.SetToolTip(help_text)
        button.Bind(wx.EVT_BUTTON, lambda _event: self._set_action(action))

    def _build_action_button(self, parent, *, label, action, help_text):
        button = wx.Button(parent, label=label)
        self._bind_action_button(button, action, help_text=help_text)
        return button

    def _build_ui(self):
        root_sizer = wx.BoxSizer(wx.VERTICAL)

        install_hint = (
            _("Os botões de instalação abrem o Windows Package Manager em uma janela separada. Dependendo da configuração do sistema, o Windows pode pedir confirmação.")
            if self._winget_available
            else _("O Windows Package Manager não está disponível nesta instalação. Use os botões abaixo para abrir os sites oficiais.")
        )
        primary_button_labels = {
            True: ((_("Instalar &Node.js"), self.ACTION_INSTALL_NODE),),
            False: ((_("Abrir site do &Node.js"), self.ACTION_OPEN_NODE),),
        }

        instructions = wx.StaticText(
            self,
            label=_(
                "Para abrir músicas e vídeos do YouTube com mais estabilidade, o player precisa de um "
                "runtime JavaScript.\n\n"
                "Sem ele, o YouTube pode bloquear a preparação do áudio ou do vídeo e a reprodução não começa.\n\n"
                "Recomendamos o Node.js 24+, utilizado pelo yt-dlp e pelo YouTube.js. "
                "O KeyTune pode manter uma cópia portátil automaticamente quando os recursos adicionais "
                "do YouTube Music estão ativados.\n\n"
            ).format() + f"{install_hint}\n\n" + _(
                "Depois da instalação, feche e abra o player novamente para que o novo runtime seja "
                "encontrado no PATH do sistema."
            ),
        )
        instructions.Wrap(720)
        instructions.SetName(_("Instruções sobre runtime JavaScript do YouTube Music"))

        note = wx.StaticText(
            self,
            label=_(
                "Se preferir entender o cenário técnico antes de instalar, abra a guia oficial do yt-dlp sobre EJS e desafios JavaScript."
            ),
        )
        note.Wrap(720)

        primary_button_row = wx.BoxSizer(wx.HORIZONTAL)
        for label, action in primary_button_labels[self._winget_available]:
            button = self._build_action_button(
                self,
                label=label,
                action=action,
                help_text=_("Executa a ação: {label}.").format(label=label),
            )
            primary_button_row.Add(button, 0, wx.RIGHT, 8)

        secondary_button_row = wx.BoxSizer(wx.HORIZONTAL)
        guide_button = self._build_action_button(
            self,
            label=_("Abrir guia do &yt-dlp"),
            action=self.ACTION_OPEN_GUIDE,
            help_text=_("Abre a documentação oficial do yt-dlp sobre o uso de runtimes JavaScript no YouTube."),
        )
        close_button = wx.Button(self, wx.ID_CANCEL, _("&Fechar"))
        close_button.SetName(_("Fechar"))
        close_button.SetToolTip(_("Fecha esta janela sem abrir instaladores nem sites."))
        secondary_button_row.Add(guide_button, 0, wx.RIGHT, 8)
        secondary_button_row.Add(close_button, 0)

        root_sizer.Add(instructions, 1, wx.ALL | wx.EXPAND, 12)
        root_sizer.Add(note, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 12)
        root_sizer.Add(primary_button_row, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM, 12)
        root_sizer.Add(secondary_button_row, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.ALIGN_RIGHT, 12)

        self.SetSizer(root_sizer)

    def get_selected_action(self):
        return self._selected_action
