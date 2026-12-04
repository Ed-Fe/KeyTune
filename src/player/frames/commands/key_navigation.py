import time

import wx

from ... import interface_sounds
from ...easter_eggs import KonamiDetector
from ...i18n import _
from ...list_edge_sound import play_list_edge_sound
from ...constants import LARGE_SEEK_STEP_MS
from ...playlists import ScreenTabState
from ...secondary_window import is_switch_window_key, switch_to_secondary_window


class KeyNavigationMixin:
    def _window_is_descendant_of(self, window, ancestor):
        current_window = window
        while isinstance(current_window, wx.Window):
            if current_window == ancestor:
                return True
            current_window = current_window.GetParent()

        return False

    def _screen_tab_focusable_windows(self, root_window):
        focusable_windows = []

        def collect(window):
            if not isinstance(window, wx.Window):
                return

            for child in window.GetChildren():
                collect(child)

            if window is root_window:
                return

            if not window.IsShownOnScreen() or not window.IsEnabled():
                return

            accepts_focus = False
            try:
                if not isinstance(window, (wx.Panel, wx.StaticBox, wx.CollapsiblePane)):
                    accepts_focus = bool(window.CanAcceptFocusFromKeyboard() or window.CanAcceptFocus())
            except Exception:
                accepts_focus = False

            if accepts_focus:
                focusable_windows.append(window)

        collect(root_window)
        return focusable_windows

    def _focus_screen_tab_edge_control(self, current_page, *, backward=False):
        focusable_windows = self._screen_tab_focusable_windows(current_page)
        if not focusable_windows:
            return False

        target_window = focusable_windows[-1] if backward else focusable_windows[0]
        try:
            target_window.SetFocus()
            return True
        except Exception:
            return False

    def _navigate_screen_tab_controls(self, *, backward=False):
        current_page = self.notebook.GetCurrentPage() if hasattr(self, "notebook") else None
        if not isinstance(current_page, wx.Window):
            return False

        focusable = self._screen_tab_focusable_windows(current_page)
        if not focusable:
            return False

        focused_window = wx.Window.FindFocus()
        focused_idx = -1
        for i, w in enumerate(focusable):
            if w == focused_window or self._window_is_descendant_of(focused_window, w):
                focused_idx = i
                break

        if focused_idx != -1:
            if backward:
                if focused_idx == 0:
                    try:
                        self.notebook.SetFocus()
                        return True
                    except Exception:
                        return False
                target = focusable[focused_idx - 1]
            else:
                if focused_idx == len(focusable) - 1:
                    try:
                        self.notebook.SetFocus()
                        return True
                    except Exception:
                        return False
                target = focusable[focused_idx + 1]
            try:
                target.SetFocus()
                return True
            except Exception:
                return False
        else:
            return self._focus_screen_tab_edge_control(current_page, backward=backward)

    def _handle_screen_tab_key_down(self, event, current_tab):
        if not isinstance(current_tab, ScreenTabState):
            return False

        key_code = event.GetKeyCode()

        if key_code == wx.WXK_ESCAPE:
            self._close_current_tab()
            return True

        if key_code == wx.WXK_TAB and not event.ControlDown() and not event.AltDown():
            if self._navigate_screen_tab_controls(backward=event.ShiftDown()):
                return True
            event.Skip()
            return True

        event.Skip()
        return True

    def _focused_window_drives_playback(self):
        """Whether bare keys (Space, arrows, letters) should control playback.

        The single-key playback shortcuts belong to the "player surface": the
        frame itself (where focus lands from the video area) and the playlist
        list. Any other focused control — buttons, checkboxes, edit fields,
        screen-tab widgets, the lyrics panel — must own those keys so, e.g.,
        Space activates the control instead of toggling play/pause.
        """
        focused_window = wx.Window.FindFocus()
        if focused_window is None:
            return False
        if focused_window is self:
            return True
        page = self.notebook.GetCurrentPage() if hasattr(self, "notebook") else None
        if page is not None and (
            focused_window is getattr(page, "video_panel", None)
            or focused_window is getattr(page, "video_surface", None)
        ):
            return True
        browser = self._get_browser_panel()
        if browser is not None and focused_window is getattr(browser, "items_list", None):
            return True
        return False

    def _autodj_navigation_panel(self):
        get_panel = getattr(self, "_get_autodj_panel", None)
        get_state = getattr(self, "_get_playlist_state", None)
        if not callable(get_panel) or not callable(get_state):
            return None
        state = get_state()
        panel = get_panel()
        if state is None or not getattr(state, "autodj_session", False) or panel is None:
            return None
        is_shown = getattr(panel, "IsShown", None)
        if callable(is_shown) and not is_shown():
            return None
        return panel

    def _focus_autodj_controls_from_list(self, *, backward=False):
        if backward:
            return False
        panel = self._autodj_navigation_panel()
        focus_first = getattr(panel, "focus_first_control", None) if panel is not None else None
        return bool(callable(focus_first) and focus_first())

    def _focus_autodj_controls_from_player(self, *, backward=False):
        if not backward:
            return False
        panel = self._autodj_navigation_panel()
        focus_last = getattr(panel, "focus_last_control", None) if panel is not None else None
        return bool(callable(focus_last) and focus_last())

    def _navigate_autodj_controls(self, *, backward=False):
        panel = self._autodj_navigation_panel()
        if panel is None or not panel.contains_focus():
            return False
        if panel.focus_adjacent_control(backward=backward):
            return True
        if backward:
            self._focus_item_navigation(announce=False)
        else:
            self._focus_player_controls(announce=False)
        return True

    def _lyrics_text_is_focused(self):
        lyrics_panel = getattr(self, "lyrics_panel", None)
        if lyrics_panel is None or not lyrics_panel.IsShown():
            return False
        text_ctrl = getattr(lyrics_panel, "lyrics_text_ctrl", None)
        return text_ctrl is not None and wx.Window.FindFocus() == text_ctrl

    def _lyrics_panel_has_focus(self):
        """Focus anywhere in the open lyrics panel: text, checkbox or button."""
        lyrics_panel = getattr(self, "lyrics_panel", None)
        if lyrics_panel is None or not lyrics_panel.IsShown():
            return False
        focused = wx.Window.FindFocus()
        return focused is not None and self._window_is_descendant_of(focused, lyrics_panel)

    def _close_lyrics_panel(self):
        lyrics_panel = getattr(self, "lyrics_panel", None)
        if lyrics_panel is None or not lyrics_panel.IsShown():
            return
        # toggle_lyrics_panel hides the panel and restores focus to wherever it
        # was before the panel opened (not the tab switcher).
        self.toggle_lyrics_panel()

    def _handle_secret_code_key(self, event):
        """``True`` se a tecla é do código secreto e não deve chegar aos atalhos."""
        detector = getattr(self, "_konami_detector", None)
        if detector is None:
            detector = self._konami_detector = KonamiDetector(
                wx.WXK_UP, wx.WXK_DOWN, wx.WXK_LEFT, wx.WXK_RIGHT
            )
        # Com Ctrl, Alt ou Shift é outro atalho: o código recomeça.
        key_code = None if event.HasAnyModifiers() else event.GetKeyCode()
        result = detector.feed(key_code, time.monotonic())
        if result.completed:
            unlock = getattr(self, "_unlock_secret_equalizer_presets", None)
            first_time = bool(unlock()) if callable(unlock) else False
            if first_time:
                message = _(
                    "Você achou um segredo! Bem-vindo à KeyTune FM 87.9. "
                    "O preset 8 bits foi liberado no equalizador e já está tocando."
                )
            else:
                message = _("KeyTune FM 87.9: preset 8 bits ligado.")
            self._announce(message)
            interface_sounds.play_for(self, interface_sounds.SOUND_SUCCESS)
        return result.consumed

    def on_key_down(self, event):
        key_code = event.GetKeyCode()
        browser = self._get_browser_panel()
        current_tab = self._get_tab_state()

        # A focused text field owns the whole keyboard: caret moves, word jumps
        # (Ctrl+Arrows), selection (Shift+...) and clipboard keys must reach the
        # control, not the global player shortcuts (Left/Right = seek, Ctrl+C =
        # copy media path, etc.). Only Esc and F1 stay global (close panel/tab,
        # help). This covers the lyrics reader and every edit field (Filtro,
        # busca, link).
        focused_window = wx.Window.FindFocus()
        # Só o som: a tecla segue o caminho normal dela. A lista da playlist toca o
        # dela no próprio painel, porque as setas de lá não chegam até aqui.
        play_list_edge_sound(focused_window, event)
        # Alt+F6 vai para a janela secundária aberta (o manual), de qualquer controle.
        if is_switch_window_key(event) and switch_to_secondary_window(self):
            return
        if isinstance(focused_window, wx.TextEntry) and key_code not in (wx.WXK_ESCAPE, wx.WXK_F1):
            autodj_panel = self._autodj_navigation_panel()
            is_autodj_info_tab = bool(
                key_code == wx.WXK_TAB
                and autodj_panel is not None
                and focused_window is getattr(autodj_panel, "info_ctrl", None)
            )
            if not is_autodj_info_tab:
                event.Skip()
                return

        # O explorador de pastas tem os próprios atalhos com Ctrl (adicionar sem
        # tocar, fila, copiar, classificar) enquanto o foco está nele.
        explorer_has_focus = getattr(self, "_explorer_has_focus", None)
        if callable(explorer_has_focus) and explorer_has_focus() and self._handle_explorer_key_down(event):
            return

        # O código secreto vem antes de qualquer atalho, inclusive os personalizados,
        # para o B e o A dele não acionarem nada. A lista de itens trata as teclas
        # dela no próprio painel.
        if self._focused_window_drives_playback() and self._handle_secret_code_key(event):
            return

        # Atalhos personalizados (Configurações > Personalizar teclado) passam à
        # frente dos fixos abaixo; sem personalização, nada muda.
        handle_custom_shortcut = getattr(self, "_handle_custom_shortcut", None)
        if callable(handle_custom_shortcut) and handle_custom_shortcut(event):
            return

        # Alt+Enter alterna a tela cheia do vídeo; Esc também sai dela.
        if (
            key_code in (wx.WXK_RETURN, wx.WXK_NUMPAD_ENTER)
            and event.AltDown()
            and not event.ControlDown()
            and not event.ShiftDown()
        ):
            self.on_toggle_video_fullscreen()
            return
        video_fullscreen_active = getattr(self, "_video_fullscreen_active", None)
        if callable(video_fullscreen_active) and video_fullscreen_active():
            if key_code == wx.WXK_ESCAPE:
                self._exit_video_fullscreen()
                return
            # A lista de itens está escondida: Tab e Ctrl+B deixam o foco no player.
            is_tab = key_code == wx.WXK_TAB and not event.ControlDown() and not event.AltDown()
            is_ctrl_b = event.ControlDown() and not event.AltDown() and key_code in (ord("B"), ord("b"))
            if is_tab or is_ctrl_b:
                return

        # Bare keys (no Ctrl/Alt) drive playback only while focus is on the
        # player surface — the frame or the playlist list. On any other control
        # (buttons, checkboxes, screen-tab widgets, the lyrics copy button) let
        # the control own the key so Space activates it instead of toggling
        # play/pause. Esc, F1 and Tab stay globally routed below.
        if (
            not event.ControlDown()
            and not event.AltDown()
            and key_code not in (wx.WXK_ESCAPE, wx.WXK_F1, wx.WXK_F3, wx.WXK_TAB)
            and not self._focused_window_drives_playback()
        ):
            event.Skip()
            return

        if key_code == wx.WXK_F1:
            self.on_show_keyboard_help(None)
            return

        # Busca na playlist/pasta ativa. Fica antes do desvio que devolve as
        # teclas para a lista de itens, senão Ctrl+F e F3 nunca chegariam aqui
        # com o foco no navegador — que é justamente onde eles são mais usados.
        if event.ControlDown() and not event.AltDown() and not event.ShiftDown() and key_code in (ord("F"), ord("f")):
            self._open_item_search_dialog()
            return

        if key_code == wx.WXK_F3 and not event.ControlDown() and not event.AltDown():
            self._repeat_item_search(-1 if event.ShiftDown() else 1)
            return

        if event.ControlDown() and event.ShiftDown() and not event.AltDown() and key_code in (ord("D"), ord("d")):
            self._open_sleep_timer_dialog()
            return

        # Ctrl+Alt+L toggles the lyrics panel. Plain Ctrl+L stays reserved for
        # rating the current YouTube Music media (handled further below).
        if event.ControlDown() and event.AltDown() and not event.ShiftDown() and key_code in (ord("L"), ord("l")):
            self.toggle_lyrics_panel()
            return

        # Ctrl+Alt+. e Ctrl+Alt+, giram o dial de presets do equalizador. Sem Alt, são
        # Parar e Preferências.
        if event.ControlDown() and event.AltDown() and not event.ShiftDown() and key_code in (ord("."), ord(",")):
            if key_code == ord("."):
                self.on_next_equalizer_preset()
            else:
                self.on_previous_equalizer_preset()
            return

        # Ctrl+Alt+V toggles the video output (plain V announces the volume
        # and Ctrl+V pastes).
        if event.ControlDown() and event.AltDown() and not event.ShiftDown() and key_code in (ord("V"), ord("v")):
            self._toggle_video_output()
            return

        # Ctrl+Alt+P abre a lista de capítulos e Ctrl+Alt+M a de marcadores.
        # Ctrl+M (criar marcador) vem do acelerador do menu.
        if event.ControlDown() and event.AltDown() and not event.ShiftDown() and key_code in (ord("P"), ord("p")):
            self.show_chapter_list()
            return

        if event.ControlDown() and event.AltDown() and not event.ShiftDown() and key_code in (ord("M"), ord("m")):
            self.show_bookmark_list()
            return

        # While the lyrics panel has focus (its text, checkbox or button), Esc
        # closes it. Caret keys are handled natively — the player-surface guard
        # above already lets the text control own them instead of driving
        # seek/volume.
        if key_code == wx.WXK_ESCAPE and (self._lyrics_text_is_focused() or self._lyrics_panel_has_focus()):
            self._close_lyrics_panel()
            return

        if event.ControlDown() and event.ShiftDown() and key_code in (ord("Y"), ord("y")):
            self.on_open_youtube_music(None)
            return

        if event.ControlDown() and event.ShiftDown() and not event.AltDown() and key_code in (ord("N"), ord("n")):
            self.on_open_radio(None)
            return

        if event.ControlDown() and event.ShiftDown() and not event.AltDown() and key_code in (ord("P"), ord("p")):
            self.on_open_podcasts(None)
            return

        if event.ControlDown() and event.ShiftDown() and not event.AltDown() and key_code in (ord("M"), ord("m")):
            self.on_show_media_comments(None)
            return

        if event.ControlDown() and event.ShiftDown() and not event.AltDown() and key_code in (ord("I"), ord("i")):
            self.on_show_media_details(None)
            return

        if key_code == wx.WXK_ESCAPE and isinstance(current_tab, ScreenTabState):
            self._close_current_tab()
            return

        if event.ControlDown() and key_code == wx.WXK_TAB:
            self._cycle_tabs(-1 if event.ShiftDown() else 1)
            return

        # Ctrl+Shift+C copia o caminho da mídia em execução. Ela pertence à
        # playlist ativa mesmo quando uma tela auxiliar está aberta, então o
        # atalho continua global.
        if (
            event.ControlDown()
            and event.ShiftDown()
            and not event.AltDown()
            and key_code in (ord("C"), ord("c"))
        ):
            self.on_copy_playing_media_path(None)
            return

        if (
            event.ControlDown()
            and not event.ShiftDown()
            and not event.AltDown()
            and key_code in (ord("R"), ord("r"))
        ):
            self.on_start_radio_from_current(None)
            return

        if event.ControlDown() and not event.AltDown() and key_code in (ord("V"), ord("v")):
            # Shift é sempre "sem tocar": vale para abrir, colar e para o explorador.
            if event.ShiftDown():
                self.on_paste_without_playing(None)
            else:
                self.on_paste_open_from_clipboard(None)
            return

        if self._handle_screen_tab_key_down(event, current_tab):
            return

        if event.ControlDown() and not event.ShiftDown() and not event.AltDown() and key_code in (ord("C"), ord("c")):
            self.on_copy_current_item(None)
            return

        if key_code == wx.WXK_TAB and not event.ControlDown() and not event.AltDown():
            if self._navigate_autodj_controls(backward=event.ShiftDown()):
                return

        if browser and browser.is_item_navigation_active():
            if key_code == wx.WXK_TAB and not event.ControlDown() and not event.AltDown():
                if not self._focus_autodj_controls_from_list(backward=event.ShiftDown()):
                    self._toggle_navigation_mode()
                return
            event.Skip()
            return

        # As checagens abaixo aceitam modificadores a mais (Ctrl+Seta esquerda
        # volta como a Seta esquerda). Se o usuário tirou o atalho padrão da
        # ação, essas variações também deixam de dispará-la.
        is_displaced_variant = getattr(self, "_is_displaced_shortcut_variant", None)
        if callable(is_displaced_variant) and is_displaced_variant(event):
            event.Skip()
            return

        if not event.ControlDown() and not event.AltDown() and key_code in (ord("E"), ord("e")):
            self._toggle_shuffle()
            return

        if not event.ControlDown() and not event.AltDown() and key_code in (ord("R"), ord("r")):
            self._cycle_repeat_mode()
            return

        if not event.ControlDown() and not event.AltDown() and key_code in (ord("A"), ord("a")):
            self._toggle_related_autoplay()
            return

        # L marca o início e o fim da repetição A-B (e desliga); Shift+L repete
        # o trecho entre os marcadores em volta da posição.
        if not event.ControlDown() and not event.AltDown() and key_code in (ord("L"), ord("l")):
            if event.ShiftDown():
                self.repeat_between_bookmarks()
            else:
                self.toggle_ab_repeat()
            return

        if event.AltDown() and not event.ControlDown() and key_code == wx.WXK_UP:
            self._move_current_item(-1)
            return

        if event.AltDown() and not event.ControlDown() and key_code == wx.WXK_DOWN:
            self._move_current_item(1)
            return

        if event.AltDown() and not event.ControlDown() and key_code == wx.WXK_LEFT:
            self._play_adjacent_item(-1)
            return

        if event.AltDown() and not event.ControlDown() and key_code == wx.WXK_RIGHT:
            self._play_adjacent_item(1)
            return

        if event.AltDown() and not event.ControlDown() and key_code == wx.WXK_HOME:
            self._jump_to_playlist_boundary(to_last=False)
            return

        if event.AltDown() and not event.ControlDown() and key_code == wx.WXK_END:
            self._jump_to_playlist_boundary(to_last=True)
            return

        if event.ControlDown() and key_code == wx.WXK_PAGEUP:
            self._play_adjacent_item(-1)
            return

        if event.ControlDown() and key_code == wx.WXK_PAGEDOWN:
            self._play_adjacent_item(1)
            return

        # Page Up e Page Down andam entre os capítulos; com Shift, entre os marcadores.
        if not event.ControlDown() and not event.AltDown() and key_code in (wx.WXK_PAGEUP, wx.WXK_NUMPAD_PAGEUP):
            if event.ShiftDown():
                self.go_to_previous_bookmark()
            else:
                self.go_to_previous_chapter()
            return

        if not event.ControlDown() and not event.AltDown() and key_code in (wx.WXK_PAGEDOWN, wx.WXK_NUMPAD_PAGEDOWN):
            if event.ShiftDown():
                self.go_to_next_bookmark()
            else:
                self.go_to_next_chapter()
            return

        if event.ControlDown() and key_code in (ord("T"), ord("t")):
            self.on_new_playlist(None)
            return

        if event.ControlDown() and event.ShiftDown() and key_code in (ord("E"), ord("e")):
            self.on_open_equalizer(None)
            return

        if event.ControlDown() and event.ShiftDown() and key_code in (ord("S"), ord("s")):
            self.on_save_playlist(None)
            return

        if event.ControlDown() and not event.AltDown() and key_code in (ord("L"), ord("l")):
            rate_current_youtube_music_media = getattr(self, "_rate_current_youtube_music_media", None)
            if callable(rate_current_youtube_music_media):
                rate_current_youtube_music_media("DISLIKE" if event.ShiftDown() else "LIKE")
            return

        if event.ControlDown() and not event.ShiftDown() and key_code in (ord("B"), ord("b")):
            self.on_toggle_playlist_browser(None)
            return

        if event.ControlDown() and not event.AltDown() and key_code == ord(","):
            self.on_open_preferences(None)
            return

        if event.ControlDown() and event.ShiftDown() and key_code in (ord("W"), ord("w")):
            self._close_current_media()
            return

        if event.ControlDown() and key_code in (ord("W"), ord("w")):
            self.on_close_current_tab(None)
            return

        if not event.ControlDown() and not event.AltDown() and key_code in (ord("T"), ord("t")):
            self._announce_playback_time()
            return

        if not event.ControlDown() and not event.AltDown() and key_code in (ord("V"), ord("v")):
            self._announce_current_volume()
            return

        if not event.ControlDown() and not event.AltDown() and key_code in (ord("S"), ord("s")):
            self._announce_player_status()
            return

        if key_code == wx.WXK_TAB:
            if self._focus_autodj_controls_from_player(backward=event.ShiftDown()):
                return
            # Com o explorador aberto, Tab percorre explorador, playlist e player.
            focus_explorer = getattr(self, "_focus_explorer_if_visible", None)
            if not event.ShiftDown() and callable(focus_explorer) and focus_explorer():
                return
            self._toggle_navigation_mode()
            return

        if key_code == wx.WXK_SPACE:
            self._toggle_play_pause()
            return

        if key_code in (wx.WXK_RETURN, wx.WXK_NUMPAD_ENTER) and not event.HasAnyModifiers():
            self._play_selected_playlist()
            return

        if key_code == wx.WXK_HOME:
            self._seek_to_start()
            return

        if key_code == wx.WXK_END:
            self._seek_to_end()
            return

        if not event.ControlDown() and event.ShiftDown() and key_code == wx.WXK_LEFT:
            self._seek_relative(-LARGE_SEEK_STEP_MS)
            return

        if not event.ControlDown() and event.ShiftDown() and key_code == wx.WXK_RIGHT:
            self._seek_relative(LARGE_SEEK_STEP_MS)
            return

        if key_code == wx.WXK_LEFT:
            self._seek_relative(-self.settings.seek_step_ms)
            return

        if key_code == wx.WXK_RIGHT:
            self._seek_relative(self.settings.seek_step_ms)
            return

        if key_code == wx.WXK_UP:
            self._change_volume(self.settings.volume_step)
            return

        if key_code == wx.WXK_DOWN:
            self._change_volume(-self.settings.volume_step)
            return

        if not event.ControlDown() and not event.AltDown() and not event.ShiftDown() and key_code == ord("]"):
            self._change_playback_rate(0.25)
            return

        if not event.ControlDown() and not event.AltDown() and not event.ShiftDown() and key_code == ord("["):
            self._change_playback_rate(-0.25)
            return

        if not event.ControlDown() and not event.AltDown() and not event.ShiftDown() and key_code == ord("\\"):
            self._reset_playback_rate()
            return

        if not event.ControlDown() and not event.AltDown() and event.ShiftDown() and key_code == ord("]"):
            self._change_pitch_semitones(1)
            return

        if not event.ControlDown() and not event.AltDown() and event.ShiftDown() and key_code == ord("["):
            self._change_pitch_semitones(-1)
            return

        if not event.ControlDown() and not event.AltDown() and event.ShiftDown() and key_code == ord("\\"):
            self._reset_pitch_semitones()
            return

        event.Skip()
