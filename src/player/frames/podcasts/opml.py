"""Importar e exportar as assinaturas em OPML, o formato que todo aplicativo de podcast entende."""

import os

import wx

from player.podcasts.opml import OpmlError

from ...i18n import _, ngettext
from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS

DEFAULT_OPML_FILENAME = "keytune-podcasts.opml"
# Um OPML de assinaturas tem poucos kilobytes; um arquivo enorme não é um OPML.
MAX_OPML_BYTES = 5 * 1024 * 1024


def _opml_wildcard():
    return _("Arquivos OPML (*.opml;*.xml)") + "|*.opml;*.xml"


class PodcastOpmlMixin:
    def _podcast_dialog_parent(self):
        return self._get_podcasts_panel() or self

    def _import_podcast_opml(self):
        parent = self._podcast_dialog_parent()
        with wx.FileDialog(
            parent,
            _("Importar assinaturas de podcasts"),
            wildcard=_opml_wildcard(),
            style=wx.FD_OPEN | wx.FD_FILE_MUST_EXIST,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return False
            path = dialog.GetPath()

        try:
            if os.path.getsize(path) > MAX_OPML_BYTES:
                raise OpmlError("file too large")
            with open(path, "rb") as opml_file:
                content = opml_file.read()
            added, already, failed = self._get_podcast_service().import_opml(content)
        except (OSError, OpmlError) as exc:
            wx.MessageBox(
                _("Não foi possível importar as assinaturas deste arquivo. Ele precisa ser um OPML de podcasts.")
                + "\n\n"
                + _("Detalhes: {detail}").format(detail=str(exc)),
                _("Podcasts"),
                wx.OK | wx.ICON_ERROR,
                parent,
            )
            return False

        if failed and not added and not already:
            self._announce_smart_library_unavailable()
            return False

        self._sync_podcast_local_views()
        self._refresh_podcasts_screen()
        if not added and not already:
            self._announce(_("O arquivo não tem nenhum podcast para assinar."), ANNOUNCE_ERRORS)
            return False

        message = ngettext(
            "{count} podcast assinado.",
            "{count} podcasts assinados.",
            len(added),
        ).format(count=len(added))
        if already:
            message = message + " " + ngettext(
                "{count} já era assinado.",
                "{count} já eram assinados.",
                len(already),
            ).format(count=len(already))
        if failed:
            message = message + " " + ngettext(
                "{count} não pôde ser gravado.",
                "{count} não puderam ser gravados.",
                len(failed),
            ).format(count=len(failed))
        self._announce(message, ANNOUNCE_CONFIRMATIONS)
        return True

    def _export_podcast_opml(self):
        service = self._get_podcast_service()
        subscriptions = service.subscriptions()
        if not subscriptions:
            self._announce(_("Nenhuma assinatura para exportar."), ANNOUNCE_ERRORS)
            return False

        parent = self._podcast_dialog_parent()
        with wx.FileDialog(
            parent,
            _("Exportar assinaturas de podcasts"),
            defaultFile=DEFAULT_OPML_FILENAME,
            wildcard=_opml_wildcard(),
            style=wx.FD_SAVE | wx.FD_OVERWRITE_PROMPT,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return False
            path = dialog.GetPath()

        if not os.path.splitext(path)[1]:
            path = path + ".opml"
            # A confirmação da caixa de salvar valeu para o nome sem extensão.
            if os.path.exists(path):
                answer = wx.MessageBox(
                    _("{name} já existe. Substituir?").format(name=os.path.basename(path)),
                    _("Podcasts"),
                    wx.YES_NO | wx.NO_DEFAULT | wx.ICON_WARNING,
                    parent,
                )
                if answer != wx.YES:
                    return False
        try:
            with open(path, "w", encoding="utf-8", newline="\n") as opml_file:
                opml_file.write(service.export_opml())
        except OSError as exc:
            wx.MessageBox(
                _("Não foi possível gravar o arquivo de assinaturas.")
                + "\n\n"
                + _("Detalhes: {detail}").format(detail=str(exc)),
                _("Podcasts"),
                wx.OK | wx.ICON_ERROR,
                parent,
            )
            return False

        self._announce(
            ngettext(
                "{count} assinatura exportada para {name}.",
                "{count} assinaturas exportadas para {name}.",
                len(subscriptions),
            ).format(count=len(subscriptions), name=os.path.basename(path)),
            ANNOUNCE_CONFIRMATIONS,
        )
        return True
