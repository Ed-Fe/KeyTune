"""AutoDJ e crossfade de uma playlist só: o diálogo, o anúncio e o que muda ao salvar."""

import wx

from ..announcements import ANNOUNCE_ERRORS, ANNOUNCE_STATE
from ..autodj.dependencies import autodj_dependencies_available
from ..i18n import _
from ..playlists import PlaylistState, describe_playlist_autodj
from ..playlists.autodj_dialog import PlaylistAutoDJDialog


class FramePlaylistAutoDJMixin:
    def on_open_playlist_autodj_settings(self, _event=None):
        state = self._get_playlist_state()
        if not isinstance(state, PlaylistState) or state.is_folder_tab:
            self._announce(_("Abra uma playlist para configurar o AutoDJ dela."), ANNOUNCE_ERRORS)
            return False

        dialog = PlaylistAutoDJDialog(self, state.title, self.settings, state.autodj_settings)
        try:
            if dialog.ShowModal() != wx.ID_OK:
                return False
            new_settings = dialog.get_settings()
        finally:
            dialog.Destroy()
        return self._apply_playlist_autodj_settings(state, new_settings)

    def _apply_playlist_autodj_settings(self, state, new_settings):
        changed = new_settings != state.autodj_settings
        state.autodj_settings = new_settings
        if changed:
            # Uma transição já analisada pode ter outro perfil ou nem valer mais.
            self._discard_autodj_transition_requests()
            if state is self._get_active_playlist_state():
                apply_filters = getattr(self, "_apply_equalizer_state_to_current_playback", None)
                if callable(apply_filters):
                    apply_filters(state)
            self._refresh_autodj_menu_state()

        effective = self._effective_autodj_settings(state)
        if effective.own:
            message = describe_playlist_autodj(effective)
        else:
            message = _("A playlist {title} segue o AutoDJ das preferências.").format(title=state.title)
        if effective.enabled and state.autodj_settings.enabled and not autodj_dependencies_available():
            message += " " + _("O AutoDJ precisa dos recursos adicionais. Instale em Preferências, Recursos adicionais.")
        self._announce(message, ANNOUNCE_STATE)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(message)
        return True

    def _playlist_autodj_tab_note(self, state):
        """Frase para o anúncio da aba, só quando a playlist tem AutoDJ próprio."""
        if not isinstance(state, PlaylistState) or state.is_folder_tab or state.autodj_settings.follows_preferences:
            return ""
        return describe_playlist_autodj(self._effective_autodj_settings(state))
