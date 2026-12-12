from pathlib import Path
import sys

import wx

from ..accessibility import attach_named_accessible
from ..constants import PROGRESS_GAUGE_RANGE, PROGRESS_TIMER_INTERVAL_MS, SLEEP_TIMER_PRESET_MINUTES
from .. import interface_sounds
from ..i18n import _, SOURCE_LANGUAGE, get_active_language
from ..library import PlaylistBrowserPanel, is_audio_playback_media
from ..links import open_local_document
from ..manual import ManualDialog, load_manual
from ..secondary_window import is_secondary_window_open, show_secondary_window
from ..radio.media import is_radio_media
from ..reading_dialog import create_reading_field, show_reading_dialog
from ..welcome import WelcomeDialog
from ..widgets import wrap_text_to_width
from .autodj_panel import AutoDJSessionPanel
from .menu_availability import bind_menu_availability
from .playback.live import is_live_media


class FrameUIMixin:
    def _localized_doc_names(self, stem):
        # Prefer a translated document (e.g. manual.en.html) when a non-source
        # language is active, then fall back to the Portuguese base document.
        language = get_active_language()
        names = []
        if language and language != SOURCE_LANGUAGE:
            names.append(f"{stem}.{language}.html")
            names.append(f"{stem}.{language}.md")
        names.append(f"{stem}.html")
        names.append(f"{stem}.md")
        return names

    def _doc_candidate_paths(self, stem):
        candidates = []
        names = self._localized_doc_names(stem)
        repo_root = Path(__file__).resolve().parents[3]

        if getattr(sys, "frozen", False):
            executable_dir = Path(sys.executable).resolve().parent
            for name in names:
                candidates.append(executable_dir / "docs" / name)

        for name in names:
            candidates.append(repo_root / "docs" / name)
            candidates.append(Path.cwd() / "docs" / name)

        unique_candidates = []
        seen = set()
        for candidate in candidates:
            normalized_candidate = str(candidate)
            if normalized_candidate in seen:
                continue
            seen.add(normalized_candidate)
            unique_candidates.append(candidate)
        return unique_candidates

    def _open_manual_document(self):
        # Sem modo modal: o player continua usável, e pedir o manual de novo traz a
        # janela que já está aberta (Alt+F6 também alterna entre as duas), sem reler
        # e reparsear o manual.md do disco de novo.
        if is_secondary_window_open(self, "manual"):
            show_secondary_window(self, "manual", None)
            return True

        sections = load_manual()
        if not sections:
            wx.MessageBox(
                _("Não foi possível localizar o manual do KeyTune. Verifique a pasta docs da instalação."),
                _("Manual do KeyTune"),
                wx.OK | wx.ICON_ERROR,
                self,
            )
            return False

        show_secondary_window(
            self,
            "manual",
            lambda: ManualDialog(self, sections, announce=lambda message: self._announce(message)),
        )
        return True

    def _credits_candidate_paths(self):
        return self._doc_candidate_paths("credits")

    def _open_credits_document(self):
        credits_path = next((path for path in self._credits_candidate_paths() if path.is_file()), None)
        if credits_path is None:
            wx.MessageBox(
                _("Não foi possível localizar os créditos do KeyTune. Gere a versão HTML da release ou verifique a pasta docs do projeto."),
                _("Créditos do KeyTune"),
                wx.OK | wx.ICON_ERROR,
                self,
            )
            return False

        if not open_local_document(credits_path):
            wx.MessageBox(
                _("Não foi possível abrir os créditos do KeyTune no visualizador padrão do sistema."),
                _("Créditos do KeyTune"),
                wx.OK | wx.ICON_ERROR,
                self,
            )
            return False

        self._set_status_message(_("Abrindo créditos: {name}").format(name=credits_path.name))
        return True

    def _primary_shortcuts_hint_text(self):
        return _(
            "Atalhos principais: Ctrl+O abrir · Ctrl+V colar · Ctrl+E explorador de pastas · "
            "Espaço reproduzir/pausar · ←/→ buscar · ↑/↓ volume · Tab itens/player · Ctrl+F localizar item (F3 próximo) · "
            "Ctrl+G buscar na biblioteca · Ctrl+D favoritar · Ctrl+Shift+H histórico · "
            "Ctrl+Shift+D temporizador · Ctrl+Shift+Y central do KeyTube (opcional) · F1 ajuda"
        )

    def _player_overlay_hint_text(self):
        return _(
            "Sem mídia carregada\n\n"
            "Ctrl+O abre arquivos ou uma playlist\n"
            "Ctrl+V cola links, arquivos ou pastas copiados\n"
            "Ctrl+E abre o explorador de pastas\n"
            "Espaço reproduz ou pausa\n"
            "Tab alterna entre itens e player\n"
            "Ctrl+Shift+Y abre a central do KeyTube quando a integração opcional estiver ativada\n"
            "F1 mostra a ajuda rápida de atalhos"
        )

    def _player_audio_only_text(self):
        return _(
            "Saída de vídeo desativada\n\n"
            "Esta mídia está tocando só o áudio.\n"
            "Pressione Ctrl+Alt+V, ou abra Preferências > Reprodução, para reativar o vídeo."
        )

    def _player_live_audio_only_text(self):
        return _(
            "Transmissão ao vivo só com áudio\n\n"
            "A saída de vídeo está desativada.\n"
            "Pressione Ctrl+Alt+V, ou abra Preferências > Reprodução, para ver a imagem."
        )

    def _player_overlay_text_for_state(self, state):
        if not state or not getattr(state, "current_media_path", None):
            return self._player_overlay_hint_text()

        if (
            not self._video_output_enabled()
            and state is self._get_active_playlist_state()
            and is_live_media(self.player.get_media())
            and not is_radio_media(state.current_media_path)
        ):
            return self._player_live_audio_only_text()

        if (
            getattr(self.settings, "disable_video_output", False)
            and not is_audio_playback_media(state.current_media_path)
        ):
            return self._player_audio_only_text()

        return ""

    def _keyboard_help_text(self):
        text = _(
            "Ajuda rápida de atalhos\n\n"
            "Arquivos e playlists\n"
            "Ctrl+O — Abrir arquivos na playlist atual e tocar (um arquivo de playlist abre como playlist)\n"
            "Ctrl+Shift+O — Abrir arquivos sem tocar: vão para o fim da playlist atual\n"
            "Ctrl+V — Colar links, arquivos ou pastas copiados (inclusive no Explorador do Windows) na playlist atual e tocar\n"
            "Ctrl+Shift+V — Colar sem tocar\n"
            "Ctrl+E — Abrir o explorador de pastas ao lado da playlist; de novo, com o foco nele, fecha\n"
            "Ctrl+T — Nova playlist (abra ou cole nela para começar outra lista)\n"
            "Ctrl+C — Copiar a seleção; arquivos copiados também podem ser colados no Explorador do Windows\n"
            "Ctrl+Shift+C — Copiar o caminho da mídia atual (no explorador, o caminho da seleção)\n"
            "Ctrl+Shift+S — Salvar playlist atual\n"
            "Ctrl+Shift+K — Converter: com o foco numa lista, a seleção; no player, a mídia atual\n"
            "Ctrl+Shift+B — Baixar da internet: com o foco numa lista, a seleção; no player, a mídia atual (playlist inteira em Arquivo > Baixar da internet)\n"
            "Ctrl+I — Editar tags (título, artista, álbum, número da faixa e capa): com o foco numa lista, a seleção; no player, a mídia atual\n"
            "Ctrl+W — Fechar aba ou playlist atual\n"
            "Ctrl+Shift+W — Fechar mídia atual\n\n"
            "Reprodução\n"
            "Espaço — Play/Pause\n"
            "Enter — No player, tocar a playlist da aba à vista, de onde ela parou\n"
            "Seta esquerda / direita — Voltar ou avançar no arquivo\n"
            "Shift+Seta esquerda / direita — Voltar ou avançar 1 minuto\n"
            "Home / End — Ir para o início ou para o fim\n"
            "Seta cima / baixo — Aumentar ou diminuir o volume\n"
            "] / [ — Aumentar ou diminuir a velocidade de reprodução\n"
            "\\ — Restaurar velocidade normal (1x)\n"
            "Shift+] / Shift+[ — Aumentar ou diminuir o tom (pitch), em semitons, sem alterar a velocidade\n"
            "Shift+\\ — Restaurar o tom original\n"
            "Ctrl+Alt+S — Salvar uma cópia da mídia atual com os efeitos de som em uso\n"
            "Alt+D — Selecionar dispositivo de áudio\n"
            "Ctrl+PageUp / Ctrl+PageDown — Faixa anterior ou próxima\n"
            "Alt+Seta esquerda / direita — Faixa anterior ou próxima na playlist\n"
            "Alt+Seta cima / baixo — Mover o item atual na playlist\n"
            "Alt+Home / End — Ir para o primeiro ou último item da playlist\n"
            "Ctrl+L — Curtir mídia atual no YouTube Music\n"
            "Ctrl+Alt+L — Alternar painel de letras\n"
            "Ctrl+Alt+V — Ativar ou desativar a saída de vídeo\n"
            "Ctrl+Alt+G — Ler ou deixar de ler as legendas de um arquivo local\n"
            "Alt+Enter — Tela cheia do vídeo (Esc também sai)\n"
            "Ctrl+Shift+L — Marcar mídia atual como não gostei no YouTube Music\n"
            "Ctrl+Shift+A — Adicionar a mídia atual a uma playlist do YouTube Music\n"
            "Ctrl+Shift+M — Ver os comentários da mídia atual\n"
            "Ctrl+Shift+I — Ver os detalhes da mídia atual (descrição, canal, visualizações)\n"
            "Ctrl+Shift+F — Adicionar o item selecionado à fila de reprodução\n"
            "Ctrl+Shift+Q — Gerenciar a fila de reprodução (ver, remover, reordenar)\n"
            "Ctrl+Shift+D — Temporizador (durações prontas ou fim da faixa)\n"
            "E — Alternar modo aleatório\n"
            "R — Alternar modo de repetição\n"
            "A — Alternar conteúdo relacionado do YouTube Music (rádio automática ao fim da playlist)\n"
            "T — Anunciar tempo\n"
            "V — Anunciar volume\n"
            "S — Anunciar status\n\n"
            "Explorador de pastas\n"
            "Enter — Entrar na pasta ou tocar o arquivo, adicionando-o à playlist atual\n"
            "Shift+Enter — Adicionar a seleção (arquivos ou pastas inteiras) à playlist sem tocar\n"
            "Ctrl+Shift+F — Adicionar a seleção à fila de reprodução\n"
            "Ctrl+Shift+K — Converter a seleção\n"
            "Ctrl+I — Editar as tags da seleção\n"
            "Backspace — Voltar para a pasta acima\n"
            "Ctrl+Espaço — Classificar a pasta\n"
            "F5 — Atualizar a pasta\n"
            "Shift+F10 — Todas as ações da seleção\n"
            "Tab / Shift+Tab — Ir para a playlist ou para o player; Esc volta para onde o foco estava\n\n"
            "Navegação\n"
            "Tab — Alternar entre a lista de itens e o player (e o explorador, quando aberto)\n"
            "Ctrl+B — Alternar foco entre a lista de itens e o player\n"
            "Ctrl+Shift+Y — Abrir a central do KeyTube em uma aba, quando a integração estiver ativada\n"
            "Ctrl+Shift+N — Abrir as rádios online em uma aba\n"
            "Ctrl+Shift+P — Abrir os podcasts em uma aba\n"
            "Ctrl+F — Localizar item na playlist ou pasta atual\n"
            "F3 / Shift+F3 — Próximo ou anterior resultado da busca\n"
            "Ctrl+G — Buscar na biblioteca inteira (playlists, pastas e histórico)\n"
            "Ctrl+D — Favoritar ou desfavoritar a seleção\n"
            "Ctrl+0 a Ctrl+5 — Avaliar a seleção de zero a cinco estrelas\n"
            "Ctrl+Shift+H — Histórico de reprodução\n"
            "Ctrl+Shift+R — Continuar ouvindo o que ficou pela metade\n"
            "Menu Biblioteca > Playlists inteligentes — Abrir uma regra salva\n"
            "Enter — Tocar o item selecionado\n"
            "Delete — Remover item da playlist\n"
            "Digite letras ou números — Ir rapidamente para itens com esse início\n"
            "Ctrl+Tab / Ctrl+Shift+Tab — Próxima ou aba anterior\n"
            "F1 — Mostrar esta ajuda"
        )
        text += "\n\n" + _(
            "Capítulos e marcadores\n"
            "Page Up / Page Down — Capítulo anterior ou próximo\n"
            "Ctrl+Alt+P — Lista de capítulos da mídia atual\n"
            "Ctrl+M — Criar um marcador na posição atual\n"
            "Shift+Page Up / Shift+Page Down — Marcador anterior ou próximo\n"
            "Ctrl+Alt+M — Lista de marcadores da mídia atual (ir, criar, renomear e apagar)"
        )
        text += "\n\n" + _(
            "Repetição A-B\n"
            "L — Marcar o início do trecho, depois o fim (e repetir), depois desligar\n"
            "Shift+L — Repetir do marcador atual até o próximo"
        )
        text += "\n\n" + _(
            "Personalização\n"
            "Configurações > Personalizar teclado — Trocar, remover ou restaurar atalhos e definir atalhos globais, "
            "que funcionam com o KeyTune minimizado ou na bandeja do sistema"
        )
        custom_help = self._custom_shortcuts_help_text()
        if custom_help:
            text += "\n\n" + custom_help
        return text

    def _refresh_shortcuts_hint_layout(self):
        if not hasattr(self, "shortcuts_hint_label") or not hasattr(self, "progress_panel"):
            return

        wrap_width = max(320, self.progress_panel.GetClientSize().Width - 24)
        self.shortcuts_hint_label.Wrap(wrap_width)
        self.progress_panel.Layout()

    def _refresh_player_visual_hints(self):
        if not hasattr(self, "notebook"):
            return

        for index in range(self.notebook.GetPageCount()):
            page = self.notebook.GetPage(index)
            video_panel = getattr(page, "video_panel", None)
            video_hint_overlay = getattr(page, "video_hint_overlay", None)
            if not video_panel or not video_hint_overlay:
                continue

            playlist_state = self._get_playlist_state(index)
            overlay_text = self._player_overlay_text_for_state(playlist_state)
            show_overlay = bool(overlay_text)
            if show_overlay:
                wrap_width = max(260, video_panel.GetClientSize().Width - 80)
                if (getattr(page, "video_hint_text", None), getattr(page, "video_hint_wrap_width", None)) != (
                    overlay_text,
                    wrap_width,
                ):
                    video_hint_overlay.SetLabel(wrap_text_to_width(video_hint_overlay, overlay_text, wrap_width))
                    page.video_hint_text = overlay_text
                    page.video_hint_wrap_width = wrap_width
            if video_hint_overlay.IsShown() != show_overlay:
                video_hint_overlay.Show(show_overlay)
            self._layout_video_page(page)

    def _layout_video_page(self, page):
        video_panel = getattr(page, "video_panel", None)
        video_surface = getattr(page, "video_surface", None)
        video_hint_overlay = getattr(page, "video_hint_overlay", None)
        if not video_panel:
            return

        if video_surface is not None:
            panel_size = video_panel.GetClientSize()
            surface_size = (panel_size.Width, panel_size.Height)
            # The progress timer lays out every video page twice per second.
            # Only touch the native surface when the size actually changed to
            # avoid pointless resize/repaint churn (and flicker) while idle.
            if getattr(page, "_video_surface_size", None) != surface_size:
                video_surface.SetSize(0, 0, panel_size.Width, panel_size.Height)
                page._video_surface_size = surface_size

        if video_hint_overlay is None or not video_hint_overlay.IsShown():
            return

        panel_size = video_panel.GetClientSize()
        overlay_size = video_hint_overlay.GetBestSize()
        position_x = max(24, (panel_size.Width - overlay_size.Width) // 2)
        position_y = max(24, (panel_size.Height - overlay_size.Height) // 2)
        video_hint_overlay.SetPosition((position_x, position_y))
        video_hint_overlay.Raise()

    def _on_progress_panel_size(self, event):
        self._refresh_shortcuts_hint_layout()
        event.Skip()

    def _on_video_erase_background(self, _event):
        # Intentionally do nothing (and do not Skip): the native MPV surface
        # owns this area, so suppressing the default background erase avoids
        # flicker during resizes without touching focus or the video output.
        return

    def _show_reading_dialog(self, *, title, label, text, actions=()):
        """Caixa só de leitura para detalhes de um item; ver ``reading_dialog``."""
        return show_reading_dialog(self, title=title, label=label, text=text, actions=actions)

    def _show_keyboard_help_dialog(self):
        dialog = wx.Dialog(
            self,
            title=_("Ajuda rápida de atalhos"),
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )
        dialog.SetMinSize((520, 420))

        root_sizer = wx.BoxSizer(wx.VERTICAL)
        instructions_label = wx.StaticText(dialog, label=_("&Ajuda rápida de atalhos:"))
        instructions = create_reading_field(dialog, _("Ajuda rápida de atalhos"), self._keyboard_help_text())

        button_sizer = dialog.CreateStdDialogButtonSizer(wx.OK)
        if button_sizer is not None:
            # Descendant-scoped FindWindow (not the global FindWindowById) so we
            # never rename a wx.ID_OK button in another open dialog.
            ok_button = dialog.FindWindow(wx.ID_OK)
            if ok_button is not None:
                ok_button.SetLabel(_("F&echar"))

        root_sizer.Add(instructions_label, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, 12)
        root_sizer.Add(instructions, 1, wx.ALL | wx.EXPAND, 12)
        if button_sizer is not None:
            root_sizer.Add(button_sizer, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.ALIGN_RIGHT, 12)

        dialog.SetSizerAndFit(root_sizer)
        dialog.SetSize((560, 460))
        # Only an OK/"Fechar" button exists here, so ESC must map to it for the
        # keyboard-first close to work like every other dialog in the app.
        dialog.SetEscapeId(wx.ID_OK)
        dialog.CentreOnParent()
        try:
            dialog.ShowModal()
        finally:
            dialog.Destroy()

    def on_open_manual(self, _event):
        self._open_manual_document()

    def _show_welcome_screen_if_first_run(self):
        if self.settings.welcome_screen_completed:
            return
        # Na primeira vez o som toca inteiro e só então a tela aparece, para o
        # leitor de tela não falar por cima dele.
        delay_ms = 0
        if interface_sounds.play_for(self, interface_sounds.SOUND_WELCOME):
            delay_ms = int(interface_sounds.seconds_until_played() * 1000)
        if delay_ms:
            wx.CallLater(delay_ms, self._show_welcome_dialog, play_sound=False)
        else:
            self._show_welcome_dialog(play_sound=False)

    def on_show_welcome_screen(self, _event):
        self._show_welcome_dialog()

    def _show_welcome_dialog(self, *, play_sound=True):
        dialog = WelcomeDialog(
            self,
            on_open_manual=self._open_manual_document,
            on_show_shortcuts=self._show_keyboard_help_dialog,
        )
        if play_sound:
            interface_sounds.play_for(self, interface_sounds.SOUND_WELCOME)
        try:
            dialog.ShowModal()
        finally:
            dialog.Destroy()
        self.settings.welcome_screen_completed = True
        self._save_settings()

    def _build_menu_bar(self):
        menu_bar = wx.MenuBar()

        file_menu = wx.Menu()
        self.file_menu = file_menu
        self.menu_new_playlist_id = wx.NewIdRef()
        self.menu_open_file_id = wx.ID_OPEN
        self.menu_open_folder_id = wx.NewIdRef()
        self.menu_youtube_music_login_id = wx.NewIdRef()
        self.menu_youtube_music_disconnect_id = wx.NewIdRef()
        self.menu_youtube_music_refresh_library_id = wx.NewIdRef()
        self.menu_open_youtube_music_id = wx.NewIdRef()
        self.menu_open_radio_id = wx.NewIdRef()
        self.menu_open_podcasts_id = wx.NewIdRef()
        self.menu_open_youtube_notifications_id = wx.NewIdRef()
        self.menu_save_playlist_id = wx.NewIdRef()
        self.menu_close_media_id = wx.NewIdRef()
        self.menu_close_tab_id = wx.NewIdRef()
        self.menu_convert_current_id = wx.NewIdRef()
        self.menu_convert_selection_id = wx.NewIdRef()
        self.menu_download_media_id = wx.NewIdRef()
        self.menu_download_selection_id = wx.NewIdRef()
        self.menu_download_playlist_id = wx.NewIdRef()
        # Ctrl+Shift+K e Ctrl+Shift+B não pertencem a um item só: agem na seleção
        # da lista em foco ou, fora de uma lista, na mídia atual.
        self.menu_convert_shortcut_id = wx.NewIdRef()
        self.menu_download_shortcut_id = wx.NewIdRef()
        self.menu_edit_tags_id = wx.NewIdRef()
        self.menu_copy_current_item_path_id = wx.NewIdRef()
        self.menu_paste_open_from_clipboard_id = wx.NewIdRef()
        self.menu_paste_without_playing_id = wx.NewIdRef()
        self.menu_add_files_without_playing_id = wx.NewIdRef()
        self.recent_menu = wx.Menu()
        self.recent_files_menu = wx.Menu()
        self.recent_folders_menu = wx.Menu()
        self.recent_playlists_menu = wx.Menu()
        file_menu.Append(self.menu_open_file_id, _("&Abrir...\tCtrl+O"))
        file_menu.Append(self.menu_add_files_without_playing_id, _("Abrir sem &tocar...\tCtrl+Shift+O"))
        file_menu.Append(self.menu_open_folder_id, _("&Explorador de Pastas\tCtrl+E"))
        file_menu.AppendSeparator()
        file_menu.Append(self.menu_copy_current_item_path_id, _("&Copiar seleção (Ctrl+C)"))
        file_menu.Append(self.menu_paste_open_from_clipboard_id, _("Co&lar (Ctrl+V)"))
        file_menu.Append(self.menu_paste_without_playing_id, _("Colar se&m tocar (Ctrl+Shift+V)"))
        file_menu.AppendSeparator()
        self.recent_menu.AppendSubMenu(self.recent_files_menu, _("Arquivos recentes"))
        self.recent_menu.AppendSubMenu(self.recent_folders_menu, _("Pastas recentes"))
        self.recent_menu.AppendSubMenu(self.recent_playlists_menu, _("Playlists recentes"))
        file_menu.AppendSubMenu(self.recent_menu, _("&Recentes"))
        file_menu.AppendSeparator()
        convert_menu = wx.Menu()
        convert_menu.Append(self.menu_convert_current_id, _("Converter &mídia atual... (Ctrl+Shift+K no player)"))
        convert_menu.Append(self.menu_convert_selection_id, _("Converter &seleção... (Ctrl+Shift+K na lista)"))
        file_menu.AppendSubMenu(convert_menu, _("Con&verter"))
        download_menu = wx.Menu()
        download_menu.Append(self.menu_download_media_id, _("Baixar &mídia atual... (Ctrl+Shift+B no player)"))
        download_menu.Append(self.menu_download_selection_id, _("Baixar &seleção... (Ctrl+Shift+B na lista)"))
        download_menu.Append(self.menu_download_playlist_id, _("Baixar &playlist inteira..."))
        file_menu.AppendSubMenu(download_menu, _("&Baixar da internet"))
        file_menu.Append(self.menu_edit_tags_id, _("Editar ta&gs... (Ctrl+I)"))
        file_menu.AppendSeparator()
        file_menu.Append(self.menu_save_playlist_id, _("Salvar &playlist\tCtrl+Shift+S"))
        file_menu.Append(self.menu_close_media_id, _("Fechar Mí&dia\tCtrl+Shift+W"))
        file_menu.AppendSeparator()
        self.menu_hide_to_tray_id = wx.NewIdRef()
        file_menu.Append(self.menu_hide_to_tray_id, _("&Ocultar na bandeja do sistema"))
        file_menu.Append(wx.ID_EXIT, _("&Sair\tAlt+F4"))

        playback_menu = wx.Menu()
        self.playback_menu = playback_menu
        self.menu_previous_track_id = wx.NewIdRef()
        self.menu_play_pause_id = wx.NewIdRef()
        self.menu_stop_id = wx.NewIdRef()
        self.menu_next_track_id = wx.NewIdRef()
        self.menu_start_radio_id = wx.NewIdRef()
        self.menu_add_to_youtube_playlist_id = wx.NewIdRef()
        self.menu_show_media_comments_id = wx.NewIdRef()
        self.menu_show_media_details_id = wx.NewIdRef()
        self.menu_show_media_live_chat_id = wx.NewIdRef()
        self.menu_show_media_chapters_id = wx.NewIdRef()
        self.menu_previous_chapter_id = wx.NewIdRef()
        self.menu_next_chapter_id = wx.NewIdRef()
        self.menu_add_bookmark_id = wx.NewIdRef()
        self.menu_previous_bookmark_id = wx.NewIdRef()
        self.menu_next_bookmark_id = wx.NewIdRef()
        self.menu_show_bookmarks_id = wx.NewIdRef()
        self.menu_toggle_ab_repeat_id = wx.NewIdRef()
        self.menu_repeat_between_bookmarks_id = wx.NewIdRef()
        self.menu_clear_ab_repeat_id = wx.NewIdRef()
        self.menu_show_media_transcript_id = wx.NewIdRef()
        self.menu_choose_audio_track_id = wx.NewIdRef()
        self.menu_toggle_read_subtitles_id = wx.NewIdRef()
        self.menu_load_subtitle_id = wx.NewIdRef()
        self.menu_choose_subtitle_id = wx.NewIdRef()
        self.menu_sponsorblock_skip_id = wx.NewIdRef()
        self.menu_sponsorblock_undo_id = wx.NewIdRef()
        self.menu_sponsorblock_mark_start_id = wx.NewIdRef()
        self.menu_sponsorblock_submit_id = wx.NewIdRef()
        self.menu_sponsorblock_vote_up_id = wx.NewIdRef()
        self.menu_sponsorblock_vote_down_id = wx.NewIdRef()
        self.menu_enqueue_item_id = wx.NewIdRef()
        self.menu_manage_queue_id = wx.NewIdRef()
        self.menu_open_equalizer_id = wx.NewIdRef()
        self.menu_next_equalizer_preset_id = wx.NewIdRef()
        self.menu_previous_equalizer_preset_id = wx.NewIdRef()
        self.menu_toggle_shuffle_id = wx.NewIdRef()
        self.menu_cycle_repeat_id = wx.NewIdRef()
        self.menu_toggle_autodj_id = wx.NewIdRef()
        self.menu_start_autodj_session_id = wx.NewIdRef()
        self.menu_stop_autodj_session_id = wx.NewIdRef()
        self.menu_playlist_autodj_settings_id = wx.NewIdRef()
        self.menu_toggle_related_autoplay_id = wx.NewIdRef()
        self.menu_autoplay_next_id = wx.NewIdRef()
        self.menu_increase_playback_rate_id = wx.NewIdRef()
        self.menu_decrease_playback_rate_id = wx.NewIdRef()
        self.menu_reset_playback_rate_id = wx.NewIdRef()
        self.menu_increase_pitch_id = wx.NewIdRef()
        self.menu_decrease_pitch_id = wx.NewIdRef()
        self.menu_reset_pitch_id = wx.NewIdRef()
        self.menu_save_copy_with_effects_id = wx.NewIdRef()
        self.menu_announce_time_id = wx.NewIdRef()
        self.menu_announce_volume_id = wx.NewIdRef()
        self.menu_announce_status_id = wx.NewIdRef()
        self.menu_cycle_audio_output_device_id = wx.NewIdRef()
        self.menu_sleep_timer_dialog_id = wx.NewIdRef()
        self.menu_sleep_timer_end_of_track_id = wx.NewIdRef()
        self.menu_sleep_timer_status_id = wx.NewIdRef()
        self.menu_sleep_timer_cancel_id = wx.NewIdRef()
        announce_menu = wx.Menu()
        playback_menu.Append(self.menu_previous_track_id, _("Faixa &Anterior\tCtrl+PageUp"))
        playback_menu.Append(self.menu_play_pause_id, _("Reproduzir / Pa&usar (Espaço)"))
        playback_menu.Append(self.menu_stop_id, _("Para&r\tCtrl+."))
        playback_menu.Append(self.menu_next_track_id, _("Próxima Fai&xa\tCtrl+PageDown"))
        playback_menu.AppendSeparator()
        playback_menu.Append(self.menu_toggle_shuffle_id, _("Em&baralhar (E)"))
        playback_menu.Append(self.menu_cycle_repeat_id, _("Modo de Repetiçã&o (R)"))
        self.menu_autoplay_next_item = playback_menu.AppendCheckItem(
            self.menu_autoplay_next_id, _("R&eprodução automática")
        )
        self.menu_autoplay_next_item.Check(bool(getattr(self.settings, "autoplay_next", True)))
        playback_menu.AppendSeparator()
        audio_menu = wx.Menu()
        audio_menu.Append(self.menu_choose_audio_track_id, _("Escolher &faixa de áudio..."))
        self.menu_toggle_read_subtitles_item = audio_menu.AppendCheckItem(
            self.menu_toggle_read_subtitles_id,
            _("Ler &legendas\tCtrl+Alt+G"),
        )
        self.menu_toggle_read_subtitles_item.Check(bool(getattr(self.settings, "read_subtitles", True)))
        audio_menu.Append(self.menu_load_subtitle_id, _("Carregar arqui&vo de legenda..."))
        audio_menu.Append(self.menu_choose_subtitle_id, _("&Escolher legenda..."))
        audio_menu.Append(self.menu_cycle_audio_output_device_id, _("Selecionar dispositivo de á&udio\tAlt+D"))
        playback_menu.AppendSubMenu(audio_menu, _("Áudio e &legendas"))
        playback_menu.AppendSubMenu(self._build_chapters_bookmarks_menu(), _("Ca&pítulos, marcadores e repetição A-B"))
        queue_menu = wx.Menu()
        queue_menu.Append(self.menu_enqueue_item_id, _("Adicionar à &Fila de Reprodução\tCtrl+Shift+F"))
        queue_menu.Append(self.menu_manage_queue_id, _("&Gerenciar Fila de Reprodução\tCtrl+Shift+Q"))
        playback_menu.AppendSubMenu(queue_menu, _("&Fila de reprodução"))
        autodj_menu = wx.Menu()
        autodj_item = autodj_menu.AppendCheckItem(self.menu_toggle_autodj_id, _("Ativar Auto&DJ"))
        autodj_item.Check(bool(getattr(self.settings, "autodj_enabled", False)))
        # Keep the command reachable so its handler can announce any blocker.
        autodj_menu.Append(self.menu_start_autodj_session_id, _("&Reproduzir playlist com AutoDJ"))
        autodj_menu.Append(self.menu_stop_autodj_session_id, _("&Encerrar sessão AutoDJ"))
        autodj_menu.Append(self.menu_playlist_autodj_settings_id, _("AutoDJ desta &playlist..."))
        playback_menu.AppendSubMenu(autodj_menu, _("Auto&DJ"))
        speed_menu = wx.Menu()
        speed_menu.Append(self.menu_increase_playback_rate_id, _("Aumentar &Velocidade (])"))
        speed_menu.Append(self.menu_decrease_playback_rate_id, _("Diminuir Ve&locidade ([)"))
        speed_menu.Append(self.menu_reset_playback_rate_id, _("Restaurar Velocidade &Normal (\\)"))
        speed_menu.Append(self.menu_increase_pitch_id, _("Aumentar &Tom (Shift+])"))
        speed_menu.Append(self.menu_decrease_pitch_id, _("Diminuir T&om (Shift+[)"))
        speed_menu.Append(self.menu_reset_pitch_id, _("Restaurar Tom Ori&ginal (Shift+\\)"))
        speed_menu.Append(
            self.menu_save_copy_with_effects_id, _("Salvar &cópia com os efeitos atuais... (Ctrl+Alt+S)")
        )
        playback_menu.AppendSubMenu(speed_menu, _("&Velocidade e tom"))
        playback_menu.AppendSubMenu(self._build_sleep_timer_menu(), _("Te&mporizador"))
        playback_menu.AppendSeparator()
        youtube_playback_menu = wx.Menu()
        youtube_playback_menu.Append(self.menu_start_radio_id, _("&Iniciar rádio desta faixa\tCtrl+R"))
        youtube_playback_menu.Append(self.menu_add_to_youtube_playlist_id, _("Adicionar à Playlist do &YouTube Music\tCtrl+Shift+A"))
        youtube_playback_menu.Append(self.menu_show_media_comments_id, _("Ver &comentários da mídia atual\tCtrl+Shift+M"))
        youtube_playback_menu.Append(self.menu_show_media_details_id, _("Ver &detalhes da mídia atual\tCtrl+Shift+I"))
        youtube_playback_menu.Append(self.menu_show_media_live_chat_id, _("Ver c&hat ao vivo da mídia atual"))
        youtube_playback_menu.Append(self.menu_show_media_transcript_id, _("Ver &transcrição da mídia atual"))
        youtube_playback_menu.Append(self.menu_toggle_related_autoplay_id, _("Conteúdo &relacionado do YouTube Music (A)"))
        youtube_playback_menu.AppendSubMenu(self._build_sponsorblock_menu(), _("&SponsorBlock"))
        playback_menu.AppendSubMenu(youtube_playback_menu, _("&YouTube"))
        announce_menu.Append(self.menu_announce_time_id, _("Anunciar &Tempo (T)"))
        announce_menu.Append(self.menu_announce_volume_id, _("Anunciar &Volume (V)"))
        announce_menu.Append(self.menu_announce_status_id, _("Anunciar &Status (S)"))
        playback_menu.AppendSubMenu(announce_menu, _("Anun&ciar"))

        view_menu = wx.Menu()
        self.view_menu = view_menu
        self.menu_playlist_browser_id = wx.NewIdRef()
        view_menu.Append(self.menu_playlist_browser_id, _("Alternar foco entre &itens e player (Tab)"))
        self.menu_toggle_video_fullscreen_id = wx.NewIdRef()
        view_menu.Append(self.menu_toggle_video_fullscreen_id, _("&Tela cheia do vídeo (Alt+Enter)"))
        view_menu.AppendSeparator()
        view_menu.Append(self.menu_open_equalizer_id, _("Eq&ualizador\tCtrl+Shift+E"))
        view_menu.Append(self.menu_next_equalizer_preset_id, _("Pró&ximo preset do equalizador\tCtrl+Alt+."))
        view_menu.Append(self.menu_previous_equalizer_preset_id, _("&Preset anterior do equalizador\tCtrl+Alt+,"))
        view_menu.AppendSeparator()
        view_menu.Append(self.menu_open_youtube_music_id, _("&KeyTube por aba\tCtrl+Shift+Y"))
        view_menu.Append(self.menu_open_youtube_notifications_id, _("&Notificações do YouTube"))
        view_menu.Append(self.menu_open_radio_id, _("&Rádios online por aba\tCtrl+Shift+N"))
        view_menu.Append(self.menu_open_podcasts_id, _("Po&dcasts por aba\tCtrl+Shift+P"))
        view_menu.AppendSeparator()
        self.menu_find_item_id = wx.NewIdRef()
        self.menu_find_next_item_id = wx.NewIdRef()
        self.menu_find_previous_item_id = wx.NewIdRef()
        view_menu.Append(self.menu_find_item_id, _("&Localizar item...\tCtrl+F"))
        view_menu.Append(self.menu_find_next_item_id, _("Próximo resultad&o\tF3"))
        view_menu.Append(self.menu_find_previous_item_id, _("Resultado &anterior\tShift+F3"))

        library_menu = self._build_library_menu()

        tabs_menu = wx.Menu()
        self.menu_next_tab_id = wx.NewIdRef()
        self.menu_previous_tab_id = wx.NewIdRef()
        tabs_menu.Append(self.menu_new_playlist_id, _("&Nova playlist\tCtrl+T"))
        tabs_menu.AppendSeparator()
        tabs_menu.Append(self.menu_next_tab_id, _("Próxima A&ba\tCtrl+Tab"))
        tabs_menu.Append(self.menu_previous_tab_id, _("Aba An&terior\tCtrl+Shift+Tab"))
        tabs_menu.AppendSeparator()
        tabs_menu.Append(self.menu_close_tab_id, _("&Fechar aba / playlist\tCtrl+W"))

        settings_menu = wx.Menu()
        self.menu_check_updates_id = wx.NewIdRef()
        self.menu_preferences_id = wx.NewIdRef()
        self.menu_manage_plugins_id = wx.NewIdRef()
        self.menu_customize_keyboard_id = wx.NewIdRef()
        settings_menu.Append(self.menu_preferences_id, _("&Preferências\tCtrl+,"))
        settings_menu.Append(self.menu_customize_keyboard_id, _("Personalizar &teclado..."))

        plugins_menu = wx.Menu()
        plugins_menu.Append(self.menu_manage_plugins_id, _("&Gerenciar plugins..."))
        plugins_menu.AppendSeparator()
        self.plugins_extensions_menu = wx.Menu()
        plugins_menu.AppendSubMenu(self.plugins_extensions_menu, _("Ações de p&lugins"))

        help_menu = wx.Menu()
        self.menu_open_manual_id = wx.NewIdRef()
        self.menu_changelog_id = wx.NewIdRef()
        self.menu_keyboard_help_id = wx.NewIdRef()
        self.menu_diagnostics_id = wx.NewIdRef()
        self.menu_diagnostic_logs_id = wx.NewIdRef()
        self.menu_show_welcome_screen_id = wx.NewIdRef()
        self.menu_about_id = wx.NewIdRef()
        help_menu.Append(self.menu_show_welcome_screen_id, _("Mostrar tela de &boas-vindas"))
        help_menu.Append(self.menu_open_manual_id, _("Abrir &manual do usuário"))
        help_menu.Append(self.menu_changelog_id, _("&Histórico de mudanças"))
        help_menu.AppendSeparator()
        help_menu.Append(self.menu_keyboard_help_id, _("Ajuda rápida de &atalhos\tF1"))
        help_menu.AppendSeparator()
        help_menu.Append(self.menu_check_updates_id, _("Verificar at&ualizações"))
        diagnostic_menu = wx.Menu()
        diagnostic_menu.Append(self.menu_diagnostics_id, _("&Executar diagnóstico..."))
        diagnostic_menu.Append(self.menu_diagnostic_logs_id, _("Configurar &logs..."))
        help_menu.AppendSubMenu(diagnostic_menu, _("&Diagnóstico"))
        help_menu.AppendSeparator()
        help_menu.Append(self.menu_about_id, _("&Sobre o KeyTune"))

        menu_bar.Append(file_menu, _("&Arquivo"))
        menu_bar.Append(playback_menu, _("&Reprodução"))
        menu_bar.Append(view_menu, _("&Exibir"))
        menu_bar.Append(library_menu, _("&Biblioteca"))
        menu_bar.Append(tabs_menu, _("A&bas"))
        menu_bar.Append(settings_menu, _("Con&figurações"))
        menu_bar.Append(plugins_menu, _("&Plugins"))
        menu_bar.Append(help_menu, _("A&juda"))
        self.SetMenuBar(menu_bar)
        self._refresh_recent_menus()

    def _build_library_menu(self):
        """Menu Biblioteca: busca global, favoritos, histórico e índice."""
        library_menu = wx.Menu()
        self.library_menu = library_menu

        self.menu_search_library_id = wx.NewIdRef()
        self.menu_open_favorites_id = wx.NewIdRef()
        self.menu_toggle_favorite_id = wx.NewIdRef()
        self.menu_announce_library_marks_id = wx.NewIdRef()
        self.menu_continue_listening_id = wx.NewIdRef()
        self.menu_manage_smart_playlists_id = wx.NewIdRef()
        self.menu_playback_history_id = wx.NewIdRef()
        self.menu_retrospective_id = wx.NewIdRef()
        self.menu_clear_playback_history_id = wx.NewIdRef()
        self.menu_index_library_folder_id = wx.NewIdRef()
        self.menu_refresh_library_index_id = wx.NewIdRef()
        self.menu_clear_resume_positions_id = wx.NewIdRef()
        self.menu_clear_library_index_id = wx.NewIdRef()
        self.menu_library_statistics_id = wx.NewIdRef()

        self.smart_playlist_menu = wx.Menu()

        library_menu.Append(self.menu_search_library_id, _("&Buscar na biblioteca...\tCtrl+G"))
        library_menu.Append(self.menu_continue_listening_id, _("C&ontinuar ouvindo\tCtrl+Shift+R"))
        library_menu.Append(self.menu_open_favorites_id, _("Abrir favoritos em &nova playlist"))
        library_menu.AppendSubMenu(self.smart_playlist_menu, _("Playlists &inteligentes"))
        library_menu.AppendSeparator()
        library_menu.Append(self.menu_toggle_favorite_id, _("&Favoritar ou desfavoritar seleção\tCtrl+D"))
        library_menu.AppendSubMenu(self._build_rating_menu(), _("&Avaliação"))
        library_menu.Append(self.menu_announce_library_marks_id, _("Anunciar &marcadores da seleção"))
        library_menu.AppendSeparator()
        library_menu.Append(self.menu_playback_history_id, _("&Histórico de reprodução...\tCtrl+Shift+H"))
        library_menu.Append(self.menu_retrospective_id, _("R&etrospectiva do ano..."))
        library_menu.Append(self.menu_clear_playback_history_id, _("&Limpar histórico de reprodução"))
        library_menu.AppendSeparator()
        library_menu.Append(self.menu_index_library_folder_id, _("Inde&xar pasta na biblioteca..."))
        library_menu.Append(self.menu_refresh_library_index_id, _("A&tualizar pastas indexadas"))
        library_menu.Append(self.menu_clear_resume_positions_id, _("Apagar &posições de retomada"))
        library_menu.Append(self.menu_clear_library_index_id, _("Limpar bibliote&ca..."))
        library_menu.AppendSeparator()
        library_menu.Append(self.menu_library_statistics_id, _("&Resumo da biblioteca"))
        self._refresh_smart_playlist_menu()
        return library_menu

    def _build_rating_menu(self):
        rating_menu = wx.Menu()
        self.rating_menu = rating_menu
        self._rating_menu_actions = {}

        rating_labels = (
            (0, _("&Sem avaliação\tCtrl+0")),
            (1, _("&1 estrela\tCtrl+1")),
            (2, _("&2 estrelas\tCtrl+2")),
            (3, _("&3 estrelas\tCtrl+3")),
            (4, _("&4 estrelas\tCtrl+4")),
            (5, _("&5 estrelas\tCtrl+5")),
        )
        for rating, label in rating_labels:
            item = rating_menu.Append(wx.NewIdRef(), label)
            item_id = item.GetId()
            self._rating_menu_actions[item_id] = rating
            self.Bind(wx.EVT_MENU, self.on_rate_media, id=item_id)

        return rating_menu

    def _build_sleep_timer_menu(self):
        sleep_timer_menu = wx.Menu()
        self.sleep_timer_menu = sleep_timer_menu
        self._sleep_timer_menu_presets = {}

        sleep_timer_menu.Append(
            self.menu_sleep_timer_dialog_id,
            _("&Configurar temporizador...\tCtrl+Shift+D"),
        )
        sleep_timer_menu.AppendSeparator()
        for minutes in SLEEP_TIMER_PRESET_MINUTES:
            item = sleep_timer_menu.Append(
                wx.NewIdRef(),
                _("{minutes} minutos").format(minutes=minutes),
            )
            item_id = item.GetId()
            self._sleep_timer_menu_presets[item_id] = minutes
            self.Bind(wx.EVT_MENU, self.on_sleep_timer_preset, id=item_id)
        sleep_timer_menu.Append(self.menu_sleep_timer_end_of_track_id, _("Ao &fim da faixa atual"))
        sleep_timer_menu.AppendSeparator()
        sleep_timer_menu.Append(self.menu_sleep_timer_status_id, _("&Tempo restante"))
        cancel_item = sleep_timer_menu.Append(self.menu_sleep_timer_cancel_id, _("Ca&ncelar temporizador"))
        cancel_item.Enable(False)
        return sleep_timer_menu

    def _build_ui(self):
        panel = wx.Panel(self)
        root_sizer = wx.BoxSizer(wx.VERTICAL)

        # Criado antes das abas para vir primeiro na ordem de leitura da janela.
        explorer_panel = self._create_explorer_panel(panel)
        self.notebook = wx.Notebook(panel)
        self.progress_panel = wx.Panel(panel)
        self.progress_label = wx.StaticText(self.progress_panel, label=_("Tempo: nenhuma mídia carregada."))
        
        # Lyrics panel toggle integrated alongside the progress label
        self.lyrics_checkbox = wx.CheckBox(self.progress_panel, label=_("Letras"))
        self.lyrics_checkbox.SetName(_("Painel de letras"))
        self.lyrics_checkbox.Bind(wx.EVT_CHECKBOX, self.on_toggle_lyrics)
        
        top_progress_sizer = wx.BoxSizer(wx.HORIZONTAL)
        top_progress_sizer.Add(self.progress_label, 1, wx.ALIGN_CENTER_VERTICAL)
        top_progress_sizer.Add(self.lyrics_checkbox, 0, wx.ALIGN_CENTER_VERTICAL | wx.LEFT, 10)

        self.progress_gauge = wx.Gauge(self.progress_panel, range=PROGRESS_GAUGE_RANGE, style=wx.GA_SMOOTH)
        self.shortcuts_hint_label = wx.StaticText(
            self.progress_panel,
            label=self._primary_shortcuts_hint_text(),
        )
        self.progress_timer = wx.Timer(self)
        self.crossfade_timer = wx.Timer(self)
        # Só corre enquanto uma contagem regressiva estiver armada.
        self.sleep_timer = wx.Timer(self)

        progress_sizer = wx.BoxSizer(wx.VERTICAL)
        progress_sizer.Add(top_progress_sizer, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, 10)
        progress_sizer.Add(self.progress_gauge, 0, wx.ALL | wx.EXPAND, 10)
        progress_sizer.Add(self.shortcuts_hint_label, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 10)
        self.progress_panel.SetSizer(progress_sizer)

        self.progress_panel.SetName(_("Painel de tempo"))
        self.progress_label.SetName(_("Tempo da mídia"))
        self.progress_gauge.SetName(_("Barra de tempo"))
        self.shortcuts_hint_label.SetName(_("Dicas rápidas de atalhos"))
        self.shortcuts_hint_label.SetForegroundColour(wx.SystemSettings.GetColour(wx.SYS_COLOUR_GRAYTEXT))
        attach_named_accessible(
            self.progress_label,
            name=_("Tempo da mídia"),
            value_provider=lambda: self.progress_label.GetLabel(),
        )
        attach_named_accessible(
            self.lyrics_checkbox,
            name=_("Painel de letras"),
            value_provider=lambda: _("Ativado") if self.lyrics_checkbox.GetValue() else _("Desativado"),
        )
        attach_named_accessible(
            self.progress_gauge,
            name=_("Barra de tempo"),
            value_provider=self._time_bar_accessible_value,
        )
        attach_named_accessible(
            self.shortcuts_hint_label,
            name=_("Dicas rápidas de atalhos"),
            value_provider=lambda: self.shortcuts_hint_label.GetLabel(),
        )

        content_sizer = wx.BoxSizer(wx.HORIZONTAL)
        content_sizer.Add(explorer_panel, 0, wx.EXPAND | wx.ALL, 4)
        content_sizer.Add(self.notebook, 1, wx.EXPAND)
        root_sizer.Add(content_sizer, 1, wx.EXPAND)
        root_sizer.Add(self.progress_panel, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 4)
        panel.SetSizer(root_sizer)

        self.status_bar = self.CreateStatusBar(1)
        self.status_bar.SetStatusText("")
        self._create_task_progress_gauge(self.status_bar)
        self._status_clear_timer = wx.Timer(self)
        self.Bind(wx.EVT_TIMER, self._on_status_clear_timer, self._status_clear_timer)

        self._create_empty_playlist_tab(select=True)
        self._apply_current_volume()
        self._update_time_bar()
        self._refresh_shortcuts_hint_layout()

    def _on_status_clear_timer(self, _event):
        if hasattr(self, "status_bar") and self.status_bar:
            self.status_bar.SetStatusText("")

    def _set_status_message(self, message, *, auto_clear_ms=6000):
        if not hasattr(self, "status_bar") or not self.status_bar:
            return
        self.status_bar.SetStatusText(message or "")
        timer = getattr(self, "_status_clear_timer", None)
        if timer:
            timer.Stop()
            if message and auto_clear_ms and auto_clear_ms > 0:
                timer.StartOnce(auto_clear_ms)

    def _bind_events(self):
        bind_menu_availability(self)
        # A tabela de aceleradores (Ctrl+O, Alt+D, Ctrl+Shift+F...) e os rótulos
        # dos menus seguem os atalhos personalizados; ver frames/keyboard.py.
        self._apply_keyboard_customization()

        self.Bind(wx.EVT_MENU, self.on_new_playlist, id=self.menu_new_playlist_id)
        self.Bind(wx.EVT_MENU, self.on_open, id=self.menu_open_file_id)
        self.Bind(wx.EVT_MENU, self.on_open_folder, id=self.menu_open_folder_id)
        self.Bind(wx.EVT_MENU, self.on_copy_current_item, id=self.menu_copy_current_item_path_id)
        self.Bind(wx.EVT_MENU, self.on_paste_open_from_clipboard, id=self.menu_paste_open_from_clipboard_id)
        self.Bind(wx.EVT_MENU, self.on_paste_without_playing, id=self.menu_paste_without_playing_id)
        self.Bind(wx.EVT_MENU, self.on_add_files_without_playing, id=self.menu_add_files_without_playing_id)
        self.Bind(wx.EVT_MENU, self.on_connect_youtube_music, id=self.menu_youtube_music_login_id)
        self.Bind(wx.EVT_MENU, self.on_disconnect_youtube_music, id=self.menu_youtube_music_disconnect_id)
        self.Bind(wx.EVT_MENU, self.on_refresh_youtube_music_library, id=self.menu_youtube_music_refresh_library_id)
        self.Bind(wx.EVT_MENU, self.on_open_youtube_music, id=self.menu_open_youtube_music_id)
        self.Bind(wx.EVT_MENU, self.on_open_radio, id=self.menu_open_radio_id)
        self.Bind(wx.EVT_MENU, self.on_open_podcasts, id=self.menu_open_podcasts_id)
        self.Bind(wx.EVT_MENU, self.on_open_youtube_notifications, id=self.menu_open_youtube_notifications_id)
        self.Bind(wx.EVT_MENU, self.on_save_playlist, id=self.menu_save_playlist_id)
        self.Bind(wx.EVT_MENU, self.on_previous_track, id=self.menu_previous_track_id)
        self.Bind(wx.EVT_MENU, self.on_play_pause, id=self.menu_play_pause_id)
        self.Bind(wx.EVT_MENU, self.on_stop, id=self.menu_stop_id)
        self.Bind(wx.EVT_MENU, self.on_next_track, id=self.menu_next_track_id)
        self.Bind(wx.EVT_MENU, self.on_start_radio_from_current, id=self.menu_start_radio_id)
        self.Bind(wx.EVT_MENU, self.on_add_to_youtube_playlist, id=self.menu_add_to_youtube_playlist_id)
        self.Bind(wx.EVT_MENU, self.on_show_media_comments, id=self.menu_show_media_comments_id)
        self.Bind(wx.EVT_MENU, self.on_show_media_details, id=self.menu_show_media_details_id)
        self.Bind(wx.EVT_MENU, self.on_show_media_live_chat, id=self.menu_show_media_live_chat_id)
        self.Bind(wx.EVT_MENU, self.on_show_media_chapters, id=self.menu_show_media_chapters_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.go_to_previous_chapter(), id=self.menu_previous_chapter_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.go_to_next_chapter(), id=self.menu_next_chapter_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.add_bookmark_here(), id=self.menu_add_bookmark_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.go_to_previous_bookmark(), id=self.menu_previous_bookmark_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.go_to_next_bookmark(), id=self.menu_next_bookmark_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.show_bookmark_list(), id=self.menu_show_bookmarks_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.toggle_ab_repeat(), id=self.menu_toggle_ab_repeat_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.repeat_between_bookmarks(), id=self.menu_repeat_between_bookmarks_id)
        self.Bind(wx.EVT_MENU, lambda _event: self.clear_ab_repeat(), id=self.menu_clear_ab_repeat_id)
        self.Bind(wx.EVT_MENU, self.on_show_media_transcript, id=self.menu_show_media_transcript_id)
        self.Bind(wx.EVT_MENU, self.on_choose_audio_track, id=self.menu_choose_audio_track_id)
        self.Bind(wx.EVT_MENU, self.on_toggle_read_subtitles, id=self.menu_toggle_read_subtitles_id)
        self.Bind(wx.EVT_MENU, self.on_load_subtitle_file, id=self.menu_load_subtitle_id)
        self.Bind(wx.EVT_MENU, self.on_choose_subtitle_track, id=self.menu_choose_subtitle_id)
        self.Bind(wx.EVT_MENU, self.on_sponsorblock_skip_segment, id=self.menu_sponsorblock_skip_id)
        self.Bind(wx.EVT_MENU, self.on_sponsorblock_undo_skip, id=self.menu_sponsorblock_undo_id)
        self.Bind(wx.EVT_MENU, self.on_sponsorblock_mark_start, id=self.menu_sponsorblock_mark_start_id)
        self.Bind(wx.EVT_MENU, self.on_sponsorblock_submit_segment, id=self.menu_sponsorblock_submit_id)
        self.Bind(wx.EVT_MENU, self.on_sponsorblock_vote_up, id=self.menu_sponsorblock_vote_up_id)
        self.Bind(wx.EVT_MENU, self.on_sponsorblock_vote_down, id=self.menu_sponsorblock_vote_down_id)
        self.Bind(wx.EVT_MENU, self.on_enqueue_item, id=self.menu_enqueue_item_id)
        self.Bind(wx.EVT_MENU, self.on_manage_queue, id=self.menu_manage_queue_id)
        self.Bind(wx.EVT_MENU, self.on_download_current_media, id=self.menu_download_media_id)
        self.Bind(wx.EVT_MENU, self.on_download_focused_selection, id=self.menu_download_selection_id)
        self.Bind(wx.EVT_MENU, self.on_download_playlist, id=self.menu_download_playlist_id)
        self.Bind(wx.EVT_MENU, self.on_download_shortcut, id=self.menu_download_shortcut_id)
        self.Bind(wx.EVT_MENU, self.on_convert_focused_selection, id=self.menu_convert_selection_id)
        self.Bind(wx.EVT_MENU, self.on_convert_current_media, id=self.menu_convert_current_id)
        self.Bind(wx.EVT_MENU, self.on_convert_shortcut, id=self.menu_convert_shortcut_id)
        self.Bind(wx.EVT_MENU, self.on_edit_tags_shortcut, id=self.menu_edit_tags_id)
        self.Bind(wx.EVT_MENU, self.on_open_equalizer, id=self.menu_open_equalizer_id)
        self.Bind(wx.EVT_MENU, self.on_next_equalizer_preset, id=self.menu_next_equalizer_preset_id)
        self.Bind(wx.EVT_MENU, self.on_previous_equalizer_preset, id=self.menu_previous_equalizer_preset_id)
        self.Bind(wx.EVT_MENU, self.on_toggle_shuffle, id=self.menu_toggle_shuffle_id)
        self.Bind(wx.EVT_MENU, self.on_cycle_repeat_mode, id=self.menu_cycle_repeat_id)
        self.Bind(wx.EVT_MENU, self.on_toggle_autodj, id=self.menu_toggle_autodj_id)
        self.Bind(wx.EVT_MENU, self.on_start_autodj_session, id=self.menu_start_autodj_session_id)
        self.Bind(wx.EVT_MENU, self.on_stop_autodj_session, id=self.menu_stop_autodj_session_id)
        self.Bind(wx.EVT_MENU, self.on_open_playlist_autodj_settings, id=self.menu_playlist_autodj_settings_id)
        self.Bind(wx.EVT_MENU, self.on_toggle_related_autoplay, id=self.menu_toggle_related_autoplay_id)
        self.Bind(wx.EVT_MENU, self._toggle_autoplay_next, id=self.menu_autoplay_next_id)
        self.Bind(wx.EVT_MENU, self.on_increase_playback_rate, id=self.menu_increase_playback_rate_id)
        self.Bind(wx.EVT_MENU, self.on_decrease_playback_rate, id=self.menu_decrease_playback_rate_id)
        self.Bind(wx.EVT_MENU, self.on_reset_playback_rate, id=self.menu_reset_playback_rate_id)
        self.Bind(wx.EVT_MENU, self.on_increase_pitch, id=self.menu_increase_pitch_id)
        self.Bind(wx.EVT_MENU, self.on_decrease_pitch, id=self.menu_decrease_pitch_id)
        self.Bind(wx.EVT_MENU, self.on_reset_pitch, id=self.menu_reset_pitch_id)
        self.Bind(wx.EVT_MENU, self.on_save_copy_with_effects, id=self.menu_save_copy_with_effects_id)
        self.Bind(wx.EVT_MENU, self.on_cycle_audio_output_device, id=self.menu_cycle_audio_output_device_id)
        self.Bind(wx.EVT_MENU, self.on_open_sleep_timer, id=self.menu_sleep_timer_dialog_id)
        self.Bind(wx.EVT_MENU, self.on_sleep_timer_end_of_track, id=self.menu_sleep_timer_end_of_track_id)
        self.Bind(wx.EVT_MENU, self.on_sleep_timer_status, id=self.menu_sleep_timer_status_id)
        self.Bind(wx.EVT_MENU, self.on_cancel_sleep_timer, id=self.menu_sleep_timer_cancel_id)
        self.Bind(wx.EVT_MENU, self.on_find_item, id=self.menu_find_item_id)
        self.Bind(wx.EVT_MENU, self.on_find_next_item, id=self.menu_find_next_item_id)
        self.Bind(wx.EVT_MENU, self.on_find_previous_item, id=self.menu_find_previous_item_id)
        self.Bind(wx.EVT_MENU, self.on_search_library, id=self.menu_search_library_id)
        self.Bind(wx.EVT_MENU, self.on_continue_listening, id=self.menu_continue_listening_id)
        self.Bind(wx.EVT_MENU, self.on_open_favorites, id=self.menu_open_favorites_id)
        self.Bind(wx.EVT_MENU, self.on_manage_smart_playlists, id=self.menu_manage_smart_playlists_id)
        self.Bind(wx.EVT_MENU, self.on_toggle_favorite, id=self.menu_toggle_favorite_id)
        self.Bind(wx.EVT_MENU, self.on_announce_library_marks, id=self.menu_announce_library_marks_id)
        self.Bind(wx.EVT_MENU, self.on_open_playback_history, id=self.menu_playback_history_id)
        self.Bind(wx.EVT_MENU, self.on_open_retrospective, id=self.menu_retrospective_id)
        self.Bind(wx.EVT_MENU, self.on_clear_playback_history, id=self.menu_clear_playback_history_id)
        self.Bind(wx.EVT_MENU, self.on_index_library_folder, id=self.menu_index_library_folder_id)
        self.Bind(wx.EVT_MENU, self.on_refresh_library_index, id=self.menu_refresh_library_index_id)
        self.Bind(wx.EVT_MENU, self.on_clear_resume_positions, id=self.menu_clear_resume_positions_id)
        self.Bind(wx.EVT_MENU, self.on_clear_library_index, id=self.menu_clear_library_index_id)
        self.Bind(wx.EVT_MENU, self.on_library_statistics, id=self.menu_library_statistics_id)
        self.Bind(wx.EVT_MENU, self.on_announce_time, id=self.menu_announce_time_id)
        self.Bind(wx.EVT_MENU, self.on_announce_volume, id=self.menu_announce_volume_id)
        self.Bind(wx.EVT_MENU, self.on_announce_status, id=self.menu_announce_status_id)
        self.Bind(wx.EVT_MENU, self.on_close_current_media, id=self.menu_close_media_id)
        self.Bind(wx.EVT_MENU, self.on_close_current_tab, id=self.menu_close_tab_id)
        self.Bind(wx.EVT_MENU, self.on_toggle_playlist_browser, id=self.menu_playlist_browser_id)
        self.Bind(wx.EVT_MENU, self.on_next_tab, id=self.menu_next_tab_id)
        self.Bind(wx.EVT_MENU, self.on_previous_tab, id=self.menu_previous_tab_id)
        self.Bind(wx.EVT_MENU, self.on_check_for_updates, id=self.menu_check_updates_id)
        self.Bind(wx.EVT_MENU, self.on_open_preferences, id=self.menu_preferences_id)
        self.Bind(wx.EVT_MENU, self.on_customize_keyboard, id=self.menu_customize_keyboard_id)
        self.Bind(wx.EVT_MENU, self.on_hide_to_tray, id=self.menu_hide_to_tray_id)
        self.Bind(wx.EVT_MENU, self.on_manage_plugins, id=self.menu_manage_plugins_id)
        self.Bind(wx.EVT_MENU, self.on_open_manual, id=self.menu_open_manual_id)
        self.Bind(wx.EVT_MENU, self.on_open_about, id=self.menu_about_id)
        self.Bind(wx.EVT_MENU, self.on_open_changelog, id=self.menu_changelog_id)
        self.Bind(wx.EVT_MENU, self.on_run_diagnostics, id=self.menu_diagnostics_id)
        self.Bind(wx.EVT_MENU, self.on_configure_diagnostic_logs, id=self.menu_diagnostic_logs_id)
        self.Bind(wx.EVT_MENU, self.on_show_keyboard_help, id=self.menu_keyboard_help_id)
        self.Bind(wx.EVT_MENU, self.on_toggle_video_fullscreen, id=self.menu_toggle_video_fullscreen_id)
        self.Bind(wx.EVT_MENU, self.on_show_welcome_screen, id=self.menu_show_welcome_screen_id)
        self.Bind(wx.EVT_MENU, self.on_exit, id=wx.ID_EXIT)

        self.notebook.Bind(wx.EVT_NOTEBOOK_PAGE_CHANGED, self.on_tab_changed)
        self.progress_panel.Bind(wx.EVT_SIZE, self._on_progress_panel_size)
        self.Bind(wx.EVT_TIMER, self.on_progress_timer, self.progress_timer)
        self.Bind(wx.EVT_TIMER, self.on_crossfade_timer, self.crossfade_timer)
        self.Bind(wx.EVT_TIMER, self.on_sleep_timer_tick, self.sleep_timer)
        self.Bind(wx.EVT_CHAR_HOOK, self.on_key_down)
        self.Bind(wx.EVT_CLOSE, self.on_close)
        self.Bind(wx.EVT_ICONIZE, self._on_iconize_to_tray)
        self.progress_timer.Start(PROGRESS_TIMER_INTERVAL_MS)
        # The crossfade timer is started on demand (only while a crossfade is
        # active) by CrossfadeMixin._ensure_crossfade_timer_running(); leaving
        # it stopped while idle avoids ~64 needless CPU wakeups per second.

    def _create_playlist_page(self):
        page = wx.Panel(self.notebook)
        root_sizer = wx.BoxSizer(wx.HORIZONTAL)

        autodj_panel = AutoDJSessionPanel(
            page,
            on_replace_next=self.on_replace_autodj_next,
            on_recalculate=self.on_recalculate_autodj_session,
            on_toggle_preparation=self.on_toggle_autodj_preparation,
            on_stop=self.on_stop_autodj_session,
        )

        browser_panel = PlaylistBrowserPanel(
            page,
            on_activate_item=self.on_playlist_browser_activate_item,
            on_remove_item=self.on_playlist_browser_remove_item,
            on_toggle_navigation_mode=self.on_toggle_playlist_browser,
            on_tab=self.on_playlist_browser_tab,
            on_show_context_menu=self.on_playlist_browser_show_context_menu,
            on_local_key=self._handle_secret_code_key,
        )

        video_panel = wx.Panel(
            page,
            style=wx.TAB_TRAVERSAL | wx.CLIP_CHILDREN | wx.NO_FULL_REPAINT_ON_RESIZE,
        )
        video_panel.SetName(_("Área do player"))
        # A plain wx.Panel does not expose its SetName() to the screen reader
        # (it just reads the generic "panel" role), so register a real
        # accessible name/description — this is the control the player focus
        # lands on.
        attach_named_accessible(
            video_panel,
            name=_("Área do player"),
        )
        video_panel.SetBackgroundColour(wx.Colour(0, 0, 0))
        video_panel.Bind(wx.EVT_SIZE, self.on_video_panel_resize)
        video_panel.Bind(wx.EVT_SET_FOCUS, lambda event, panel=video_panel: self.on_video_panel_focus(event, panel))
        # MPV paints the native child surface, so the wx-side background never
        # needs erasing. Swallowing EVT_ERASE_BACKGROUND removes the black
        # flash behind the video while the border is dragged (wxWiki
        # Flicker-Free Drawing).
        video_panel.Bind(wx.EVT_ERASE_BACKGROUND, self._on_video_erase_background)

        video_surface = wx.Window(
            video_panel,
            style=wx.NO_BORDER | wx.WANTS_CHARS | wx.NO_FULL_REPAINT_ON_RESIZE,
        )
        video_surface.SetName(_("Superfície de vídeo"))
        video_surface.SetBackgroundColour(wx.Colour(0, 0, 0))
        video_surface.Bind(wx.EVT_SIZE, self.on_video_panel_resize)
        video_surface.Bind(wx.EVT_SET_FOCUS, lambda event, panel=video_panel: self.on_video_panel_focus(event, panel))
        video_surface.Bind(wx.EVT_ERASE_BACKGROUND, self._on_video_erase_background)

        video_hint_overlay = wx.StaticText(
            video_panel,
            label=self._player_overlay_hint_text(),
            style=wx.ALIGN_CENTER_HORIZONTAL,
        )
        video_hint_overlay.SetName(_("Ajuda visual do player"))
        video_hint_overlay.SetForegroundColour(wx.Colour(255, 255, 255))
        # Texto grande para quem tem baixa visão: o aviso ocupa a área do vídeo.
        overlay_font = video_hint_overlay.GetFont()
        overlay_font.SetPointSize(max(16, round(overlay_font.GetPointSize() * 1.8)))
        video_hint_overlay.SetFont(overlay_font)

        video_panel_sizer = wx.BoxSizer(wx.VERTICAL)
        video_panel_sizer.Add(video_surface, 1, wx.EXPAND)
        video_panel.SetSizer(video_panel_sizer)

        navigation_sizer = wx.BoxSizer(wx.VERTICAL)
        navigation_sizer.Add(autodj_panel, 0, wx.EXPAND | wx.BOTTOM, 6)
        navigation_sizer.Add(browser_panel, 1, wx.EXPAND)
        root_sizer.Add(navigation_sizer, 0, wx.EXPAND | wx.ALL, 4)
        root_sizer.Add(video_panel, 1, wx.EXPAND | wx.TOP | wx.RIGHT | wx.BOTTOM, 4)
        page.SetSizer(root_sizer)
        page.autodj_panel = autodj_panel
        page.browser_panel = browser_panel
        page.video_panel = video_panel
        page.video_surface = video_surface
        page.video_hint_overlay = video_hint_overlay
        page.video_hint_text = None
        page.video_hint_wrap_width = None
        self._layout_video_page(page)
        return page

    def on_add_to_youtube_playlist(self, _event):
        self._add_current_media_to_youtube_playlist()

    def on_show_media_comments(self, _event):
        self.show_current_media_comments()

    def _build_chapters_bookmarks_menu(self):
        menu = wx.Menu()
        menu.Append(self.menu_previous_chapter_id, _("Capítulo &anterior (Page Up)"))
        menu.Append(self.menu_next_chapter_id, _("&Próximo capítulo (Page Down)"))
        menu.Append(self.menu_show_media_chapters_id, _("&Ver capítulos da mídia atual...\tCtrl+Alt+P"))
        menu.AppendSeparator()
        menu.Append(self.menu_add_bookmark_id, _("&Criar marcador na posição atual\tCtrl+M"))
        menu.Append(self.menu_previous_bookmark_id, _("&Marcador anterior (Shift+Page Up)"))
        menu.Append(self.menu_next_bookmark_id, _("Pró&ximo marcador (Shift+Page Down)"))
        menu.Append(self.menu_show_bookmarks_id, _("Ver &todos os marcadores...\tCtrl+Alt+M"))
        menu.AppendSeparator()
        menu.Append(self.menu_toggle_ab_repeat_id, _("&Repetição A-B: marcar início, fim ou desligar (L)"))
        menu.Append(self.menu_repeat_between_bookmarks_id, _("Repetir &entre os marcadores (Shift+L)"))
        menu.Append(self.menu_clear_ab_repeat_id, _("&Desligar a repetição A-B"))
        return menu

    def _build_sponsorblock_menu(self):
        menu = wx.Menu()
        menu.Append(self.menu_sponsorblock_skip_id, _("&Pular o trecho avisado"))
        menu.Append(self.menu_sponsorblock_undo_id, _("&Voltar ao último trecho pulado"))
        menu.AppendSeparator()
        menu.Append(self.menu_sponsorblock_mark_start_id, _("&Marcar início de um trecho"))
        menu.Append(self.menu_sponsorblock_submit_id, _("Marcar &fim e enviar o trecho..."))
        menu.Append(self.menu_sponsorblock_vote_up_id, _("Votar: último trecho está &certo"))
        menu.Append(self.menu_sponsorblock_vote_down_id, _("Votar: último trecho está &errado"))
        return menu

    def on_show_media_details(self, _event):
        self.show_current_media_details()

    def on_show_media_live_chat(self, _event):
        self.show_current_media_live_chat()

    def on_show_media_chapters(self, _event):
        self.show_chapter_list()

    def on_show_media_transcript(self, _event):
        self.show_current_media_transcript()

    def on_choose_audio_track(self, _event):
        self.choose_current_media_audio_track()

    def on_enqueue_item(self, _event):
        self._enqueue_selected_item()

    def on_manage_queue(self, _event):
        self._open_queue_manager()

    def on_toggle_lyrics(self, _event):
        if hasattr(self, 'toggle_lyrics_panel'):
            self.toggle_lyrics_panel()
