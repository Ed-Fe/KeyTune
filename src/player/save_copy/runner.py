"""Gravação da cópia com os efeitos pelo FFmpeg, com progresso e cancelamento."""

from __future__ import annotations

from pathlib import Path
import subprocess
import tempfile

from ..convert.probe import measure_stream_bit_rate, probe_media
from ..convert.runner import ConversionCancelled, run_ffmpeg
from ..download.ffmpeg import FFMPEG_EXECUTABLE_NAME, FFPROBE_EXECUTABLE_NAME
from ..equalizer.effects import build_mpv_effect_filter, effect_labels, normalize_effect
from ..i18n import _
from ..log import get_logger
from ..process_control import CancelToken, run_cancellable
from .capabilities import has_afir_irnorm, has_rubberband
from .effects import EFFECT_PITCH, EFFECT_SPECIAL, EFFECT_SPEED, EffectSnapshot, effective_selection
from .filters import applied_effects, replaygain_gain_db
from .naming import output_file_name, title_with_suffix
from .ogg_cover import OGG_COVER_EXTENSIONS, copy_ogg_pictures
from .output_file import claim_final_name, create_part_file, remove_part_file
from .plan import (
    build_save_copy_command,
    cover_attachment_for,
    extract_cover_bytes_command,
    first_audio_stream,
    matroska_cover_stream,
    needs_measured_bit_rate,
    output_extension,
)


_logger = get_logger(__name__)

_COVER_TIMEOUT_SECONDS = 60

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
    alterado, nenhum arquivo que já existe é sobrescrito ou apagado, e nada
    fica pela metade se der erro ou for cancelado (``ConversionCancelled``):
    a cópia é gravada num temporário que só no fim ganha o nome.
    """
    chosen = effective_selection(snapshot, selected)
    if not chosen:
        raise RuntimeError(_("Escolha pelo menos um efeito para aplicar na cópia."))

    ffmpeg_path = Path(ffmpeg_directory) / FFMPEG_EXECUTABLE_NAME
    ffprobe_path = Path(ffmpeg_directory) / FFPROBE_EXECUTABLE_NAME
    source = Path(source_path)
    if not source.is_file():
        raise RuntimeError(_("O arquivo de origem não foi encontrado."))

    _check_ffmpeg_capabilities(ffmpeg_path, snapshot, chosen)

    info = probe_media(ffprobe_path, source)
    _raise_if_cancelled(cancel_token)
    first_audio_stream(info)
    replaygain_db = replaygain_gain_db(info, snapshot.replaygain_mode)
    # Daqui em diante só contam os efeitos que entram mesmo no filtro: o
    # ReplayGain sai se o arquivo não tem um ganho que dê para usar.
    chosen = applied_effects(snapshot, chosen, replaygain_db=replaygain_db)
    if not chosen:
        raise RuntimeError(_("Os efeitos escolhidos não mudam o som deste arquivo."))

    raw_directory = str(output_directory or "").strip() or str(source.parent)
    try:
        directory = Path(raw_directory).expanduser()
        directory.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        raise RuntimeError(_("Não foi possível usar a pasta de destino escolhida.")) from exc

    extension = output_extension(source, info)
    if title is None:
        title = title_with_suffix(info.tag("title"), snapshot, chosen)
    measured_bit_rate = 0
    if needs_measured_bit_rate(info, extension):
        measured_bit_rate = measure_stream_bit_rate(
            ffprobe_path,
            source,
            first_audio_stream(info).index,
            info.duration_seconds,
            cancel_token=cancel_token,
        )
        _raise_if_cancelled(cancel_token)

    # O progresso conta o tempo da cópia, que encolhe ou estica com a velocidade.
    duration = info.duration_seconds
    if EFFECT_SPEED in chosen and snapshot.speed > 0:
        duration /= float(snapshot.speed)

    part_path = None
    try:
        with tempfile.TemporaryDirectory(prefix="keytune-save-copy-") as work_dir:
            cover_attachment = _extract_matroska_cover(ffmpeg_path, source, info, extension, work_dir, cancel_token)
            # O temporário só nasce agora: cancelar antes disso não deixa nada na pasta.
            _raise_if_cancelled(cancel_token)
            try:
                part_path = create_part_file(directory, extension)
            except OSError as exc:
                raise RuntimeError(_("Não foi possível usar a pasta de destino escolhida.")) from exc
            command = build_save_copy_command(
                ffmpeg_path,
                source,
                info,
                snapshot,
                chosen,
                part_path,
                title=title,
                measured_bit_rate=measured_bit_rate,
                cover_attachment=cover_attachment,
            )
            _logger.info("Saving a copy with effects (%s) to .%s", ",".join(chosen), extension)
            run_ffmpeg(command, duration, progress_callback, cancel_token)
        if extension in OGG_COVER_EXTENSIONS and info.cover_streams:
            copy_ogg_pictures(source, part_path)
        _raise_if_cancelled(cancel_token)
        output_path = claim_final_name(
            part_path,
            directory,
            lambda counter: output_file_name(source, snapshot, chosen, extension, counter=counter),
        )
    except BaseException:
        # Só o temporário é nosso: nada pela metade fica para trás.
        if part_path is not None:
            remove_part_file(part_path)
        raise
    return str(output_path)


def _raise_if_cancelled(cancel_token: CancelToken | None) -> None:
    if cancel_token is not None and cancel_token.cancelled:
        raise ConversionCancelled(_("Conversão cancelada."))


def _extract_matroska_cover(ffmpeg_path, source, info, extension, work_dir, cancel_token=None):
    """A capa do Matroska copiada para *work_dir*, para virar anexo; None sem ela.

    O FFmpeg lê o anexo da capa como uma imagem, que copiada viraria uma faixa
    de vídeo; por isso ela é extraída e anexada de novo. Se falhar, a cópia
    sai sem a capa. Cancelar o *cancel_token* mata o FFmpeg na hora.
    """
    stream = matroska_cover_stream(info, extension)
    if stream is None:
        return None
    attachment = cover_attachment_for(stream, Path(work_dir) / "cover")
    try:
        completed = run_cancellable(
            extract_cover_bytes_command(ffmpeg_path, source, stream, attachment.path),
            timeout=_COVER_TIMEOUT_SECONDS,
            cancel_token=cancel_token,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if completed.returncode != 0 or not Path(attachment.path).is_file() or not Path(attachment.path).stat().st_size:
        return None
    return attachment


def _check_ffmpeg_capabilities(ffmpeg_path: Path, snapshot: EffectSnapshot, chosen) -> None:
    """Explica antes de começar o que este FFmpeg não sabe fazer.

    O FFmpeg que o KeyTune instala (a build completa recomendada pelo yt-dlp)
    tem tudo; o que falta só acontece com um FFmpeg do sistema, e reinstalar
    pelo KeyTune não o troca. Por isso a mensagem aponta a pasta dele.
    """
    folder = str(ffmpeg_path.parent)
    if (EFFECT_PITCH in chosen or EFFECT_SPEED in chosen) and not has_rubberband(ffmpeg_path):
        raise RuntimeError(
            _(
                "O FFmpeg encontrado em {folder} não tem o filtro rubberband, que muda o tom e a velocidade. "
                "Troque-o por uma versão completa do FFmpeg e tente outra vez."
            ).format(folder=folder)
        )
    if (
        EFFECT_SPECIAL in chosen
        and "irnorm=" in build_mpv_effect_filter(snapshot.special_effect)
        and not has_afir_irnorm(ffmpeg_path)
    ):
        raise RuntimeError(
            _(
                "O FFmpeg encontrado em {folder} é antigo demais para o efeito {effect}, que precisa do FFmpeg 7 "
                "ou mais novo. Atualize-o e tente outra vez."
            ).format(folder=folder, effect=effect_labels()[normalize_effect(snapshot.special_effect)])
        )
