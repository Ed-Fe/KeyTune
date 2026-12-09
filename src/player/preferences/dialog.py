from dataclasses import replace
import wx

import os
import subprocess
import sys

from ..audio_output import is_selectable_audio_output_device_id, normalize_audio_output_device_id

from ..constants import (
    AUTODJ_BEAT_COUNTS,
    AUTODJ_PROFILES,
    LOGGING_LEVEL_LABELS,
    LOGGING_LEVELS,
    MAX_CROSSFADE_SECONDS,
    MAX_SMART_LIBRARY_CACHE_LIMIT,
    MAX_SMART_LIBRARY_HISTORY_LIMIT,
    MAX_SMART_LIBRARY_RESUME_EDGE_SECONDS,
    MAX_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
    MAX_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
    MAX_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
    MIN_SMART_LIBRARY_CACHE_LIMIT,
    MIN_SMART_LIBRARY_HISTORY_LIMIT,
    MIN_SMART_LIBRARY_RESUME_EDGE_SECONDS,
    MIN_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
    MIN_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
    MIN_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
    REPEAT_MODE_LABELS,
    REPEAT_MODES,
    UPDATE_CHANNEL_ALPHA,
    UPDATE_CHANNEL_STABLE,
    UPDATE_CHANNELS,
    YOUTUBE_NOTIFICATION_CHECK_MINUTES,
)
from ..download.ffmpeg import ffmpeg_available
from ..download.panel import DownloadOptionsPanel
from .. import interface_sounds
from ..announcer import voices as announcer_voices
from ..announcer.preview import VoicePreview
from ..i18n import _, available_languages, get_active_language, language_display_name
from ..interface_sounds.custom import CustomSoundError, import_custom_sound
from ..accessibility import strip_mnemonic
from ..announcements import announcement_labels
from ..interface_sounds.labels import sound_labels
from ..log import get_log_dir
from ..monitor_output import monitor_conflict_message, same_monitor_device, wasapi_endpoint_id
from ..session import DEFAULT_MONITOR_VOLUME
from ..widgets import (
    ROW_BORDER,
    CheckList,
    add_choice_row,
    add_labeled_row,
    create_group,
    describe_control,
    equalize_row_controls,
)


UPDATE_CHANNEL_LABELS = {
    UPDATE_CHANNEL_STABLE: _("Estável"),
    UPDATE_CHANNEL_ALPHA: _("Alfa (versões de teste)"),
}

AUTODJ_PROFILE_LABELS = {
    "smooth": _("Suave"),
    "party": _("Festa"),
    "electronic": _("Eletrônica"),
}


class PreferencesDialog(wx.Dialog):
    def __init__(self, parent, settings, *, audio_output_devices=None, monitor_volume=DEFAULT_MONITOR_VOLUME):
        super().__init__(
            parent,
            title=_("Preferências"),
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )

        self._settings = settings
        self._autodj_optional_resources_confirmed = bool(
            getattr(settings, "autodj_optional_resources_confirmed", False)
        )
        self._audio_output_devices = list(audio_output_devices or [])
        self._audio_output_choice_ids = []
        self._monitor_choice_ids = []
        self._monitor_volume = monitor_volume

        panel = wx.Panel(self)
        root_sizer = wx.BoxSizer(wx.VERTICAL)

        # Várias linhas de guias: se os nomes não couberem (fonte maior, tradução
        # mais longa), as guias quebram em outra linha em vez de ficarem escondidas
        # atrás de setas de rolagem.
        self.notebook = wx.Notebook(panel, style=wx.NB_MULTILINE)
        self.notebook.SetName(_("Categorias de preferências"))

        self._build_general_tab()
        self._build_playback_tab()
        self._build_accessibility_tab()
        self._build_smart_library_tab()
        self._build_download_tab()
        self._build_keytube_tab()
        self._build_radio_tab()
        self._build_podcasts_tab()
        self._build_additional_resources_tab()
        equalize_row_controls(self.notebook)

        root_sizer.Add(self.notebook, 1, wx.ALL | wx.EXPAND, 10)

        button_sizer = wx.StdDialogButtonSizer()
        self.save_button = wx.Button(panel, wx.ID_OK, _("&Salvar"))
        self.cancel_button = wx.Button(panel, wx.ID_CANCEL, _("&Cancelar"))
        self.save_button.SetDefault()
        self.save_button.Bind(wx.EVT_BUTTON, self._on_save_preferences)
        button_sizer.AddButton(self.save_button)
        button_sizer.AddButton(self.cancel_button)
        button_sizer.Realize()
        root_sizer.Add(button_sizer, 0, wx.ALL | wx.EXPAND, 10)

        panel.SetSizer(root_sizer)

        frame_sizer = wx.BoxSizer(wx.VERTICAL)
        frame_sizer.Add(panel, 1, wx.EXPAND)
        self.SetSizer(frame_sizer)
        self.SetMinSize(self.FromDIP(wx.Size(620, 480)))
        # As guias rolam, então o diálogo tem um tamanho próprio em vez de
        # crescer até caber a guia mais longa.
        display_size = wx.Display(max(wx.Display.GetFromWindow(parent) if parent else 0, 0)).GetClientArea().GetSize()
        wanted_size = self.FromDIP(wx.Size(720, 600))
        self.SetSize((min(wanted_size.width, display_size.width), min(wanted_size.height, display_size.height)))
        self.SetEscapeId(wx.ID_CANCEL)
        self.CentreOnParent()

        self._populate_controls(settings)
        # ESC handling is provided by SetEscapeId(wx.ID_CANCEL) above;
        # an extra EVT_CHAR_HOOK would duplicate that behavior.

    def _build_general_tab(self):
        page, page_sizer = self._create_tab_page()

        box, sizer = self._create_group(page, page_sizer, _("Idioma"))
        self._language_choice_codes = [""]
        language_labels = [_("Automático (seguir o sistema)")]
        for code in available_languages():
            self._language_choice_codes.append(code)
            language_labels.append(language_display_name(code))
        self.language_choice = self._add_choice(
            box, sizer, _("Idio&ma da interface"), _("Vale quando o KeyTune é aberto de novo; ao confirmar, ele oferece reiniciar."), language_labels
        )

        box, sizer = self._create_group(page, page_sizer, _("Inicialização e sessão"))
        self.restore_session_checkbox = self._add_checkbox(
            box, sizer, _("&Restaurar sessão ao iniciar"), _("Reabre as abas da última sessão.")
        )
        self.open_keytube_on_startup_checkbox = self._add_checkbox(
            box, sizer, _("Abrir o &KeyTube ao iniciar"), _("A aba KeyTube abre junto com o app.")
        )
        self.remember_window_size_checkbox = self._add_checkbox(
            box, sizer, _("Lembrar tamanho da &janela"), _("Restaura o tamanho da janela principal.")
        )
        self.remember_last_folder_checkbox = self._add_checkbox(
            box, sizer, _("Lembrar última &pasta usada"), _("Abre os diálogos de arquivo na última pasta usada.")
        )
        self.confirm_on_exit_checkbox = self._add_checkbox(
            box, sizer, _("Con&firmar ao sair"), _("Pede confirmação antes de fechar.")
        )
        self.quick_player_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Usar o player rápido ao abrir arqui&vos pelo Windows"),
            _("Toca numa janela pequena, sem carregar as playlists."),
        )

        box, sizer = self._create_group(page, page_sizer, _("Bandeja do sistema"))
        self.minimize_to_tray_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Ao m&inimizar, ocultar na bandeja do sistema"),
            _("A janela sai da barra de tarefas e fica um ícone perto do relógio."),
        )
        self.close_to_tray_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Ao fechar, ocultar na band&eja do sistema"),
            _("Fechar a janela só a esconde; para sair, use Arquivo > Sair ou o menu do ícone."),
        )

        if sys.platform == "win32":
            box, sizer = self._create_group(page, page_sizer, _("Associação de arquivos"))
            self._register_assoc_button = wx.Button(box, label=_("Re&gistrar como player padrão"))
            self._unregister_assoc_button = wx.Button(box, label=_("&Desregistrar associações"))
            describe_control(
                self._register_assoc_button,
                self._register_assoc_button.GetLabelText(),
                _("Põe o KeyTune no menu de contexto do Explorador para áudio, vídeo e playlists, para abrir o arquivo ou adicionar à playlist."),
            )
            self._register_assoc_button.Bind(wx.EVT_BUTTON, self._on_register_associations)
            self._unregister_assoc_button.Bind(wx.EVT_BUTTON, self._on_unregister_associations)

            button_row = wx.BoxSizer(wx.HORIZONTAL)
            button_row.Add(self._register_assoc_button, 0, wx.RIGHT, 6)
            button_row.Add(self._unregister_assoc_button, 0, 0)
            sizer.Add(button_row, 0, wx.ALL, ROW_BORDER)

            self._build_youtube_links_group(page, page_sizer)

        box, sizer = self._create_group(page, page_sizer, _("Atualizações"))
        self.update_channel_choice = self._add_choice(
            box,
            sizer,
            _("C&anal de atualização"),
            _("O alfa recebe versões de teste a cada mudança, que podem ter erros."),
            [UPDATE_CHANNEL_LABELS[channel] for channel in UPDATE_CHANNELS],
        )

        box, sizer = self._create_group(page, page_sizer, _("Registro de logs"))
        self.logging_enabled_checkbox = self._add_checkbox(
            box, sizer, _("Registrar &logs de diagnóstico"), _("Grava um arquivo de log, útil para relatar problemas.")
        )
        self.logging_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_logging_enabled)
        self.logging_level_choice = self._add_choice(
            box,
            sizer,
            _("&Nível de detalhe"),
            _("Quanto mais detalhado, maior o arquivo."),
            [LOGGING_LEVEL_LABELS[lvl] for lvl in LOGGING_LEVELS],
        )
        open_log_folder_button = wx.Button(box, label=_("Abrir pasta de l&ogs"))
        open_log_folder_button.Bind(wx.EVT_BUTTON, self._on_open_log_folder)
        sizer.Add(open_log_folder_button, 0, wx.ALL, ROW_BORDER)

        self.notebook.AddPage(page, _("Geral"), select=True)

    def _build_youtube_links_group(self, page, page_sizer):
        """Grupo do KeyTune como navegador padrão, só no Windows (ver ``link_router``)."""
        from ..link_router import registered_browsers

        box, sizer = self._create_group(page, page_sizer, _("Links do YouTube"))
        try:
            self._link_browser_names = sorted(registered_browsers(), key=str.casefold)
        except OSError:
            self._link_browser_names = []
        saved_browser = str(getattr(self._settings, "link_browser", "") or "")
        if saved_browser and saved_browser not in self._link_browser_names:
            # Um navegador desinstalado continua visível até a pessoa trocar.
            self._link_browser_names.append(saved_browser)
        self.link_browser_choice = self._add_choice(
            box,
            sizer,
            _("Navegador para os ou&tros links"),
            _("Recebe os links que não são do YouTube quando o KeyTune é o navegador padrão."),
            [_("O navegador padrão anterior")] + self._link_browser_names,
        )

        self._set_default_browser_button = wx.Button(box, label=_("Definir o KeyT&une como navegador padrão..."))
        self._unregister_link_button = wx.Button(box, label=_("Parar de rece&ber links"))
        describe_control(
            self._set_default_browser_button,
            self._set_default_browser_button.GetLabelText(),
            _("Abre os Aplicativos padrão do Windows para escolher o KeyTune em HTTP e HTTPS."),
        )
        describe_control(
            self._unregister_link_button,
            self._unregister_link_button.GetLabelText(),
            _("Tira o KeyTune da lista de navegadores do Windows."),
        )
        self._set_default_browser_button.Bind(wx.EVT_BUTTON, self._on_set_default_browser)
        self._unregister_link_button.Bind(wx.EVT_BUTTON, self._on_unregister_link_handler)

        button_row = wx.BoxSizer(wx.HORIZONTAL)
        button_row.Add(self._set_default_browser_button, 0, wx.RIGHT, 6)
        button_row.Add(self._unregister_link_button, 0, 0)
        sizer.Add(button_row, 0, wx.ALL, ROW_BORDER)

    def _build_playback_tab(self):
        page, page_sizer = self._create_tab_page()

        box, sizer = self._create_group(page, page_sizer, _("Volume"))
        self.default_volume_ctrl = self._add_spin(
            box, sizer, _("Volume &padrão"), _("Volume inicial, de 0 a 100."), 0, 100
        )
        self.volume_step_ctrl = self._add_spin(
            box, sizer, _("Passo de vo&lume"), _("Quanto o volume muda a cada seta para cima ou para baixo."), 1, 25
        )
        self.volume_boost_limit_ctrl = self._add_spin(
            box,
            sizer,
            _("Amplificação &máxima (%)"),
            _(
                "Até onde o volume pode passar de 100%. "
                "O extra de cada faixa para no pico dela, sem estourar. 100 desliga a amplificação."
            ),
            100,
            200,
        )

        box, sizer = self._create_group(page, page_sizer, _("Avanço e transição entre faixas"))
        self.seek_step_ctrl = self._add_spin(
            box,
            sizer,
            _("Passo de &busca (segundos)"),
            _("Quanto a mídia avança ou volta a cada seta esquerda ou direita."),
            1,
            120,
        )
        self.crossfade_ctrl = self._add_spin(
            box,
            sizer,
            _("Cr&ossfade (segundos, 0 desativa)"),
            _("Sobreposição entre duas faixas de áudio."),
            0,
            MAX_CROSSFADE_SECONDS,
        )
        self.crossfade_on_manual_change_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Aplicar crossfade ao trocar de fai&xa manualmente"),
            _("Usa o crossfade também ao avançar ou voltar pelos controles."),
        )

        box, sizer = self._create_group(page, page_sizer, _("Reprodução automática"))
        self.autoplay_next_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Passar &sozinho para a próxima faixa ou vídeo"),
            _("Desmarcada, o que você escolhe toca até o fim e para, sem tocar mais nada em seguida."),
        )
        self._build_announcer_group(page, page_sizer)

        box, sizer = self._create_group(page, page_sizer, _("Playlists novas"))
        self.repeat_mode_choice = self._add_choice(
            box,
            sizer,
            _("&Repetição padrão"),
            _("Modo de repetição das playlists novas."),
            [REPEAT_MODE_LABELS[mode] for mode in REPEAT_MODES],
        )
        self.shuffle_new_playlists_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Ativar e&mbaralhamento em novas playlists"),
            _("Playlists novas já começam em modo aleatório."),
        )

        box, sizer = self._create_group(page, page_sizer, _("Arquivos abertos"))
        self.play_opened_files_alone_checkbox = self._add_checkbox(
            box,
            sizer,
            _("&Tocar arquivos abertos sem pôr na playlist"),
            _("O Enter no explorador de pastas e os arquivos abertos pelo Windows tocam na aba Fora da playlist."),
        )

        box, sizer = self._create_group(page, page_sizer, _("Saída de áudio e vídeo"))
        self.audio_output_choice = self._add_choice(
            box,
            sizer,
            _("&Dispositivo de áudio"),
            _("Saída de áudio usada na reprodução."),
            self._audio_output_choice_labels(),
        )
        self.disable_video_output_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Desativar saída de &vídeo (tocar só o áudio)"),
            _("Toca só o áudio, mesmo em vídeos e transmissões ao vivo. Ctrl+Alt+V alterna."),
        )
        self.read_subtitles_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Ler &legendas"),
            _("Fala cada fala da legenda de um arquivo local. Ctrl+Alt+G alterna durante a reprodução."),
        )
        self.subtitle_speech_interrupt_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Uma fala nova &interrompe a anterior"),
            _("Desligado, a fala nova espera o leitor terminar a anterior."),
        )
        self.read_subtitles_checkbox.Bind(wx.EVT_CHECKBOX, self._refresh_subtitle_speech_controls)

        if sys.platform == "win32":
            self._build_monitor_group(page, page_sizer)
        self.notebook.AddPage(page, _("Reprodução"))

    def _build_announcer_group(self, page, page_sizer):
        box, sizer = self._create_group(page, page_sizer, _("Locutor"))
        self.announcer_mode_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Modo locutor: anunciar cada música por cima do com&eço"),
            _("Abaixa a música enquanto a voz fala o nome da faixa."),
        )
        self._announcer_preview = VoicePreview()
        self._announcer_voices = []
        labels = announcer_voices.engine_labels()
        self.announcer_engine_choice = self._add_choice(
            box, sizer, _("Motor de &fala"),
            _("Cada motor tem as próprias vozes."),
            [labels[engine] for engine in announcer_voices.ENGINES],
        )
        self.announcer_voice_choice = self._add_choice(
            box, sizer, _("Vo&z do locutor"),
            _("A automática segue o idioma do KeyTune."),
            [_("Automática")],
        )
        self.announcer_rate_ctrl = self._add_spin(
            box, sizer, _("Velocidade da fala"),
            _("De -10, a mais lenta, a 10, a mais rápida."),
            announcer_voices.RATE_MIN, announcer_voices.RATE_MAX,
        )
        self.announcer_volume_ctrl = self._add_spin(
            box, sizer, _("Volume da fala"),
            _("De 10 a 100, independente do volume da música."),
            announcer_voices.VOLUME_MIN, announcer_voices.VOLUME_MAX,
        )
        self.announcer_test_button = wx.Button(box, label=_("Ouvir um exemplo a&gora"))
        sizer.Add(self.announcer_test_button, 0, wx.ALL, ROW_BORDER)
        self.announcer_mode_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_announcer)
        self.announcer_engine_choice.Bind(wx.EVT_CHOICE, lambda _event: self._load_announcer_voices())
        self.announcer_test_button.Bind(wx.EVT_BUTTON, self._on_test_announcer)
        # O exemplo não continua falando depois que o diálogo fecha.
        self.Bind(wx.EVT_WINDOW_DESTROY, self._on_destroy_stop_announcer)

    def _on_destroy_stop_announcer(self, event):
        if event.GetEventObject() is self:
            self._announcer_preview.stop()
        event.Skip()

    def _announcer_device_id(self):
        """A saída de áudio escolhida nesta tela; a desconectada dá lugar ao padrão."""
        index = self.audio_output_choice.GetSelection()
        device_id = self._audio_output_choice_ids[index] if 0 <= index < len(self._audio_output_choice_ids) else ""
        available = {normalize_audio_output_device_id(device.device_id) for device in self._audio_output_devices}
        return device_id if device_id in available else ""

    def _announcer_engine(self):
        return announcer_voices.ENGINES[max(0, self.announcer_engine_choice.GetSelection())]

    def _announcer_voice_id(self):
        index = self.announcer_voice_choice.GetSelection() - 1
        if 0 <= index < len(self._announcer_voices):
            return self._announcer_voices[index].voice_id
        return announcer_voices.AUTOMATIC_VOICE

    def _load_announcer_voices(self, voice_id=announcer_voices.AUTOMATIC_VOICE):
        self._announcer_voices = announcer_voices.list_voices(self._announcer_engine())
        ids = [voice.voice_id for voice in self._announcer_voices]
        self.announcer_voice_choice.Set([_("Automática"), *(voice.name for voice in self._announcer_voices)])
        self.announcer_voice_choice.SetSelection(ids.index(voice_id) + 1 if voice_id in ids else 0)

    def _on_toggle_announcer(self, event=None):
        enabled = self.announcer_mode_checkbox.GetValue()
        for control in (
            self.announcer_engine_choice, self.announcer_voice_choice, self.announcer_rate_ctrl,
            self.announcer_volume_ctrl, self.announcer_test_button,
        ):
            control.Enable(enabled)
        if event is not None:
            self._announce_from_parent(
                _("Opções do locutor disponíveis.") if enabled else _("Opções do locutor indisponíveis.")
            )

    def _on_test_announcer(self, _event):
        self._announcer_preview.play(
            _("Você está ouvindo um exemplo, na KeyTune FM."),
            self._announcer_device_id(),
            engine=self._announcer_engine(),
            voice_id=self._announcer_voice_id(),
            rate=self.announcer_rate_ctrl.GetValue(),
            volume=self.announcer_volume_ctrl.GetValue(),
            language=get_active_language(),
        )

    def _build_monitor_group(self, page, page_sizer):
        box, sizer = self._create_group(page, page_sizer, _("Saída de monitoração"))
        self.monitor_enabled_checkbox = self._add_checkbox(
            box, sizer, _("Ativar mo&nitoração"),
            _("Copia o som da saída de áudio para um fone ou caixas em outro dispositivo."),
        )
        self.monitor_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_monitor)

        self._monitor_choice_ids = [""]
        labels = [_("Escolha um dispositivo")]
        seen = set()
        for device in self._audio_output_devices:
            endpoint = wasapi_endpoint_id(device.device_id)
            if endpoint and endpoint not in seen:
                seen.add(endpoint)
                self._monitor_choice_ids.append(device.device_id)
                labels.append(device.menu_label)
        selected_id = self._settings.monitor_output_device_id
        if selected_id and wasapi_endpoint_id(selected_id) not in seen:
            self._monitor_choice_ids.append(selected_id)
            labels.append(_("Dispositivo salvo indisponível — {device}").format(device=selected_id))

        self.monitor_device_choice = self._add_choice(
            box, sizer, _("Dispositivo da mon&itoração"),
            _("Saída do fone ou das caixas, diferente da saída de transmissão."),
            labels,
        )
        self.monitor_volume_ctrl = self._add_spin(
            box, sizer, _("Vol&ume da monitoração"),
            _("Nível do fone ou das caixas, de 0 a 100. As setas mudam este volume."),
            0, 100,
        )
        self.broadcast_volume_ctrl = self._add_spin(
            box, sizer, _("Volume da tr&ansmissão"),
            _("Nível da saída principal enquanto a monitoração estiver ligada, de 0 a 100."),
            0, 100,
        )

    def _on_toggle_monitor(self, event=None):
        enabled = self.monitor_enabled_checkbox.GetValue()
        for control in (self.monitor_device_choice, self.monitor_volume_ctrl, self.broadcast_volume_ctrl):
            control.Enable(enabled)
        if event is not None:
            message = (
                _("Opções de monitoração disponíveis.") if enabled else _("Opções de monitoração indisponíveis.")
            )
            self._announce_from_parent(message)

    def get_monitor_volume(self):
        return self.monitor_volume_ctrl.GetValue() if self._monitor_choice_ids else self._monitor_volume

    def _build_accessibility_tab(self):
        page, page_sizer = self._create_tab_page()

        box, sizer = self._create_group(page, page_sizer, _("Leitor de tela"))
        self.announcements_enabled_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Ativar a&núncios de acessibilidade"),
            _("Desligado, nada é falado. Ligado, vale a escolha de cada aviso na lista abaixo."),
        )
        self.announcements_interrupt_checkbox = self._add_checkbox(
            box,
            sizer,
            _("&Interromper a fala do leitor de tela"),
            _("Desligado, o aviso espera o leitor terminar o que está dizendo."),
        )
        self.announcements_in_window_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Falar os avisos de &eventos com o KeyTune ativo"),
            _("Chat, notificações, download e temporizador. Desligado, só falam com o KeyTune em segundo plano."),
        )
        self._announcement_names = [name for name, _label in announcement_labels()]
        self._announcement_labels = [label for _name, label in announcement_labels()]
        announcements_label = wx.StaticText(box, label=_("&Avisos que falam:"))
        self.announcements_list = CheckList(
            box,
            [label for _name, label in announcement_labels()],
            size=self.FromDIP(wx.Size(-1, 260)),
        )
        sizer.Add(announcements_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, ROW_BORDER)
        sizer.Add(self.announcements_list, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        self.announcements_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_announcements)
        
        box, sizer = self._create_group(page, page_sizer, _("Sons de aviso"))
        self.interface_sounds_enabled_checkbox = self._add_checkbox(
            box,
            sizer,
            _("T&ocar sons de aviso"),
            _("Sons curtos para o chat, as notificações, as listas, a fila e os avisos do player."),
        )
        self.interface_sounds_volume_ctrl = self._add_spin(
            box,
            sizer,
            _("Vo&lume dos sons de aviso"),
            _("De 1 a 100, sem depender do volume da mídia."),
            1,
            100,
        )
        self._interface_sound_names = [name for name, _label in sound_labels()]
        self._interface_sound_labels = [label for _name, label in sound_labels()]
        self._interface_sounds_custom = {}
        sounds_label = wx.StaticText(box, label=_("Sons que &tocam:"))
        self.interface_sounds_list = CheckList(
            box, [label for _name, label in sound_labels()], size=self.FromDIP(wx.Size(-1, 190))
        )
        sizer.Add(sounds_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, ROW_BORDER)
        sizer.Add(self.interface_sounds_list, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        buttons = wx.BoxSizer(wx.HORIZONTAL)
        self.interface_sound_play_button = wx.Button(box, label=_("O&uvir o som"))
        self.interface_sound_choose_button = wx.Button(box, label=_("Escolher um a&rquivo para o som..."))
        self.interface_sound_reset_button = wx.Button(box, label=_("&Voltar ao som original"))
        describe_control(
            self.interface_sound_choose_button,
            self.interface_sound_choose_button.GetLabelText(),
            _("Um áudio do computador toca no lugar do som do item selecionado."),
        )
        for button, handler in (
            (self.interface_sound_play_button, self._on_play_interface_sound),
            (self.interface_sound_choose_button, self._on_choose_interface_sound),
            (self.interface_sound_reset_button, self._on_reset_interface_sound),
        ):
            button.Bind(wx.EVT_BUTTON, handler)
            buttons.Add(button, 0, wx.RIGHT, ROW_BORDER)
        sizer.Add(buttons, 0, wx.ALL, ROW_BORDER)
        self.interface_sounds_list.Bind(wx.EVT_LIST_ITEM_SELECTED, self._refresh_interface_sound_buttons)
        self.interface_sounds_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_interface_sounds)
        self.interface_sounds_list.Bind(wx.EVT_LIST_ITEM_CHECKED, self._on_check_interface_sound)

        self.notebook.AddPage(page, _("Acessibilidade"))

    def _build_smart_library_tab(self):
        page, page_sizer = self._create_tab_page()

        box, sizer = self._create_group(page, page_sizer, _("Índice da biblioteca"))
        self.smart_library_enabled_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Ativar a &biblioteca inteligente"),
            _("Busca global (Ctrl+G), favoritos, avaliações, histórico e retomada. Tudo fica no seu computador."),
        )
        self.smart_library_index_opened_folders_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Indexar automaticamente as &pastas abertas no navegador"),
            _("As mídias da pasta entram no índice em segundo plano."),
        )

        box, sizer = self._create_group(page, page_sizer, _("Histórico de reprodução"))
        self.smart_library_history_enabled_checkbox = self._add_checkbox(
            box, sizer, _("Guardar um &histórico local de reprodução"), _("Registra as faixas ouvidas.")
        )
        self.smart_library_history_limit_ctrl = self._add_spin(
            box,
            sizer,
            _("&Reproduções guardadas no histórico"),
            _("Acima desse número, as mais antigas saem."),
            MIN_SMART_LIBRARY_HISTORY_LIMIT,
            MAX_SMART_LIBRARY_HISTORY_LIMIT,
        )

        box, sizer = self._create_group(page, page_sizer, _("Retomar de onde parou"))
        self.smart_library_resume_enabled_checkbox = self._add_checkbox(
            box,
            sizer,
            _("&Lembrar a posição de mídias longas"),
            _("Podcasts, audiolivros e vídeos longos voltam do ponto onde pararam."),
        )
        self.smart_library_resume_minimum_ctrl = self._add_spin(
            box,
            sizer,
            _("&Duração mínima para lembrar a posição (minutos)"),
            _("Mídias mais curtas sempre recomeçam do início."),
            MIN_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
            MAX_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
        )
        self.smart_library_resume_edge_ctrl = self._add_spin(
            box,
            sizer,
            _("&Margem ignorada no início e no fim (segundos)"),
            _("Parar dentro dessa margem não cria ponto de retomada."),
            MIN_SMART_LIBRARY_RESUME_EDGE_SECONDS,
            MAX_SMART_LIBRARY_RESUME_EDGE_SECONDS,
        )

        box, sizer = self._create_group(page, page_sizer, _("Cache de metadados e análises"))
        self.smart_library_cache_limit_ctrl = self._add_spin(
            box,
            sizer,
            _("&Entradas guardadas no cache"),
            _("Ao atingir o limite, as mais antigas saem."),
            MIN_SMART_LIBRARY_CACHE_LIMIT,
            MAX_SMART_LIBRARY_CACHE_LIMIT,
        )

        self.smart_library_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_smart_library_enabled)
        self.smart_library_history_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_smart_library_history)
        self.smart_library_resume_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_smart_library_resume)

        self.notebook.AddPage(page, _("Biblioteca"))

    def _on_toggle_smart_library_enabled(self, _event):
        self._refresh_smart_library_controls()
        if self.smart_library_enabled_checkbox.GetValue():
            self._announce_from_parent(_("Biblioteca inteligente ativada. Opções disponíveis."))
        else:
            self._announce_from_parent(_("Biblioteca inteligente desativada. Opções indisponíveis."))

    def _on_toggle_smart_library_history(self, _event):
        self._refresh_smart_library_controls()

    def _on_toggle_smart_library_resume(self, _event):
        self._refresh_smart_library_controls()

    def _refresh_smart_library_controls(self):
        library_enabled = self.smart_library_enabled_checkbox.GetValue()
        history_enabled = library_enabled and self.smart_library_history_enabled_checkbox.GetValue()
        resume_enabled = library_enabled and self.smart_library_resume_enabled_checkbox.GetValue()

        self.smart_library_index_opened_folders_checkbox.Enable(library_enabled)
        self.smart_library_history_enabled_checkbox.Enable(library_enabled)
        self.smart_library_history_limit_ctrl.Enable(history_enabled)
        self.smart_library_resume_enabled_checkbox.Enable(library_enabled)
        self.smart_library_resume_minimum_ctrl.Enable(resume_enabled)
        self.smart_library_resume_edge_ctrl.Enable(resume_enabled)
        self.smart_library_cache_limit_ctrl.Enable(library_enabled)

    def _build_download_tab(self):
        page, page_sizer = self._create_tab_page()

        box, sizer = self._create_group(page, page_sizer, _("Opções de download"))
        self.download_options_panel = DownloadOptionsPanel(box, kind_label=_("&Tipo de download padrão"))
        sizer.Add(self.download_options_panel, 0, wx.EXPAND)
        self.download_always_ask_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Sempre &mostrar o diálogo ao baixar"),
            _("Confirma formato e qualidade a cada download (Ctrl+Shift+B)."),
        )
        if not ffmpeg_available():
            self._add_note(
                box,
                sizer,
                _("Converter o áudio e baixar vídeo em alta resolução exigem o FFmpeg; o KeyTune oferece instalá-lo quando precisar."),
            )

        self.notebook.AddPage(page, _("Download"))

    def _build_keytube_tab(self):
        page, page_sizer = self._create_tab_page()

        from ..youtube_music.audio_tracks import AUDIO_CHOICE_ORIGINAL, AUDIO_LANGUAGES
        from ..youtube_music.content_locale import CONTENT_LANGUAGES, CONTENT_REGIONS

        box, sizer = self._create_group(page, page_sizer, _("Biblioteca"))
        self.youtube_music_library_page_size_ctrl = self._add_spin(
            box,
            sizer,
            _("&Itens carregados por vez"),
            _("Vale para as listas da aba: playlists, resultados e faixas. Valores menores abrem mais rápido."),
            MIN_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
            MAX_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
        )
        self.youtube_music_home_discovery_limit_ctrl = self._add_spin(
            box,
            sizer,
            _("&Mixes personalizadas para descobrir"),
            _("Itens da página inicial varridos em busca de mixes."),
            MIN_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
            MAX_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
        )
        box, sizer = self._create_group(page, page_sizer, _("Reprodução"))
        self.youtube_music_autoplay_related_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Tocar faixas relacionadas ao fim da &playlist"),
            _("A rádio automática do YouTube Music. A tecla A alterna."),
        )
        self.youtube_music_save_history_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Salvar o que ouvi e assisti no &histórico do YouTube"),
            _("Marca as faixas e os vídeos no histórico da sua conta."),
        )

        box, sizer = self._create_group(page, page_sizer, _("Conta do YouTube"))
        self.youtube_notification_check_choice = self._add_choice(
            box,
            sizer,
            _("&Avisar das notificações novas"),
            _("O KeyTune consulta a caixa da conta e fala as notificações que chegaram."),
            [_("Nunca")]
            + [
                _("A cada {minutes} minutos").format(minutes=minutes)
                for minutes in YOUTUBE_NOTIFICATION_CHECK_MINUTES
                if minutes
            ],
        )
        self.youtube_notification_windows_toast_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Usar a notificação do &Windows com o KeyTune em segundo plano"),
            _("O aviso fica na central de notificações em vez de ser falado pelo KeyTune."),
        )

        box, sizer = self._create_group(page, page_sizer, _("Idioma e região"))
        self._youtube_content_language_codes = [""] + [code for code, _label in CONTENT_LANGUAGES]
        self.youtube_content_language_choice = self._add_choice(
            box,
            sizer,
            _("I&dioma do conteúdo"),
            _("Usado nas buscas, nos comentários e nos nomes das faixas de áudio."),
            [_("O mesmo do KeyTune")] + [label for _code, label in CONTENT_LANGUAGES],
        )
        self._youtube_content_region_codes = [""] + [code for code, _label in CONTENT_REGIONS]
        self.youtube_content_region_choice = self._add_choice(
            box,
            sizer,
            _("&Região do conteúdo"),
            _("País usado nas buscas do YouTube e do YouTube Music."),
            [_("Automática")] + [label for _code, label in CONTENT_REGIONS],
        )
        self._youtube_audio_language_codes = ["", AUDIO_CHOICE_ORIGINAL] + [code for code, _label in AUDIO_LANGUAGES]
        self.youtube_audio_language_choice = self._add_choice(
            box,
            sizer,
            _("Áudio dos &vídeos dublados"),
            _("Faixa tocada nos vídeos com mais de um áudio."),
            [_("A que o YouTube entregar"), _("Original do vídeo")] + [label for _code, label in AUDIO_LANGUAGES],
        )

        self._build_sponsorblock_group(page, page_sizer)

        self.notebook.AddPage(page, _("KeyTube"))

    def _build_sponsorblock_group(self, page, page_sizer):
        from ..youtube_music import sponsorblock

        box, sizer = self._create_group(page, page_sizer, _("SponsorBlock"))
        self.sponsorblock_enabled_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Pu&lar trechos marcados pela comunidade SponsorBlock"),
            _("Patrocínios, pedidos de inscrição e trechos sem música nos vídeos do YouTube."),
        )
        self._sponsorblock_modes = list(sponsorblock.MODES)
        self.sponsorblock_mode_choice = self._add_choice(
            box,
            sizer,
            _("Ao chegar num &trecho"),
            _("Pular sozinho ou só avisar; o comando Pular trecho do SponsorBlock pula quando avisado."),
            [_("Pular e avisar"), _("Só avisar")],
        )
        self._sponsorblock_category_names = list(sponsorblock.CATEGORIES)
        categories_label = wx.StaticText(box, label=_("Cat&egorias de trecho:"))
        self.sponsorblock_categories_list = CheckList(
            box,
            [sponsorblock.category_label(name) for name in self._sponsorblock_category_names],
            size=self.FromDIP(wx.Size(-1, 130)),
        )
        sizer.Add(categories_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, ROW_BORDER)
        sizer.Add(self.sponsorblock_categories_list, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        self.sponsorblock_contribute_checkbox = self._add_checkbox(
            box,
            sizer,
            _("A&judar o SponsorBlock: enviar trechos novos e votar"),
            _("Libera os comandos de marcar, enviar e votar; o SponsorBlock conta os trechos pulados."),
        )
        self.sponsorblock_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_sponsorblock)

    def _on_toggle_sponsorblock(self, _event=None):
        enabled = self.sponsorblock_enabled_checkbox.GetValue()
        self.sponsorblock_mode_choice.Enable(enabled)
        self.sponsorblock_categories_list.Enable(enabled)

    def _build_radio_tab(self):
        page, page_sizer = self._create_tab_page()

        from ..youtube_music.content_locale import CONTENT_REGIONS

        box, sizer = self._create_group(page, page_sizer, _("Região"))
        self._radio_country_choices = [("", _("Automático (seguir o sistema)"))] + list(CONTENT_REGIONS)
        saved_radio_code = str(getattr(self._settings, "radio_country_code", "") or "").strip().upper()
        if saved_radio_code and saved_radio_code not in {code for code, _label in self._radio_country_choices}:
            # Escolhido na própria aba de rádios, fora da lista curta daqui.
            saved_radio_name = str(getattr(self._settings, "radio_country_name", "") or "").strip()
            self._radio_country_choices.append((saved_radio_code, saved_radio_name or saved_radio_code))
        self.radio_country_choice = self._add_choice(
            box,
            sizer,
            _("&Meu país"),
            _("País do início da aba e da busca. Outros países: menu de ações do país, na aba."),
            [label for _code, label in self._radio_country_choices],
        )

        self.notebook.AddPage(page, _("Rádios online"))

    def _build_podcasts_tab(self):
        from ..youtube_music.content_locale import CONTENT_REGIONS

        page, page_sizer = self._create_tab_page()
        self._podcast_country_codes = [""] + [code for code, _label in CONTENT_REGIONS]
        self.podcast_country_choice = self._add_choice(
            page,
            page_sizer,
            _("&País do catálogo"),
            _("Define o país da busca e da lista de podcasts mais populares."),
            [_("Seguir as rádios online")] + [label for _code, label in CONTENT_REGIONS],
        )
        self.notebook.AddPage(page, _("Podcasts"))

    def _build_additional_resources_tab(self):
        page, page_sizer = self._create_tab_page()

        box, sizer = self._create_group(page, page_sizer, _("Componentes do YouTube"))
        self.youtube_music_manage_dependencies_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Ativar a integração com &YouTube e YouTube Music"),
            _("Baixa e mantém o yt-dlp, o ytmusicapi e o Node.js. Necessário para o KeyTube."),
        )
        self.youtube_music_use_nightly_yt_dlp_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Usar versão &nightly do yt-dlp (recomendado)"),
            _("Recebe correções do YouTube antes da versão estável."),
        )
        self.youtube_music_use_youtubejs_checkbox = self._add_checkbox(
            box, sizer, _("Usar YouTube.&js (recomendado)"), _("Melhora a resolução e a reprodução.")
        )
        self.youtube_music_auto_update_dependencies_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Atualizar os componentes a&utomaticamente"),
            _("Verifica atualizações ao abrir o KeyTube, no intervalo a seguir."),
        )
        self.youtube_music_dependency_update_interval_ctrl = self._add_spin(
            box, sizer, _("&Intervalo de atualização (horas)"), _("Horas entre as verificações."), 1, 720
        )

        box, sizer = self._create_group(page, page_sizer, _("AutoDJ"))
        self.autodj_enabled_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Baixar recursos e ativar &AutoDJ"),
            _("Baixa as bibliotecas de análise de áudio: librosa, NumPy, SciPy, Numba e PyAV."),
        )
        self.autodj_profile_choice = self._add_choice(
            box,
            sizer,
            _("&Perfil do AutoDJ"),
            _("Estilo da sequência e das transições."),
            [AUTODJ_PROFILE_LABELS[profile] for profile in AUTODJ_PROFILES],
        )
        self.autodj_beats_choice = self._add_choice(
            box,
            sizer,
            _("Duração da &transição do AutoDJ"),
            _("Batidas de sobreposição entre duas faixas."),
            [_("{count} batidas").format(count=count) for count in AUTODJ_BEAT_COUNTS],
        )
        self.autodj_transition_sounds_checkbox = self._add_checkbox(
            box,
            sizer,
            _("Tocar efeitos de &DJ nas transições"),
            _("Um efeito curto no início de cada transição."),
        )

        self.youtube_music_manage_dependencies_checkbox.Bind(
            wx.EVT_CHECKBOX,
            self._on_toggle_youtube_music_manage_dependencies,
        )
        self.youtube_music_auto_update_dependencies_checkbox.Bind(
            wx.EVT_CHECKBOX,
            self._on_toggle_youtube_music_auto_update_dependencies,
        )
        self.autodj_enabled_checkbox.Bind(wx.EVT_CHECKBOX, self._on_toggle_autodj_resource)

        self.notebook.AddPage(page, _("Recursos adicionais"))

    def _create_tab_page(self):
        # Rolável: uma guia longa não empurra os botões do diálogo para fora da
        # tela, e o controle que recebe o foco é trazido para a área visível.
        page = wx.ScrolledWindow(self.notebook, style=wx.TAB_TRAVERSAL | wx.VSCROLL)
        page.SetScrollRate(0, 16)
        page_sizer = wx.BoxSizer(wx.VERTICAL)
        page_sizer.AddSpacer(8)
        page.SetSizer(page_sizer)
        return page, page_sizer

    def _create_group(self, page, page_sizer, label):
        """Abre um grupo na página; os controles dele têm a caixa devolvida como pai."""
        box, sizer = create_group(page, label)
        page_sizer.Add(sizer, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 8)
        return box, sizer

    def _add_checkbox(self, box, sizer, label, help_text):
        checkbox = wx.CheckBox(box, label=label)
        describe_control(checkbox, checkbox.GetLabelText(), help_text)
        sizer.Add(checkbox, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        return checkbox

    def _add_spin(self, box, sizer, label_text, help_text, min_value, max_value):
        name = strip_mnemonic(label_text)
        label = wx.StaticText(box, label=f"{label_text}:")
        control = wx.SpinCtrl(box, min=min_value, max=max_value, name=name)
        describe_control(control, name, help_text)
        add_labeled_row(sizer, label, control)
        return control

    def _add_choice(self, box, sizer, label_text, help_text, choices):
        return add_choice_row(box, sizer, label_text, help_text, choices)

    def _add_note(self, box, sizer, text):
        note = wx.StaticText(box, label=text)
        note.Wrap(560)
        sizer.Add(note, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        return note

    def _on_toggle_announcements(self, _event=None):
        enabled = self.announcements_enabled_checkbox.GetValue()
        self.announcements_interrupt_checkbox.Enable(enabled)
        self.announcements_in_window_checkbox.Enable(enabled)
        self.announcements_list.Enable(enabled)
        self._refresh_subtitle_speech_controls()

    def _refresh_subtitle_speech_controls(self, _event=None):
        self.subtitle_speech_interrupt_checkbox.Enable(
            self.read_subtitles_checkbox.GetValue() and self.announcements_enabled_checkbox.GetValue()
        )

    def _on_toggle_interface_sounds(self, _event=None):
        enabled = self.interface_sounds_enabled_checkbox.GetValue()
        self.interface_sounds_volume_ctrl.Enable(enabled)
        self.interface_sounds_list.Enable(enabled)
        self._refresh_interface_sound_buttons()

    def _selected_interface_sound(self):
        index = self.interface_sounds_list.GetSelection()
        return index if 0 <= index < len(self._interface_sound_names) else -1

    def _refresh_interface_sound_buttons(self, event=None):
        if event is not None:
            event.Skip()
        index = self._selected_interface_sound()
        enabled = self.interface_sounds_enabled_checkbox.GetValue() and index >= 0
        self.interface_sound_play_button.Enable(enabled)
        self.interface_sound_choose_button.Enable(enabled)
        self.interface_sound_reset_button.Enable(
            enabled and self._interface_sound_names[index] in self._interface_sounds_custom
        )

    def _refresh_interface_sound_label(self, index):
        label = self._interface_sound_labels[index]
        if self._interface_sound_names[index] in self._interface_sounds_custom:
            label = _("{sound} (arquivo escolhido)").format(sound=label)
        self.interface_sounds_list.SetItemText(index, label)

    def _play_interface_sound_at(self, index):
        name = self._interface_sound_names[index]
        return interface_sounds.play(
            name, self.interface_sounds_volume_ctrl.GetValue(), self._interface_sounds_custom.get(name, "")
        )

    def _on_play_interface_sound(self, _event):
        index = self._selected_interface_sound()
        if index >= 0:
            self._play_interface_sound_at(index)

    def _on_choose_interface_sound(self, _event):
        index = self._selected_interface_sound()
        if index < 0:
            return
        with wx.FileDialog(
            self,
            _("Escolher o som de: {sound}").format(sound=self._interface_sound_labels[index]),
            wildcard=_("Arquivos de áudio")
            + "|*.wav;*.mp3;*.ogg;*.oga;*.opus;*.flac;*.m4a;*.aac;*.wma|"
            + _("Todos os arquivos")
            + "|*.*",
            style=wx.FD_OPEN | wx.FD_FILE_MUST_EXIST,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return
            source_path = dialog.GetPath()
        name = self._interface_sound_names[index]
        try:
            with wx.BusyCursor():
                self._interface_sounds_custom[name] = import_custom_sound(name, source_path)
        except CustomSoundError as exc:
            wx.MessageBox(str(exc), _("Sons de aviso"), wx.OK | wx.ICON_ERROR, self)
            return
        self._refresh_interface_sound_label(index)
        self._refresh_interface_sound_buttons()
        self._play_interface_sound_at(index)
        self._announce_from_parent(_("Arquivo escolhido para o som."))

    def _on_reset_interface_sound(self, _event):
        index = self._selected_interface_sound()
        if index < 0 or self._interface_sounds_custom.pop(self._interface_sound_names[index], None) is None:
            return
        self._refresh_interface_sound_label(index)
        self._refresh_interface_sound_buttons()
        self.interface_sounds_list.SetFocus()
        self._play_interface_sound_at(index)
        self._announce_from_parent(_("O som voltou ao original."))

    def _on_check_interface_sound(self, event):
        """Toca o som que acabou de ser ligado, no volume escolhido, para saber qual é."""
        index = event.GetIndex()
        if getattr(self, "_populating_lists", False) or not 0 <= index < len(self._interface_sound_names):
            return
        self._play_interface_sound_at(index)

    def _on_toggle_logging_enabled(self, _event):
        self._refresh_logging_controls()
        if self.logging_enabled_checkbox.GetValue():
            self._announce_from_parent(_("Registro de logs ativado. Nível de detalhe disponível."))
        else:
            self._announce_from_parent(_("Registro de logs desativado. Nível de detalhe indisponível."))

    def _refresh_logging_controls(self):
        enabled = self.logging_enabled_checkbox.GetValue()
        self.logging_level_choice.Enable(enabled)

    def _on_open_log_folder(self, _event):
        log_dir = get_log_dir()
        os.makedirs(log_dir, exist_ok=True)
        if sys.platform == "win32":
            os.startfile(log_dir)
        else:
            subprocess.Popen(["xdg-open", log_dir])

    @staticmethod
    def _choice_index(codes, code):
        """A posição de *code* na lista da caixa; a primeira (o padrão) quando ele não está lá."""
        try:
            return codes.index(code or "")
        except ValueError:
            return 0

    def _announce_from_parent(self, message):
        if not message:
            return
        parent = self.GetParent()
        announce = getattr(parent, "_announce", None)
        if callable(announce):
            announce(message)

    def _on_toggle_youtube_music_manage_dependencies(self, _event):
        self._refresh_additional_resources_controls()
        if self.youtube_music_manage_dependencies_checkbox.GetValue():
            self._announce_from_parent(_("Integração com o YouTube ativada. Opções dos componentes disponíveis."))
        else:
            self._announce_from_parent(_("Integração com o YouTube desativada. Opções dos componentes indisponíveis."))

    def _on_toggle_autodj_resource(self, _event):
        self._refresh_additional_resources_controls()
        if self.autodj_enabled_checkbox.GetValue():
            self._announce_from_parent(_("AutoDJ selecionado. As bibliotecas serão baixadas após a confirmação."))
        else:
            self._announce_from_parent(_("AutoDJ desativado."))

    def _on_toggle_youtube_music_auto_update_dependencies(self, _event):
        self._refresh_additional_resources_controls()
        if self.youtube_music_auto_update_dependencies_checkbox.GetValue():
            self._announce_from_parent(_("Atualização automática ativada. Intervalo de atualização disponível."))
        else:
            self._announce_from_parent(_("Atualização automática desativada. Intervalo de atualização indisponível."))

    def _refresh_additional_resources_controls(self):
        # Só habilita ou desabilita, e só o que está nesta guia: as opções da
        # guia KeyTube ficam sempre ao alcance do teclado, mesmo antes de a
        # integração ser ativada.
        managed_dependencies_enabled = self.youtube_music_manage_dependencies_checkbox.GetValue()
        # Abrir o KeyTube ao iniciar só faz sentido com a integração ativa.
        self.open_keytube_on_startup_checkbox.Enable(managed_dependencies_enabled)
        auto_update_enabled = self.youtube_music_auto_update_dependencies_checkbox.GetValue()
        for control in (
            self.youtube_music_use_nightly_yt_dlp_checkbox,
            self.youtube_music_use_youtubejs_checkbox,
            self.youtube_music_auto_update_dependencies_checkbox,
        ):
            control.Enable(managed_dependencies_enabled)
        self.youtube_music_dependency_update_interval_ctrl.Enable(managed_dependencies_enabled and auto_update_enabled)

        autodj_enabled = self.autodj_enabled_checkbox.GetValue()
        self.autodj_transition_sounds_checkbox.Enable(autodj_enabled)
        self.autodj_profile_choice.Enable(autodj_enabled)
        self.autodj_beats_choice.Enable(autodj_enabled)

    def _audio_output_choice_labels(self):
        self._audio_output_choice_ids = [""]
        labels = [_("Padrão do sistema")]

        selected_device_id = normalize_audio_output_device_id(getattr(self._settings, "audio_output_device_id", ""))
        if not is_selectable_audio_output_device_id(selected_device_id):
            selected_device_id = ""
        seen_ids = {""}

        for device in self._audio_output_devices:
            device_id = normalize_audio_output_device_id(getattr(device, "device_id", ""))
            if not is_selectable_audio_output_device_id(device_id) or device_id in seen_ids:
                continue
            labels.append(getattr(device, "menu_label", device_id))
            self._audio_output_choice_ids.append(device_id)
            seen_ids.add(device_id)

        if selected_device_id and selected_device_id not in seen_ids:
            labels.append(_("Dispositivo salvo indisponível — {device}").format(device=selected_device_id))
            self._audio_output_choice_ids.append(selected_device_id)

        return labels

    def _populate_controls(self, settings):
        try:
            language_index = self._language_choice_codes.index(settings.language or "")
        except ValueError:
            language_index = 0
        self.language_choice.SetSelection(language_index)
        self.restore_session_checkbox.SetValue(settings.restore_session_on_startup)
        self.open_keytube_on_startup_checkbox.SetValue(settings.open_keytube_on_startup)
        self.remember_window_size_checkbox.SetValue(settings.remember_window_size)
        self.remember_last_folder_checkbox.SetValue(settings.remember_last_folder)
        self.confirm_on_exit_checkbox.SetValue(settings.confirm_on_exit)
        self.quick_player_checkbox.SetValue(settings.quick_player_enabled)
        if hasattr(self, "link_browser_choice"):
            link_browser = str(getattr(settings, "link_browser", "") or "")
            link_index = self._link_browser_names.index(link_browser) + 1 if link_browser in self._link_browser_names else 0
            self.link_browser_choice.SetSelection(link_index)
        self.minimize_to_tray_checkbox.SetValue(settings.minimize_to_tray)
        self.close_to_tray_checkbox.SetValue(settings.close_to_tray)
        self.read_subtitles_checkbox.SetValue(bool(getattr(settings, "read_subtitles", True)))
        self.subtitle_speech_interrupt_checkbox.SetValue(
            bool(getattr(settings, "subtitle_speech_interrupt", True))
        )
        self.announcements_enabled_checkbox.SetValue(settings.announcements_enabled)
        self.announcements_interrupt_checkbox.SetValue(settings.announcements_interrupt)
        self.announcements_in_window_checkbox.SetValue(settings.announcements_in_window)
        self._populating_lists = True
        disabled_announcements = set(settings.announcements_disabled)
        for index, name in enumerate(self._announcement_names):
            self.announcements_list.Check(index, name not in disabled_announcements)
        if self._announcement_names:
            self.announcements_list.SetSelection(0)
        self._on_toggle_announcements()
        self.interface_sounds_enabled_checkbox.SetValue(settings.interface_sounds_enabled)
        self.interface_sounds_volume_ctrl.SetValue(max(1, settings.interface_sounds_volume))
        disabled_sounds = set(settings.interface_sounds_disabled)
        self._interface_sounds_custom = dict(settings.interface_sounds_custom)
        for index, name in enumerate(self._interface_sound_names):
            self.interface_sounds_list.Check(index, name not in disabled_sounds)
            self._refresh_interface_sound_label(index)
        self._populating_lists = False
        if self._interface_sound_names:
            self.interface_sounds_list.SetSelection(0)
        self._on_toggle_interface_sounds()
        self.disable_video_output_checkbox.SetValue(settings.disable_video_output)
        self.default_volume_ctrl.SetValue(settings.default_volume)
        self.crossfade_ctrl.SetValue(settings.crossfade_seconds)
        self.crossfade_on_manual_change_checkbox.SetValue(settings.crossfade_on_manual_track_change)
        self.autodj_enabled_checkbox.SetValue(settings.autodj_enabled)
        self.autodj_transition_sounds_checkbox.SetValue(settings.autodj_transition_sounds_enabled)
        self.autodj_profile_choice.SetSelection(AUTODJ_PROFILES.index(settings.autodj_profile))
        self.autodj_beats_choice.SetSelection(AUTODJ_BEAT_COUNTS.index(settings.autodj_beats))
        self.volume_step_ctrl.SetValue(settings.volume_step)
        self.volume_boost_limit_ctrl.SetValue(getattr(settings, "volume_boost_limit", 200))
        self.seek_step_ctrl.SetValue(settings.seek_step_seconds)
        self.play_opened_files_alone_checkbox.SetValue(settings.play_opened_files_alone)
        self.shuffle_new_playlists_checkbox.SetValue(settings.shuffle_new_playlists)
        self.youtube_music_manage_dependencies_checkbox.SetValue(settings.youtube_music_manage_dependencies)
        self.youtube_music_auto_update_dependencies_checkbox.SetValue(settings.youtube_music_auto_update_dependencies)
        self.youtube_music_use_nightly_yt_dlp_checkbox.SetValue(settings.youtube_music_use_nightly_yt_dlp)
        self.youtube_music_use_youtubejs_checkbox.SetValue(settings.youtube_music_use_youtubejs)
        self.youtube_music_dependency_update_interval_ctrl.SetValue(settings.youtube_music_dependency_update_interval_hours)
        self.youtube_music_library_page_size_ctrl.SetValue(settings.youtube_music_library_page_size)
        self.youtube_music_home_discovery_limit_ctrl.SetValue(settings.youtube_music_home_discovery_limit)
        self.autoplay_next_checkbox.SetValue(settings.autoplay_next)
        self.announcer_mode_checkbox.SetValue(settings.announcer_mode_enabled)
        self.announcer_engine_choice.SetSelection(announcer_voices.ENGINES.index(settings.announcer_engine))
        self._load_announcer_voices(settings.announcer_voice_id)
        self.announcer_rate_ctrl.SetValue(settings.announcer_rate)
        self.announcer_volume_ctrl.SetValue(settings.announcer_volume)
        self._on_toggle_announcer()
        self.youtube_music_autoplay_related_checkbox.SetValue(settings.youtube_music_autoplay_related)
        self.youtube_music_save_history_checkbox.SetValue(settings.youtube_music_save_history)
        self.sponsorblock_enabled_checkbox.SetValue(settings.sponsorblock_enabled)
        self.sponsorblock_mode_choice.SetSelection(
            self._choice_index(self._sponsorblock_modes, settings.sponsorblock_mode)
        )
        for index, name in enumerate(self._sponsorblock_category_names):
            self.sponsorblock_categories_list.Check(index, name in settings.sponsorblock_categories)
        if self._sponsorblock_category_names:
            self.sponsorblock_categories_list.SetSelection(0)
        self.sponsorblock_contribute_checkbox.SetValue(settings.sponsorblock_contribute)
        self._on_toggle_sponsorblock()
        self.youtube_notification_check_choice.SetSelection(
            self._choice_index(YOUTUBE_NOTIFICATION_CHECK_MINUTES, settings.youtube_notification_check_minutes)
        )
        self.youtube_notification_windows_toast_checkbox.SetValue(settings.youtube_notification_windows_toast)
        self.youtube_content_language_choice.SetSelection(
            self._choice_index(self._youtube_content_language_codes, settings.youtube_content_language)
        )
        self.youtube_content_region_choice.SetSelection(
            self._choice_index(self._youtube_content_region_codes, settings.youtube_content_region)
        )
        self.youtube_audio_language_choice.SetSelection(
            self._choice_index(self._youtube_audio_language_codes, settings.youtube_audio_language)
        )
        self.logging_enabled_checkbox.SetValue(settings.logging_enabled)
        try:
            logging_level_index = list(LOGGING_LEVELS).index(settings.logging_level)
        except ValueError:
            logging_level_index = list(LOGGING_LEVELS).index("WARNING")
        self.logging_level_choice.SetSelection(logging_level_index)
        self._refresh_logging_controls()
        self.update_channel_choice.SetSelection(
            self._choice_index(list(UPDATE_CHANNELS), getattr(settings, "update_channel", UPDATE_CHANNEL_STABLE))
        )

        repeat_mode_index = REPEAT_MODES.index(settings.repeat_mode_new_playlists)
        self.repeat_mode_choice.SetSelection(repeat_mode_index)

        selected_audio_output_device_id = normalize_audio_output_device_id(settings.audio_output_device_id)
        if not is_selectable_audio_output_device_id(selected_audio_output_device_id):
            selected_audio_output_device_id = ""
        try:
            audio_output_index = self._audio_output_choice_ids.index(selected_audio_output_device_id)
        except ValueError:
            audio_output_index = 0
        self.audio_output_choice.SetSelection(audio_output_index)
        if self._monitor_choice_ids:
            endpoint = wasapi_endpoint_id(settings.monitor_output_device_id)
            monitor_index = next(
                (index for index, device_id in enumerate(self._monitor_choice_ids)
                 if wasapi_endpoint_id(device_id) == endpoint), 0
            )
            self.monitor_enabled_checkbox.SetValue(settings.monitor_output_enabled)
            self.monitor_device_choice.SetSelection(monitor_index)
            self.monitor_volume_ctrl.SetValue(self._monitor_volume)
            self.broadcast_volume_ctrl.SetValue(settings.broadcast_volume)
            self._on_toggle_monitor()

        self.podcast_country_choice.SetSelection(
            self._choice_index(self._podcast_country_codes, settings.podcast_country_code)
        )
        self.radio_country_choice.SetSelection(
            self._choice_index([code for code, _label in self._radio_country_choices], settings.radio_country_code)
        )

        self.smart_library_enabled_checkbox.SetValue(settings.smart_library_enabled)
        self.smart_library_index_opened_folders_checkbox.SetValue(settings.smart_library_index_opened_folders)
        self.smart_library_history_enabled_checkbox.SetValue(settings.smart_library_history_enabled)
        self.smart_library_history_limit_ctrl.SetValue(settings.smart_library_history_limit)
        self.smart_library_resume_enabled_checkbox.SetValue(settings.smart_library_resume_enabled)
        self.smart_library_resume_minimum_ctrl.SetValue(settings.smart_library_resume_minimum_minutes)
        self.smart_library_resume_edge_ctrl.SetValue(settings.smart_library_resume_edge_seconds)
        self.smart_library_cache_limit_ctrl.SetValue(settings.smart_library_cache_limit)
        self._refresh_smart_library_controls()

        self.download_options_panel.set_values(
            kind=settings.download_kind,
            audio_quality=settings.download_audio_quality,
            video_quality=settings.download_video_quality,
            sample_rate=settings.download_sample_rate,
            directory=settings.download_directory,
        )
        self.download_always_ask_checkbox.SetValue(settings.download_always_ask)

        self._refresh_additional_resources_controls()

    def get_settings(self):
        settings = replace(self._settings)
        selected_language_index = self.language_choice.GetSelection()
        if 0 <= selected_language_index < len(self._language_choice_codes):
            settings.language = self._language_choice_codes[selected_language_index]
        else:
            settings.language = ""
        settings.restore_session_on_startup = self.restore_session_checkbox.GetValue()
        settings.open_keytube_on_startup = self.open_keytube_on_startup_checkbox.GetValue()
        settings.remember_window_size = self.remember_window_size_checkbox.GetValue()
        settings.remember_last_folder = self.remember_last_folder_checkbox.GetValue()
        settings.confirm_on_exit = self.confirm_on_exit_checkbox.GetValue()
        settings.quick_player_enabled = self.quick_player_checkbox.GetValue()
        if hasattr(self, "link_browser_choice"):
            link_index = self.link_browser_choice.GetSelection()
            settings.link_browser = (
                self._link_browser_names[link_index - 1] if 1 <= link_index <= len(self._link_browser_names) else ""
            )
        settings.minimize_to_tray = self.minimize_to_tray_checkbox.GetValue()
        settings.close_to_tray = self.close_to_tray_checkbox.GetValue()
        settings.announcements_enabled = self.announcements_enabled_checkbox.GetValue()
        settings.announcements_interrupt = self.announcements_interrupt_checkbox.GetValue()
        settings.announcements_in_window = self.announcements_in_window_checkbox.GetValue()
        settings.announcements_disabled = [
            name for index, name in enumerate(self._announcement_names) if not self.announcements_list.IsChecked(index)
        ]
        settings.interface_sounds_enabled = self.interface_sounds_enabled_checkbox.GetValue()
        settings.interface_sounds_volume = self.interface_sounds_volume_ctrl.GetValue()
        settings.interface_sounds_disabled = [
            name
            for index, name in enumerate(self._interface_sound_names)
            if not self.interface_sounds_list.IsChecked(index)
        ]
        settings.interface_sounds_custom = dict(self._interface_sounds_custom)
        settings.disable_video_output = self.disable_video_output_checkbox.GetValue()
        settings.read_subtitles = self.read_subtitles_checkbox.GetValue()
        settings.subtitle_speech_interrupt = self.subtitle_speech_interrupt_checkbox.GetValue()
        settings.default_volume = int(self.default_volume_ctrl.GetValue())
        settings.crossfade_seconds = int(self.crossfade_ctrl.GetValue())
        settings.crossfade_on_manual_track_change = self.crossfade_on_manual_change_checkbox.GetValue()
        settings.autodj_enabled = self.autodj_enabled_checkbox.GetValue()
        settings.autodj_optional_resources_confirmed = self._autodj_optional_resources_confirmed
        settings.autodj_transition_sounds_enabled = self.autodj_transition_sounds_checkbox.GetValue()
        settings.autodj_profile = AUTODJ_PROFILES[self.autodj_profile_choice.GetSelection()]
        settings.autodj_beats = AUTODJ_BEAT_COUNTS[self.autodj_beats_choice.GetSelection()]
        settings.volume_step = int(self.volume_step_ctrl.GetValue())
        settings.volume_boost_limit = int(self.volume_boost_limit_ctrl.GetValue())
        settings.seek_step_seconds = int(self.seek_step_ctrl.GetValue())
        settings.shuffle_new_playlists = self.shuffle_new_playlists_checkbox.GetValue()
        settings.play_opened_files_alone = self.play_opened_files_alone_checkbox.GetValue()
        settings.repeat_mode_new_playlists = REPEAT_MODES[self.repeat_mode_choice.GetSelection()]
        settings.youtube_music_manage_dependencies = self.youtube_music_manage_dependencies_checkbox.GetValue()
        settings.youtube_music_auto_update_dependencies = self.youtube_music_auto_update_dependencies_checkbox.GetValue()
        settings.youtube_music_use_nightly_yt_dlp = self.youtube_music_use_nightly_yt_dlp_checkbox.GetValue()
        settings.youtube_music_use_youtubejs = self.youtube_music_use_youtubejs_checkbox.GetValue()
        settings.youtube_music_dependency_update_interval_hours = int(
            self.youtube_music_dependency_update_interval_ctrl.GetValue()
        )
        settings.youtube_music_library_page_size = int(self.youtube_music_library_page_size_ctrl.GetValue())
        settings.youtube_music_home_discovery_limit = int(self.youtube_music_home_discovery_limit_ctrl.GetValue())
        settings.autoplay_next = self.autoplay_next_checkbox.GetValue()
        settings.announcer_mode_enabled = self.announcer_mode_checkbox.GetValue()
        settings.announcer_engine = self._announcer_engine()
        settings.announcer_voice_id = self._announcer_voice_id()
        settings.announcer_rate = self.announcer_rate_ctrl.GetValue()
        settings.announcer_volume = self.announcer_volume_ctrl.GetValue()
        settings.youtube_music_autoplay_related = self.youtube_music_autoplay_related_checkbox.GetValue()
        settings.youtube_music_save_history = self.youtube_music_save_history_checkbox.GetValue()
        settings.sponsorblock_enabled = self.sponsorblock_enabled_checkbox.GetValue()
        settings.sponsorblock_mode = self._sponsorblock_modes[max(self.sponsorblock_mode_choice.GetSelection(), 0)]
        settings.sponsorblock_categories = [
            name
            for index, name in enumerate(self._sponsorblock_category_names)
            if self.sponsorblock_categories_list.IsChecked(index)
        ]
        settings.sponsorblock_contribute = self.sponsorblock_contribute_checkbox.GetValue()
        settings.youtube_notification_check_minutes = YOUTUBE_NOTIFICATION_CHECK_MINUTES[
            max(self.youtube_notification_check_choice.GetSelection(), 0)
        ]
        settings.youtube_notification_windows_toast = self.youtube_notification_windows_toast_checkbox.GetValue()
        settings.youtube_content_language = self._youtube_content_language_codes[
            max(self.youtube_content_language_choice.GetSelection(), 0)
        ]
        settings.youtube_content_region = self._youtube_content_region_codes[
            max(self.youtube_content_region_choice.GetSelection(), 0)
        ]
        settings.youtube_audio_language = self._youtube_audio_language_codes[
            max(self.youtube_audio_language_choice.GetSelection(), 0)
        ]
        selected_audio_output_index = self.audio_output_choice.GetSelection()
        if 0 <= selected_audio_output_index < len(self._audio_output_choice_ids):
            settings.audio_output_device_id = self._audio_output_choice_ids[selected_audio_output_index]
        else:
            settings.audio_output_device_id = ""
        if self._monitor_choice_ids:
            settings.monitor_output_enabled = self.monitor_enabled_checkbox.GetValue()
            selection = self.monitor_device_choice.GetSelection()
            settings.monitor_output_device_id = self._monitor_choice_ids[max(0, selection)]
            settings.broadcast_volume = self.broadcast_volume_ctrl.GetValue()

        if not settings.remember_last_folder:
            settings.last_open_dir = ""

        settings.podcast_country_code = self._podcast_country_codes[
            max(self.podcast_country_choice.GetSelection(), 0)
        ]
        radio_country_code, radio_country_name = self._radio_country_choices[
            max(self.radio_country_choice.GetSelection(), 0)
        ]
        # Sem mudança de país, o nome escolhido na aba de rádios fica como está.
        if radio_country_code != settings.radio_country_code:
            settings.radio_country_code = radio_country_code
            settings.radio_country_name = radio_country_name if radio_country_code else ""

        settings.smart_library_enabled = self.smart_library_enabled_checkbox.GetValue()
        settings.smart_library_index_opened_folders = self.smart_library_index_opened_folders_checkbox.GetValue()
        settings.smart_library_history_enabled = self.smart_library_history_enabled_checkbox.GetValue()
        settings.smart_library_history_limit = int(self.smart_library_history_limit_ctrl.GetValue())
        settings.smart_library_resume_enabled = self.smart_library_resume_enabled_checkbox.GetValue()
        settings.smart_library_resume_minimum_minutes = int(self.smart_library_resume_minimum_ctrl.GetValue())
        settings.smart_library_resume_edge_seconds = int(self.smart_library_resume_edge_ctrl.GetValue())
        settings.smart_library_cache_limit = int(self.smart_library_cache_limit_ctrl.GetValue())

        download_choice = self.download_options_panel.get_choice()
        settings.download_kind = download_choice.kind
        settings.download_audio_quality = download_choice.audio_quality
        settings.download_video_quality = download_choice.video_quality
        settings.download_sample_rate = download_choice.sample_rate
        settings.download_directory = self.download_options_panel.get_directory_setting()
        settings.download_always_ask = self.download_always_ask_checkbox.GetValue()

        settings.logging_enabled = self.logging_enabled_checkbox.GetValue()
        selected_level_index = self.logging_level_choice.GetSelection()
        if 0 <= selected_level_index < len(LOGGING_LEVELS):
            settings.logging_level = LOGGING_LEVELS[selected_level_index]
        selected_channel_index = self.update_channel_choice.GetSelection()
        if 0 <= selected_channel_index < len(UPDATE_CHANNELS):
            settings.update_channel = UPDATE_CHANNELS[selected_channel_index]

        return settings

    def _on_save_preferences(self, _event):
        proposed_settings = self.get_settings()
        if self._monitor_choice_ids and proposed_settings.monitor_output_enabled:
            monitor_id = proposed_settings.monitor_output_device_id
            source_id = proposed_settings.audio_output_device_id
            error = ""
            if not monitor_id:
                error = _("Escolha um dispositivo para a monitoração.")
            elif source_id and not wasapi_endpoint_id(source_id):
                error = _("A monitoração precisa de uma saída de áudio WASAPI para a transmissão.")
            elif same_monitor_device(source_id, monitor_id):
                error = monitor_conflict_message()
            if error:
                self._announce_from_parent(error)
                wx.MessageBox(error, _("Saída de monitoração"), wx.OK | wx.ICON_ERROR, self)
                return
        if not self._confirm_alpha_channel(proposed_settings):
            return
        components = []
        youtube_newly_enabled = (
            proposed_settings.youtube_music_manage_dependencies
            and not self._settings.youtube_music_manage_dependencies
        )
        youtubejs_newly_enabled = (
            proposed_settings.youtube_music_manage_dependencies
            and proposed_settings.youtube_music_use_youtubejs
            and not self._settings.youtube_music_use_youtubejs
        )
        if youtube_newly_enabled:
            components.extend(["yt-dlp", "ytmusicapi", _("Node.js portátil (se não houver um compatível)")])
            if proposed_settings.youtube_music_use_youtubejs:
                components.append("YouTube.js")
        elif youtubejs_newly_enabled:
            components.extend([_("Node.js portátil (se não houver um compatível)"), "YouTube.js"])
        autodj_needs_confirmation = (
            proposed_settings.autodj_enabled
            and (
                not self._settings.autodj_enabled
                or not self._autodj_optional_resources_confirmed
            )
        )
        if autodj_needs_confirmation:
            components.append(_("AutoDJ: librosa, NumPy, SciPy, Numba e PyAV"))

        if components:
            message = _(
                "Para melhorar a reprodução e habilitar os recursos selecionados, o KeyTune instalará:\n\n{components}\n\n"
                "Os arquivos ficarão apenas na pasta de recursos do KeyTune. Deseja instalar e ativar agora?"
            ).format(components="\n".join(f"• {component}" for component in components))
            response = wx.MessageBox(
                message,
                _("Preparar recursos adicionais"),
                wx.YES_NO | wx.NO_DEFAULT | wx.ICON_INFORMATION,
                self,
            )
            if response != wx.YES:
                return
            if autodj_needs_confirmation:
                self._autodj_optional_resources_confirmed = True
        self.EndModal(wx.ID_OK)

    def _confirm_alpha_channel(self, proposed_settings):
        """Ao passar para o canal alfa, avisa que as versões de teste podem ter erros."""
        if proposed_settings.update_channel != UPDATE_CHANNEL_ALPHA:
            return True
        if getattr(self._settings, "update_channel", UPDATE_CHANNEL_STABLE) == UPDATE_CHANNEL_ALPHA:
            return True
        response = wx.MessageBox(
            _(
                "No canal alfa, o KeyTune oferece versões de teste, geradas a cada mudança no código. "
                "Elas podem ter erros e funcionar pior que a versão estável. "
                "Para voltar ao estável, troque o canal; você fica na alfa instalada até sair uma "
                "versão estável mais nova. Deseja mudar para o canal alfa?"
            ),
            _("Canal de atualização"),
            wx.YES_NO | wx.NO_DEFAULT | wx.ICON_WARNING,
            self,
        )
        return response == wx.YES

    def _confirm_portable_registry_change(self):
        """No modo portátil, avisa que a associação grava no Windows deste computador."""
        from ..portable import is_portable

        if not is_portable():
            return True
        response = wx.MessageBox(
            _(
                "No modo portátil, esta opção grava no Windows deste computador, "
                "não só na pasta do KeyTune. Deseja continuar?"
            ),
            _("Associação de arquivos"),
            wx.YES_NO | wx.NO_DEFAULT | wx.ICON_WARNING,
            self,
        )
        return response == wx.YES

    def _on_register_associations(self, _event):
        from ..file_associations import register_file_associations

        if not self._confirm_portable_registry_change():
            return

        if register_file_associations():
            response = wx.MessageBox(
                _("Associações registradas com sucesso.")
                + "\n\n"
                + _("Para definir o KeyTune como player padrão, abra as configurações de Aplicativos padrão do Windows. Deseja abri-las agora?"),
                _("Associação de arquivos"),
                wx.YES_NO | wx.ICON_INFORMATION,
                self,
            )
            if response == wx.YES:
                self._open_default_apps_settings()
        else:
            wx.MessageBox(
                _("Não foi possível registrar as associações de arquivo."),
                _("Associação de arquivos"),
                wx.OK | wx.ICON_ERROR,
                self,
            )

    def _open_default_apps_settings(self):
        try:
            os.startfile("ms-settings:defaultapps")
        except OSError:
            wx.MessageBox(
                _("Não foi possível abrir as configurações do Windows.")
                + "\n\n"
                + _("Abra manualmente: Configurações > Aplicativos > Aplicativos padrão."),
                _("Aplicativos padrão"),
                wx.OK | wx.ICON_INFORMATION,
                self,
            )

    def _on_set_default_browser(self, _event):
        from ..file_associations import is_link_handler_registered, register_link_handler
        from ..link_router import default_apps_uri

        title = _("Links do YouTube")
        if not is_link_handler_registered():
            if not self._confirm_portable_registry_change():
                return
            if not register_link_handler():
                wx.MessageBox(
                    _("Não foi possível registrar o KeyTune como navegador."),
                    title,
                    wx.OK | wx.ICON_ERROR,
                    self,
                )
                return
        response = wx.MessageBox(
            _(
                "O Windows não deixa um programa abrir só os links de um site. Por isso o KeyTune "
                "entra como navegador: ele toca os links do YouTube e do YouTube Music e manda "
                "todos os outros para o navegador escolhido acima."
            )
            + "\n\n"
            + _("Nas configurações que vão abrir, escolha o KeyTune para HTTP e HTTPS. Abrir agora?"),
            title,
            wx.YES_NO | wx.ICON_INFORMATION,
            self,
        )
        if response != wx.YES:
            return
        try:
            os.startfile(default_apps_uri())
        except OSError:
            self._open_default_apps_settings()

    def _on_unregister_link_handler(self, _event):
        from ..file_associations import unregister_link_handler

        if not self._confirm_portable_registry_change():
            return
        if unregister_link_handler():
            wx.MessageBox(
                _("O KeyTune saiu da lista de navegadores.")
                + "\n\n"
                + _("Se ele era o navegador padrão, escolha outro em Configurações > Aplicativos > Aplicativos padrão."),
                _("Links do YouTube"),
                wx.OK | wx.ICON_INFORMATION,
                self,
            )
        else:
            wx.MessageBox(
                _("Não foi possível remover o registro de navegador."),
                _("Links do YouTube"),
                wx.OK | wx.ICON_ERROR,
                self,
            )

    def _on_unregister_associations(self, _event):
        from ..file_associations import unregister_file_associations

        if not self._confirm_portable_registry_change():
            return

        if unregister_file_associations():
            wx.MessageBox(
                _("Associações removidas."),
                _("Associação de arquivos"),
                wx.OK | wx.ICON_INFORMATION,
                self,
            )
        else:
            wx.MessageBox(
                _("Não foi possível remover as associações de arquivo."),
                _("Associação de arquivos"),
                wx.OK | wx.ICON_ERROR,
                self,
            )
