"""Login do YouTube pelo navegador do KeyTune, do lado da janela.

O login tem duas partes. Na primeira, a pessoa entra na conta numa janela do
navegador e a fecha; isso pode levar minutos, então roda numa thread própria, fora
da fila do YouTube Music (que tem um só trabalho por vez e um prazo curto). Na
segunda, quando a janela fecha, o KeyTune volta para a frente e lê os cookies como
um trabalho normal da fila, com prazo de alguns segundos.
"""
import threading

import wx

from ...announcements import ANNOUNCE_ERRORS, ANNOUNCE_PROGRESS
from ...i18n import _

# Espera do perfil, leitura headless dos cookies, validação da conta e limpeza.
_BROWSER_LOGIN_READ_TIMEOUT_MS = 150000
# De quanto em quanto tempo a leitura tenta de novo enquanto outro trabalho ocupa a fila.
_BUSY_RETRY_MS = 500


class BrowserLoginMixin:
    def _is_youtube_music_browser_login_pending(self):
        return bool(getattr(self, "_youtube_music_browser_login_pending", False))

    def _announce_youtube_music_browser_login_pending(self):
        message = _(
            "O navegador do KeyTune já está aberto para você entrar na conta. "
            "Termine o login e feche a janela do navegador."
        )
        self._announce(message, ANNOUNCE_ERRORS)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(message)

    def _start_youtube_music_keytune_browser_login(self, service, read_worker, on_success, on_error, focus_before_connect):
        """Abre o navegador para o login e espera, numa thread, a pessoa fechá-lo.

        ``read_worker(session)`` roda depois na fila do YouTube Music e devolve o
        resultado entregue a ``on_success``.
        """
        if self._is_youtube_music_browser_login_pending():
            self._announce_youtube_music_browser_login_pending()
            return False
        self._youtube_music_browser_login_pending = True

        message = _("Abrindo o navegador. Entre na sua conta e feche a janela para concluir.")
        self._announce(message, ANNOUNCE_PROGRESS)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(message)

        def wait_for_sign_in():
            session = None
            try:
                session = service.start_keytune_login()
                # Guardado na janela para o KeyTune fechar o navegador se for encerrado agora.
                self._youtube_music_browser_login_session = session
                session.wait_for_sign_in()
            except Exception as exc:
                if session is not None:
                    self._youtube_music_browser_login_session = None
                    session.close()
                self._post_youtube_music_browser_login_step(
                    self._finish_youtube_music_browser_login_early, exc, on_error, focus_before_connect
                )
                return
            self._post_youtube_music_browser_login_step(
                self._continue_youtube_music_browser_login,
                session,
                read_worker,
                on_success,
                on_error,
                focus_before_connect,
                session=session,
            )

        threading.Thread(target=wait_for_sign_in, name="ytmusic-browser-login", daemon=True).start()
        return True

    def _post_youtube_music_browser_login_step(self, callback, *args, session=None):
        """Leva o próximo passo para a thread da interface; se ela não existe mais, apaga o perfil."""
        try:
            wx.CallAfter(callback, *args)
        except Exception:
            # O KeyTune está fechando. O perfil não pode ficar para trás.
            if session is not None:
                session.close()

    def _cancel_youtube_music_browser_login(self):
        """No fechamento do KeyTune: fecha a janela do login e apaga o perfil."""
        session = getattr(self, "_youtube_music_browser_login_session", None)
        self._youtube_music_browser_login_session = None
        if session is not None:
            session.cancel()
            session.close()

    def _finish_youtube_music_browser_login_early(self, error, on_error, focus_before_connect):
        """A janela do navegador fechou (ou nem abriu) e não há o que ler."""
        self._youtube_music_browser_login_pending = False
        if not self:
            return
        self._bring_keytune_to_front_after_browser_login(focus_before_connect)
        on_error(error)

    def _continue_youtube_music_browser_login(self, session, read_worker, on_success, on_error, focus_before_connect):
        """A pessoa fechou o navegador: o KeyTune volta e lê os cookies na fila."""
        if not self:
            session.close()
            return
        self._bring_keytune_to_front_after_browser_login(focus_before_connect)
        reading_message = _("Lendo a conta do navegador...")
        self._announce(reading_message, ANNOUNCE_PROGRESS)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(reading_message)
        self._read_youtube_music_browser_login(session, read_worker, on_success, on_error)

    def _read_youtube_music_browser_login(self, session, read_worker, on_success, on_error):
        if not self:
            session.close()
            return
        if getattr(self, "_youtube_music_operation_in_progress", False):
            # Outro trabalho do YouTube Music está rodando; a leitura vem logo depois.
            # Até lá, o login continua "em andamento" para ninguém abrir outro. Tenta
            # de novo em instantes (e não pela fila de depois do trabalho, que não é
            # esvaziada quando a aba do YouTube é fechada no meio dele).
            wx.CallLater(
                _BUSY_RETRY_MS,
                self._read_youtube_music_browser_login,
                session,
                read_worker,
                on_success,
                on_error,
            )
            return
        self._youtube_music_browser_login_pending = False
        self._youtube_music_browser_login_session = None

        def worker():
            # O serviço apaga o perfil no fim, dê certo ou não.
            return read_worker(session)

        started = self._run_youtube_music_background_task(
            worker,
            on_success,
            on_error=on_error,
            timeout_ms=_BROWSER_LOGIN_READ_TIMEOUT_MS,
        )
        if not started:
            session.close()

    def _bring_keytune_to_front_after_browser_login(self, previous_focus):
        """Traz o KeyTune de volta quando a janela do navegador fecha.

        A pessoa acabou de fechar o navegador, então o Windows deixa o foco na área
        de trabalho ou em outro programa, e o que vem depois (a escolha de conta, a
        confirmação ou o erro) ficaria escondido. A janela volta (da bandeja ou
        minimizada) e, se o KeyTune não estava em uso, o foco volta ao controle em
        que estava ao conectar.
        """
        try:
            focus_inside_keytune = self._focus_is_inside_keytune()
            if getattr(self, "_hidden_in_tray", False) and hasattr(self, "_restore_from_tray"):
                # Restaurar da bandeja já devolve o foco ao controle de antes.
                self._restore_from_tray()
            else:
                if self.IsIconized():
                    self.Iconize(False)
                self.Show()
                self.Raise()
                # Com um diálogo modal aberto, a janela fica desativada: o foco é dele.
                if not focus_inside_keytune and self.IsEnabled():
                    self._restore_focus_after_browser_login(previous_focus)
        except RuntimeError:
            # A janela já foi destruída (o KeyTune está fechando).
            return
        # O Windows pode recusar trazer para a frente um programa em segundo
        # plano; nesse caso o botão na barra de tarefas pisca.
        wx.CallLater(400, self._request_attention_if_keytune_inactive)

    def _focus_is_inside_keytune(self):
        """``True`` se a pessoa já está usando o KeyTune; aí o foco fica onde ela pôs."""
        app = wx.GetApp()
        if app is not None and not app.IsActive():
            return False
        focus = wx.Window.FindFocus()
        if focus is None:
            return False
        is_descendant = getattr(self, "_window_is_descendant_of", None)
        return not callable(is_descendant) or bool(is_descendant(focus, self))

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
            if hasattr(self, "_focus_player_surface"):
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
