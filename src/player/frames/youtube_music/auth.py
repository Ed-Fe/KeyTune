from ... import interface_sounds
from ...i18n import _
import wx

from player.youtube_music.browser_login import LOGIN_TIMEOUT_SECONDS, BrowserLoginCancelledError
from player.youtube_music.dialog import (
    AUTH_MODE_BROWSER,
    AUTH_MODE_KEYTUNE_LOGIN,
    AUTH_MODE_MANUAL,
    YouTubeMusicBrowserAuthDialog,
)
from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PROGRESS


class AuthMixin:
    def _handle_invalid_youtube_music_auth(self, service, *, announce=True):
        message = _(
            "O YouTube não aceita mais os cookies salvos: eles venceram ou o navegador os trocou. "
            "Conecte a conta de novo. O manual explica como exportar cookies que duram."
        )
        service.clear_client_cache()

        self._set_youtube_music_account_name("")
        # O arquivo dos cookies fica, mas eles não valem: o grupo YouTube volta a oferecer a conexão.
        self._youtube_music_auth_invalid = True
        self._clear_youtube_music_library_cache(
            loaded=False,
            status_message=message,
        )
        self._sync_youtube_group_views()
        self._refresh_youtube_music_menu_state()
        if hasattr(self, "_set_status_message"):
            self._set_status_message(message)
        if announce:
            self._announce(message, ANNOUNCE_ERRORS)
        return False

    def _handle_youtube_music_auth_validation_failure(self, service, error, *, announce=True):
        if bool(getattr(error, "should_disconnect", True)):
            return self._handle_invalid_youtube_music_auth(service, announce=announce)

        if bool(getattr(error, "is_dependency_unavailable", False)):
            message = str(error).strip()
        else:
            message = _("Não foi possível validar a autenticação salva do YouTube agora. Tente novamente em instantes.")
        service.clear_client_cache()
        self._youtube_music_library_status_message = message
        self._refresh_youtube_music_screen_later()
        self._refresh_youtube_music_menu_state()
        if hasattr(self, "_set_status_message"):
            self._set_status_message(message)
        if announce:
            self._announce(message, ANNOUNCE_ERRORS)
        return False

    def _ensure_youtube_music_authenticated(self):
        service = self._get_youtube_music_service()
        if not service.has_saved_browser_auth():
            self.on_connect_youtube_music(None)
            if not service.has_saved_browser_auth():
                return False

        try:
            valid = service.validate_saved_authentication()
        except Exception as exc:
            return self._handle_youtube_music_auth_validation_failure(service, exc)
        if valid and getattr(self, "_youtube_music_auth_invalid", False):
            # Os cookies voltaram a valer: os grupos mostram de novo as pastas da conta.
            self._youtube_music_auth_invalid = False
            self._sync_youtube_group_views()
        return valid

    def on_connect_youtube_music(self, _event):
        service = self._get_youtube_music_service()
        # Guardado antes do diálogo: no login pelo navegador do KeyTune, o foco
        # volta para cá quando a pessoa fecha a janela do navegador.
        focus_before_connect = wx.Window.FindFocus()
        dialog = YouTubeMusicBrowserAuthDialog(self)
        try:
            if dialog.ShowModal() != wx.ID_OK:
                self._announce(_("Conexão com o YouTube Music cancelada."), ANNOUNCE_ERRORS)
                return

            auth_mode = dialog.get_auth_mode()
            selected_browser = dialog.get_selected_browser()
            headers_raw = dialog.get_headers_raw()
            browser_json_path = dialog.get_browser_json_path()
        finally:
            dialog.Destroy()

        is_keytune_login = auth_mode == AUTH_MODE_KEYTUNE_LOGIN

        if auth_mode == AUTH_MODE_BROWSER and not selected_browser:
            wx.MessageBox(
                _("Selecione um navegador na lista antes de conectar."),
                "KeyTube",
                wx.OK | wx.ICON_INFORMATION,
                self,
            )
            return False
        if auth_mode == AUTH_MODE_MANUAL and not headers_raw and not browser_json_path:
            wx.MessageBox(
                _("Cole os dados de conexão do navegador ou selecione um arquivo válido de browser.json, JSON de cookies ou cookies.txt."),
                "KeyTube",
                wx.OK | wx.ICON_INFORMATION,
                self,
            )
            return False

        def worker():
            if is_keytune_login:
                saved_path = service.save_browser_auth_from_keytune_login()
            elif auth_mode == AUTH_MODE_BROWSER:
                saved_path = service.save_browser_auth_from_browser(selected_browser)
            else:
                saved_path = service.save_browser_auth(
                    headers_raw=headers_raw,
                    source_file_path=browser_json_path,
                )
            try:
                accounts = service.list_session_accounts()
            except Exception:
                accounts = []
            return saved_path, service.get_connected_account_name(), accounts

        def on_success(connection_result):
            if is_keytune_login:
                # Antes da escolha de conta e da mensagem de conectado: a
                # pessoa estava no navegador que acabou de fechar.
                self._bring_keytune_to_front_after_browser_login(focus_before_connect)
            saved_path, account_name, accounts = connection_result
            chosen_index = self._choose_youtube_music_session_account(service, accounts)
            if chosen_index is None:
                self._complete_youtube_music_connection(saved_path, account_name)
                return
            self._run_youtube_music_background_task(
                lambda: service.select_session_account(chosen_index),
                lambda chosen_name: self._complete_youtube_music_connection(saved_path, chosen_name),
                # A conta padrão já está conectada; se a troca falhar, ela fica.
                on_error=lambda _exc: self._complete_youtube_music_connection(saved_path, account_name),
            )

        def on_error(exc):
            if is_keytune_login:
                self._bring_keytune_to_front_after_browser_login(focus_before_connect)
            if not service.has_saved_browser_auth():
                self._set_youtube_music_account_name("")
            if isinstance(exc, BrowserLoginCancelledError):
                # A pessoa fechou a janela sem entrar na conta: é um cancelamento,
                # não um erro, então não há caixa de detalhes.
                cancelled_message = _("Conexão com o YouTube Music cancelada.")
                self._announce(cancelled_message, ANNOUNCE_ERRORS)
                if hasattr(self, "_set_status_message"):
                    self._set_status_message(cancelled_message)
                self._refresh_youtube_music_menu_state()
                return
            error_message = _("Não foi possível conectar a conta do YouTube.")
            wx.MessageBox(
                error_message
                + "\n\n"
                + _("Detalhes: {detail}").format(detail=self._format_youtube_music_error_detail(exc)),
                "KeyTube",
                wx.OK | wx.ICON_ERROR,
                self,
            )
            if hasattr(self, "_set_status_message"):
                self._set_status_message(error_message)
            self._sync_youtube_group_views()
            self._refresh_youtube_music_menu_state()

        if is_keytune_login:
            # O painel do modo já explicou os passos; aqui só o lembrete do que
            # fazer na janela que vai abrir.
            connecting_message = _("Abrindo o navegador. Entre na sua conta e feche a janela para concluir.")
            # A espera vai até a pessoa fechar o navegador (LOGIN_TIMEOUT_SECONDS),
            # mais a leitura dos cookies e a validação da conta.
            timeout_ms = (LOGIN_TIMEOUT_SECONDS + 90) * 1000
        else:
            connecting_message = _("Conectando a conta do YouTube...")
            timeout_ms = 90000
        self._announce(connecting_message, ANNOUNCE_PROGRESS)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(connecting_message)
        return self._run_youtube_music_background_task(
            worker,
            on_success,
            on_error=on_error,
            timeout_ms=timeout_ms,
        )

    def _bring_keytune_to_front_after_browser_login(self, previous_focus):
        """Traz o KeyTune de volta quando o login pelo navegador termina.

        A pessoa acabou de fechar a janela do navegador, então o Windows deixa
        o foco na área de trabalho ou em outro programa, e a escolha de conta,
        a confirmação ou o erro ficariam escondidos. A janela volta (da bandeja
        ou minimizada) e o foco volta ao controle em que estava ao conectar.
        """
        try:
            if getattr(self, "_hidden_in_tray", False) and hasattr(self, "_restore_from_tray"):
                self._restore_from_tray()
            else:
                if self.IsIconized():
                    self.Iconize(False)
                self.Show()
                self.Raise()
            self._restore_focus_after_browser_login(previous_focus)
        except RuntimeError:
            # A janela já foi destruída (o KeyTune está fechando).
            return
        # O Windows pode recusar trazer para a frente um programa em segundo
        # plano; nesse caso o botão na barra de tarefas pisca.
        wx.CallLater(400, self._request_attention_if_keytune_inactive)

    def _restore_focus_after_browser_login(self, previous_focus):
        target = previous_focus
        is_descendant = getattr(self, "_window_is_descendant_of", None)
        if not (
            isinstance(target, wx.Window)
            and bool(target)
            and (not callable(is_descendant) or is_descendant(target, self))
            and target.IsShownOnScreen()
            and target.IsEnabled()
        ):
            if wx.Window.FindFocus() is None and hasattr(self, "_focus_player_surface"):
                self._focus_player_surface()
            return

        # Na área do player, o foco vai para o painel, nunca para a superfície
        # nativa em que o MPV desenha o vídeo.
        window = target
        while isinstance(window, wx.Window) and window != self:
            parent = window.GetParent()
            if parent is not None and getattr(parent, "video_panel", None) == window:
                if hasattr(self, "_focus_player_surface"):
                    self._focus_player_surface(window)
                return
            window = parent
        target.SetFocus()

    def _request_attention_if_keytune_inactive(self):
        try:
            app = wx.GetApp()
            active = app.IsActive() if app is not None else self.IsActive()
            if not active and hasattr(self, "RequestUserAttention"):
                self.RequestUserAttention()
        except RuntimeError:
            return

    def _choose_youtube_music_session_account(self, service, accounts):
        """Com mais de uma conta Google na sessão, pergunta qual usar.

        Devolve o índice escolhido, ou ``None`` quando não há o que trocar.
        """
        if len(accounts) < 2:
            return None
        current_index = service.saved_account_index()
        indexes = [index for index, _name in accounts]
        with wx.SingleChoiceDialog(
            self,
            _("Esta sessão do navegador tem mais de uma conta Google. Qual delas o KeyTune deve usar?"),
            _("Escolher a conta do YouTube"),
            [name for _index, name in accounts],
        ) as dialog:
            if current_index in indexes:
                dialog.SetSelection(indexes.index(current_index))
            if dialog.ShowModal() != wx.ID_OK:
                return None
            chosen_index = indexes[dialog.GetSelection()]
        return None if chosen_index == current_index else chosen_index

    def _complete_youtube_music_connection(self, saved_path, account_name):
        self._youtube_music_auth_invalid = False
        self._set_youtube_music_account_name(account_name)
        self._youtube_music_library_status_message = _("Conta conectada: {name}.").format(name=account_name)
        self._clear_youtube_music_library_cache(loaded=False, status_message=self._youtube_music_status_message())
        self._sync_youtube_group_views()
        self._refresh_youtube_music_menu_state()
        self._refresh_pending_restored_youtube_music_tabs()
        self._announce(_("Conta do YouTube conectada: {name}.").format(name=account_name), ANNOUNCE_CONFIRMATIONS)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(_("YouTube conectado como {name}.").format(name=account_name))
        self.on_refresh_youtube_music_library(None, announce=False)
        connected_message = _("Autenticação do navegador salva em:\n{path}\n\nConta conectada: {name}").format(
            path=saved_path, name=account_name
        )
        if self._get_youtube_music_service().saved_auth_has_login_info() is False:
            connected_message += "\n\n" + _(
                "Atenção: os cookies não trazem o LOGIN_INFO. A biblioteca funciona, mas faixas que exigem "
                "a conta podem não tocar. Se isso acontecer, exporte todos os cookies de youtube.com "
                "em um arquivo cookies.txt e conecte de novo."
            )
        wx.MessageBox(
            connected_message,
            "KeyTube",
            wx.OK | wx.ICON_INFORMATION,
            self,
        )

    def on_disconnect_youtube_music(self, _event):
        service = self._get_youtube_music_service()
        if not service.has_saved_browser_auth():
            self._announce(_("Nenhuma conta do YouTube está conectada."), ANNOUNCE_ERRORS)
            self._refresh_youtube_music_menu_state()
            return

        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        with wx.MessageDialog(
            self,
            _("Deseja remover a autenticação salva do YouTube neste computador?"),
            "KeyTube",
            wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_YES:
                return

        service.disconnect()
        self._youtube_music_auth_invalid = False
        self._set_youtube_music_account_name("")
        self._clear_youtube_music_library_cache(
            loaded=False,
            status_message=_("A conta do YouTube foi desconectada desta instalação."),
        )
        self._sync_youtube_group_views()
        self._refresh_youtube_music_menu_state()
        self._announce(_("Conta do YouTube desconectada."), ANNOUNCE_CONFIRMATIONS)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(_("YouTube desconectado."))
        wx.MessageBox(
            _("A autenticação salva do YouTube foi removida."),
            "KeyTube",
            wx.OK | wx.ICON_INFORMATION,
            self,
        )
