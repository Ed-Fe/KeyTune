"""Salvar uma cópia da mídia atual com os efeitos de som em uso.

Menu Reprodução > Velocidade e tom > Salvar cópia com os efeitos atuais
(Ctrl+Alt+S). Este módulo cuida só do lado da janela: validar a mídia, tirar o
retrato dos efeitos, perguntar o tom, quais efeitos entram e onde salvar, oferecer o FFmpeg
quando faltar e acompanhar a gravação em segundo plano. Montar o comando e
executar o FFmpeg ficam em ``player/save_copy``.
"""

import dataclasses
import os
import threading
import time

import wx

from .. import interface_sounds
from ..announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PROGRESS
from ..download.ffmpeg import (
    FFMPEG_APPROXIMATE_DOWNLOAD_MB,
    FFmpegInstallCancelled,
    ffmpeg_install_supported,
    find_ffmpeg_directory,
    install_managed_ffmpeg,
)
from ..i18n import _
from ..log import get_logger
from ..process_control import CancelToken
from ..save_copy.capabilities import clear_capability_cache
from ..save_copy.dialog import SaveCopyDialog
from ..save_copy.effects import EFFECT_PITCH
from ..save_copy.labels import active_effect_choices
from ..save_copy.runner import ConversionCancelled, run_save_copy
from ..save_copy.snapshot import is_local_media_path, snapshot_from_frame
from .task_progress import TaskProgressMixin


_logger = get_logger(__name__)

_PROGRESS_SOURCE = "save_copy"
_STATUS_UPDATE_INTERVAL_SECONDS = 0.5
# Ao fechar o KeyTune, quanto esperar a cópia cancelada apagar o temporário.
_SHUTDOWN_WAIT_SECONDS = 5.0


class FrameSaveCopyMixin(TaskProgressMixin):
    def _initialize_save_copy_state(self):
        self._save_copy_token = None
        self._save_copy_thread = None
        self._save_copy_percent = None
        self._save_copy_last_status_at = 0.0

    def _save_copy_in_progress(self):
        return getattr(self, "_save_copy_token", None) is not None

    def _begin_save_copy_shutdown(self):
        """Ao fechar: cancela a cópia; a espera fica para ``_finish_save_copy_shutdown``.

        Assim a limpeza da cópia corre junto com a gravação da sessão.
        """
        token = getattr(self, "_save_copy_token", None)
        if token is not None:
            token.cancel()

    def _finish_save_copy_shutdown(self):
        """Espera a thread cancelada apagar o arquivo pela metade.

        A thread é daemon e morreria junto com o processo antes de limpar.
        """
        thread = getattr(self, "_save_copy_thread", None)
        if thread is not None and thread is not threading.current_thread() and thread.is_alive():
            _logger.info("Waiting for the cancelled save copy to clean up.")
            thread.join(_SHUTDOWN_WAIT_SECONDS)

    # -- Comando -----------------------------------------------------------------

    def on_save_copy_with_effects(self, _event=None):
        """Ctrl+Alt+S: pergunta o tom, os efeitos e a pasta e grava a cópia; durante uma, oferece cancelar."""
        if self._save_copy_in_progress():
            self._offer_to_cancel_save_copy()
            return

        source_path = self._validated_save_copy_source()
        if not source_path:
            return

        # O retrato é tirado agora: mudar o tom do player depois não muda o que foi pedido.
        snapshot = snapshot_from_frame(self)
        # O tom tem um campo próprio no diálogo, que começa no do player; mesmo
        # sem nenhum efeito ativo, dá para salvar uma cópia em outro tom.
        choices = tuple(choice for choice in active_effect_choices(snapshot) if choice[0] != EFFECT_PITCH)

        choice = self._ask_save_copy_options(source_path, choices, snapshot.pitch_semitones)
        if choice is None:
            return
        pitch, selected, output_directory = choice
        snapshot = dataclasses.replace(snapshot, pitch_semitones=pitch)
        if pitch:
            selected = (EFFECT_PITCH, *selected)

        install_ffmpeg = self._confirm_save_copy_ffmpeg()
        if install_ffmpeg is None:
            return
        self._start_save_copy(source_path, output_directory, snapshot, selected, install_ffmpeg=install_ffmpeg)

    # -- Fluxo -------------------------------------------------------------------

    def _current_save_copy_media_path(self):
        state = self._get_active_playlist_state()
        return str(getattr(state, "current_media_path", "") or "").strip() if state else ""

    def _validated_save_copy_source(self):
        """Caminho da mídia atual se dela puder sair uma cópia; vazio (com aviso) se não."""
        media_path = self._current_save_copy_media_path()
        if not media_path:
            self._announce(_("Nenhuma mídia está aberta para salvar uma cópia."), ANNOUNCE_ERRORS)
            return ""
        if "://" in media_path:
            self._announce(
                _(
                    "Salvar uma cópia funciona com arquivos do computador. "
                    "Para mídias do YouTube, use Baixar (Ctrl+Shift+B) primeiro."
                ),
                ANNOUNCE_ERRORS,
            )
            return ""
        if not is_local_media_path(media_path):
            self._announce(_("Não é possível salvar uma cópia deste tipo de arquivo."), ANNOUNCE_ERRORS)
            return ""
        if not os.path.isfile(media_path):
            self._announce(_("O arquivo da mídia atual não foi encontrado."), ANNOUNCE_ERRORS)
            return ""
        return media_path

    def _ask_save_copy_options(self, source_path, choices, pitch_semitones=0):
        """``(tom, outros efeitos escolhidos, pasta)``; ``None`` se o usuário desistiu."""
        settings = getattr(self, "settings", None)
        dialog = SaveCopyDialog(self, source_path, choices, pitch_semitones=pitch_semitones, settings=settings)
        try:
            if dialog.ShowModal() != wx.ID_OK:
                return None
            pitch = dialog.selected_pitch()
            selected = dialog.selected_effects()
            output_directory = dialog.output_directory()
            if settings is not None:
                # A última pasta escolhida volta no próximo diálogo, como na conversão.
                dialog.store_choices(settings)
                self._save_settings()
            return pitch, selected, output_directory
        finally:
            dialog.Destroy()

    def _confirm_save_copy_ffmpeg(self):
        """True para instalar o FFmpeg antes, False se já existe e None para desistir."""
        if find_ffmpeg_directory() is not None:
            return False

        if not ffmpeg_install_supported():
            self._announce(
                _("Salvar a cópia precisa do FFmpeg, que não foi encontrado. Instale-o e tente de novo."),
                ANNOUNCE_ERRORS,
            )
            return None

        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        response = wx.MessageBox(
            _(
                "Para salvar a cópia, o KeyTune precisa do FFmpeg, que não foi encontrado. "
                "Ele será baixado das versões oficiais (cerca de {size} MB) e guardado na pasta de recursos do KeyTune.\n\n"
                "Deseja instalar o FFmpeg e salvar a cópia agora?"
            ).format(size=FFMPEG_APPROXIMATE_DOWNLOAD_MB),
            _("FFmpeg necessário"),
            wx.YES_NO | wx.YES_DEFAULT | wx.ICON_QUESTION,
            self,
        )
        return True if response == wx.YES else None

    def _start_save_copy(self, source_path, output_directory, snapshot, selected, *, install_ffmpeg):
        token = CancelToken()
        self._save_copy_token = token
        self._save_copy_percent = None
        self._save_copy_last_status_at = 0.0

        self._announce(_("Salvando a cópia."), ANNOUNCE_PROGRESS)
        self._set_status_message(_("Salvando a cópia..."), auto_clear_ms=0)
        self._set_task_progress(_PROGRESS_SOURCE, None)

        thread = threading.Thread(
            target=self._save_copy_worker,
            args=(source_path, output_directory, snapshot, tuple(selected), token, install_ffmpeg),
            name="keytune-save-copy",
            daemon=True,
        )
        self._save_copy_thread = thread
        thread.start()

    def _save_copy_worker(self, source_path, output_directory, snapshot, selected, token, install_ffmpeg):
        try:
            if install_ffmpeg:
                wx.CallAfter(self._set_save_copy_status, _("Instalando o FFmpeg..."))
                install_managed_ffmpeg(cancel_event=token.event)
                # O FFmpeg mudou: o que se sabia do anterior não vale mais.
                clear_capability_cache()
                wx.CallAfter(self._set_save_copy_status, _("Salvando a cópia..."))

            ffmpeg_directory = find_ffmpeg_directory()
            if ffmpeg_directory is None:
                raise RuntimeError(_("O FFmpeg não foi encontrado."))

            output_path = run_save_copy(
                source_path,
                output_directory,
                snapshot,
                selected,
                ffmpeg_directory=ffmpeg_directory,
                progress_callback=self._on_save_copy_progress,
                cancel_token=token,
            )
        except (ConversionCancelled, FFmpegInstallCancelled):
            wx.CallAfter(self._on_save_copy_cancelled, token)
        except Exception as exc:
            _logger.warning("Save copy failed: %s", exc)
            wx.CallAfter(self._on_save_copy_failed, token, str(exc))
        else:
            wx.CallAfter(self._on_save_copy_finished, token, output_path)

    # -- Chamadas vindas da thread da cópia (sempre via wx.CallAfter) -------------

    def _on_save_copy_progress(self, percent):
        now = time.monotonic()
        self._save_copy_percent = percent
        if now - self._save_copy_last_status_at < _STATUS_UPDATE_INTERVAL_SECONDS:
            return
        self._save_copy_last_status_at = now
        wx.CallAfter(self._update_save_copy_progress, percent)

    def _update_save_copy_progress(self, percent):
        if not self._save_copy_in_progress():
            return
        self._set_status_message(_("Salvando a cópia... {percent}%").format(percent=percent), auto_clear_ms=0)
        self._set_task_progress(_PROGRESS_SOURCE, percent)

    def _set_save_copy_status(self, message):
        if self._save_copy_in_progress():
            self._set_status_message(message, auto_clear_ms=0)

    def _finish_save_copy_state(self, token):
        if self._save_copy_token is not token:
            return False
        self._save_copy_token = None
        self._save_copy_thread = None
        self._save_copy_percent = None
        self._clear_task_progress(_PROGRESS_SOURCE)
        return True

    def _on_save_copy_finished(self, token, output_path):
        if not self._finish_save_copy_state(token):
            return
        message = _("Cópia salva: {name}.").format(name=os.path.basename(output_path))
        _logger.info("Save copy finished: %s", os.path.basename(output_path))
        self._set_status_message(message)
        self._announce(message, ANNOUNCE_CONFIRMATIONS)

    def _on_save_copy_failed(self, token, reason):
        if not self._finish_save_copy_state(token):
            return
        message = _("Não foi possível salvar a cópia: {reason}").format(reason=reason)
        self._set_status_message(message)
        self._announce(message, ANNOUNCE_ERRORS)

    def _on_save_copy_cancelled(self, token):
        if not self._finish_save_copy_state(token):
            return
        message = _("Cópia cancelada.")
        self._set_status_message(message)
        self._announce(message, ANNOUNCE_CONFIRMATIONS)

    def _offer_to_cancel_save_copy(self):
        percent = self._save_copy_percent
        if percent is not None:
            state_text = _("Cópia em andamento: {percent}%.").format(percent=percent)
        else:
            state_text = _("Cópia em andamento.")
        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        response = wx.MessageBox(
            state_text + "\n\n" + _("Deseja cancelar a cópia?"),
            _("Salvar cópia"),
            wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION,
            self,
        )
        if response == wx.YES and self._save_copy_token is not None:
            self._save_copy_token.cancel()
