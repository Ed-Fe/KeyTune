"""Virtualização fixa dos canais do filme para fones de ouvido."""

from .room import room_impulse_filters

_SAMPLE_RATE = 48000
_ROOM_SECONDS = 0.55
_ROOM_ONSET = 0.018


def build_cinema_graph():
    # O pan trata canais ausentes como silêncio. Em estéreo, o centro
    # fantasma continua na frente; em mono, o canal central vai aos dois ouvidos.
    parts = [
        f"aformat=sample_rates={_SAMPLE_RATE}:sample_fmts=fltp,"
        "asplit=6[screen][front][sides][rear][cross][room]",
        "[screen]pan=stereo|FL=0.79*FL+0.72*FC+0.40*LFE"
        "|FR=0.79*FR+0.72*FC+0.40*LFE[direct]",
        # A orelha oposta recebe a caixa frontal um pouco mais tarde.
        "[front]pan=stereo|FL=0.14*FR|FR=0.14*FL,"
        "lowpass=f=2200,adelay=0.30:all=1[front_far]",
        "[sides]pan=stereo|FL=0.80*SL|FR=0.80*SR,lowpass=f=7500[side_near]",
        "[rear]pan=stereo|FL=0.77*BL+0.42*BC|FR=0.77*BR+0.42*BC,"
        "lowpass=f=3900,adelay=2:all=1[rear_near]",
        "[cross]pan=stereo|FL=0.24*SR+0.29*BR+0.12*BC"
        "|FR=0.24*SL+0.29*BL+0.12*BC,lowpass=f=1700,"
        "adelay=0.65:all=1[surround_far]",
        # A diferença entre os frontais alimenta mais a sala que o centro.
        # Voz igual nos dois canais entra só com a diferença dos coeficientes.
        "[room]pan=stereo|FL=0.46*FL-0.38*FR+0.08*FC+0.38*SL+0.42*BL+0.18*BC"
        "|FR=0.46*FR-0.38*FL+0.08*FC+0.38*SR+0.42*BR+0.18*BC,"
        "highpass=f=170,adelay=8|12[room_send]",
    ]
    for ear in ("l", "r"):
        parts.extend(room_impulse_filters(ear, _SAMPLE_RATE, _ROOM_SECONDS, _ROOM_ONSET))
    parts.extend((
        "[irl][irr]join=inputs=2:channel_layout=stereo:map=0.0-FL|1.0-FR[room_ir]",
        "[room_send][room_ir]afir=irnorm=2:irlink=0:minp=512:maxp=8192,"
        "volume=0.65[reflections]",
        "[direct][front_far][side_near][rear_near][surround_far][reflections]"
        "amix=inputs=6:duration=first:normalize=0,"
        "alimiter=limit=0.95:attack=3:release=60:level=0:latency=1",
    ))
    return ";".join(parts)
