"""Respostas de impulso sintéticas para os efeitos de sala."""

# Reflexões difusas independentes em cada ouvido. Os agudos somem primeiro.
# (filtro, decaimento, ganho, sementes esquerda e direita)
ROOM_BANDS = (
    ("highpass=f=150,lowpass=f=2500", 7.5, 1.0, (11, 23)),
    ("highpass=f=2500,lowpass=f=9000", 14.0, 0.5, (37, 41)),
)


def room_impulse_filters(ear, sample_rate, duration, onset):
    parts = []
    for index, (tone, decay, gain, seeds) in enumerate(ROOM_BANDS):
        envelope = f"{gain}*exp(-{decay}*t)*min(1,t/{onset})"
        parts.append(
            f"anoisesrc=r={sample_rate}:d={duration}:c=white:seed={seeds[ear == 'r']},"
            f"{tone},aeval='val(0)*{envelope}':c=same[n{ear}{index}]"
        )
    parts.append(
        "".join(f"[n{ear}{index}]" for index in range(len(ROOM_BANDS)))
        + f"amix=inputs={len(ROOM_BANDS)}:normalize=0,aformat=sample_fmts=fltp:channel_layouts=mono[ir{ear}]"
    )
    return parts
