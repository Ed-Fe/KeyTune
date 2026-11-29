"""Capítulos da mídia que está tocando: ler, anunciar a troca e andar entre eles.

Os capítulos vêm primeiro do próprio arquivo, pelo MPV (M4B, MP3 com quadros
CHAP, MKV e outros). Quando o arquivo não traz nenhum e a mídia é um vídeo do
YouTube, eles vêm da página do vídeo, buscados numa thread à parte. Com o
YouTube.js ligado a busca é leve e acontece sozinha ao começar o vídeo; sem ele,
só quando a pessoa pede (próximo, anterior ou a lista), porque cai no yt-dlp.
"""

import threading
import time

import wx

from ...announcements import ANNOUNCE_CHAPTERS, ANNOUNCE_ERRORS, ANNOUNCE_NAVIGATION, ANNOUNCE_PLAYBACK, ANNOUNCE_PROGRESS
from ...chapters.models import (
    chapter_announcement,
    chapter_index_at,
    chapter_list_label,
    chapters_from_mpv,
    chapters_from_seconds,
    next_chapter_index,
    previous_chapter_index,
)
from ...i18n import _
from ...log import get_logger
from .helpers import is_music_youtube_url, is_youtube_music_media
from .live import is_live_media


_logger = get_logger(__name__)

_ACTION_NEXT = "next"
_ACTION_PREVIOUS = "previous"
_ACTION_LIST = "list"
# Uma lista pedida antes de os capítulos chegarem só abre se eles chegarem logo;
# depois disso, abrir uma janela sozinha tiraria o foco de onde a pessoa está.
_PENDING_LIST_MAX_SECONDS = 10.0


def _youtube_chapters_url(media_path):
    """O link do vídeo do YouTube cujos capítulos valem para *media_path*, ou ``""``."""
    media_path = str(media_path or "").strip()
    if not media_path or not is_youtube_music_media(media_path):
        return ""
    from ...youtube_music.playlists import extract_video_id_from_text

    return media_path if extract_video_id_from_text(media_path) else ""


def _youtube_automatic_fetch_allowed(media_url):
    """Buscar sozinho só os vídeos do youtube.com, e só com o YouTube.js (leve)."""
    if not media_url or is_music_youtube_url(media_url):
        return False
    try:
        from ...youtube_music.dependencies import youtubejs_resolver_enabled

        return bool(youtubejs_resolver_enabled())
    except Exception:
        return False


def _fetch_youtube_chapters(media_url):
    from ...youtube_music import chapters as youtube_chapters

    return chapters_from_seconds(
        (chapter.title, chapter.start_seconds) for chapter in youtube_chapters.media_chapters(media_url)
    )


class ChaptersMixin:
    # ------------------------------------------------------------------
    # Estado: um por mídia carregada, refeito quando a mídia muda.

    def _chapters_media_ready(self):
        player = getattr(self, "player", None)
        if player is None or player.get_media() is None:
            return False
        length = player.get_length()
        return length is not None and length > 0

    def _chapters_state(self, create=True):
        media_path = self._player_loaded_media_path()
        state = getattr(self, "_chapter_state", None)
        if not media_path:
            self._chapter_state = None
            return None
        if state is None or state.get("media_path") != media_path:
            if not create:
                return None
            state = {
                "media_path": media_path,
                "youtube_url": _youtube_chapters_url(media_path),
                "chapters": None,
                "mpv_read": False,
                "youtube_loading": False,
                "youtube_tried": False,
                "youtube_failed": False,
                "announced_index": None,
                "pending": None,
                "pending_at": None,
            }
            self._chapter_state = state
        return state

    def _read_chapters_from_player(self, state):
        """Lê os capítulos do MPV uma vez, depois que o arquivo abriu de fato."""
        if state["mpv_read"] or not self._chapters_media_ready():
            return
        state["mpv_read"] = True
        reader = getattr(self.player, "get_chapter_list", None)
        try:
            chapters = chapters_from_mpv(reader() if callable(reader) else ())
        except Exception as exc:
            _logger.warning("Could not read chapters from the player: %s", exc)
            chapters = ()
        if chapters or not state["youtube_url"]:
            state["chapters"] = chapters
        # Sem capítulos no arquivo de um vídeo do YouTube: fica em aberto até a busca.

    def _start_youtube_chapters_fetch(self, state):
        if state["youtube_loading"] or not state["youtube_url"]:
            return
        state["youtube_loading"] = True
        state["youtube_tried"] = True
        media_url = state["youtube_url"]

        def worker():
            try:
                chapters = _fetch_youtube_chapters(media_url)
            except Exception as exc:
                _logger.warning("Could not load the YouTube chapters of %s: %s", media_url, exc)
                chapters = None

            def deliver():
                if getattr(self, "_chapter_state", None) is not state:
                    return
                state["youtube_loading"] = False
                if chapters is None:
                    state["youtube_failed"] = True
                    pending, state["pending"] = state["pending"], None
                    if pending:
                        self._announce(_("Não foi possível carregar os capítulos agora."), ANNOUNCE_ERRORS)
                    return
                state["youtube_failed"] = False
                # O arquivo pode ter trazido capítulos enquanto a busca corria: valem os dele.
                if not state["chapters"]:
                    state["chapters"] = chapters
                self._run_pending_chapter_action(state)

            wx.CallAfter(deliver)

        threading.Thread(target=worker, daemon=True, name="chapters-fetch").start()

    # ------------------------------------------------------------------
    # Timer de progresso: anunciar a troca de capítulo durante a reprodução.

    def _maybe_announce_chapter_change(self):
        """Chamado pelo timer de progresso; ``True`` quando anunciou um capítulo novo."""
        player = getattr(self, "player", None)
        if player is None or player.get_media() is None or is_live_media(player.get_media()):
            return False
        state = self._chapters_state()
        if state is None:
            return False
        self._read_chapters_from_player(state)
        if state["chapters"] is None and state["mpv_read"] and not state["youtube_loading"]:
            # Um pedido feito antes de o arquivo abrir também espera pela busca.
            if state["pending"] or (
                not state["youtube_tried"] and _youtube_automatic_fetch_allowed(state["youtube_url"])
            ):
                self._start_youtube_chapters_fetch(state)
        if state["pending"] and state["chapters"] is not None:
            if state["pending"] == _ACTION_LIST:
                # A lista é uma janela modal: abri-la dentro do timer de progresso
                # pararia o resto do timer (AutoDJ, crossfade) enquanto ela estiver aberta.
                pending, state["pending"] = state["pending"], None
                wx.CallAfter(self._deliver_pending_chapter_action, state, pending, state.get("pending_at"))
            else:
                self._run_pending_chapter_action(state)
        chapters = state["chapters"]
        if not chapters:
            return False
        position = player.get_time()
        if position is None or position < 0:
            return False
        index = chapter_index_at(chapters, position)
        if state["announced_index"] is None:
            # A primeira leitura não fala: quem acabou de começar a faixa já ouviu o nome dela.
            state["announced_index"] = index
            return False
        if index == state["announced_index"]:
            return False
        state["announced_index"] = index
        if index < 0:
            return False
        self._announce(chapter_announcement(chapters, index), ANNOUNCE_CHAPTERS)
        return True

    # ------------------------------------------------------------------
    # Comandos: próximo, anterior e a lista.

    def go_to_next_chapter(self):
        return self._request_chapter_action(_ACTION_NEXT)

    def go_to_previous_chapter(self):
        return self._request_chapter_action(_ACTION_PREVIOUS)

    def show_chapter_list(self):
        return self._request_chapter_action(_ACTION_LIST)

    def _request_chapter_action(self, action):
        player = getattr(self, "player", None)
        media = player.get_media() if player is not None else None
        if media is None:
            self._announce(_("Nenhuma mídia carregada."), ANNOUNCE_ERRORS)
            return False
        if is_live_media(media):
            self._announce(_("Transmissões ao vivo não têm capítulos."), ANNOUNCE_ERRORS)
            return False
        state = self._chapters_state()
        if state is None:
            self._announce(_("Nenhuma mídia carregada."), ANNOUNCE_ERRORS)
            return False
        self._read_chapters_from_player(state)
        if state["chapters"] is not None:
            return self._perform_chapter_action(state, action)

        state["pending"] = action
        state["pending_at"] = time.monotonic()
        self._announce(_("Carregando os capítulos."), ANNOUNCE_PROGRESS)
        if state["mpv_read"] and state["youtube_url"] and not state["youtube_loading"]:
            self._start_youtube_chapters_fetch(state)
        return True

    def _run_pending_chapter_action(self, state):
        pending, state["pending"] = state["pending"], None
        return self._deliver_pending_chapter_action(state, pending, state.get("pending_at"))

    def _deliver_pending_chapter_action(self, state, pending, pending_at):
        if not pending or state["chapters"] is None:
            return False
        if (
            pending == _ACTION_LIST
            and state["chapters"]
            and pending_at is not None
            and time.monotonic() - pending_at > _PENDING_LIST_MAX_SECONDS
        ):
            self._announce(_("Capítulos carregados. Ctrl+Alt+P abre a lista."), ANNOUNCE_PROGRESS)
            return False
        if getattr(self, "_chapter_state", None) is not state or self._player_loaded_media_path() != state["media_path"]:
            return False
        return self._perform_chapter_action(state, pending)

    def _perform_chapter_action(self, state, action):
        chapters = state["chapters"]
        if not chapters:
            self._announce(_("Esta mídia não tem capítulos."), ANNOUNCE_ERRORS)
            return False
        if action == _ACTION_LIST:
            return self._open_chapter_list(state)
        position = self.player.get_time()
        if position is None or position < 0:
            position = 0
        if action == _ACTION_NEXT:
            target = next_chapter_index(chapters, position)
            if target is None:
                self._announce(_("Este é o último capítulo."), ANNOUNCE_NAVIGATION)
                return False
        else:
            target = previous_chapter_index(chapters, position)
            if target is None:
                self._announce(_("Este é o primeiro capítulo."), ANNOUNCE_NAVIGATION)
                return False
        return self._seek_to_chapter(state, target)

    def _open_chapter_list(self, state):
        from ...chapters.dialog import ChapterListDialog

        chapters = state["chapters"]
        position = self.player.get_time() or 0
        current = max(0, chapter_index_at(chapters, position))
        labels = [chapter_list_label(chapters, index) for index in range(len(chapters))]
        media_path = state["media_path"]
        with ChapterListDialog(
            self,
            labels=labels,
            selected_index=current,
            media_title=self._media_label(media_path),
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return False
            chosen = dialog.get_selected_index()
        # A mídia pode ter mudado enquanto a lista estava aberta.
        if chosen is None or getattr(self, "_chapter_state", None) is not state:
            return False
        if self._player_loaded_media_path() != media_path:
            return False
        return self._seek_to_chapter(state, chosen)

    def _seek_to_chapter(self, state, index):
        chapters = state["chapters"]
        if not chapters or not 0 <= index < len(chapters):
            return False
        self._settle_crossfade_before_seek()
        if self._player_loaded_media_path() != state["media_path"]:
            return False
        self.player.set_time(chapters[index].start_ms)
        state["announced_index"] = index
        self._update_time_bar()
        self._announce(chapter_announcement(chapters, index), ANNOUNCE_PLAYBACK)
        return True

    def _mark_chapter_announced_at(self, position_ms):
        """Depois de um salto que não é de capítulo (um marcador), o timer não
        anuncia o capítulo de chegada por cima do que acabou de ser dito."""
        state = getattr(self, "_chapter_state", None)
        if not state or not state.get("chapters"):
            return
        state["announced_index"] = chapter_index_at(state["chapters"], position_ms)

    def _settle_crossfade_before_seek(self):
        crossfade_state = getattr(self, "_crossfade_state", None)
        if not crossfade_state:
            return
        if crossfade_state.get("phase") == "running":
            self._finish_crossfade()
        else:
            self._cancel_crossfade_transition(
                stop_incoming=True, stop_outgoing=False, invalidate_requests=True, restore_selection=True,
            )
