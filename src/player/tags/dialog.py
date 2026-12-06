"""O editor de tags: título, artista, álbum, número da faixa e capa.

O diálogo monta um plano para o lote ou só para a faixa escolhida.
Um campo vazio fica como está; só a opção Limpar remove seu conteúdo.
"""

import os

import wx

from ..i18n import _
from ..widgets import ROW_BORDER, add_labeled_row, create_group, describe_control, equalize_row_controls
from .editor import (
    COVER_KEEP,
    COVER_REMOVE,
    COVER_REPLACE,
    FIELD_ALBUM,
    FIELD_ARTIST,
    FIELD_TITLE,
    FIELD_TRACK,
    TagError,
    cover_kind_label,
    cover_summary,
    format_cover_size,
    initial_field_values,
    load_cover_image,
    plan_changes,
    track_is_valid,
)

_COVER_CHOICE_KEEP = 0
_COVER_CHOICE_REMOVE = 1
_COVER_CHOICE_IMAGE = 2


class TagEditorDialog(wx.Dialog):
    """Edita as tags de *file_tags* (uma lista de ``editor.FileTags``, na ordem da lista)."""

    def __init__(self, parent, file_tags, *, announce=None):
        self._batch = self._file_tags = list(file_tags)
        self._scope_index = 0
        count = len(self._file_tags)
        if count == 1:
            title = _("Editar tags de {name}").format(name=os.path.basename(self._file_tags[0].path))
        else:
            title = _("Editar tags de {count} arquivos").format(count=count)
        super().__init__(parent, title=title, style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)

        self._batch_title = title
        self._announce = announce
        self._initial = initial_field_values(self._file_tags)
        self._cover = None
        self._cover_name = ""

        root = wx.BoxSizer(wx.VERTICAL)
        self._fields = {}
        if count > 1:
            scope_label = wx.StaticText(self, label=_("&Aplicar a:"))
            names = [_("Todas as faixas selecionadas")] + [
                _("{position}. {name}").format(position=i, name=os.path.basename(tags.path))
                for i, tags in enumerate(self._batch, 1)
            ]
            self.scope_ctrl = wx.Choice(self, choices=names)
            self.scope_ctrl.SetSelection(0)
            describe_control(self.scope_ctrl, _("Aplicar a"), _("Edite todas as faixas ou escolha uma faixa específica."))
            self.scope_ctrl.Bind(wx.EVT_CHOICE, self._on_scope)
            self.scope_ctrl.SetMinSize(self.FromDIP(wx.Size(300, -1)))
            root.Add(scope_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, 10)
            root.Add(self.scope_ctrl, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, 10)

        tags_box, tags_sizer = create_group(self, _("Tags"))
        self.title_ctrl = self._add_text_field(tags_box, tags_sizer, _("&Título"), _("Limpar título"), FIELD_TITLE)
        self.artist_ctrl = self._add_text_field(tags_box, tags_sizer, _("A&rtista"), _("Limpar artista"), FIELD_ARTIST)
        self.album_ctrl = self._add_text_field(tags_box, tags_sizer, _("Ál&bum"), _("Limpar álbum"), FIELD_ALBUM)
        self.track_ctrl = self._add_text_field(
            tags_box,
            tags_sizer,
            _("&Número da faixa"),
            _("Limpar número da faixa"),
            FIELD_TRACK,
            help_text=_("Um número, como 3, ou o número e o total, como 3/12."),
        )
        self.number_checkbox = None
        if count > 1:
            self.number_checkbox = wx.CheckBox(tags_box, label=_("Numerar as faixas na &ordem da lista"))
            describe_control(
                self.number_checkbox,
                _("Numerar as faixas na ordem da lista"),
                _("O primeiro arquivo da lista vira a faixa 1, o segundo a 2, e assim por diante."),
            )
            tags_sizer.Add(self.number_checkbox, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
            self.number_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_numbering)
        root.Add(tags_sizer, 0, wx.ALL | wx.EXPAND, 10)

        cover_box, cover_sizer = create_group(self, _("Capa"))
        cover_label = wx.StaticText(cover_box, label=_("&Capa:"))
        self.cover_choice = wx.Choice(cover_box, choices=[_("Manter como está"), _("Remover a capa")])
        self.cover_choice.SetSelection(_COVER_CHOICE_KEEP)
        self._describe_cover()
        add_labeled_row(cover_sizer, cover_label, self.cover_choice)
        self.cover_button = wx.Button(cover_box, label=_("Escolher &imagem..."))
        describe_control(self.cover_button, _("Escolher imagem"), _("Uma imagem JPEG ou PNG para a capa."))
        cover_sizer.Add(self.cover_button, 0, wx.ALL, ROW_BORDER)
        root.Add(cover_sizer, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 10)

        buttons = wx.BoxSizer(wx.HORIZONTAL)
        self.save_button = wx.Button(self, wx.ID_OK, _("&Salvar"))
        self.cancel_button = wx.Button(self, wx.ID_CANCEL, _("Cancelar"))
        self.save_button.SetDefault()
        buttons.Add(self.save_button, 0, wx.RIGHT, 8)
        buttons.Add(self.cancel_button, 0)
        root.Add(buttons, 0, wx.ALL | wx.ALIGN_RIGHT, 10)

        self.SetSizer(root)
        equalize_row_controls(self)
        self.SetMinSize(self.FromDIP(wx.Size(520, -1)))
        self.Fit()
        self.SetEscapeId(wx.ID_CANCEL)
        self.SetAffirmativeId(wx.ID_OK)
        self.CentreOnParent()

        self.cover_button.Bind(wx.EVT_BUTTON, self._on_choose_cover)
        self.save_button.Bind(wx.EVT_BUTTON, self._on_save)

    # ------------------------------------------------------------------
    def _add_text_field(self, parent, sizer, label_text, clear_label, field_name, help_text=""):
        label = wx.StaticText(parent)
        control = wx.TextCtrl(parent)
        clear = wx.CheckBox(parent, label=clear_label)
        clear.Bind(wx.EVT_CHECKBOX, self._on_field_state)
        self._fields[field_name] = (label, control, clear, label_text, help_text)
        self._load_field(field_name)
        row = wx.BoxSizer(wx.HORIZONTAL)
        row.Add(control, 1, wx.ALIGN_CENTER_VERTICAL | wx.RIGHT, ROW_BORDER)
        row.Add(clear, 0, wx.ALIGN_CENTER_VERTICAL)
        sizer.Add(label, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, ROW_BORDER)
        sizer.Add(row, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        return control

    def _load_field(self, field):
        label, control, clear, label_text, help_text = self._fields[field]
        value, differs = self._initial[field]
        caption = _("{field} (valores diferentes)").format(field=label_text) if differs else label_text
        label.SetLabel(caption + ":")
        control.ChangeValue(value)
        clear.SetValue(False)
        help_text = (help_text + " " + _("Vazio mantém o valor de cada faixa.")).strip()
        describe_control(control, caption.replace("&", ""), help_text)

    def _describe_cover(self):
        describe_control(
            self.cover_choice,
            _("Capa"),
            cover_summary(self._file_tags) + " " + _("Trocar ou remover vale para todas as imagens do arquivo."),
        )

    def _on_scope(self, _event):
        index = self.scope_ctrl.GetSelection()
        if index == self._scope_index:
            return
        if self.get_plan() or not self._track_is_valid():
            self.scope_ctrl.SetSelection(self._scope_index)
            answer = wx.MessageBox(
                _("Trocar de faixa descarta as alterações ainda não salvas. Continuar?"),
                _("Aplicar a"), wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION, self,
            )
            if answer != wx.YES:
                return
            self.scope_ctrl.SetSelection(index)
        self._scope_index = index
        self._file_tags = self._batch if index == 0 else [self._batch[index - 1]]
        self.SetTitle(
            self._batch_title if index == 0
            else _("Editar tags de {name}").format(name=os.path.basename(self._file_tags[0].path))
        )
        self._initial = initial_field_values(self._file_tags)
        for field in self._fields:
            self._load_field(field)
        self.number_checkbox.SetValue(False)
        self.number_checkbox.Enable(index == 0)
        self.cover_choice.SetSelection(_COVER_CHOICE_KEEP)
        self._describe_cover()
        self._on_field_state()
        self.Layout()

    def _clear_fields(self):
        return {field for field, (_, _, clear, _, _) in self._fields.items() if clear.GetValue()}

    def _track_is_valid(self):
        value = self.track_ctrl.GetValue()
        return (
            self._numbering() or FIELD_TRACK in self._clear_fields()
            or value == self._initial[FIELD_TRACK][0] or track_is_valid(value)
        )

    def _on_field_state(self, _event=None):
        for field, (_, control, clear, _, _) in self._fields.items():
            editable = field != FIELD_TRACK or not self._numbering()
            clear.Enable(editable)
            control.Enable(editable and not clear.GetValue())

    def _say(self, message):
        if message and callable(self._announce):
            self._announce(message)

    def _numbering(self):
        return bool(self.number_checkbox is not None and self.number_checkbox.GetValue())

    def _on_toggle_numbering(self, _event):
        numbering = self._numbering()
        # Desabilitado, não escondido: o campo volta a valer ao desmarcar.
        self._on_field_state()
        if numbering:
            self._say(_("Cada arquivo recebe o número da sua posição na lista."))

    def _on_choose_cover(self, _event):
        wildcard = _("Imagens JPEG ou PNG") + " (*.jpg;*.jpeg;*.png)|*.jpg;*.jpeg;*.png"
        with wx.FileDialog(
            self,
            _("Escolher a imagem da capa"),
            wildcard=wildcard,
            style=wx.FD_OPEN | wx.FD_FILE_MUST_EXIST,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return
            path = dialog.GetPath()
        try:
            cover = load_cover_image(path)
        except TagError as exc:
            wx.MessageBox(str(exc), _("Capa"), wx.OK | wx.ICON_WARNING, self)
            return
        self._cover = cover
        self._cover_name = os.path.basename(path)
        label = _("Usar a imagem {name}").format(name=self._cover_name)
        if self.cover_choice.GetCount() > _COVER_CHOICE_IMAGE:
            self.cover_choice.SetString(_COVER_CHOICE_IMAGE, label)
        else:
            self.cover_choice.Append(label)
        self.cover_choice.SetSelection(_COVER_CHOICE_IMAGE)
        self._say(
            _("Capa escolhida: {name}, {kind} de {size}. Ela é gravada ao salvar.").format(
                name=self._cover_name, kind=cover_kind_label(cover.mime), size=format_cover_size(len(cover.data))
            )
        )

    def _cover_action(self):
        selection = self.cover_choice.GetSelection()
        if selection == _COVER_CHOICE_REMOVE:
            return COVER_REMOVE
        if selection == _COVER_CHOICE_IMAGE and self._cover is not None:
            return COVER_REPLACE
        return COVER_KEEP

    def _edited_values(self):
        return {
            FIELD_TITLE: self.title_ctrl.GetValue(),
            FIELD_ARTIST: self.artist_ctrl.GetValue(),
            FIELD_ALBUM: self.album_ctrl.GetValue(),
            FIELD_TRACK: self.track_ctrl.GetValue(),
        }

    def _on_save(self, _event):
        if not self._track_is_valid():
            wx.MessageBox(
                _("O número da faixa precisa ser um número, como 3 ou 3/12."),
                _("Número da faixa"),
                wx.OK | wx.ICON_WARNING,
                self,
            )
            self.track_ctrl.SetFocus()
            return
        self.EndModal(wx.ID_OK)

    # ------------------------------------------------------------------
    def get_plan(self):
        """``[(caminho, TagChanges)]`` com o que gravar; vazio quando nada mudou."""
        return plan_changes(
            self._file_tags,
            self._edited_values(),
            clear_fields=self._clear_fields(),
            number_in_order=self._numbering(),
            cover_action=self._cover_action(),
            cover=self._cover,
        )
