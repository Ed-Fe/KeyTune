"""Gravação da cópia com os efeitos pelo FFmpeg, com progresso e cancelamento."""

from __future__ import annotations

from pathlib import Path

from ..convert.probe import probe_media
from ..convert.plan import unique_output_path
from ..convert.runner import ConversionCancelled, remove_quietly, run_ffmpeg
from ..download.ffmpeg import FFMPEG_EXECUTABLE_NAME, FFPROBE_EXECUTABLE_NAME
from ..i18n import _
from ..log import get_logger
from ..process_control import CancelToken
from .capabilities import has_rubberband
from .effects import EFFECT_PITCH, EFFECT_SPEED, EffectSnapshot, effective_selection
from .filters import build_filter_graph, replaygain_gain_db
from .naming import output_stem, title_with_suffix
from .plan import build_save_copy_command, first_audio_stream, output_extension


_logger = get_logger(__name__)

__all__ = ["ConversionCancelled", "run_save_copy"]


def run_save_copy(
    source_path,
    output_directory,
    snapshot: EffectSnapshot,
    selected,
    *,
    ffmpeg_directory,
    title=None,
    progress_callback=None,
    cancel_token: CancelToken | None = None,
) -> str:
    """Grava a cópia de *source_path* com os efeitos escolhidos e devolve o caminho dela.

    *title* vira a tag de título; sem ele, o título da origem ganha o sufixo
    dos efeitos (e um arquivo sem título continua sem). O original nunca é
    alterado, e nada fica pela metade se der erro ou for cancelado
    (``ConversionCancelled``).
    """
    chosen = effective_selection(snapshot, selected)
    if not chosen:
        raise RuntimeError(_("Escolha pelo menos um efeito para aplicar na cópia."))

    ffmpeg_path = Path(ffmpeg_directory) / FFMPEG_EXECUTABLE_NAME
    ffprobe_path = Path(ffmpeg_directory) / FFPROBE_EXECUTABLE_NAME
    source = Path(source_path)
    if not source.is_file():
        raise RuntimeError(_("O arquivo de origem não foi encontrado."))

    if (EFFECT_PITCH in chosen or EFFECT_SPEED in chosen) and not has_rubberband(ffmpeg_path):
        raise RuntimeError(
            _(
                "O FFmpeg instalado não consegue mudar o tom nem a velocidade. "
                "Instale o FFmpeg de novo pelo KeyTune e tente outra vez."
            )
        )

    info = probe_media(ffprobe_path, source)
    first_audio_stream(info)
    replaygain_db = replaygain_gain_db(info, snapshot.replaygain_mode)
    if not build_filter_graph(snapshot, chosen, replaygain_db=replaygain_db):
        raise RuntimeError(_("Os efeitos escolhidos não mudam o som deste arquivo."))

    raw_directory = str(output_directory or "").strip() or str(source.parent)
    try:
        directory = Path(raw_directory).expanduser()
        directory.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        raise RuntimeError(_("Não foi possível usar a pasta de destino escolhida.")) from exc

    output_path = unique_output_path(
        directory,
        output_stem(source, snapshot, chosen),
        output_extension(source, info),
    )
    if title is None:
        title = title_with_suffix(info.tag("title"), snapshot, chosen)

    command = build_save_copy_command(ffmpeg_path, source, info, snapshot, chosen, output_path, title=title)
    # O progresso conta o tempo da cópia, que encolhe ou estica com a velocidade.
    duration = info.duration_seconds
    if EFFECT_SPEED in chosen and snapshot.speed > 0:
        duration /= float(snapshot.speed)
    _logger.info("Saving a copy with effects (%s) to %s", ",".join(chosen), output_path.suffix)
    try:
        run_ffmpeg(command, duration, progress_callback, cancel_token)
    except BaseException:
        # Nunca deixa um arquivo pela metade para trás.
        remove_quietly(output_path)
        raise
    return str(output_path)
