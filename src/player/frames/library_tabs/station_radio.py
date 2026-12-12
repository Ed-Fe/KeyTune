import threading

import wx

from ...constants import (
    REPEAT_OFF,
    YOUTUBE_MUSIC_RADIO_FETCH_LIMIT,
    YOUTUBE_MUSIC_RADIO_NEW_STATION_ATTEMPTS,
    YOUTUBE_MUSIC_RADIO_RECENT_LIMIT,
)
from ...i18n import _
from ...log import get_logger
from ...playlists import PlaylistState
from ...youtube_music.playlists import (
    extract_video_id_from_text,
    is_regular_youtube_media,
    is_youtube_music_media,
)
from ...youtube_music.related import youtube_related_content
from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS


_logger = get_logger(__name__)


class StationRadioMixin:
    """Create a fresh radio tab from the current YouTube Music track."""

    def _youtube_music_radio_recent_video_ids(self):
        recent = getattr(self, "_youtube_music_radio_recent", None)
        if not isinstance(recent, list):
            recent = []
            self._youtube_music_radio_recent = recent
        return recent

    def _remember_youtube_music_radio_playback(self, media_path):
        if not is_youtube_music_media(media_path):
            return False
        video_id = extract_video_id_from_text(media_path)
        if not video_id:
            return False

        recent = self._youtube_music_radio_recent_video_ids()
        recent[:] = [candidate for candidate in recent if candidate != video_id]
        recent.append(video_id)
        del recent[:-YOUTUBE_MUSIC_RADIO_RECENT_LIMIT]
        return True

    def _restore_youtube_music_radio_recent(self, values):
        if not isinstance(values, (list, tuple)):
            values = ()
        recent = []
        for value in values or ():
            video_id = str(value or "").strip()
            if video_id and video_id not in recent:
                recent.append(video_id)
        self._youtube_music_radio_recent = recent[-YOUTUBE_MUSIC_RADIO_RECENT_LIMIT:]

    def _youtube_music_radio_recent_for_session(self):
        return list(self._youtube_music_radio_recent_video_ids())

    def _new_station_excluded_video_ids(self, source_state, seed_video_id):
        excluded = set(self._youtube_music_radio_recent_video_ids())
        if isinstance(source_state, PlaylistState):
            last_seen_index = max(0, int(source_state.current_index or 0))
            for media_path in source_state.items[: last_seen_index + 1]:
                video_id = extract_video_id_from_text(media_path)
                if video_id:
                    excluded.add(video_id)
        excluded.discard(seed_video_id)
        return excluded

    def on_start_radio_from_current(self, _event=None):
        source_state = self._get_active_playlist_state()
        media_path = str(getattr(source_state, "current_media_path", "") or "").strip()
        if not media_path:
            self._announce(_("Nenhuma mídia está tocando para iniciar uma rádio."), ANNOUNCE_ERRORS)
            return False
        if not is_youtube_music_media(media_path):
            self._announce(_("A mídia atual não é uma faixa compatível do YouTube Music."), ANNOUNCE_ERRORS)
            return False

        seed_video_id = extract_video_id_from_text(media_path)
        youtube_music_service = self._youtube_music_service_for_playback()
        if not seed_video_id or youtube_music_service is None:
            self._announce(_("O serviço do YouTube Music não está disponível para iniciar a rádio."), ANNOUNCE_ERRORS)
            return False

        self._capture_active_playlist_state()
        source_label = self._media_label(media_path)
        excluded_video_ids = self._new_station_excluded_video_ids(source_state, seed_video_id)
        self._remember_youtube_music_radio_playback(media_path)
        self._related_autoplay = None

        target_index = self._create_empty_playlist_tab(select=False)
        target_state = self._get_playlist_state(target_index)
        if target_state is None:
            return False

        target_state.finish_library_load()
        target_state.clear_folder_location()
        target_state.title = _("Rádio: {name}").format(name=source_label)
        target_state.source_path = None
        target_state.shuffle_enabled = False
        target_state.repeat_mode = REPEAT_OFF
        target_state.radio_queue_playlist_id = None
        target_state.set_items_prepared(
            [media_path],
            {media_path: 0},
            [source_label],
            start_index=0,
        )
        target_state.last_position_ms = max(0, int(getattr(source_state, "last_position_ms", 0) or 0))
        target_state.was_playing = bool(getattr(source_state, "was_playing", False))

        self.notebook.SetPageText(target_index, target_state.title)
        # A posição da playlist de origem já foi guardada acima; a rádio nova
        # passa a ser a dona do player, que segue com a mesma mídia.
        self.active_playlist_index = target_index
        self._select_tab(target_index, announce=False)
        self._refresh_playlist_browser()
        message = _("Nova rádio iniciada com {name} como primeira faixa.").format(name=source_label)
        self._announce(message, ANNOUNCE_CONFIRMATIONS)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(_("Buscando músicas inéditas para a nova rádio."))

        self._fetch_new_station_tracks(
            target_state,
            media_path,
            seed_video_id,
            excluded_video_ids,
        )
        return True

    def _fetch_new_station_tracks(self, target_state, seed_media_path, seed_video_id, excluded_video_ids):
        youtube_music_service = self._youtube_music_service_for_playback()
        if youtube_music_service is None:
            return False

        def worker():
            known_video_ids = set(excluded_video_ids or ())
            known_video_ids.add(seed_video_id)
            radio_playlist_id = ""
            last_error = ""
            target_count = max(1, YOUTUBE_MUSIC_RADIO_FETCH_LIMIT - 1)
            collected_count = 0
            delivered_initial = False

            for attempt in range(YOUTUBE_MUSIC_RADIO_NEW_STATION_ATTEMPTS):
                try:
                    if is_regular_youtube_media(seed_media_path):
                        content = youtube_related_content(
                            seed_video_id,
                            limit=YOUTUBE_MUSIC_RADIO_FETCH_LIMIT,
                            exclude_video_ids=known_video_ids,
                        )
                    else:
                        content = youtube_music_service.get_radio_content(
                            seed_video_id,
                            limit=YOUTUBE_MUSIC_RADIO_FETCH_LIMIT,
                            exclude_video_ids=known_video_ids,
                            continue_playlist_id=radio_playlist_id or None,
                        )
                except Exception as exc:
                    last_error = str(exc) or exc.__class__.__name__
                    _logger.warning("Fresh YouTube Music radio fetch failed: %s", exc, exc_info=True)
                    continue

                item_urls = list(getattr(content, "item_urls", None) or [])
                item_labels = list(getattr(content, "item_labels", None) or [])
                if item_urls:
                    radio_playlist_id = str(getattr(content, "playlist_id", "") or "").strip() or radio_playlist_id
                batch_urls = []
                batch_labels = []
                for index, item_url in enumerate(item_urls):
                    video_id = extract_video_id_from_text(item_url)
                    if not video_id or video_id in known_video_ids:
                        continue
                    known_video_ids.add(video_id)
                    batch_urls.append(item_url)
                    batch_labels.append(item_labels[index] if index < len(item_labels) else "")
                    if collected_count + len(batch_urls) >= target_count:
                        break

                if not batch_urls:
                    continue

                collected_count += len(batch_urls)
                is_initial = not delivered_initial
                is_final = (
                    collected_count >= target_count
                    or attempt + 1 >= YOUTUBE_MUSIC_RADIO_NEW_STATION_ATTEMPTS
                )
                delivered_initial = True
                wx.CallAfter(
                    self._finish_new_station_tracks,
                    target_state,
                    seed_media_path,
                    batch_urls,
                    batch_labels,
                    radio_playlist_id,
                    last_error,
                    is_initial,
                    is_final,
                )
                if collected_count >= target_count:
                    return

            if not delivered_initial or collected_count < target_count:
                wx.CallAfter(
                    self._finish_new_station_tracks,
                    target_state,
                    seed_media_path,
                    [],
                    [],
                    radio_playlist_id,
                    last_error,
                    not delivered_initial,
                    True,
                )

        threading.Thread(target=worker, daemon=True).start()
        return True

    def _finish_new_station_tracks(
        self,
        target_state,
        seed_media_path,
        item_urls,
        item_labels,
        radio_playlist_id,
        error_message="",
        is_initial=True,
        is_final=True,
    ):
        if self._resolve_playlist_state_index(target_state) == wx.NOT_FOUND:
            return False
        if not target_state.items or target_state.items[0] != seed_media_path:
            return False

        if item_urls:
            browser = self._get_browser_panel() if hasattr(self, "_get_browser_panel") else None
            preserved_selection = None
            if not is_initial and browser is not None:
                if hasattr(browser, "_get_focused_index"):
                    preserved_selection = browser._get_focused_index()
                if (preserved_selection is None or preserved_selection < 0) and hasattr(browser, "get_selected_index"):
                    preserved_selection = browser.get_selected_index()

            inserted_items = target_state.append_items(item_urls, item_labels)
            if inserted_items:
                if radio_playlist_id:
                    target_state.radio_queue_playlist_id = str(radio_playlist_id).strip() or None
                if self._is_current_playlist_state(target_state):
                    self._refresh_playlist_browser()
                    if (
                        not is_initial
                        and browser is not None
                        and hasattr(browser, "_set_list_selection")
                        and preserved_selection is not None
                        and 0 <= preserved_selection < len(target_state.items)
                        and preserved_selection != target_state.current_index
                    ):
                        browser._set_list_selection(preserved_selection, ensure_visible=False)
                    if is_initial:
                        prefetch_upcoming = getattr(self, "_prefetch_upcoming_media_stream", None)
                        if callable(prefetch_upcoming):
                            prefetch_upcoming(target_state)

                total_tracks = len(target_state.items)
                if is_initial:
                    message = _("Nova rádio pronta com {count} músicas sem repetição recente.").format(
                        count=total_tracks
                    )
                    if hasattr(self, "_set_status_message"):
                        status_message = (
                            message
                            if is_final
                            else _("Nova rádio com {count} músicas; completando em segundo plano...").format(
                                count=total_tracks
                            )
                        )
                        self._set_status_message(status_message)
                    self._announce(message, ANNOUNCE_CONFIRMATIONS)
                elif is_final and hasattr(self, "_set_status_message"):
                    self._set_status_message(
                        _("Rádio atualizada com {count} músicas.").format(count=total_tracks)
                    )
                return True

            if is_initial:
                message = _("A rádio foi criada, mas o YouTube Music só retornou músicas já presentes na playlist.")
                if hasattr(self, "_set_status_message"):
                    self._set_status_message(message)
                self._announce(message, ANNOUNCE_ERRORS)
            elif is_final and hasattr(self, "_set_status_message") and len(target_state.items) > 1:
                self._set_status_message(
                    _("Rádio atualizada com {count} músicas.").format(count=len(target_state.items))
                )
            return False

        if not is_initial:
            if is_final and hasattr(self, "_set_status_message") and len(target_state.items) > 1:
                self._set_status_message(
                    _("Rádio atualizada com {count} músicas.").format(count=len(target_state.items))
                )
            return False

        if error_message:
            message = _("A rádio foi criada, mas não foi possível buscar músicas relacionadas: {error}.").format(
                error=error_message
            )
        else:
            message = _("A rádio foi criada, mas o YouTube Music não retornou músicas inéditas agora.")

        if hasattr(self, "_set_status_message"):
            self._set_status_message(message)
        self._announce(message, ANNOUNCE_ERRORS)
        return False
