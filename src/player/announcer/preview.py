"""O exemplo de voz das preferências: uma fala por vez, em segundo plano."""

import threading

from .output import prepare_voice


class VoicePreview:
    def __init__(self):
        self._cancelled = threading.Event()

    def play(self, text, device_id, **voice):
        self.stop()
        cancelled = self._cancelled = threading.Event()

        def run():
            speak = prepare_voice(text, device_id, **voice)
            if speak is not None and not cancelled.is_set():
                speak(cancelled.is_set)

        threading.Thread(target=run, name="keytune-voice-preview", daemon=True).start()

    def stop(self):
        self._cancelled.set()
