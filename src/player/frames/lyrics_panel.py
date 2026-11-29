import threading
import time

import wx

from ..accessibility import attach_named_accessible
from ..i18n import _
from ..lyrics import (
    HEADER_LINE_COUNT,
    STATUS_FOUND,
    STATUS_INSTRUMENTAL,
    STATUS_NETWORK_ERROR,
    fetch_lyrics,
    line_index_at,
)
from ..reading_dialog import create_reading_field
from ..announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS
from ..widgets import describe_control

# How often the current line is checked while synchronized lyrics are loaded.
SYNC_INTERVAL_MS = 250
# Show (and speak) a line slightly before its timestamp, so speech starts with
# the singing instead of after it.
SYNC_LEAD_SECONDS = 0.2
# After a lookup failed for lack of connection, the same track is not looked up
# again on its own before this delay (reopening the panel retries at once).
NETWORK_RETRY_SECONDS = 30.0


class LyricsPanel(wx.Panel):
    """Read-only panel that displays lyrics for the current track.

    UI only: the actual lookup (network + parsing) lives in ``player.lyrics``.
    Each lookup runs on a background thread and is tagged with a request id so a
    stale result from a previous track cannot overwrite the current one.

    With synchronized lyrics, a timer follows playback: the caret of the lyrics
    field moves to the line being sung while the field does not have focus (so
    it never pulls the caret away from someone reading), the "Linha atual" text
    shows it, and, when **Ler a linha atual** is checked, the screen reader
    speaks each new line.

    ``position_provider`` and ``length_provider`` return the playback position
    and the media length in milliseconds (or ``None``); ``settings_provider``
    returns the app's current ``AppSettings`` (the Preferences dialog replaces
    the object) and ``on_settings_changed`` saves it. All optional, so
    the panel can be built alone (the accessibility audit does that).
    """

    def __init__(
        self,
        parent,
        *args,
        position_provider=None,
        length_provider=None,
        settings_provider=None,
        on_settings_changed=None,
        **kwargs,
    ):
        super().__init__(parent, *args, **kwargs)

        self.SetName(_("Painel de letras"))
        self._position_provider = position_provider
        self._length_provider = length_provider
        self._settings_provider = settings_provider
        self._on_settings_changed = on_settings_changed
        self._current_request_id = 0
        # Track already fetched/fetching, so repeated metadata refreshes (web
        # radios update their title every few seconds) don't re-lookup the same
        # song over and over. Reset via reset_loaded_track() when playback stops.
        self._loaded_track_key = None
        self._failed_track = None
        self._retry_not_before = 0.0
        self._synced_lines = ()
        self._current_line_index = None

        root_sizer = wx.BoxSizer(wx.VERTICAL)

        # The app's standard read-only field: one whole lyric line per arrow press.
        self.lyrics_text_ctrl = create_reading_field(self, _("Letra da música"))
        # EVT_CHAR_HOOK lets the panel own copy/navigation keys before the main
        # player's global shortcuts can act on them.
        self.lyrics_text_ctrl.Bind(wx.EVT_CHAR_HOOK, self._on_text_char_hook)
        self._attach_accessible(_("Letra da música"))
        root_sizer.Add(self.lyrics_text_ctrl, 1, wx.EXPAND | wx.ALL, 10)

        # Created after the field on purpose: a static text right before an edit
        # becomes its name on Windows, and this one changes with every line.
        self.current_line_label = wx.StaticText(self, label=self._current_line_text(None))
        attach_named_accessible(
            self.current_line_label,
            name=_("Linha atual da letra"),
            value_provider=lambda: self.current_line_label.GetLabel(),
        )
        root_sizer.Add(self.current_line_label, 0, wx.EXPAND | wx.LEFT | wx.RIGHT | wx.BOTTOM, 10)

        self.read_line_checkbox = wx.CheckBox(self, label=_("Ler a &linha atual"))
        describe_control(
            self.read_line_checkbox,
            _("Ler a linha atual"),
            _("Com a letra sincronizada, o leitor de tela fala cada linha quando ela começa."),
        )
        self.read_line_checkbox.SetValue(self._read_line_enabled())
        self.read_line_checkbox.Bind(wx.EVT_CHECKBOX, self._on_read_line_toggled)
        self.read_line_checkbox.Bind(wx.EVT_CHAR_HOOK, self._on_checkbox_char_hook)
        root_sizer.Add(self.read_line_checkbox, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM, 10)

        self.copy_button = wx.Button(self, label=_("&Copiar letra completa"))
        self.copy_button.SetName(_("Copiar letra completa"))
        self.copy_button.SetToolTip(_("Copia toda a letra exibida para a área de transferência."))
        self.copy_button.Bind(wx.EVT_BUTTON, self._on_copy_button_click)
        self.copy_button.Bind(wx.EVT_CHAR_HOOK, self._on_button_char_hook)
        root_sizer.Add(self.copy_button, 0, wx.EXPAND | wx.LEFT | wx.RIGHT | wx.BOTTOM, 10)

        self.SetSizer(root_sizer)

        self._sync_timer = wx.Timer(self)
        self.Bind(wx.EVT_TIMER, self._on_sync_timer, self._sync_timer)
        self.Bind(wx.EVT_WINDOW_DESTROY, self._on_destroy)

    # ------------------------------------------------------------------ #
    # Public API used by the frame
    # ------------------------------------------------------------------ #
    def reset_loaded_track(self):
        """Forget the last looked-up track so playing it again fetches fresh."""
        self._loaded_track_key = None
        self._failed_track = None

    def update_lyrics(self, text):
        """Show a plain message or plain lyrics (no synchronization)."""
        self._set_synced_lines(())
        if text:
            self.lyrics_text_ctrl.SetValue(text)
        else:
            self.lyrics_text_ctrl.SetValue(_("Letra não encontrada para esta mídia."))

    def load_lyrics_for_track(self, artist, title):
        """Start a background lookup for the given track without blocking the UI."""
        artist_str = str(artist or "").strip()
        title_str = str(title or "").strip()

        # Skip if this is the same track we already looked up: streaming
        # metadata keeps firing this with the current title, which would
        # otherwise restart the lookup repeatedly for the same song.
        track_key = (artist_str.casefold(), title_str.casefold())
        if track_key == self._loaded_track_key:
            return
        if (
            self._failed_track is not None
            and self._failed_track[0] == track_key
            and time.monotonic() < self._retry_not_before
        ):
            return
        self._start_lookup(artist_str, title_str, track_key)

    def prepare_for_focus(self):
        """Called right before the panel opens: retry an offline lookup, and put
        the caret on the line being sung so focus lands there."""
        self.retry_failed_lookup()
        if self._synced_lines:
            self._current_line_index = None
            self._sync_to_playback(announce=False, move_caret=True)

    def retry_failed_lookup(self):
        """Look the last track up again if it failed for lack of connection."""
        failed = self._failed_track
        if failed is None:
            return False
        track_key, artist, title = failed
        self._start_lookup(artist, title, track_key)
        return True

    # ------------------------------------------------------------------ #
    # Lookup
    # ------------------------------------------------------------------ #
    def _start_lookup(self, artist, title, track_key):
        self._loaded_track_key = track_key
        self._failed_track = None
        self._set_synced_lines(())

        self._attach_accessible(self._accessible_name_for(artist, title))

        if not artist and not title:
            self.update_lyrics(_("Informações da faixa incompletas para buscar a letra."))
            return

        self.lyrics_text_ctrl.SetValue(_("Buscando letra..."))

        duration_seconds = self._media_length_seconds()
        self._current_request_id += 1
        request_id = self._current_request_id
        thread = threading.Thread(
            target=self._fetch_lyrics_worker,
            args=(request_id, artist, title, duration_seconds),
            daemon=True,
        )
        thread.start()

    def _media_length_seconds(self):
        if not callable(self._length_provider):
            return None
        try:
            length_ms = self._length_provider()
        except Exception:
            return None
        if not length_ms or length_ms <= 0:
            return None
        return length_ms / 1000.0

    def _fetch_lyrics_worker(self, request_id, artist, title, duration_seconds):
        def on_progress(message):
            wx.CallAfter(self._apply_progress, request_id, message)

        result = fetch_lyrics(artist, title, duration_seconds=duration_seconds, on_progress=on_progress)
        wx.CallAfter(self._apply_result, request_id, result, artist, title)

    def _apply_progress(self, request_id, message):
        if request_id == self._current_request_id:
            self.lyrics_text_ctrl.SetValue(message)

    def _apply_result(self, request_id, result, artist, title):
        if request_id != self._current_request_id:
            return
        query = f"{artist} {title}".strip()

        if result.status == STATUS_FOUND:
            self.lyrics_text_ctrl.SetValue(result.text)
            self.lyrics_text_ctrl.SetInsertionPoint(0)
            self._set_synced_lines(result.synced_lines)
            return

        if result.status == STATUS_INSTRUMENTAL:
            self.update_lyrics(_("Segundo o LRCLIB, esta faixa é instrumental: não tem letra."))
            return

        if result.status == STATUS_NETWORK_ERROR:
            self.update_lyrics(
                _(
                    "Sem conexão para buscar a letra de: {query}. "
                    "O KeyTune tenta de novo quando você reabrir o painel de letras."
                ).format(query=query)
            )
            # Keep what is needed to retry; the same track is not looked up
            # again on its own for a while, so an offline computer is not
            # hammered by metadata refreshes.
            self._failed_track = (self._loaded_track_key, artist, title)
            self._loaded_track_key = None
            self._retry_not_before = time.monotonic() + NETWORK_RETRY_SECONDS
            return

        self.update_lyrics(
            _("Letra não encontrada em nenhum banco de dados para: {query}").format(query=query)
        )

    # ------------------------------------------------------------------ #
    # Following playback
    # ------------------------------------------------------------------ #
    def _set_synced_lines(self, lines):
        self._synced_lines = tuple(lines or ())
        self._current_line_index = None
        self.current_line_label.SetLabel(self._current_line_text(None))
        if self._synced_lines:
            if not self._sync_timer.IsRunning():
                self._sync_timer.Start(SYNC_INTERVAL_MS)
        elif self._sync_timer.IsRunning():
            self._sync_timer.Stop()

    def _on_sync_timer(self, _event):
        # Hidden panel (closed, or the video in full screen): nothing to follow,
        # and nothing is spoken.
        if not self._synced_lines or not self.IsShown():
            return
        self._sync_to_playback(announce=True, move_caret=None)

    def _playback_position_seconds(self):
        if not callable(self._position_provider):
            return None
        try:
            position_ms = self._position_provider()
        except Exception:
            return None
        if position_ms is None or position_ms < 0:
            return None
        return position_ms / 1000.0

    def _sync_to_playback(self, *, announce, move_caret):
        position = self._playback_position_seconds()
        if position is None:
            return
        index = line_index_at(self._synced_lines, position + SYNC_LEAD_SECONDS)
        if index == self._current_line_index:
            return
        self._current_line_index = index
        self.current_line_label.SetLabel(self._current_line_text(index))

        # The caret only follows while the field is not focused: moving it under
        # someone reading line by line would lose their place.
        if move_caret is None:
            move_caret = wx.Window.FindFocus() is not self.lyrics_text_ctrl
        if move_caret:
            self._move_caret_to_line(index)

        if announce and self._read_line_enabled() and index >= 0:
            line_text = self._synced_lines[index].text
            if line_text:
                self._announce(line_text)

    def _move_caret_to_line(self, index):
        line_number = HEADER_LINE_COUNT + max(index, 0)
        position = self.lyrics_text_ctrl.XYToPosition(0, line_number)
        if position < 0:
            return
        self.lyrics_text_ctrl.SetInsertionPoint(position)
        self.lyrics_text_ctrl.ShowPosition(position)

    def _current_line_text(self, index):
        if not self._synced_lines:
            return _("Linha atual: esta letra não acompanha a música.")
        if index is None or index < 0:
            return _("Linha atual: a letra ainda não começou.")
        line_text = self._synced_lines[index].text
        if not line_text:
            return _("Linha atual: trecho sem letra.")
        return _("Linha atual: {line}").format(line=line_text)

    def _current_settings(self):
        if not callable(self._settings_provider):
            return None
        return self._settings_provider()

    def _read_line_enabled(self):
        return bool(getattr(self._current_settings(), "lyrics_read_current_line", False))

    def _on_read_line_toggled(self, _event):
        enabled = self.read_line_checkbox.GetValue()
        settings = self._current_settings()
        if settings is not None:
            settings.lyrics_read_current_line = enabled
            if callable(self._on_settings_changed):
                self._on_settings_changed()

    def _on_destroy(self, event):
        if event.GetEventObject() is self and self._sync_timer.IsRunning():
            self._sync_timer.Stop()
        event.Skip()

    # ------------------------------------------------------------------ #
    # Accessibility, clipboard and keys
    # ------------------------------------------------------------------ #
    def _accessible_name_for(self, artist, title):
        if title and artist:
            info = f"{title}, {artist}"
        elif title:
            info = title
        else:
            info = _("desconhecida")
        return _("Letra da música {info}").format(info=info)

    def _attach_accessible(self, name):
        self.lyrics_text_ctrl.SetName(name)
        attach_named_accessible(
            self.lyrics_text_ctrl,
            name=name,
            value_provider=lambda: self.lyrics_text_ctrl.GetValue(),
        )

    def _announce(self, message, category=None):
        # The panel has no announcer of its own; route feedback through the
        # owning frame so it follows the app's screen-reader settings (and the
        # per-category choice) instead of popping a modal dialog.
        if not message:
            return
        frame = wx.GetTopLevelParent(self)
        announce = getattr(frame, "_announce", None)
        if callable(announce):
            announce(message, category)

    def _copy_to_clipboard(self, text):
        text = str(text or "")
        if not text or not wx.TheClipboard.Open():
            return False
        try:
            wx.TheClipboard.SetData(wx.TextDataObject(text))
        finally:
            wx.TheClipboard.Close()
        return True

    def _copy_selection_or_all(self):
        selection = self.lyrics_text_ctrl.GetStringSelection()
        if self._copy_to_clipboard(selection or self.lyrics_text_ctrl.GetValue()):
            self._announce(_("Trecho da letra copiado.") if selection else _("Letra copiada."), ANNOUNCE_CONFIRMATIONS)
        else:
            self._announce(_("Não há letra para copiar."), ANNOUNCE_ERRORS)

    def _copy_all(self):
        if self._copy_to_clipboard(self.lyrics_text_ctrl.GetValue()):
            self._announce(_("Letra completa copiada."), ANNOUNCE_CONFIRMATIONS)
        else:
            self._announce(_("Não há letra para copiar."), ANNOUNCE_ERRORS)

    @staticmethod
    def _is_plain_key(event, key_code):
        return (
            event.GetKeyCode() == key_code
            and not event.ControlDown()
            and not event.AltDown()
            and not event.ShiftDown()
        )

    def _on_text_char_hook(self, event):
        """Add the two lyrics-specific niceties on top of the frame's global
        text-field routing: a copy that announces feedback, and Down at the end
        of the text jumping to the controls below. Caret movement, word jumps
        and select-all are handled natively (the frame lets text fields own
        them)."""
        key_code = event.GetKeyCode()
        ctrl_only = event.ControlDown() and not event.ShiftDown() and not event.AltDown()

        if ctrl_only and key_code in (ord("C"), ord("c")):
            self._copy_selection_or_all()
            return

        # Down at the end of the text goes on to the checkbox (Tab also works).
        if self._is_plain_key(event, wx.WXK_DOWN):
            if self.lyrics_text_ctrl.GetInsertionPoint() >= self.lyrics_text_ctrl.GetLastPosition():
                self.read_line_checkbox.SetFocus()
                return

        event.Skip()

    def _on_checkbox_char_hook(self, event):
        """Up goes back to the lyrics text, Down on to the copy button."""
        if self._is_plain_key(event, wx.WXK_UP):
            self.lyrics_text_ctrl.SetFocus()
            self.lyrics_text_ctrl.SetInsertionPointEnd()
            return
        if self._is_plain_key(event, wx.WXK_DOWN):
            self.copy_button.SetFocus()
            return
        event.Skip()

    def _on_button_char_hook(self, event):
        """Up returns focus from the copy button to the checkbox."""
        if self._is_plain_key(event, wx.WXK_UP):
            self.read_line_checkbox.SetFocus()
            return
        event.Skip()

    def _on_copy_button_click(self, event):
        self._copy_all()
