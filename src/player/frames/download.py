"""Download de mídia pelo yt-dlp (Ctrl+Shift+B).

Este módulo cuida só do lado da janela: validar o que será baixado, perguntar o
formato, oferecer o FFmpeg quando preciso e acompanhar o download em segundo
plano, seja uma faixa, uma seleção da lista ou a playlist inteira. Montar o
comando, executar o yt-dlp e instalar o FFmpeg ficam em ``player/download``.
"""

from concurrent.futures import ThreadPoolExecutor
import dataclasses
import os
import threading
import time

import wx

from ..announcements import (
    ANNOUNCE_CONFIRMATIONS,
    ANNOUNCE_DOWNLOADS,
    ANNOUNCE_ERRORS,
    ANNOUNCE_PROGRESS,
)
from ..download.dialog import DownloadDialog
from ..download.ffmpeg import (
    FFMPEG_APPROXIMATE_DOWNLOAD_MB,
    FFmpegInstallCancelled,
    ffmpeg_install_supported,
    find_ffmpeg_directory,
    install_managed_ffmpeg,
)
from ..download.names import preferred_stem
from ..download.options import DOWNLOAD_KIND_VIDEO, resolve_download_directory
from ..download.plan import (
    DownloadChoice,
    DownloadItem,
    build_download_plan,
    describe_format_difference,
    describe_quality_difference,
    download_file_stem,
    download_source_url,
    is_youtube_url,
    requires_ffmpeg,
    safe_folder_name,
    select_download_items,
    unique_file_stem,
)
from ..download.runner import DownloadCancelled, DownloadCancelToken, run_download
from .. import interface_sounds
from ..i18n import _
from ..library.playlist_io import is_remote_media_path
from ..log import get_logger
from ..task_failures_dialog import offer_task_failures
from ..youtube_music.playlists import extract_playlist_id_from_source
from .playback.live import is_live_media
from .selection import SCOPE_EXPLORER, SCOPE_PODCASTS, SCOPE_SEARCH, focused_list_scope, selected_list_entries
from .task_progress import TaskProgressMixin


_logger = get_logger(__name__)

# Intervalo mínimo entre atualizações da barra de status, para o progresso não
# disparar um redesenho a cada bloco baixado.
_STATUS_UPDATE_INTERVAL_SECONDS = 0.5
# Itens de uma fila baixados ao mesmo tempo. Cada item gasta alguns segundos
# fixos (abrir o yt-dlp, resolver o endereço) que a conexão não acelera; mais
# do que isso e o YouTube passa a recusar os pedidos.
PARALLEL_DOWNLOADS = 3


def _existing_file_stems(directory):
    """Nomes (sem extensão) já usados em *directory*: um download nunca sobrescreve outro arquivo."""
    try:
        names = os.listdir(os.path.expanduser(str(directory)))
    except OSError:
        return set()
    return {os.path.splitext(name)[0].casefold() for name in names}


def _common_folder(results):
    """A pasta dos arquivos baixados; com subpastas de playlists, a que contém todas."""
    folders = [os.path.dirname(result.paths[0]) for result in results if result.paths]
    if not folders:
        return ""
    try:
        return os.path.commonpath(folders)
    except ValueError:
        return folders[0]


class FrameDownloadMixin(TaskProgressMixin):
    def _initialize_download_state(self):
        self._download_token = None
        self._download_percent = None
        self._download_title = ""
        self._download_last_status_at = 0.0
        self._download_batch_index = 1
        self._download_batch_total = 1

    def _download_in_progress(self):
        return getattr(self, "_download_token", None) is not None

    def _shutdown_download(self):
        token = getattr(self, "_download_token", None)
        if token is not None:
            token.cancel()

    # -- Pontos de entrada -------------------------------------------------------

    def on_download_shortcut(self, _event=None):
        """Ctrl+Shift+B: com o foco numa lista baixa a seleção dela; fora, a mídia atual."""
        if self._download_in_progress():
            self._offer_to_cancel_download()
            return

        if focused_list_scope(self):
            self.on_download_focused_selection()
        else:
            self.on_download_current_media()

    def on_download_focused_selection(self, _event=None):
        """Baixa a seleção da lista que está com o foco; sem lista em foco, a da playlist."""
        if self._download_in_progress():
            self._offer_to_cancel_download()
            return

        scope = focused_list_scope(self)
        if scope == SCOPE_EXPLORER:
            # O explorador só mostra arquivos do computador.
            self._announce(_("Esta mídia já está no seu computador."), ANNOUNCE_ERRORS)
        elif scope == SCOPE_SEARCH:
            self.download_youtube_music_search_selection()
        elif scope == SCOPE_PODCASTS:
            self.download_selected_podcast_episodes()
        else:
            self.on_download_selection()

    def on_download_current_media(self, _event=None):
        if self._download_in_progress():
            self._offer_to_cancel_download()
            return

        media_path = self._current_download_media_path()
        if not media_path:
            self._announce(_("Nenhuma mídia está tocando no momento."), ANNOUNCE_ERRORS)
            return

        player = getattr(self, "player", None)
        if player is not None and is_live_media(player.get_media()):
            self._announce(_("Não é possível baixar uma transmissão ao vivo."), ANNOUNCE_ERRORS)
            return

        if not download_source_url(media_path):
            if is_remote_media_path(media_path):
                self._announce(
                    _("Não é possível baixar esta mídia: rádios, transmissões e endereços de playlists ficam de fora."),
                    ANNOUNCE_ERRORS,
                )
            else:
                self._announce(_("Esta mídia já está no seu computador."), ANNOUNCE_ERRORS)
            return

        state = self._get_active_playlist_state()
        known_music = bool(extract_playlist_id_from_source(getattr(state, "source_path", None)))
        item = self._playlist_download_item(media_path, self._current_download_media_title(), 0, 0, "",
                                            music_labels=known_music)
        self._begin_download([item])

    def on_download_selection(self, _event=None):
        """Baixa os itens selecionados na lista da aba atual."""
        entries = self._download_selection_entries()
        if not entries:
            self._announce(_("Nenhum item selecionado para baixar."), ANNOUNCE_ERRORS)
            return
        self._begin_download(entries)

    def _download_selection_entries(self):
        state = self._get_playlist_state()
        browser = getattr(self, "_get_browser_panel", lambda: None)()
        selected_indexes = getattr(browser, "get_selected_indexes", None)
        if state is None or getattr(state, "is_folder_tab", False) or not callable(selected_indexes):
            return selected_list_entries(self)

        items = state.items
        labels = getattr(state, "browser_item_labels", ())
        known_music = bool(extract_playlist_id_from_source(getattr(state, "source_path", None)))
        # A lista da aba exibe state.items sem reordenar. A URL sozinha não
        # distingue duas ocorrências da mesma faixa na playlist.
        return [
            self._playlist_download_item(
                items[index], labels[index] if index < len(labels) and labels[index] else os.path.basename(items[index]),
                index + 1, len(items), state.title, music_labels=known_music,
            )
            for index in selected_indexes() if 0 <= index < len(items) and items[index]
        ]

    @staticmethod
    def _playlist_download_item(path, label, position, size, playlist, *, music_labels=False):
        # Only playlist entries from YouTube Music use the known "artist — title" label.
        artist, separator, title = str(label).partition(" — ") if music_labels else ("", "", "")
        return DownloadItem(path, label, position=position, playlist_size=size, playlist=playlist,
                            artist=artist if separator else "", name_title=title)

    def on_download_playlist(self, _event=None):
        """Baixa todos os itens da playlist da aba atual, numa pasta com o nome dela."""
        state = self._get_playlist_state()
        if state is None or getattr(state, "is_folder_tab", False) or not getattr(state, "items", None):
            self._announce(_("Esta aba não tem uma playlist para baixar."), ANNOUNCE_ERRORS)
            return

        labels = list(getattr(state, "browser_item_labels", None) or [])
        known_music = bool(extract_playlist_id_from_source(getattr(state, "source_path", None)))
        entries = [
            self._playlist_download_item(
                path, labels[index] if index < len(labels) else "", index + 1, len(state.items), state.title,
                music_labels=known_music,
            )
            for index, path in enumerate(state.items)
        ]
        self._begin_download(entries, folder_name=safe_folder_name(state.title), number_by_default=True)

    def download_media_entries(self, entries, *, folder_name="", number_by_default=False):
        """Baixa DownloadItem ou tuplas vindas de outras telas, como a aba do YouTube Music."""
        self._begin_download(list(entries), folder_name=folder_name, number_by_default=number_by_default)

    # -- Fluxo -------------------------------------------------------------------

    def _begin_download(self, entries, *, folder_name="", number_by_default=False):
        if self._download_in_progress():
            self._offer_to_cancel_download()
            return

        selection = select_download_items(entries)
        if not selection.items:
            self._announce(
                _("Nada para baixar: a seleção só tem arquivos do computador, rádios ou endereços de playlists."),
                ANNOUNCE_ERRORS,
            )
            return

        count = len(selection.items)
        title = selection.items[0].title if count == 1 else ""
        sample = next((item for item in selection.items if item.position), selection.items[0])
        choice = self._choose_download_options(title, count, sample=sample, number_by_default=number_by_default)
        if choice is None:
            return

        if count > 1 and not self._confirm_batch_download(selection, choice, folder_name):
            return

        install_ffmpeg = self._confirm_ffmpeg_installation(choice)
        if install_ffmpeg is None:
            return

        self._start_download(selection.items, choice, install_ffmpeg=install_ffmpeg, folder_name=folder_name)

    def _current_download_media_path(self):
        state = self._get_active_playlist_state()
        return str(getattr(state, "current_media_path", "") or "").strip() if state else ""

    def _current_download_media_title(self):
        # O mesmo nome que a janela mostra para a mídia atual.
        media_label = getattr(self, "_media_label", None)
        media_path = self._current_download_media_path()
        if callable(media_label) and media_path:
            label = str(media_label(media_path) or "").strip()
            if label:
                return label

        state = self._get_active_playlist_state()
        if state is None:
            return ""
        labels = getattr(state, "browser_item_labels", None) or []
        index = getattr(state, "current_index", -1)
        if 0 <= index < len(labels):
            return str(labels[index] or "").strip()
        return ""

    def _choose_download_options(self, media_title, item_count=1, *, sample=None, number_by_default=False):
        """Devolve o :class:`DownloadChoice` a baixar, ou None se o usuário desistir."""
        settings = self.settings
        default_numbering = number_by_default and settings.download_number_playlist
        if not settings.download_always_ask:
            return DownloadChoice(
                kind=settings.download_kind,
                audio_quality=settings.download_audio_quality,
                video_quality=settings.download_video_quality,
                sample_rate=settings.download_sample_rate,
                directory=resolve_download_directory(settings.download_directory),
                number_playlist=default_numbering,
                name_pattern=settings.download_name_pattern,
            )

        dialog = DownloadDialog(self, settings, media_title=media_title, item_count=item_count,
                                sample=sample, number_by_default=default_numbering)
        try:
            if dialog.ShowModal() != wx.ID_OK:
                return None
            choice = dialog.get_choice()
            self._remember_download_choice(
                choice, dialog.get_directory_setting(), dialog.always_ask(),
                whole_playlist=number_by_default and bool(sample and sample.position),
            )
        finally:
            dialog.Destroy()
        return choice

    def _remember_download_choice(self, choice, directory_setting, always_ask, *, whole_playlist=False):
        # A última escolha vira o padrão das Preferências, então o próximo
        # diálogo já abre como o usuário deixou.
        settings = self.settings
        settings.download_kind = choice.kind
        settings.download_audio_quality = choice.audio_quality
        settings.download_video_quality = choice.video_quality
        settings.download_sample_rate = choice.sample_rate
        settings.download_directory = directory_setting
        settings.download_always_ask = always_ask
        settings.download_name_pattern = choice.name_pattern
        if whole_playlist:
            settings.download_number_playlist = choice.number_playlist
        self._save_settings()

    def _confirm_batch_download(self, selection, choice, folder_name):
        """Pede confirmação antes de uma fila: ela pode ser longa e ocupar disco."""
        destination = os.path.join(choice.directory, folder_name) if folder_name else choice.directory
        lines = [
            _("Baixar {count} itens para a pasta:").format(count=len(selection.items)),
            destination,
        ]
        if any(item.folder for item in selection.items):
            lines.append("")
            lines.append(_("Cada playlist ou álbum fica em uma subpasta com o nome dele."))
        if selection.skipped:
            lines.append("")
            lines.append(
                _("{count} itens que não podem ser baixados serão ignorados.").format(count=selection.skipped)
            )
        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        response = wx.MessageBox(
            "\n".join(lines),
            _("Baixar mídia"),
            wx.YES_NO | wx.YES_DEFAULT | wx.ICON_QUESTION,
            self,
        )
        return response == wx.YES

    def _confirm_ffmpeg_installation(self, choice):
        """True para instalar o FFmpeg antes de baixar, False para seguir sem
        ele (qualidade original) e None para cancelar o download."""
        if not requires_ffmpeg(choice) or find_ffmpeg_directory() is not None:
            return False

        if not ffmpeg_install_supported():
            self._announce(
                _("O FFmpeg não foi encontrado. O download seguirá na qualidade original, sem conversão."),
                ANNOUNCE_ERRORS
            )
            return False

        what = (
            _("unir o vídeo e o áudio")
            if choice.kind == DOWNLOAD_KIND_VIDEO
            else _("converter o áudio")
        )
        message = _(
            "Para {what} o KeyTune precisa do FFmpeg, que não foi encontrado. "
            "Ele será baixado das versões oficiais (cerca de {size} MB) e guardado na pasta de recursos do KeyTune.\n\n"
            "Sim: instalar o FFmpeg e baixar.\n"
            "Não: baixar agora na qualidade original, sem conversão.\n"
            "Cancelar: não baixar."
        ).format(what=what, size=FFMPEG_APPROXIMATE_DOWNLOAD_MB)
        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        response = wx.MessageBox(
            message,
            _("FFmpeg necessário"),
            wx.YES_NO | wx.CANCEL | wx.YES_DEFAULT | wx.ICON_QUESTION,
            self,
        )
        if response == wx.YES:
            return True
        if response == wx.NO:
            return False
        return None

    def _start_download(self, items, choice, *, install_ffmpeg, folder_name=""):
        token = DownloadCancelToken()
        self._download_token = token
        self._download_percent = None
        self._download_title = items[0].title if len(items) == 1 else ""
        self._download_last_status_at = 0.0
        self._download_batch_index = 1
        self._download_batch_total = len(items)

        if len(items) > 1:
            self._announce(_("Iniciando o download de {count} itens.").format(count=len(items)), ANNOUNCE_PROGRESS)
        else:
            self._announce(_("Iniciando o download."), ANNOUNCE_PROGRESS)
        self._set_status_message(_("Baixando..."), auto_clear_ms=0)
        self._set_task_progress("download", None)

        worker = threading.Thread(
            target=self._download_worker,
            args=(tuple(items), choice, token, install_ffmpeg, folder_name),
            name="keytune-download",
            daemon=True,
        )
        worker.start()

    def _download_worker(self, items, choice, token, install_ffmpeg, folder_name):
        cookie_file_path = ""
        try:
            from ..youtube_music.auth import (
                create_temporary_browser_auth_cookie_file,
                load_saved_playback_auth,
            )
            from ..youtube_music.dependencies import ensure_yt_dlp_executable_available
            from ..youtube_music.yt_dlp_runtime import find_all_available_javascript_runtimes

            ensure_yt_dlp_executable_available()

            if install_ffmpeg:
                wx.CallAfter(self._set_download_status, _("Instalando o FFmpeg..."))
                install_managed_ffmpeg(
                    progress_callback=self._make_ffmpeg_progress_callback(),
                    cancel_event=token.event,
                )
                wx.CallAfter(self._set_download_status, _("Baixando..."))

            ffmpeg_directory = find_ffmpeg_directory()
            plan = build_download_plan(choice, ffmpeg_available=ffmpeg_directory is not None)

            playback_auth = load_saved_playback_auth()
            if playback_auth.cookie_header:
                cookie_file_path = create_temporary_browser_auth_cookie_file(playback_auth.cookie_header)

            base_directory = os.path.join(choice.directory, folder_name) if folder_name else choice.directory
            js_runtimes = find_all_available_javascript_runtimes()

            # Nomes já usados em cada pasta de destino desta fila. Cada item recebe
            # a pasta e o nome antes de a fila começar, para dois downloads
            # simultâneos nunca disputarem o mesmo arquivo.
            used_stems_by_directory = {}
            jobs = []
            for item in items:
                # Um item de playlist ou álbum vai para a subpasta dela; os avulsos, para a pasta escolhida.
                directory = os.path.join(base_directory, item.folder) if item.folder else base_directory
                used_stems = used_stems_by_directory.get(directory)
                if used_stems is None:
                    used_stems = used_stems_by_directory[directory] = _existing_file_stems(directory)
                stem = preferred_stem(item, choice, download_file_stem(item.title))
                jobs.append((item, directory, unique_file_stem(stem, used_stems)))

            single = len(jobs) == 1
            stopped = threading.Event()
            finished_lock = threading.Lock()
            finished = [0]
            outcomes = [None] * len(jobs)

            def run_job(index):
                item, directory, file_stem = jobs[index]
                # A conta do YouTube só acompanha os pedidos ao próprio YouTube.
                from_youtube = is_youtube_url(item.url)
                try:
                    if stopped.is_set() or token.cancelled:
                        raise DownloadCancelled()
                    outcomes[index] = run_download(
                        item.url,
                        dataclasses.replace(choice, directory=directory),
                        plan,
                        ffmpeg_directory=str(ffmpeg_directory or ""),
                        cookie_file_path=cookie_file_path if from_youtube else "",
                        http_headers=playback_auth.yt_dlp_http_headers if from_youtube else None,
                        js_runtimes=js_runtimes,
                        file_stem=file_stem,
                        # Com vários itens ao mesmo tempo, o andamento é o de itens concluídos.
                        progress_callback=self._on_download_progress if single else None,
                        processing_callback=(lambda: wx.CallAfter(self._on_download_processing)) if single else None,
                        cancel_token=token,
                    )
                except DownloadCancelled as exc:
                    stopped.set()
                    outcomes[index] = exc
                except Exception as exc:
                    _logger.warning("Download failed: %s", exc)
                    outcomes[index] = exc
                with finished_lock:
                    finished[0] += 1
                    done = finished[0]
                if done < len(jobs) and not stopped.is_set():
                    wx.CallAfter(self._on_download_item_started, token, done + 1)

            wx.CallAfter(self._on_download_item_started, token, 1)
            with ThreadPoolExecutor(
                max_workers=min(PARALLEL_DOWNLOADS, len(jobs)), thread_name_prefix="keytune-download"
            ) as pool:
                list(pool.map(run_job, range(len(jobs))))

            cancelled = stopped.is_set() or token.cancelled
            results = [outcome for outcome in outcomes if outcome is not None and not isinstance(outcome, Exception)]
            failures = [
                (jobs[index][0].title, str(outcome))
                for index, outcome in enumerate(outcomes)
                if isinstance(outcome, Exception) and not isinstance(outcome, DownloadCancelled)
            ]
        except FFmpegInstallCancelled:
            wx.CallAfter(self._on_download_cancelled, token)
        except Exception as exc:
            _logger.warning("Download failed: %s", exc)
            wx.CallAfter(self._on_download_failed, token, str(exc))
        else:
            wx.CallAfter(
                self._dispatch_download_outcome, token, choice, plan, tuple(results), tuple(failures), len(items), cancelled
            )
        finally:
            if cookie_file_path:
                try:
                    os.remove(cookie_file_path)
                except OSError:
                    pass

    def _dispatch_download_outcome(self, token, choice, plan, results, failures, total, cancelled):
        if cancelled:
            self._on_download_cancelled(token, done=len(results), total=total)
        elif total == 1 and results:
            self._on_download_finished(token, choice, plan, results[0])
        elif total == 1:
            self._on_download_failed(token, failures[0][1] if failures else "")
        else:
            self._on_batch_download_finished(token, choice, plan, results, failures, total)

    def _make_ffmpeg_progress_callback(self):
        def report(downloaded, total):
            if total:
                self._on_download_progress_percent(int(downloaded * 100 / total))

        return report

    # -- Chamadas vindas da thread de download (sempre via wx.CallAfter) --------

    def _on_download_progress(self, progress):
        percent = progress.percent
        if percent is not None:
            self._on_download_progress_percent(percent)

    def _on_download_progress_percent(self, percent):
        now = time.monotonic()
        # Lida na thread de download; a barra só é atualizada de tempos em tempos.
        self._download_percent = percent
        if now - self._download_last_status_at < _STATUS_UPDATE_INTERVAL_SECONDS:
            return
        self._download_last_status_at = now
        wx.CallAfter(self._update_download_progress, percent)

    def _download_status_text(self, percent):
        if self._download_batch_total > 1:
            return _("Baixando {index} de {total}... {percent}%").format(
                index=self._download_batch_index, total=self._download_batch_total, percent=percent
            )
        return _("Baixando... {percent}%").format(percent=percent)

    def _update_download_progress(self, percent):
        """Texto da barra de status e barra de progresso, na thread da interface."""
        if not self._download_in_progress():
            return
        self._set_status_message(self._download_status_text(percent), auto_clear_ms=0)
        self._set_task_progress("download", self._download_overall_percent(percent))

    def _download_overall_percent(self, item_percent):
        # Numa fila, cada item vale uma fatia igual da barra.
        total = max(1, self._download_batch_total)
        return ((self._download_batch_index - 1) * 100 + item_percent) / total

    def _on_download_processing(self):
        if not self._download_in_progress():
            return
        self._set_status_message(_("Processando o arquivo..."), auto_clear_ms=0)
        self._set_task_progress("download", self._download_overall_percent(100))

    def _on_download_item_started(self, token, position):
        if self._download_token is not token:
            return
        self._download_batch_index = position
        self._download_percent = None
        self._set_task_progress("download", self._download_overall_percent(0) if position > 1 else None)
        if self._download_batch_total > 1:
            self._set_status_message(
                _("Baixando {index} de {total}...").format(index=position, total=self._download_batch_total),
                auto_clear_ms=0,
            )

    def _set_download_status(self, message):
        if self._download_in_progress():
            self._set_status_message(message, auto_clear_ms=0)

    def _finish_download_state(self, token):
        if self._download_token is not token:
            return False
        self._download_token = None
        self._download_percent = None
        self._download_batch_index = 1
        self._download_batch_total = 1
        self._clear_task_progress("download")
        return True

    def _on_download_finished(self, token, choice, plan, result):
        if not self._finish_download_state(token):
            return

        file_name = os.path.basename(result.paths[0]) if result.paths else ""
        parts = [_("Download concluído: {name}.").format(name=file_name)]
        if plan.reduced_without_ffmpeg:
            parts.append(_("Sem o FFmpeg, o arquivo foi baixado na qualidade original, sem conversão."))
        difference = describe_quality_difference(choice, result.height)
        if difference:
            parts.append(difference)
        format_difference = describe_format_difference(choice, result.paths)
        if format_difference:
            parts.append(format_difference)
        message = " ".join(parts)
        _logger.info("Download finished: %s", file_name)
        interface_sounds.play_for(self, interface_sounds.SOUND_DOWNLOAD_DONE)
        self._set_status_message(message)
        self._announce(message, ANNOUNCE_DOWNLOADS)

    def _on_batch_download_finished(self, token, choice, plan, results, failures, total):
        if not self._finish_download_state(token):
            return

        done = len(results)
        interface_sounds.play_for(
            self, interface_sounds.SOUND_DOWNLOAD_DONE if done else interface_sounds.SOUND_FAILURE
        )
        if done == 0:
            reason = failures[0][1] if failures else ""
            message = _("Não foi possível baixar nenhum dos {total} itens: {reason}").format(
                total=total, reason=reason
            )
        else:
            folder = _common_folder(results)
            if failures:
                message = _("Download concluído: {done} de {total} itens em {folder}. {failed} falharam.").format(
                    done=done, total=total, folder=folder, failed=len(failures)
                )
            else:
                message = _("Download concluído: {done} itens em {folder}.").format(done=done, folder=folder)
        parts = [message]
        if done and plan.reduced_without_ffmpeg:
            parts.append(_("Sem o FFmpeg, os arquivos foram baixados na qualidade original, sem conversão."))
        format_difference = describe_format_difference(
            choice, [path for result in results for path in result.paths]
        )
        if format_difference:
            parts.append(format_difference)
        message = " ".join(parts)
        for title, reason in failures:
            _logger.warning("Batch download item failed (%s): %s", title, reason)
        self._set_status_message(message)
        self._announce(message, ANNOUNCE_DOWNLOADS)
        if failures and done:
            wx.CallAfter(offer_task_failures, self, _("Falhas no download"), failures)

    def _on_download_failed(self, token, reason):
        if not self._finish_download_state(token):
            return
        message = _("Não foi possível baixar a mídia: {reason}").format(reason=reason)
        self._set_status_message(message)
        self._announce(message, ANNOUNCE_ERRORS)

    def _on_download_cancelled(self, token, done=0, total=1):
        if not self._finish_download_state(token):
            return
        if total > 1 and done:
            message = _("Download cancelado. {done} de {total} itens já foram baixados.").format(
                done=done, total=total
            )
        else:
            message = _("Download cancelado.")
        self._set_status_message(message)
        self._announce(message, ANNOUNCE_CONFIRMATIONS)

    def _offer_to_cancel_download(self):
        percent = self._download_percent
        if self._download_batch_total > 1:
            state_text = _("Download em andamento: item {index} de {total}.").format(
                index=self._download_batch_index, total=self._download_batch_total
            )
        elif percent is not None:
            state_text = _("Download em andamento: {percent}%.").format(percent=percent)
        else:
            state_text = _("Download em andamento.")
        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        response = wx.MessageBox(
            state_text + "\n\n" + _("Deseja cancelar o download?"),
            _("Baixar mídia"),
            wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION,
            self,
        )
        if response == wx.YES and self._download_token is not None:
            self._download_token.cancel()
