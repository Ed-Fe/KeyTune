"""Diagnóstico pela janela: a pedido em Ajuda e sozinho quando o player não inicia."""

import wx

from ..diagnostics import run_diagnostics, summarize
from ..diagnostics.dialog import show_diagnostics_report, show_player_startup_failure
from ..i18n import _
from ..log import get_logger, setup_logging
from .background import run_in_background
from ..announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PROGRESS

_logger = get_logger(__name__)


class FrameDiagnosticsMixin:
    def on_configure_diagnostic_logs(self, _event):
        from ..diagnostics.logging_dialog import DiagnosticLoggingDialog

        previous = self.settings.logging_enabled, self.settings.logging_level
        with DiagnosticLoggingDialog(
            self, enabled=previous[0], level=previous[1], announce=self._announce
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return
            enabled, level = dialog.get_options()
        if (enabled, level) == previous:
            return
        try:
            setup_logging(enabled, level)
        except OSError:
            try:
                setup_logging(*previous)
            except OSError:
                setup_logging(False, previous[1])
            self._announce(_("Não foi possível salvar o registro de logs."), ANNOUNCE_ERRORS)
            return
        self.settings.logging_enabled = enabled
        self.settings.logging_level = level
        self._save_settings()
        self._announce(_("Preferências salvas."), ANNOUNCE_CONFIRMATIONS)

    def on_run_diagnostics(self, _event):
        if getattr(self, "_diagnostics_running", False):
            self._announce(_("O diagnóstico já está em andamento."), ANNOUNCE_ERRORS)
            return
        self._diagnostics_running = True
        self._announce(_("Executando o diagnóstico..."), ANNOUNCE_PROGRESS)
        youtube_service = self._get_youtube_music_service()
        youtubejs_enabled = bool(getattr(self.settings, "youtube_music_use_youtubejs", False))
        run_in_background(
            self,
            lambda: run_diagnostics(youtube_service=youtube_service, youtubejs_enabled=youtubejs_enabled),
            self._on_diagnostics_finished,
        )

    def _on_diagnostics_finished(self, results):
        self._diagnostics_running = False
        self._announce(summarize(results), ANNOUNCE_CONFIRMATIONS)
        show_diagnostics_report(self, results)

    def _handle_player_startup_failure(self, error):
        """O MPV não iniciou: diz por quê e fecha, porque nada na janela funciona sem ele."""
        _logger.error("Playback backend could not be created: %s", error, exc_info=error)
        self._announce(_("O player não iniciou."), ANNOUNCE_ERRORS)
        show_player_startup_failure(self, error)
        self.Destroy()
