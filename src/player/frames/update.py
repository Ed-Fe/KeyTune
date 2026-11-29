from __future__ import annotations

import threading

import wx

from ..constants import STARTUP_UPDATE_CHECK_DELAY_MS
from .. import interface_sounds
from ..i18n import _
from ..update import (
    UpdateAvailableDialog,
    UpdateDownloadDialog,
    UpdateError,
    can_self_update,
    check_for_update,
    format_byte_count,
    launch_installer_update,
    launch_portable_update,
    take_failed_update,
    unsupported_install_message,
)
from ..announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS


class FrameUpdateMixin:
    def _schedule_startup_update_check(self):
        if self._startup_update_check_scheduled or not can_self_update():
            return

        self._startup_update_check_scheduled = True
        failed_update = take_failed_update()
        if failed_update is not None:
            wx.CallLater(STARTUP_UPDATE_CHECK_DELAY_MS, self._warn_failed_update, failed_update)
        wx.CallLater(STARTUP_UPDATE_CHECK_DELAY_MS, self._start_update_check, False)

    def _warn_failed_update(self, failed_update):
        from ..portable import is_portable

        message = _(
            "A última atualização, para a versão {target}, não foi concluída. "
            "Você continua na versão {current}. Tente de novo em Ajuda > Verificar atualizações. "
            "Se o problema continuar, envie o arquivo de log ao desenvolvedor."
        ).format(target=failed_update.target_version, current=failed_update.current_version)
        if is_portable():
            message = message + "\n\n" + _(
                "O registro desta tentativa ficou em data/portable-update.log, ao lado do programa."
            )
        self._announce(message, ANNOUNCE_ERRORS)
        wx.MessageBox(message, _("Atualizações"), wx.OK | wx.ICON_WARNING, self)

    def on_check_for_updates(self, _event):
        self._on_manual_check_for_additional_updates()
        self._start_update_check(manual=True)

    def _on_manual_check_for_additional_updates(self):
        return None

    def _start_update_check(self, manual=False):
        if self._update_check_in_progress:
            if manual:
                wx.MessageBox(
                    _("A verificação já está em andamento."),
                    _("Atualizações"),
                    wx.OK | wx.ICON_INFORMATION,
                    self,
                )
            return

        self._update_check_in_progress = True
        if hasattr(self, "_set_status_message") and manual:
            self._set_status_message(_("Verificando atualizações..."), auto_clear_ms=0)
        # Lido aqui, na thread da interface; a verificação roda em outra thread.
        channel = getattr(getattr(self, "settings", None), "update_channel", "") or ""
        worker_thread = threading.Thread(target=self._update_check_worker, args=(manual, channel), daemon=True)
        worker_thread.start()

    def _update_check_worker(self, manual, channel=""):
        try:
            update_info = check_for_update(channel)
        except UpdateError as exc:
            wx.CallAfter(self._finish_update_check, manual, None, str(exc))
            return
        except Exception:
            wx.CallAfter(self._finish_update_check, manual, None, _("Não foi possível verificar as atualizações."))
            return

        wx.CallAfter(self._finish_update_check, manual, update_info, "")

    def _finish_update_check(self, manual, update_info, error_message):
        self._update_check_in_progress = False

        if error_message:
            if manual:
                wx.MessageBox(error_message, _("Atualizações"), wx.OK | wx.ICON_ERROR, self)
            if hasattr(self, "_set_status_message"):
                self._set_status_message("")
            return

        if update_info is None:
            if manual:
                wx.MessageBox(
                    _("Você já está na versão mais recente."),
                    _("Atualizações"),
                    wx.OK | wx.ICON_INFORMATION,
                    self,
                )
            if hasattr(self, "_set_status_message"):
                self._set_status_message(_("Você está na versão mais recente."))
            return

        new_version = getattr(update_info, "version", None) or getattr(update_info, "tag", None) or ""
        if hasattr(self, "_set_status_message"):
            if new_version:
                self._set_status_message(_("Atualização disponível: versão {version}.").format(version=new_version))
            else:
                self._set_status_message(_("Atualização disponível."))

        self._prompt_for_update(update_info, manual=manual)

    def _prompt_for_update(self, update_info, *, manual):
        from ..portable import is_portable

        install_message = ""
        confirm_label = ""
        if is_portable() and can_self_update():
            install_message = _(
                "Esta é a versão portátil. A atualização troca os arquivos desta pasta, "
                "mantém o portable.ini e a pasta data, e abre o KeyTune de novo. "
                "O instalador do Windows não é usado."
            )
            confirm_label = _("&Baixar e atualizar")
        elif not can_self_update():
            install_message = unsupported_install_message()

        interface_sounds.play_for(self, interface_sounds.SOUND_UPDATE_AVAILABLE)
        with UpdateAvailableDialog(
            self,
            update_info,
            install_message=install_message,
            confirm_label=confirm_label,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return

        if not can_self_update():
            wx.MessageBox(
                unsupported_install_message(),
                _("Atualizações"),
                wx.OK | wx.ICON_INFORMATION,
                self,
            )
            return

        self._download_and_install_update(update_info)

    def _download_and_install_update(self, update_info):
        dialog = UpdateDownloadDialog(self, update_info)
        try:
            dialog_result = dialog.ShowModal()
            downloaded_file_path = dialog.downloaded_file_path
            error_message = dialog.error_message
            was_cancelled = dialog.was_cancelled
        finally:
            dialog.Destroy()

        if dialog_result != wx.ID_OK:
            if error_message:
                wx.MessageBox(error_message, _("Atualizações"), wx.OK | wx.ICON_ERROR, self)
            elif was_cancelled:
                self._announce(_("Download da atualização cancelado."), ANNOUNCE_ERRORS)
            return

        from ..portable import is_portable

        portable = is_portable()
        try:
            self._save_settings()
            self._save_session()
            if portable:
                launch_portable_update(downloaded_file_path, target_version=update_info.latest_version)
            else:
                launch_installer_update(downloaded_file_path, target_version=update_info.latest_version)
        except UpdateError as exc:
            wx.MessageBox(str(exc), _("Atualizações"), wx.OK | wx.ICON_ERROR, self)
            return

        self._update_restart_pending = True
        if portable:
            self._announce(
                _("Atualização baixada. O player será fechado para trocar os arquivos e aberto de novo."),
                ANNOUNCE_CONFIRMATIONS,
            )
            status_message = _("Atualização baixada. Fechando para atualizar...")
        else:
            self._announce(
                _("Atualização baixada. O player será reiniciado para concluir a instalação."),
                ANNOUNCE_CONFIRMATIONS,
            )
            status_message = _("Atualização baixada. Reiniciando para instalar...")
        if hasattr(self, "_set_status_message"):
            self._set_status_message(status_message, auto_clear_ms=0)
        self.Close()
