"""Repetição A-B: repetir um trecho da faixa até a pessoa desligar.

A mesma tecla faz as três coisas, na ordem: marca o início, marca o fim (e o
trecho começa a repetir) e desliga. O trecho também pode vir dos marcadores:
do marcador em que a mídia está até o seguinte.

Quem repete é o MPV; o início marcado e ainda sem fim fica só aqui, preso à
mídia, porque o MPV com só o ponto A repetiria do fim do arquivo até ele.
Trocar de faixa desfaz a repetição (o ``MPVPlayer`` limpa os pontos ao abrir
outro arquivo). Enquanto o trecho repete, a faixa não chega ao fim: o
temporizador de progresso não prepara a próxima nem começa o crossfade.
"""

from ...ab_repeat import ab_range_between_bookmarks, ordered_ab_range
from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PLAYBACK
from ...i18n import _
from ...position_text import format_position
from .live import is_live_media


class AbRepeatMixin:
    def _ab_repeat_target(self):
        """``(player, caminho da mídia, posição em ms)``, ou ``(None, None, None)`` com o aviso dado."""
        settle = getattr(self, "_settle_crossfade_before_seek", None)
        if callable(settle):
            settle()
        player = getattr(self, "player", None)
        media = player.get_media() if player is not None else None
        media_path = self._player_loaded_media_path() if media is not None else None
        if media is None or not media_path:
            self._announce(_("Nenhuma mídia carregada."), ANNOUNCE_ERRORS)
            return None, None, None
        if is_live_media(media):
            self._announce(_("Transmissões ao vivo não aceitam repetição A-B."), ANNOUNCE_ERRORS)
            return None, None, None
        if not callable(getattr(player, "set_ab_loop", None)):
            self._announce(_("A repetição A-B não está disponível neste player."), ANNOUNCE_ERRORS)
            return None, None, None
        position = player.get_time()
        if position is None or position < 0:
            position = 0
        return player, media_path, int(position)

    def _current_ab_loop(self, player=None):
        player = player if player is not None else getattr(self, "player", None)
        get_loop = getattr(player, "get_ab_loop", None)
        if not callable(get_loop):
            return None
        try:
            return get_loop()
        except Exception:
            return None

    def _ab_repeat_active(self):
        """Se um trecho está repetindo agora (a faixa não chega ao fim enquanto isso)."""
        return self._current_ab_loop() is not None

    def _pending_ab_start(self, media_path):
        pending = getattr(self, "_ab_repeat_pending_start", None)
        if not pending or pending[0] != media_path:
            return None
        return pending[1]

    # ------------------------------------------------------------------
    def toggle_ab_repeat(self):
        """Marca o início, depois o fim (e repete), depois desliga."""
        player, media_path, position = self._ab_repeat_target()
        if player is None:
            return False
        if self._current_ab_loop(player) is not None:
            return self.clear_ab_repeat()
        start = self._pending_ab_start(media_path)
        if start is None:
            self._ab_repeat_pending_start = (media_path, position)
            self._announce(
                _("Início da repetição em {position}. Marque o fim do trecho.").format(
                    position=format_position(position)
                ),
                ANNOUNCE_CONFIRMATIONS,
            )
            return True
        loop = ordered_ab_range(start, position)
        if loop is None:
            self._announce(
                _("O trecho precisa ter pelo menos meio segundo. O início continua em {position}.").format(
                    position=format_position(start),
                ),
                ANNOUNCE_ERRORS,
            )
            return False
        return self._start_ab_repeat(player, *loop)

    def repeat_between_bookmarks(self):
        """Repete do marcador em que a mídia está (ou do começo) até o marcador seguinte."""
        player, media_path, position = self._ab_repeat_target()
        if player is None:
            return False
        bookmarks = self._bookmarks_store().bookmarks_for(media_path)
        if not bookmarks:
            self._announce(_("Esta mídia não tem marcadores."), ANNOUNCE_ERRORS)
            return False
        loop = ab_range_between_bookmarks(bookmarks, position)
        if loop is None:
            self._announce(_("Não há marcador depois deste ponto."), ANNOUNCE_ERRORS)
            return False
        return self._start_ab_repeat(player, *loop)

    def clear_ab_repeat(self):
        player = getattr(self, "player", None)
        had_pending = getattr(self, "_ab_repeat_pending_start", None) is not None
        self._ab_repeat_pending_start = None
        if self._current_ab_loop(player) is None:
            if had_pending:
                self._announce(_("Início da repetição desmarcado."), ANNOUNCE_CONFIRMATIONS)
            else:
                self._announce(_("Nenhuma repetição A-B ligada."), ANNOUNCE_ERRORS)
            return had_pending
        try:
            player.clear_ab_loop()
        except Exception:
            pass
        self._announce(_("Repetição A-B desligada."), ANNOUNCE_CONFIRMATIONS)
        return True

    def _start_ab_repeat(self, player, start_ms, end_ms):
        self._ab_repeat_pending_start = None
        if not player.set_ab_loop(start_ms, end_ms):
            self._announce(_("Não foi possível ligar a repetição A-B."), ANNOUNCE_ERRORS)
            return False
        # O trecho começa a tocar do início, como quem ouve de novo.
        player.set_time(start_ms)
        mark_chapter = getattr(self, "_mark_chapter_announced_at", None)
        if callable(mark_chapter):
            mark_chapter(start_ms)
        self._update_time_bar()
        self._announce(
            _("Repetindo de {start} a {end}.").format(
                start=format_position(start_ms),
                end=format_position(end_ms),
            ),
            ANNOUNCE_PLAYBACK,
        )
        return True

    def _ab_repeat_status_text(self):
        """Uma frase para o anúncio de status, ou ``""`` sem repetição A-B."""
        loop = self._current_ab_loop()
        if loop is not None:
            return _("Repetindo de {start} a {end}.").format(
                start=format_position(loop[0]), end=format_position(loop[1])
            )
        media_path = self._player_loaded_media_path() if getattr(self, "player", None) is not None else None
        start = self._pending_ab_start(media_path) if media_path else None
        if start is not None:
            return _("Início da repetição em {position}.").format(position=format_position(start))
        return ""

