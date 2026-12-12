"""O retrato dos efeitos tirado da janela e a mídia que pode virar cópia.

Só lê atributos da janela (sem wx): o tom e a velocidade em uso, o equalizador
da aba que está tocando, os efeitos das preferências e se o player achou o
ReplayGain na mídia que toca.
"""

from __future__ import annotations

from ..convert.options import media_kind
from .effects import EffectSnapshot


def _media_has_replaygain(frame) -> bool:
    """Se o player ativo achou o ReplayGain gravado na mídia que toca.

    É a mesma resposta com que o player tira a normalização da cadeia; um
    player sem essa pergunta (ou que falhe) conta como mídia sem ReplayGain.
    """
    has_replaygain = getattr(getattr(frame, "player", None), "media_has_replaygain", None)
    if not callable(has_replaygain):
        return False
    try:
        return bool(has_replaygain())
    except Exception:
        return False


def snapshot_from_frame(frame) -> EffectSnapshot:
    """O que está mudando o som agora, como o player aplica.

    O equalizador é o da aba que toca (o próprio dela ou o geral); o efeito
    especial, a normalização, o compressor e o ReplayGain valem para todas.
    Se o ReplayGain age (e tira a normalização) depende da mídia que toca.
    """
    settings = getattr(frame, "settings", None)
    state = frame._get_equalizer_target_state()
    _enabled, preset_id = frame._equalizer_selection(state)
    equalizer_chain = frame._equalizer_filter_chain_for_state(state) or ""
    equalizer_name = ""
    if equalizer_chain:
        preset = frame._get_equalizer_preset(preset_id)
        equalizer_name = str(getattr(preset, "name", "") or "")
    try:
        pitch = int(getattr(frame, "current_pitch_semitones", 0) or 0)
    except (TypeError, ValueError):
        pitch = 0
    try:
        speed = float(getattr(frame, "current_playback_rate", 1.0) or 1.0)
    except (TypeError, ValueError):
        speed = 1.0
    return EffectSnapshot(
        pitch_semitones=pitch,
        speed=speed,
        equalizer_chain=equalizer_chain,
        equalizer_name=equalizer_name,
        special_effect=str(getattr(settings, "audio_effect", "") or ""),
        normalization=bool(getattr(settings, "audio_normalization_enabled", False)),
        compressor_mode=str(getattr(settings, "audio_compressor_mode", "") or ""),
        replaygain_mode=str(getattr(settings, "audio_replaygain_mode", "") or ""),
        media_has_replaygain=_media_has_replaygain(frame),
    )


def is_local_media_path(path) -> bool:
    """Arquivo de áudio ou vídeo do computador (não um endereço da internet)."""
    text = str(path or "").strip()
    return bool(text) and "://" not in text and bool(media_kind(text))


def save_copy_command_available(media_path, *, saving: bool) -> bool:
    """O comando fica disponível com um arquivo local aberto, ou durante uma
    cópia, para oferecer o cancelamento (como a conversão)."""
    return bool(saving) or is_local_media_path(media_path)
