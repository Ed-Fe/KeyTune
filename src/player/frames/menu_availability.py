"""Disponibilidade dos comandos enquanto a barra de menus está aberta."""

import wx

from ..convert.options import media_kind
from ..download.plan import download_source_url
from ..library import is_remote_media_path
from ..save_copy.snapshot import save_copy_command_available
from ..tags.editor import is_taggable
from ..youtube_music.playlists import extract_video_id_from_text
from .playback.live import is_live_media
from .selection import selected_list_entries


def bind_menu_availability(frame):
    suspended = []
    menus = (
        (frame.file_menu, _file_actions),
        (frame.playback_menu, _playback_actions),
        (frame.view_menu, _view_actions),
        (frame.library_menu, _library_actions),
    )

    def restore():
        while suspended:
            suspended.pop().Enable(True)

    def on_open(event):
        event.Skip()
        menu = event.GetMenu()
        actions = next((actions for root, actions in menus if menu is root), None)
        if actions is None:
            return
        restore()
        for item_id, available in actions(frame).items():
            item = menu.FindItemById(item_id)
            if item is not None and item.IsEnabled() and not available:
                item.Enable(False)
                suspended.append(item)

    def on_close(event):
        event.Skip()
        menu = event.GetMenu()
        if not event.IsPopup() and (menu is None or any(menu is root for root, _ in menus)):
            # A disponibilidade do menu aberto depende do contexto. Os
            # atalhos usam o contexto no momento em que são pressionados.
            restore()

    frame.Bind(wx.EVT_MENU_OPEN, on_open)
    frame.Bind(wx.EVT_MENU_CLOSE, on_close)


def _current_media_path(frame):
    state = frame._get_active_playlist_state()
    return str(getattr(state, "current_media_path", "") or "")


def _file_actions(frame):
    path = _current_media_path(frame)
    entries = selected_list_entries(frame)
    state = frame._get_playlist_state()
    playlist_items = getattr(state, "items", ()) if not getattr(state, "is_folder_tab", False) else ()
    converting = frame._convert_in_progress()
    downloading = frame._download_in_progress()
    player = getattr(frame, "player", None)
    media = player.get_media() if player is not None else None

    def convertible(source):
        return not is_remote_media_path(source) and bool(media_kind(source))

    availability = {
        "menu_convert_current_id": converting or convertible(path),
        "menu_convert_selection_id": converting or any(convertible(source) for source, _ in entries),
        "menu_download_media_id": downloading or (not is_live_media(media) and bool(download_source_url(path))),
        "menu_download_selection_id": any(download_source_url(source) for source, _ in entries),
        "menu_download_playlist_id": any(download_source_url(source) for source in playlist_items),
        "menu_edit_tags_id": bool(path and is_taggable(path)),
        "menu_close_media_id": bool(path),
    }
    return {getattr(frame, name): enabled for name, enabled in availability.items()}


def _playback_actions(frame):
    path = _current_media_path(frame)
    player = getattr(frame, "player", None)
    youtube = bool(path and extract_video_id_from_text(path))
    loaded = bool(path and player is not None and frame._media_paths_match(path, frame._player_loaded_media_path()))
    local = loaded and frame._subtitle_player_matches_current_media(player)
    subtitles = bool(local and frame._subtitle_tracks(player))
    availability = {
        "menu_stop_id": loaded,
        "menu_choose_audio_track_id": youtube or (loaded and len(player.list_audio_tracks()) > 1),
        "menu_load_subtitle_id": local,
        "menu_choose_subtitle_id": subtitles,
        "menu_start_radio_id": youtube,
        "menu_add_to_youtube_playlist_id": youtube,
        "menu_show_media_comments_id": youtube,
        "menu_show_media_details_id": youtube,
        "menu_show_media_live_chat_id": youtube and (not loaded or is_live_media(player.get_media())),
        "menu_show_media_transcript_id": youtube,
        # Durante uma cópia o comando continua ativo para oferecer o cancelamento.
        "menu_save_copy_with_effects_id": save_copy_command_available(
            path, saving=frame._save_copy_in_progress()
        ),
    }
    return {getattr(frame, name): enabled for name, enabled in availability.items()}


def _view_actions(frame):
    searchable = frame._item_search_browser() is not None
    return dict.fromkeys(
        (frame.menu_find_item_id, frame.menu_find_next_item_id, frame.menu_find_previous_item_id),
        searchable,
    )


def _library_actions(frame):
    available = frame._smart_library() is not None
    selected = available and bool(frame._smart_library_selected_media_paths())
    actions = dict.fromkeys(
        (
            frame.menu_search_library_id, frame.menu_continue_listening_id, frame.menu_open_favorites_id,
            frame.menu_playback_history_id, frame.menu_retrospective_id, frame.menu_clear_playback_history_id,
            frame.menu_index_library_folder_id, frame.menu_refresh_library_index_id,
            frame.menu_clear_resume_positions_id, frame.menu_clear_library_index_id,
            frame.menu_library_statistics_id,
        ),
        available,
    )
    actions.update(dict.fromkeys(
        (frame.menu_toggle_favorite_id, frame.menu_announce_library_marks_id, *frame._rating_menu_actions),
        selected,
    ))
    return actions
