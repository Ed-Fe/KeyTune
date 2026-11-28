"""Motores e vozes do locutor, pelo SAPI do Windows.

As vozes clássicas (SAPI 5, as instaladas por outros programas incluídas) e as
do Windows 10/11 (OneCore) ficam em categorias diferentes, mas o mesmo
``SpVoice`` fala com as duas. A fala vai para a memória: sem arquivo temporário
nem processo à parte. Fora do Windows, ou sem o pywin32, não há vozes.
"""

import array
import contextlib
import io
import locale
import sys
import wave
from dataclasses import dataclass

from ..i18n import _
from ..log import get_logger

_logger = get_logger(__name__)

ENGINE_ONECORE = "onecore"
ENGINE_SAPI = "sapi5"
ENGINES = (ENGINE_ONECORE, ENGINE_SAPI)
DEFAULT_ENGINE = ENGINE_ONECORE
# "" escolhe a voz pelo idioma do KeyTune.
AUTOMATIC_VOICE = ""

RATE_MIN, RATE_MAX, DEFAULT_RATE = -10, 10, 0
VOLUME_MIN, VOLUME_MAX, DEFAULT_VOLUME = 10, 100, 80

_CATEGORIES = {
    ENGINE_ONECORE: r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech_OneCore\Voices",
    ENGINE_SAPI: r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices",
}
_SAMPLE_RATE = 22050
_FORMAT_22KHZ_16BIT_MONO = 22
_SPEAK_NOT_XML = 16  # o nome da faixa é texto, nunca marcação
_SILENCE_LEVEL = 200
_PEAK_LEVEL = 23000  # cerca de -3 dBFS
_FADE_IN_MS, _FADE_OUT_MS = 30, 150


@dataclass(frozen=True)
class Voice:
    voice_id: str
    name: str
    language: str = ""  # idioma principal: "pt", "en"...


def engine_labels():
    return {
        ENGINE_ONECORE: _("Vozes do Windows 10 e 11 (OneCore)"),
        ENGINE_SAPI: _("Vozes SAPI 5"),
    }


def normalize_engine(engine):
    return engine if engine in ENGINES else DEFAULT_ENGINE


def clamp_int(value, low, high, default):
    try:
        return max(low, min(high, int(value)))
    except (TypeError, ValueError):
        return default


@contextlib.contextmanager
def _com():
    import pythoncom

    pythoncom.CoInitialize()
    try:
        yield
    finally:
        pythoncom.CoUninitialize()


def _tokens(engine):
    import win32com.client

    category = win32com.client.Dispatch("SAPI.SpObjectTokenCategory")
    category.SetId(_CATEGORIES[normalize_engine(engine)], False)
    tokens = category.EnumerateTokens()
    return [tokens.Item(index) for index in range(tokens.Count)]


def _token_language(token):
    try:
        lcid = int(str(token.GetAttribute("Language")).split(";")[0], 16)
    except Exception:
        return ""
    return locale.windows_locale.get(lcid, "").split("_")[0]


def list_voices(engine):
    if not sys.platform.startswith("win"):
        return []
    try:
        with _com():
            return [Voice(token.Id, token.GetDescription(), _token_language(token)) for token in _tokens(engine)]
    except Exception as exc:
        _logger.warning("Could not list the %s voices: %s", engine, exc)
        return []


def pick_voice(voices, voice_id, language):
    """A voz escolhida; na automática (ou se ela sumiu), a melhor do idioma.

    A Maria só entra na automática quando é a única do idioma.
    """
    for voice in voices:
        if voice_id and voice.voice_id == voice_id:
            return voice
    language = str(language or "").replace("-", "_").split("_")[0].lower()
    same_language = [voice for voice in voices if voice.language == language]
    for voice in same_language:
        if "maria" not in voice.name.lower():
            return voice
    return next(iter(same_language or voices), None)


def synthesize(text, *, engine=DEFAULT_ENGINE, voice_id=AUTOMATIC_VOICE, rate=DEFAULT_RATE,
               volume=DEFAULT_VOLUME, language="pt"):
    """O WAV da fala, em bytes; ``None`` quando não há voz ou a síntese falha."""
    text = str(text or "").strip()
    if not text or not sys.platform.startswith("win"):
        return None
    engine = normalize_engine(engine)
    try:
        # Sem vozes no motor escolhido, vale o outro.
        for candidate in (engine, *(other for other in ENGINES if other != engine)):
            voice = pick_voice(list_voices(candidate), voice_id, language)
            if voice is not None:
                pcm = _speak(text, candidate, voice, rate)
                return polish(pcm, clamp_int(volume, VOLUME_MIN, VOLUME_MAX, DEFAULT_VOLUME))
    except Exception as exc:
        _logger.warning("The announcer voice failed: %s", exc)
    return None


def _speak(text, engine, voice, rate):
    import win32com.client

    with _com():
        speaker = win32com.client.Dispatch("SAPI.SpVoice")
        speaker.Voice = next(token for token in _tokens(engine) if token.Id == voice.voice_id)
        speaker.Rate = clamp_int(rate, RATE_MIN, RATE_MAX, DEFAULT_RATE)
        stream = win32com.client.Dispatch("SAPI.SpMemoryStream")
        stream.Format.Type = _FORMAT_22KHZ_16BIT_MONO
        speaker.AudioOutputStream = stream
        speaker.Speak(text, _SPEAK_NOT_XML)
        pcm = bytes(stream.GetData())
        # Os objetos COM soltam antes do CoUninitialize.
        del speaker, stream
    return pcm


def polish(pcm, volume):
    """Corta o silêncio das pontas, iguala o pico e suaviza o começo e o fim."""
    samples = array.array("h")
    samples.frombytes(pcm[: len(pcm) // 2 * 2])
    loud = [index for index, sample in enumerate(samples) if abs(sample) > _SILENCE_LEVEL]
    if not loud:
        return None
    margin = _SAMPLE_RATE // 20
    samples = samples[max(0, loud[0] - margin):loud[-1] + margin]
    # O ouvido percebe volume em escala logarítmica; ao quadrado, 50 soa como metade.
    gain = _PEAK_LEVEL / max(abs(sample) for sample in samples) * (volume / 100) ** 2
    fade_in = max(1, _SAMPLE_RATE * _FADE_IN_MS // 1000)
    fade_out = max(1, _SAMPLE_RATE * _FADE_OUT_MS // 1000)
    total = len(samples)
    for index, sample in enumerate(samples):
        edge = min(1.0, (index + 1) / fade_in, (total - index) / fade_out)
        samples[index] = max(-32768, min(32767, int(sample * gain * edge)))
    output = io.BytesIO()
    with wave.open(output, "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(2)
        handle.setframerate(_SAMPLE_RATE)
        handle.writeframes(samples.tobytes())
    return output.getvalue()
