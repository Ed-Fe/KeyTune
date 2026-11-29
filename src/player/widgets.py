"""Linhas de controles acessíveis reutilizadas pelos diálogos de download e conversão."""

from __future__ import annotations

import wx

from .accessibility import attach_named_accessible, strip_mnemonic
from .i18n import _

# Margem em volta de cada linha de um grupo.
ROW_BORDER = 4


def show_context_menu(parent, menu):
    """Mostra só as ações disponíveis e descarta o menu temporário."""
    def remove_unavailable(items_menu):
        has_action = False
        separator = None
        for item in items_menu.GetMenuItems():
            if item.IsSeparator():
                if has_action and separator is None:
                    separator = item
                else:
                    items_menu.DestroyItem(item)
                continue
            submenu = item.GetSubMenu()
            if not item.IsEnabled() or (submenu is not None and not remove_unavailable(submenu)):
                items_menu.DestroyItem(item)
                continue
            has_action = True
            separator = None
        if separator is not None:
            items_menu.DestroyItem(separator)
        return has_action

    try:
        if not remove_unavailable(menu):
            return False
        parent.PopupMenu(menu)
        return True
    finally:
        menu.Destroy()


class CheckList(wx.ListCtrl):
    """Lista de itens com caixa de marcação que o leitor de tela entende.

    A ``wx.CheckListBox`` desenha a caixa por conta própria e o Windows não expõe o
    estado dela; a lista nativa com caixas diz "marcado" ou "não marcado" sozinha, e
    `Espaço` fala só o novo estado. Os métodos seguem a ``CheckListBox``.
    """

    def __init__(self, parent, choices, size=wx.DefaultSize):
        super().__init__(
            parent,
            style=wx.LC_REPORT | wx.LC_NO_HEADER | wx.LC_SINGLE_SEL | wx.BORDER_THEME,
            size=size,
        )
        self.EnableCheckBoxes(True)
        self.InsertColumn(0, "")
        for index, label in enumerate(choices):
            self.InsertItem(index, label)
        self.Bind(wx.EVT_SIZE, self._fit_column)

    def _fit_column(self, event):
        event.Skip()
        width = self.GetClientSize().width
        if width > 0:
            self.SetColumnWidth(0, width)

    def IsChecked(self, index):
        return self.IsItemChecked(index)

    def Check(self, index, check=True):
        self.CheckItem(index, check)

    def GetSelection(self):
        return self.GetFirstSelected()

    def SetSelection(self, index):
        self.Select(index)
        self.Focus(index)


def create_group(parent, label):
    """Grupo com moldura; devolve ``(caixa, sizer)``.

    Os controles do grupo são criados com a *caixa* como pai: só assim o leitor
    de tela anuncia o nome do grupo ao entrar nele. Com a caixa apenas ao lado
    dos controles, ela é só um desenho na tela.
    """
    box = wx.StaticBox(parent, label=label)
    return box, wx.StaticBoxSizer(box, wx.VERTICAL)


def describe_control(control, name, help_text):
    """Dá ao controle um nome e a ajuda como descrição acessível.

    O tooltip só aparece com o mouse; a descrição chega ao leitor de tela junto
    com o controle, sem virar um texto solto lido ao abrir o diálogo.
    """
    control.SetName(name)
    control.SetToolTip(help_text)
    control.SetHelpText(help_text)
    attach_named_accessible(control, name=name, description=help_text)


def add_labeled_row(sizer, label, control):
    """Põe o rótulo e o controle na mesma linha: o rótulo à esquerda, o controle à direita."""
    row = wx.BoxSizer(wx.HORIZONTAL)
    row.Add(label, 1, wx.ALIGN_CENTER_VERTICAL | wx.RIGHT, 8)
    row.Add(control, 0, wx.ALIGN_CENTER_VERTICAL)
    sizer.Add(row, 0, wx.ALL | wx.EXPAND, ROW_BORDER)


def equalize_row_controls(root, max_width=360):
    """Deixa as listas e os campos numéricos sob *root* com a mesma largura.

    Vale a do mais largo, até *max_width* (em pixels independentes de escala),
    para a coluna da direita ficar uniforme.
    """
    controls = []

    def collect(window):
        for child in window.GetChildren():
            if isinstance(child, (wx.Choice, wx.SpinCtrl)):
                controls.append(child)
            else:
                collect(child)

    collect(root)
    if not controls:
        return
    width = min(max(control.GetBestSize().width for control in controls), root.FromDIP(max_width))
    for control in controls:
        control.SetMinSize((width, -1))


def add_choice_row(parent, sizer, label_text, help_text, labels):
    """Rótulo visível e lista de opções numa linha; a ajuda, curta, vai como descrição acessível.

    Um texto de ajuda visível seria lido por inteiro pelo leitor de tela ao abrir o
    diálogo, antes de qualquer controle.
    """
    # O "&" do rótulo marca o atalho Alt+letra; o nome acessível vai sem ele.
    name = strip_mnemonic(label_text)
    label = wx.StaticText(parent, label=f"{label_text}:")
    choice = wx.Choice(parent, choices=labels, name=name)
    describe_control(choice, name, help_text)
    add_labeled_row(sizer, label, choice)
    return choice


def add_directory_row(parent, sizer, label_text, help_text, dialog_message, browse_name):
    """Campo de pasta com botão «Escolher pasta...»; devolve o campo de texto.

    O botão fica em ``campo.browse_button`` para quem precisar habilitá-lo ou
    desabilitá-lo junto com o campo.
    """
    name = strip_mnemonic(label_text)
    label = wx.StaticText(parent, label=f"{label_text}:")
    directory_ctrl = wx.TextCtrl(parent, name=name)
    describe_control(directory_ctrl, name, help_text)
    browse_button = wx.Button(parent, label=_("Escolher &pasta..."))
    browse_button.SetName(browse_name)

    def on_browse(_event):
        dialog = wx.DirDialog(
            parent,
            dialog_message,
            defaultPath=directory_ctrl.GetValue().strip(),
            style=wx.DD_DEFAULT_STYLE | wx.DD_NEW_DIR_BUTTON,
        )
        try:
            if dialog.ShowModal() == wx.ID_OK:
                directory_ctrl.SetValue(dialog.GetPath())
        finally:
            dialog.Destroy()

    browse_button.Bind(wx.EVT_BUTTON, on_browse)
    directory_ctrl.browse_button = browse_button
    row = wx.BoxSizer(wx.HORIZONTAL)
    row.Add(directory_ctrl, 1, wx.RIGHT | wx.ALIGN_CENTER_VERTICAL, 6)
    row.Add(browse_button, 0, wx.ALIGN_CENTER_VERTICAL)
    sizer.Add(label, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, ROW_BORDER)
    sizer.Add(row, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
    return directory_ctrl


def wrap_text_to_width(control, text, width):
    """Quebra *text* em linhas que cabem em *width* pixels na fonte de *control*.

    Mantém as quebras de linha do texto e só corta entre palavras; uma palavra
    maior que a largura fica sozinha na linha.
    """
    wrapped_lines = []
    for paragraph in str(text or "").split("\n"):
        line = ""
        for word in paragraph.split(" "):
            candidate = f"{line} {word}" if line else word
            if line and control.GetTextExtent(candidate).Width > width:
                wrapped_lines.append(line)
                line = word
            else:
                line = candidate
        wrapped_lines.append(line)
    return "\n".join(wrapped_lines)
