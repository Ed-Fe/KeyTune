import os
import random
from collections.abc import Callable
from dataclasses import dataclass, field

from ..constants import REPEAT_MODES, REPEAT_OFF
from ..equalizer.models import DEFAULT_EQUALIZER_PRESET_ID
from ..folder_sort import FOLDER_SORT_NAME, FOLDER_SORT_OPTIONS
from .autodj_settings import PlaylistAutoDJSettings
from .titles import build_playlist_title


TAB_TYPE_PLAYLIST = "playlist"
TAB_TYPE_FOLDER = "folder"
TAB_TYPE_SCREEN = "screen"
# Quantas faixas ouvidas no aleatório Anterior consegue refazer.
SHUFFLE_HISTORY_LIMIT = 200


@dataclass
class ScreenTabState:
    title: str
    screen_id: str
    activation_message: str | None = None
    on_activate: Callable[[], None] | None = None
    on_close: Callable[[], None] | None = None
    persist_session: bool = False
    return_to_tab_index: int | None = None
    return_focus_mode: str | None = None
    tab_type: str = TAB_TYPE_SCREEN

    @property
    def is_empty(self):
        return False

    @property
    def is_folder_tab(self):
        return False

    @property
    def is_screen_tab(self):
        return True


@dataclass
class PlaylistState:
    title: str
    items: list[str] = field(default_factory=list)
    item_index_map: dict[str, int] = field(default_factory=dict)
    custom_queue: list[str] = field(default_factory=list)
    is_loading: bool = False
    loading_message: str | None = None
    library_request_serial: int = 0
    current_index: int = -1
    current_media_path: str | None = None
    last_position_ms: int = 0
    was_playing: bool = False
    source_path: str | None = None
    shuffle_enabled: bool = False
    repeat_mode: str = REPEAT_OFF
    playback_order: list[int] = field(default_factory=list)
    playback_order_position: int = 0
    shuffle_history: list[str] = field(default_factory=list)
    shuffle_history_cursor: int = -1
    # Em que ordem aleatória (``playback_order_generation``) cada entrada do
    # histórico foi ouvida; None quando não se sabe. Anterior, no começo do
    # histórico, só refaz a ordem atual a partir de uma faixa ouvida nela.
    shuffle_history_orders: list = field(default_factory=list)
    playback_order_generation: int = 0
    autodj_next_path: str | None = None
    autodj_session: bool = False
    # Os Shorts do YouTube: cada item repete até o próximo, e a fila se enche sozinha.
    shorts_session: bool = False
    shorts_loading: bool = False
    shorts_advance_when_loaded: bool = False
    # A aba Fora da playlist (Enter do explorador, arquivo aberto pelo Windows): trocada a cada vez.
    standalone_tab: bool = False
    autodj_source_title: str | None = None
    autodj_source_items: list[str] = field(default_factory=list)
    autodj_source_labels: list[str] = field(default_factory=list)
    autodj_remaining_items: list[str] = field(default_factory=list)
    autodj_history: list[str] = field(default_factory=list)
    autodj_preparation_paused: bool = False
    autodj_waiting_for_next: bool = False
    tab_type: str = TAB_TYPE_PLAYLIST
    folder_root_path: str | None = None
    folder_current_path: str | None = None
    folder_selected_path: str | None = None
    folder_entries: list = field(default_factory=list)
    folder_entry_index_map: dict[str, int] = field(default_factory=dict)
    folder_entries_loaded: bool = False
    folder_entries_revision: int = 0
    folder_sort_by: str = FOLDER_SORT_NAME
    folder_sort_descending: bool = False
    browser_item_labels: list[str] = field(default_factory=list)
    items_revision: int = 0
    # Radio queue that produced the last related-autoplay batch, so the next
    # fetch can continue it instead of opening a new radio around the seed.
    radio_queue_playlist_id: str | None = None
    # False: a aba segue o equalizador padrão das preferências, e os dois
    # campos abaixo não valem. True: ela usa os dela.
    equalizer_custom: bool = False
    equalizer_enabled: bool = False
    equalizer_preset_id: str = DEFAULT_EQUALIZER_PRESET_ID
    playback_gain_db: float = 0.0
    # AutoDJ e crossfade desta playlist; o que ficar vazio segue as preferências.
    autodj_settings: PlaylistAutoDJSettings = field(default_factory=PlaylistAutoDJSettings)

    @property
    def is_empty(self):
        return not self.is_folder_tab and not self.items and not self.current_media_path

    @property
    def is_folder_tab(self):
        return self.tab_type == TAB_TYPE_FOLDER

    @property
    def is_screen_tab(self):
        return False

    @property
    def item_count(self):
        return len(self.items)

    def clear(self):
        self.is_loading = False
        self.loading_message = None
        self.items = []
        self.item_index_map = {}
        self.custom_queue = []
        self.browser_item_labels = []
        self.items_revision += 1
        self.current_index = -1
        self.current_media_path = None
        self.last_position_ms = 0
        self.was_playing = False
        self.playback_order = []
        self.playback_order_position = 0
        self.shuffle_history = []
        self.shuffle_history_cursor = -1
        self.autodj_next_path = None
        self.autodj_session = False
        self.autodj_source_title = None
        self.autodj_source_items = []
        self.autodj_source_labels = []
        self.autodj_remaining_items = []
        self.autodj_history = []
        self.autodj_preparation_paused = False
        self.autodj_waiting_for_next = False
        self.playback_gain_db = 0.0

    def _fallback_browser_item_label(self, item):
        normalized_item = str(item or "")
        return os.path.basename(normalized_item) or normalized_item

    def _normalize_browser_item_labels(self, labels):
        labels_by_item = {}
        for item, label in zip(self.items, labels or []):
            normalized_label = str(label or "").strip()
            if normalized_label:
                labels_by_item.setdefault(item, []).append(normalized_label)

        normalized_labels = []
        for item in self.items:
            existing_labels = labels_by_item.get(item)
            if existing_labels:
                normalized_labels.append(existing_labels.pop(0))
            else:
                normalized_labels.append(self._fallback_browser_item_label(item))

        return normalized_labels

    def _apply_prepared_items(self, items, item_index_map, browser_item_labels):
        # Qualquer outra mudança nos itens faz da aba uma playlist comum: o
        # próximo arquivo aberto não pode apagar o que o usuário pôs ali.
        self.standalone_tab = False
        self.items = items if isinstance(items, list) else list(items)
        self.item_index_map = dict(item_index_map or {})
        self.browser_item_labels = self._normalize_browser_item_labels(browser_item_labels)
        self.items_revision += 1

    def refresh_browser_item_labels(self):
        self.item_index_map = {item: index for index, item in enumerate(self.items)}
        self.browser_item_labels = self._normalize_browser_item_labels(self.browser_item_labels)
        self.items_revision += 1

    def contains_item(self, media_path):
        return media_path in self.item_index_map

    def index_of_item(self, media_path):
        return self.item_index_map.get(media_path)

    def begin_library_load(self, message):
        self.is_loading = True
        self.loading_message = str(message or "").strip() or None

    def finish_library_load(self):
        self.is_loading = False
        self.loading_message = None

    def set_items(self, items, start_index=0, auto_select=True):
        normalized_items = list(items)
        self._apply_prepared_items(
            normalized_items,
            {item: index for index, item in enumerate(normalized_items)},
            [os.path.basename(item) or item for item in normalized_items],
        )
        if not self.items:
            self.current_index = -1
            self.current_media_path = None
            self.last_position_ms = 0
            self.was_playing = False
            self.playback_order = []
            self.playback_order_position = 0
            self.shuffle_history = []
            self.shuffle_history_cursor = -1
            self.custom_queue = []
            self.autodj_next_path = None
            return

        self.shuffle_history = []
        self.shuffle_history_cursor = -1
        if auto_select:
            self.select_index(start_index)
        else:
            self.current_index = -1
            self.current_media_path = None
            self.last_position_ms = 0
            self.was_playing = False
            self.reset_playback_order(preferred_index=0)

    def append_items(self, new_items, new_labels=None):
        """Append *new_items*, skipping any already in the playlist.

        Returns the list of paths actually inserted (a subset of
        *new_items*, in order), so callers that report a count or assume a
        specific resulting index can rely on what really landed rather than
        on ``len(new_items)``.
        """
        raw_new_items = [str(item) for item in new_items if item]
        if not raw_new_items:
            return []

        padded_labels = list(new_labels or []) + [None] * len(raw_new_items)
        seen_paths = set(self.item_index_map)
        normalized_new_items = []
        normalized_new_labels = []
        for item, label in zip(raw_new_items, padded_labels):
            if item in seen_paths:
                # Already in the playlist (e.g. a radio/related fetch
                # surfacing a track that's already queued): skip it instead
                # of creating a literal duplicate entry that can play again.
                continue
            seen_paths.add(item)
            normalized_new_items.append(item)
            normalized_new_labels.append(label)

        if not normalized_new_items:
            return []

        combined_items = self.items + normalized_new_items
        combined_labels = list(self.browser_item_labels) + [
            str(label or "").strip() or self._fallback_browser_item_label(item)
            for item, label in zip(normalized_new_items, normalized_new_labels)
        ]
        self._apply_prepared_items(
            combined_items,
            {item: index for index, item in enumerate(combined_items)},
            combined_labels,
        )
        self.sync_playback_order()
        return normalized_new_items

    def enqueue_item(self, media_path, label=None):
        if not media_path:
            return False

        normalized_path = str(media_path)
        if normalized_path not in self.item_index_map:
            # append_items() -> sync_playback_order() already merges a
            # brand-new index into the still-upcoming part of the shuffle
            # order (or appends it in order when shuffle is off); no need to
            # hand-roll that here too.
            self.append_items([normalized_path], [label])

        if normalized_path not in self.item_index_map:
            return False
        if normalized_path in self.custom_queue:
            return False

        self.custom_queue.append(normalized_path)
        return True

    def dequeue_item(self, media_path):
        normalized_path = str(media_path)
        if normalized_path not in self.custom_queue:
            return False
        self.custom_queue = [path for path in self.custom_queue if path != normalized_path]
        return True

    def is_queued(self, media_path):
        return str(media_path) in self.custom_queue

    def clear_queue(self):
        had_entries = bool(self.custom_queue)
        self.custom_queue = []
        return had_entries

    def queue_paths(self):
        # Only surface entries that still resolve to a playlist item; stale
        # paths (removed meanwhile) are dropped so the manager never lists them.
        resolved = [path for path in self.custom_queue if path in self.item_index_map]
        if len(resolved) != len(self.custom_queue):
            self.custom_queue = resolved
        return list(resolved)

    def remove_queue_entry(self, position):
        self.queue_paths()
        if not 0 <= position < len(self.custom_queue):
            return None
        return self.custom_queue.pop(position)

    def move_queue_entry(self, position, direction):
        self.queue_paths()
        if not 0 <= position < len(self.custom_queue):
            return None
        target = position + (1 if direction > 0 else -1)
        if not 0 <= target < len(self.custom_queue):
            return None
        self.custom_queue[position], self.custom_queue[target] = (
            self.custom_queue[target],
            self.custom_queue[position],
        )
        return target

    def set_items_prepared(self, items, item_index_map, browser_item_labels, start_index=0, auto_select=True):
        self._apply_prepared_items(items, item_index_map, browser_item_labels)
        if not self.items:
            self.current_index = -1
            self.current_media_path = None
            self.last_position_ms = 0
            self.was_playing = False
            self.playback_order = []
            self.playback_order_position = 0
            self.shuffle_history = []
            self.shuffle_history_cursor = -1
            self.custom_queue = []
            self.autodj_next_path = None
            return

        self.shuffle_history = []
        self.shuffle_history_cursor = -1
        if auto_select:
            self.select_index(start_index)
        else:
            self.current_index = -1
            self.current_media_path = None
            self.last_position_ms = 0
            self.was_playing = False
            self.reset_playback_order(preferred_index=0)

    def set_folder_location(self, root_path, current_path=None, selected_path=None):
        normalized_root_path = os.path.abspath(os.path.normpath(str(root_path or "")))
        normalized_current_path = current_path or normalized_root_path
        normalized_current_path = os.path.abspath(os.path.normpath(str(normalized_current_path or normalized_root_path)))

        self.tab_type = TAB_TYPE_FOLDER
        self.folder_root_path = normalized_root_path
        self.folder_current_path = normalized_current_path
        self.folder_selected_path = str(selected_path or "").strip() or None
        self.folder_entries = []
        self.folder_entry_index_map = {}
        self.folder_entries_loaded = False
        self.folder_entries_revision += 1

    def clear_folder_location(self):
        self.tab_type = TAB_TYPE_PLAYLIST
        self.folder_root_path = None
        self.folder_current_path = None
        self.folder_selected_path = None
        self.folder_entries = []
        self.folder_entry_index_map = {}
        self.folder_entries_loaded = False
        self.folder_entries_revision += 1

    def set_folder_entries(self, entries, entry_index_map=None):
        self.folder_entries = entries if isinstance(entries, list) else list(entries)
        self.folder_entry_index_map = dict(entry_index_map or {})
        self.folder_entries_loaded = True
        self.folder_entries_revision += 1

    def reorder_items(self, items, browser_item_labels=None):
        """Reorder items without changing the current media or queued paths."""
        old_items = list(self.items)
        old_playback_paths = [
            old_items[index]
            for index in self.playback_order
            if 0 <= index < len(old_items)
        ]
        current_media_path = self.current_media_path
        normalized_items = list(items)
        if browser_item_labels is None:
            labels_by_item = dict(zip(old_items, self.browser_item_labels))
            browser_item_labels = [labels_by_item.get(item) for item in normalized_items]
        self._apply_prepared_items(
            normalized_items,
            {item: index for index, item in enumerate(normalized_items)},
            list(browser_item_labels),
        )
        self.current_index = self.item_index_map.get(current_media_path, -1)
        if self.current_index < 0:
            self.current_media_path = None

        if self.shuffle_enabled:
            self.playback_order = [
                self.item_index_map[path]
                for path in old_playback_paths
                if path in self.item_index_map
            ]
            missing_indices = [index for index in range(len(self.items)) if index not in self.playback_order]
            self.playback_order.extend(missing_indices)
        else:
            self.playback_order = list(range(len(self.items)))
        self.playback_order_position = (
            self.playback_order.index(self.current_index)
            if self.current_index in self.playback_order
            else 0
        )
        # O histórico guarda caminhos: reordenar não muda o que ele aponta.
        self._prune_shuffle_history()

    def set_current_media_path(self, media_path):
        media_index = self.index_of_item(media_path)
        if not self.items or media_index is None:
            self.current_index = -1
            self.current_media_path = None
            self.last_position_ms = 0
            self.was_playing = False
            self.sync_playback_order()
            return None

        return self.select_index(media_index)

    def _aligned_shuffle_history_orders(self):
        """``shuffle_history_orders`` do tamanho do histórico.

        Quem troca o histórico por fora (ligar o aleatório, por exemplo) não
        mexe nesta lista: as voltas ficam desconhecidas.
        """
        if len(self.shuffle_history_orders) != len(self.shuffle_history):
            self.shuffle_history_orders = [None] * len(self.shuffle_history)
        return self.shuffle_history_orders

    def _record_shuffle_history(self, index):
        if not self.items or not 0 <= index < len(self.items):
            return
        media_path = self.items[index]
        orders = self._aligned_shuffle_history_orders()
        if (
            0 <= self.shuffle_history_cursor < len(self.shuffle_history)
            and self.shuffle_history[self.shuffle_history_cursor] == media_path
        ):
            return
        keep = self.shuffle_history_cursor + 1 if self.shuffle_history_cursor >= 0 else 0
        truncated = self.shuffle_history[:keep]
        truncated_orders = orders[:keep]
        truncated.append(media_path)
        truncated_orders.append(self.playback_order_generation)
        self.shuffle_history = truncated[-SHUFFLE_HISTORY_LIMIT:]
        self.shuffle_history_orders = truncated_orders[-SHUFFLE_HISTORY_LIMIT:]
        self.shuffle_history_cursor = len(self.shuffle_history) - 1

    def forget_failed_shuffle_entry(self, media_path, direction):
        """Drop the track that failed to play from the shuffle history.

        The history only keeps what was actually heard, so Previous after a
        skipped failure goes back to the track before it, never to the one
        that never played. The cursor is left where the next move in
        ``direction`` lands on the neighbour of the dropped entry.
        """
        if not self.shuffle_enabled or not media_path:
            return False
        cursor = self.shuffle_history_cursor
        if not 0 <= cursor < len(self.shuffle_history):
            return False
        if self.shuffle_history[cursor] != media_path:
            return False
        self._aligned_shuffle_history_orders().pop(cursor)
        self.shuffle_history.pop(cursor)
        if not self.shuffle_history:
            self.shuffle_history_cursor = -1
        elif direction < 0:
            # Moving back: the entry that followed the dropped one slides into
            # its place, so the next step (cursor - 1) lands on the one before.
            # A backward step always leaves a later entry behind it, so the
            # cursor stays inside the history.
            self.shuffle_history_cursor = min(cursor, len(self.shuffle_history) - 1)
        else:
            # Moving forward: the next step is cursor + 1, the entry that
            # followed the dropped one (or a new draw when there is none).
            self.shuffle_history_cursor = cursor - 1
        return True

    def _shuffle_history_reached_start(self):
        # With a history of what was heard, Previous stops at its first entry
        # rather than jumping to some point of the shuffled order.
        return 0 <= self.shuffle_history_cursor < len(self.shuffle_history) and self.shuffle_history_cursor == 0

    def _order_position_before_shuffle_history(self):
        """Where Previous goes, with repeat-all on, from the first entry of the history.

        Nothing heard comes before it, so Previous walks back through the
        shuffled order: from its first track, it wraps to the last one. When
        that entry was heard in an earlier order (a new lap, or a track
        picked directly, reshuffles it), its place in the current order means
        nothing, so Previous goes to the last track of the current order.
        """
        if not self.playback_order:
            return None
        last_position = len(self.playback_order) - 1
        orders = self._aligned_shuffle_history_orders()
        if not self.shuffle_history or orders[0] != self.playback_order_generation:
            return last_position
        first_index = self.item_index_map.get(self.shuffle_history[0])
        if first_index not in self.playback_order:
            return last_position
        position = self.playback_order.index(first_index) - 1
        return position if position >= 0 else last_position

    def _step_back_before_shuffle_history(self):
        position = self._order_position_before_shuffle_history()
        if position is None:
            return None
        self.playback_order_position = position
        self.select_index(self.playback_order[position], reset_playback_order=False, record_history=False)
        # A faixa entra antes do começo do histórico: Próximo volta pelo mesmo
        # caminho até a faixa de onde se recuou.
        media_path = self.current_media_path
        orders = self._aligned_shuffle_history_orders()
        if self.shuffle_history and self.shuffle_history[0] == media_path:
            orders[0] = self.playback_order_generation
        else:
            self.shuffle_history = ([media_path] + self.shuffle_history)[:SHUFFLE_HISTORY_LIMIT]
            self.shuffle_history_orders = ([self.playback_order_generation] + orders)[:SHUFFLE_HISTORY_LIMIT]
        self.shuffle_history_cursor = 0
        return media_path

    def _prune_shuffle_history(self):
        """Drop history entries whose track left the playlist.

        The history stores media paths, so removing or moving other items
        never makes it point at a different song. The cursor keeps pointing
        at the same entry, or at the nearest earlier one if its own entry
        was removed.
        """
        if not self.items:
            self.shuffle_history = []
            self.shuffle_history_cursor = -1
            return
        kept = []
        kept_orders = []
        new_cursor = -1
        orders = self._aligned_shuffle_history_orders()
        for position, media_path in enumerate(self.shuffle_history):
            if isinstance(media_path, str) and media_path in self.item_index_map:
                kept.append(media_path)
                kept_orders.append(orders[position])
                if position <= self.shuffle_history_cursor:
                    new_cursor = len(kept) - 1
        self.shuffle_history = kept
        self.shuffle_history_orders = kept_orders
        self.shuffle_history_cursor = new_cursor if kept else -1

    def _shuffle_history_index(self, position):
        if not 0 <= position < len(self.shuffle_history):
            return None
        return self.item_index_map.get(self.shuffle_history[position])

    def snapshot_playback_position(self):
        """Capture the playback selection/order fields so a failed switch can roll back."""
        return {
            "current_index": self.current_index,
            "current_media_path": self.current_media_path,
            "last_position_ms": self.last_position_ms,
            "was_playing": self.was_playing,
            "custom_queue": list(self.custom_queue),
            "autodj_next_path": self.autodj_next_path,
            "autodj_history": list(self.autodj_history),
            "playback_order": list(self.playback_order),
            "playback_order_position": self.playback_order_position,
            "shuffle_history": list(self.shuffle_history),
            "shuffle_history_cursor": self.shuffle_history_cursor,
            "shuffle_history_orders": list(self._aligned_shuffle_history_orders()),
            "playback_order_generation": self.playback_order_generation,
            "playback_gain_db": self.playback_gain_db,
        }

    def restore_playback_position(self, snapshot):
        """Restore selection/order fields from a snapshot captured before switching."""
        if not snapshot:
            return
        for name, value in snapshot.items():
            setattr(self, name, list(value) if isinstance(value, list) else value)

    def select_index(self, index, reset_playback_order=True, *, record_history=True):
        if not self.items:
            self.clear()
            return None

        previous_media_path = self.current_media_path
        bounded_index = max(0, min(index, len(self.items) - 1))
        self.current_index = bounded_index
        self.current_media_path = self.items[bounded_index]
        self.last_position_ms = 0
        if self.autodj_session and previous_media_path and previous_media_path != self.current_media_path:
            self.autodj_history.append(previous_media_path)
            self.autodj_history = self.autodj_history[-50:]

        if reset_playback_order:
            self.autodj_next_path = None
            self.reset_playback_order(preferred_index=bounded_index)
        else:
            self.sync_playback_order()

        if record_history:
            self._record_shuffle_history(bounded_index)

        return self.current_media_path

    def current_item_name(self):
        if not self.current_media_path:
            return None
        return os.path.basename(self.current_media_path)

    def has_next(self):
        return self.current_index + 1 < len(self.items)

    def has_previous(self):
        return self.current_index > 0

    def move_next(self):
        return self.move_in_playback_order(1)

    def move_previous(self):
        return self.move_in_playback_order(-1)

    def peek_in_playback_order(self, direction, wrap=False):
        if not self.items:
            return None

        self.sync_playback_order()

        if direction > 0:
            for queued_path in self.custom_queue:
                if queued_path in self.item_index_map:
                    return queued_path
            if self.autodj_next_path in self.item_index_map:
                return self.autodj_next_path

        if not self.shuffle_enabled:
            target_index = self.current_index + direction
            if 0 <= target_index < len(self.items):
                return self.items[target_index]

            if not wrap:
                return None

            if direction < 0:
                return self.items[-1]
            return self.items[0]

        self._prune_shuffle_history()
        if direction < 0:
            if self.shuffle_history_cursor > 0:
                return self.items[self._shuffle_history_index(self.shuffle_history_cursor - 1)]
            if self._shuffle_history_reached_start():
                position = self._order_position_before_shuffle_history() if wrap else None
                return self.items[self.playback_order[position]] if position is not None else None
        elif (
            direction > 0
            and self.shuffle_history_cursor >= 0
            and self.shuffle_history_cursor + 1 < len(self.shuffle_history)
        ):
            return self.items[self._shuffle_history_index(self.shuffle_history_cursor + 1)]

        target_position = self.playback_order_position + direction
        if 0 <= target_position < len(self.playback_order):
            return self.items[self.playback_order[target_position]]

        if not wrap or not self.playback_order:
            return None

        if direction < 0:
            return self.items[self.playback_order[-1]]

        return None

    def reset_playback_order(self, preferred_index=None, anchor_current=True):
        if not self.items:
            self.playback_order = []
            self.playback_order_position = 0
            self.shuffle_history = []
            self.shuffle_history_cursor = -1
            return

        if preferred_index is None or not 0 <= preferred_index < len(self.items):
            preferred_index = self.current_index if 0 <= self.current_index < len(self.items) else 0

        # Ordem nova: o que foi ouvido até aqui foi ouvido em outra.
        self.playback_order_generation += 1

        if not self.shuffle_enabled:
            self.playback_order = list(range(len(self.items)))
            self.playback_order_position = preferred_index
            return

        ordered_indices = list(range(len(self.items)))
        if anchor_current and preferred_index in ordered_indices:
            ordered_indices.remove(preferred_index)
            random.shuffle(ordered_indices)
            ordered_indices.insert(0, preferred_index)
            self.playback_order = ordered_indices
            self.playback_order_position = 0
            self._prune_shuffle_history()
            # A faixa da vez abre a ordem nova: conta como ouvida nela.
            cursor = self.shuffle_history_cursor
            if 0 <= cursor < len(self.shuffle_history) and self.shuffle_history[cursor] == self.items[preferred_index]:
                self.shuffle_history_orders[cursor] = self.playback_order_generation
            return

        random.shuffle(ordered_indices)
        if (
            len(ordered_indices) > 1
            and preferred_index in ordered_indices
            and ordered_indices[0] == preferred_index
        ):
            # anchor_current=False means "start a fresh, unanchored lap" —
            # never "play preferred_index immediately again". A fully random
            # draw can still land it first (e.g. the track that just ended,
            # when a shuffled repeat-all lap wraps): keep it in this lap, just
            # not as the very next track.
            swap_with = random.randint(1, len(ordered_indices) - 1)
            ordered_indices[0], ordered_indices[swap_with] = ordered_indices[swap_with], ordered_indices[0]
        self.playback_order = ordered_indices
        self.playback_order_position = (
            ordered_indices.index(preferred_index) if preferred_index in ordered_indices else 0
        )
        self._prune_shuffle_history()

    def sync_playback_order(self):
        if not self.items:
            self.playback_order = []
            self.playback_order_position = 0
            self.shuffle_history = []
            self.shuffle_history_cursor = -1
            return

        if not self.playback_order:
            self.reset_playback_order(preferred_index=self.current_index)
            return

        expected_indices = set(range(len(self.items)))
        current_indices = set(self.playback_order)

        if (
            current_indices - expected_indices
            or len(self.playback_order) != len(current_indices)
        ):
            # Either some stored index no longer points at the same item (a
            # removal or a reorder can shift what every later index means),
            # or the order holds a duplicated index (e.g. ``items`` itself
            # has a duplicate path, so two old slots collapsed to the same
            # new index) — the duplicate-index set still matches
            # expected_indices and would otherwise be let through. Either
            # way there is no safe way to patch it from here: rebuild from
            # scratch, like before.
            self.reset_playback_order(preferred_index=self.current_index)
            return

        missing_indices = [index for index in expected_indices if index not in current_indices]
        if missing_indices:
            # Pure growth (e.g. a radio/related-autoplay fetch appending more
            # tracks, or enqueue_item() adding a brand-new item): every
            # existing index is still valid and its relative order — played
            # and still-upcoming alike — is left exactly as it was. The new
            # indices are just appended after it. A full reshuffle (or even
            # reshuffling just the upcoming tail together with the new
            # items) would scatter already-heard tracks back into the pool
            # and let them play again.
            if self.shuffle_enabled:
                random.shuffle(missing_indices)
            else:
                missing_indices.sort()
            self.playback_order.extend(missing_indices)

        if self.current_index in self.playback_order:
            self.playback_order_position = self.playback_order.index(self.current_index)
        self._prune_shuffle_history()

    def _bring_index_next_in_shuffle_order(self, target_index):
        if not self.shuffle_enabled or target_index not in self.playback_order:
            return
        old_pos = self.playback_order.index(target_index)
        if old_pos == self.playback_order_position:
            return
        self.playback_order.pop(old_pos)
        insert_pos = (
            self.playback_order_position
            if old_pos < self.playback_order_position
            else self.playback_order_position + 1
        )
        self.playback_order.insert(insert_pos, target_index)
        self.playback_order_position = insert_pos

    def move_in_playback_order(self, direction, wrap=False):
        if not self.items:
            return None

        # Stashed before anything below consumes custom_queue/autodj_next_path
        # or reshuffles playback_order, so a caller that forgets to snapshot
        # before calling this (and _play_media ends up failing) can still
        # recover everything this move is about to touch. Callers that do
        # snapshot explicitly (see _snapshot_playlist_state_for_revert) just
        # overwrite this with an equivalent copy.
        self._last_move_snapshot = self.snapshot_playback_position()

        self.sync_playback_order()

        if direction > 0:
            while self.custom_queue:
                queued_path = self.custom_queue.pop(0)
                target_index = self.item_index_map.get(queued_path)
                if target_index is not None and 0 <= target_index < len(self.items):
                    self.autodj_next_path = None
                    self._bring_index_next_in_shuffle_order(target_index)
                    return self.select_index(target_index, reset_playback_order=False)
            autodj_path = self.autodj_next_path
            self.autodj_next_path = None
            target_index = self.item_index_map.get(autodj_path)
            if target_index is not None and 0 <= target_index < len(self.items):
                self._bring_index_next_in_shuffle_order(target_index)
                return self.select_index(target_index, reset_playback_order=False)

        if not self.shuffle_enabled:
            target_index = self.current_index + direction
            if wrap:
                target_index %= len(self.items)
            elif not 0 <= target_index < len(self.items):
                return None

            return self.select_index(target_index, reset_playback_order=False)

        self._prune_shuffle_history()
        if direction < 0:
            if self.shuffle_history_cursor > 0:
                self.shuffle_history_cursor -= 1
                target_index = self._shuffle_history_index(self.shuffle_history_cursor)
                return self.select_index(target_index, reset_playback_order=False, record_history=False)
            if self._shuffle_history_reached_start():
                return self._step_back_before_shuffle_history() if wrap else None
        elif direction > 0 and self.shuffle_history_cursor >= 0 and self.shuffle_history_cursor + 1 < len(self.shuffle_history):
            self.shuffle_history_cursor += 1
            target_index = self._shuffle_history_index(self.shuffle_history_cursor)
            return self.select_index(target_index, reset_playback_order=False, record_history=False)

        target_position = self.playback_order_position + direction
        if 0 <= target_position < len(self.playback_order):
            self.playback_order_position = target_position
            return self.select_index(self.playback_order[target_position], reset_playback_order=False)

        if not wrap:
            return None

        if direction < 0:
            self.playback_order_position = len(self.playback_order) - 1
            return self.select_index(self.playback_order[self.playback_order_position], reset_playback_order=False)

        # anchor_current=False starts a fresh, unanchored lap; reset_playback_order
        # itself guarantees the just-finished track won't be drawn first, so a
        # shuffled repeat-all lap boundary never reads as the same song twice
        # in a row.
        self.reset_playback_order(preferred_index=self.current_index, anchor_current=False)
        if not self.playback_order:
            return None

        self.playback_order_position = 0
        return self.select_index(self.playback_order[0], reset_playback_order=False)

    def set_autodj_next(self, media_path):
        normalized_path = str(media_path or "")
        if self.custom_queue or normalized_path not in self.item_index_map:
            return False
        self.autodj_next_path = normalized_path
        return True

    def to_dict(self):
        return {
            "title": self.title,
            "items": list(self.items),
            "custom_queue": list(self.custom_queue),
            "browser_item_labels": list(self.browser_item_labels),
            "current_index": self.current_index,
            "current_media_path": self.current_media_path,
            "last_position_ms": self.last_position_ms,
            "was_playing": self.was_playing,
            "source_path": self.source_path,
            "shuffle_enabled": self.shuffle_enabled,
            "repeat_mode": self.repeat_mode,
            "tab_type": self.tab_type,
            "folder_root_path": self.folder_root_path,
            "folder_current_path": self.folder_current_path,
            "folder_selected_path": self.folder_selected_path,
            "folder_sort_by": self.folder_sort_by,
            "folder_sort_descending": self.folder_sort_descending,
            "equalizer_custom": self.equalizer_custom,
            "equalizer_enabled": self.equalizer_enabled,
            "equalizer_preset_id": self.equalizer_preset_id,
            "playback_gain_db": self.playback_gain_db,
            "autodj_session": self.autodj_session,
            "autodj_source_title": self.autodj_source_title,
            "autodj_source_items": list(self.autodj_source_items),
            "autodj_source_labels": list(self.autodj_source_labels),
            "autodj_remaining_items": list(self.autodj_remaining_items),
            "autodj_history": list(self.autodj_history),
            "autodj_preparation_paused": self.autodj_preparation_paused,
            "autodj_settings": self.autodj_settings.to_dict(),
            "standalone_tab": self.standalone_tab,
        }

    @classmethod
    def from_dict(cls, data):
        items = [str(item) for item in data.get("items", []) if item]
        title = str(data.get("title") or build_playlist_title(items))
        state = cls(title=title)
        state.items = items
        
        raw_queue = data.get("custom_queue", [])
        item_set = set(items)
        state.custom_queue = [str(path) for path in raw_queue if path and str(path) in item_set]

        raw_browser_item_labels = data.get("browser_item_labels")
        if isinstance(raw_browser_item_labels, list):
            state.browser_item_labels = [str(label or "") for label in raw_browser_item_labels]
        state.refresh_browser_item_labels()
        state.source_path = data.get("source_path")
        state.shuffle_enabled = bool(data.get("shuffle_enabled", False))
        state.standalone_tab = bool(data.get("standalone_tab", False))
        tab_type = data.get("tab_type", TAB_TYPE_PLAYLIST)
        state.tab_type = tab_type if tab_type in {TAB_TYPE_PLAYLIST, TAB_TYPE_FOLDER} else TAB_TYPE_PLAYLIST
        state.folder_root_path = data.get("folder_root_path") or None
        state.folder_current_path = data.get("folder_current_path") or None
        state.folder_selected_path = data.get("folder_selected_path") or None
        folder_sort_by = str(data.get("folder_sort_by") or FOLDER_SORT_NAME)
        state.folder_sort_by = folder_sort_by if folder_sort_by in FOLDER_SORT_OPTIONS else FOLDER_SORT_NAME
        state.folder_sort_descending = bool(data.get("folder_sort_descending", False))
        state.equalizer_custom = bool(data.get("equalizer_custom", False))
        state.equalizer_enabled = bool(data.get("equalizer_enabled", False))
        state.equalizer_preset_id = str(data.get("equalizer_preset_id") or DEFAULT_EQUALIZER_PRESET_ID)
        try:
            state.playback_gain_db = max(-6.0, min(0.0, float(data.get("playback_gain_db", 0.0))))
        except (TypeError, ValueError):
            state.playback_gain_db = 0.0
        state.autodj_session = bool(data.get("autodj_session", False))
        state.autodj_source_title = str(data.get("autodj_source_title") or "").strip() or None
        state.autodj_source_items = [str(item) for item in data.get("autodj_source_items", []) if item]
        state.autodj_source_labels = [str(label or "") for label in data.get("autodj_source_labels", [])]
        remaining_source = set(state.autodj_source_items)
        state.autodj_remaining_items = [
            str(item)
            for item in data.get("autodj_remaining_items", [])
            if item and str(item) in remaining_source
        ]
        state.autodj_history = [str(item) for item in data.get("autodj_history", []) if item]
        state.autodj_preparation_paused = bool(data.get("autodj_preparation_paused", False))
        state.autodj_settings = PlaylistAutoDJSettings.from_dict(data.get("autodj_settings"))

        repeat_mode = data.get("repeat_mode", REPEAT_OFF)
        state.repeat_mode = repeat_mode if repeat_mode in REPEAT_MODES else REPEAT_OFF

        current_media_path = data.get("current_media_path")
        current_index = data.get("current_index", -1)

        if items:
            if current_media_path in items:
                state.current_index = items.index(current_media_path)
                state.current_media_path = current_media_path
            elif isinstance(current_index, int) and 0 <= current_index < len(items):
                state.current_index = current_index
                state.current_media_path = items[current_index]
            else:
                state.current_index = 0
                state.current_media_path = items[0]
        else:
            state.current_index = -1
            state.current_media_path = None

        try:
            state.last_position_ms = max(0, int(data.get("last_position_ms", 0)))
        except (TypeError, ValueError):
            state.last_position_ms = 0

        state.was_playing = bool(data.get("was_playing", False))
        state.reset_playback_order(preferred_index=state.current_index if state.current_index >= 0 else 0)
        return state
