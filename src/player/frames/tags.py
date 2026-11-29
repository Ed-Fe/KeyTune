"""Editor de tags (Arquivo > Editar tags, Ctrl+I).

Como converter e baixar: com o foco numa lista, age na seleção dela; fora de
uma lista, na mídia atual. As tags são lidas e gravadas fora da thread da
interface; o diálogo só diz o que mudar (``player/tags``).

Um arquivo que está tocando é solto do player antes de gravar, porque o
``mutagen`` pode reescrever o arquivo inteiro enquanto o MPV o lê, e no Windows
um arquivo aberto pode recusar a gravação. Depois a faixa volta a tocar do
mesmo ponto, pausada se estava pausada.
"""

import os
import threading

import wx

from ..announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PROGRESS
from ..i18n import _, ngettext
from ..log import get_logger
from ..tags.editor import FIELD_ARTIST, FIELD_TITLE, TagError, apply_plan, is_taggable, read_tags
from ..task_failures_dialog import offer_task_failures
from .background import run_in_background
from .selection import SCOPE_EXPLORER, SCOPE_PODCASTS, SCOPE_SEARCH, focused_list_scope, selected_list_entries


_logger = get_logger(__name__)

# A reprodução espera no máximo isto por um arquivo cujas tags estão sendo gravadas.
TAG_WRITE_PLAYBACK_WAIT_S = 60.0
# Ao fechar, o KeyTune espera o arquivo em gravação terminar, para não deixá-lo pela metade.
TAG_WRITE_SHUTDOWN_WAIT_S = 10.0

_PHASE_READING = "reading"
_PHASE_WRITING = "writing"


def _read_all(paths):
    """``(tags lidas, [(caminho, motivo)])``, na ordem de *paths*; roda fora da interface."""
    file_tags = []
    failures = []
    for path in paths:
        if not os.path.isfile(path):
            failures.append((path, _("O arquivo não foi encontrado.")))
            continue
        try:
            file_tags.append(read_tags(path))
        except TagError as exc:
            failures.append((path, str(exc)))
    return file_tags, failures


class FrameTagEditorMixin:
    def _tag_editor_busy(self):
        return getattr(self, "_tag_editor_phase", None) is not None

    def _tags_being_written(self, media_path):
        """Se as tags de *media_path* estão sendo gravadas agora; vale em qualquer thread."""
        done = getattr(self, "_tag_writing_done", None)
        paths = getattr(self, "_tag_writing_paths", None) or ()
        if done is None or done.is_set() or not media_path:
            return False
        matches = getattr(self, "_media_paths_match", None)
        if not callable(matches):
            return media_path in paths
        return any(matches(media_path, path) for path in paths)

    def _wait_until_tags_written(self, media_path, superseded=None):
        """Chamado pela thread de reprodução antes de abrir *media_path*.

        Espera a gravação das tags dele terminar, porque o ``mutagen`` pode estar
        reescrevendo o arquivo. Devolve ``False`` se *superseded* disser que um
        pedido mais novo chegou durante a espera.
        """
        if not self._tags_being_written(media_path):
            return True
        done = self._tag_writing_done
        waited = 0.0
        while waited < TAG_WRITE_PLAYBACK_WAIT_S and not done.wait(0.1):
            waited += 0.1
            if callable(superseded) and superseded():
                return False
        return True

    def _shutdown_tag_editor(self):
        """Ao fechar: não começa outro arquivo; o que está sendo gravado termina."""
        cancel = getattr(self, "_tag_writing_cancel", None)
        if cancel is not None:
            cancel.set()

    def _finish_tag_editor_shutdown(self):
        done = getattr(self, "_tag_writing_done", None)
        if done is not None and not done.is_set():
            _logger.info("Waiting for the tag writer to finish the current file.")
            done.wait(TAG_WRITE_SHUTDOWN_WAIT_S)

    # -- Comandos ---------------------------------------------------------
    def on_edit_tags_shortcut(self, _event=None):
        """Ctrl+I: com o foco numa lista edita a seleção dela; fora, a mídia atual."""
        scope = focused_list_scope(self)
        if scope == SCOPE_EXPLORER:
            self._explorer_with_media(self._explorer_selected_paths(), self._edit_tags_of_paths)
        elif scope in (SCOPE_SEARCH, SCOPE_PODCASTS):
            self._announce(_("O editor de tags funciona com arquivos do computador."), ANNOUNCE_ERRORS)
        elif scope:
            self.on_edit_tags_of_selection()
        else:
            self.on_edit_tags_of_current_media()

    def on_edit_tags_of_selection(self, _event=None):
        self._edit_tags_of_paths([path for path, _title in selected_list_entries(self)])

    def on_edit_tags_of_current_media(self, _event=None):
        state = self._get_active_playlist_state()
        media_path = str(getattr(state, "current_media_path", "") or "").strip() if state else ""
        if not media_path:
            self._announce(_("Nenhuma mídia está aberta para editar as tags."), ANNOUNCE_ERRORS)
            return
        self._edit_tags_of_paths([media_path])

    # -- Fluxo ------------------------------------------------------------
    def _edit_tags_of_paths(self, paths):
        phase = getattr(self, "_tag_editor_phase", None)
        if phase == _PHASE_WRITING:
            self._announce(_("Aguarde: as tags ainda estão sendo gravadas."), ANNOUNCE_ERRORS)
            return
        if phase == _PHASE_READING:
            self._announce(_("Aguarde: as tags ainda estão sendo lidas."), ANNOUNCE_ERRORS)
            return
        # O mesmo arquivo selecionado duas vezes conta uma só.
        paths = list(dict.fromkeys(str(path) for path in paths if path))
        accepted = [path for path in paths if is_taggable(path)]
        if not accepted:
            if paths and all("://" in path for path in paths):
                self._announce(_("O editor de tags funciona com arquivos do computador."), ANNOUNCE_ERRORS)
            else:
                self._announce(
                    _("Nenhum arquivo selecionado aceita tags. O editor aceita MP3, FLAC, Ogg, Opus e M4A."),
                    ANNOUNCE_ERRORS,
                )
            return
        left_out = len(paths) - len(accepted)
        if len(accepted) > 1:
            self._announce(_("Lendo as tags..."), ANNOUNCE_PROGRESS)
        self._tag_editor_phase = _PHASE_READING
        run_in_background(self, lambda: _read_all(accepted), lambda result: self._open_tag_editor(result, left_out))

    def _open_tag_editor(self, result, left_out):
        self._tag_editor_phase = None
        file_tags, failures = result
        left_out += len(failures)
        if not file_tags:
            if len(failures) == 1:
                self._announce(failures[0][1], ANNOUNCE_ERRORS)
            else:
                self._announce(_("Não foi possível ler as tags dos arquivos selecionados."), ANNOUNCE_ERRORS)
            return
        if left_out:
            self._announce(
                ngettext(
                    "{count} arquivo ficou de fora: não aceita tags ou não pôde ser lido.",
                    "{count} arquivos ficaram de fora: não aceitam tags ou não puderam ser lidos.",
                    left_out,
                ).format(count=left_out),
                ANNOUNCE_ERRORS,
            )

        from ..tags.dialog import TagEditorDialog

        dialog = TagEditorDialog(self, file_tags, announce=lambda message: self._announce(message, ANNOUNCE_CONFIRMATIONS))
        try:
            if dialog.ShowModal() != wx.ID_OK:
                return
            plan = dialog.get_plan()
        finally:
            dialog.Destroy()
        if not plan:
            self._announce(_("Nada mudou nas tags."), ANNOUNCE_CONFIRMATIONS)
            return
        self._write_tag_plan(plan, file_tags)

    def _write_tag_plan(self, plan, file_tags):
        paths = [path for path, _changes in plan]
        # Antes de soltar o arquivo: a partir daqui nada da reprodução o abre de novo
        # (nem o pré-carregamento da próxima faixa) até a gravação terminar.
        self._tag_writing_paths = paths
        self._tag_writing_cancel = threading.Event()
        self._tag_writing_done = threading.Event()
        self._tag_editor_phase = _PHASE_WRITING
        resume = self._release_files_for_tag_writing(paths)
        if len(plan) > 1:
            self._announce(_("Gravando as tags..."), ANNOUNCE_PROGRESS)
        cancel = self._tag_writing_cancel
        done = self._tag_writing_done

        def write():
            try:
                return apply_plan(plan, should_stop=cancel.is_set)
            except Exception as exc:  # nunca deixar o editor preso em "gravando"
                _logger.exception("Tag writing failed.")
                return [], [(path, str(exc)) for path in paths]
            finally:
                done.set()

        run_in_background(
            self,
            write,
            lambda result: self._finish_tag_writing(result, plan, file_tags, resume),
        )

    def _finish_tag_writing(self, result, plan, file_tags, resume):
        self._tag_editor_phase = None
        written, failures = result
        self._resume_after_tag_writing(resume)
        self._show_written_tags(written, plan, file_tags)

        if written and not failures:
            message = ngettext(
                "Tags salvas.",
                "Tags salvas em {count} arquivos.",
                len(written),
            ).format(count=len(written))
            self._announce(message, ANNOUNCE_CONFIRMATIONS)
        elif written:
            self._announce(
                _("Tags salvas em {written} de {total} arquivos.").format(written=len(written), total=len(plan)),
                ANNOUNCE_ERRORS,
            )
        elif len(failures) == 1:
            self._announce(failures[0][1], ANNOUNCE_ERRORS)
        else:
            self._announce(_("Nenhum arquivo foi gravado."), ANNOUNCE_ERRORS)

        if failures and len(plan) > 1:
            offer_task_failures(
                self,
                _("Editar tags"),
                [(os.path.basename(path), reason) for path, reason in failures],
            )

    def _show_written_tags(self, written, plan, file_tags):
        """Atualiza o nome dos itens na lista com o título e o artista novos."""
        apply_display = getattr(self, "_apply_media_display_metadata", None)
        if not callable(apply_display):
            return
        written = set(written)
        tags_by_path = {tags.path: tags for tags in file_tags}
        for path, changes in plan:
            if path not in written or not (FIELD_TITLE in changes.fields or FIELD_ARTIST in changes.fields):
                continue
            tags = tags_by_path.get(path)
            title = changes.fields.get(FIELD_TITLE, tags.title if tags else "")
            artist = changes.fields.get(FIELD_ARTIST, tags.artist if tags else "")
            if not title:
                # Sem título, o item volta a se chamar pelo nome do arquivo, como numa lista nova.
                title, artist = os.path.basename(path.rstrip("\\/")), ""
            try:
                apply_display(path, title, artist)
            except Exception:
                _logger.debug("Could not refresh the item label of %r.", path, exc_info=True)

    # -- O arquivo que está tocando ----------------------------------------
    def _release_files_for_tag_writing(self, paths):
        """Solta do player os arquivos a gravar; devolve como retomar a faixa atual, ou ``None``."""
        matches = getattr(self, "_media_paths_match", None)

        def is_target(media_path):
            if not media_path or not callable(matches):
                return False
            return any(matches(media_path, path) for path in paths)

        settle = getattr(self, "_settle_crossfade_before_seek", None)
        if callable(settle):
            settle()

        preload = getattr(self, "_preload", None)
        discard_preload = getattr(self, "_discard_preload", None)
        if preload and callable(discard_preload) and is_target(preload.get("media_path")):
            discard_preload("as tags do arquivo vão ser gravadas")

        player = getattr(self, "player", None)
        if player is None or player.get_media() is None:
            return None
        loaded_path = self._player_loaded_media_path()
        if not is_target(loaded_path):
            return None

        self._capture_active_playlist_state()
        state = self._get_active_playlist_state()
        tab_index = self._get_active_playlist_index()
        resume = None
        if state is not None and tab_index is not None and tab_index >= 0 and is_target(state.current_media_path):
            resume = {
                "media_path": state.current_media_path,
                "state": state,
                "position_ms": int(getattr(state, "last_position_ms", 0) or 0),
                "pause": not bool(getattr(state, "was_playing", False)),
            }
        # Um pedido de reprodução em andamento não pode reabrir o arquivo no meio da gravação.
        next_serial = getattr(self, "_next_playback_request_serial", None)
        if callable(next_serial):
            next_serial()
        self._stop_player(self._active_player_key, unload=True)
        return resume

    def _resume_after_tag_writing(self, resume):
        if not resume:
            return
        state = resume["state"]
        # A pessoa pode ter trocado de faixa ou fechado a aba enquanto as tags eram gravadas.
        if state.current_media_path != resume["media_path"]:
            return
        if self.player.get_media() is not None and self._player_loaded_media_path():
            return
        tab_index = self._resolve_playlist_state_index(state)
        if tab_index == wx.NOT_FOUND or tab_index is None:
            return
        self._queue_media_start(
            resume["media_path"],
            tab_index=tab_index,
            restore_position_ms=resume["position_ms"],
            pause_after_start=resume["pause"],
        )
