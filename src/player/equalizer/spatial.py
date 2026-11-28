"""O Áudio 8D: a música dá voltas em torno da cabeça, por um modelo simples de HRTF.

Um modelo, e não uma HRTF medida: as três pistas que o ouvido usa no fone são
calculadas a partir do ângulo de cada canal, que gira com o tempo.

- Atraso entre os ouvidos (só nos graves e médios graves, onde ele conta).
- Sombra da cabeça: quanto mais agudo, menos chega ao ouvido do outro lado.
- Frente e trás: de trás, a orelha tampa os agudos e sobram os médios.

O ângulo 0 é a frente, e o sentido é o do relógio: direita, trás, esquerda.
"""

import math

ROTATION_HZ = 0.08  # uma volta a cada 12,5 s
# Os dois canais giram juntos, a 40 graus um do outro. Mais longe, a voz (igual nos
# dois) chegaria a cada ouvido em tempos diferentes o bastante para se cancelar.
_CHANNEL_ANGLE = math.radians(20)
_SAMPLE_RATE = 48000
# Os ganhos mudam a cada bloco (cerca de 11 ms), em passos pequenos demais para ouvir.
# Blocos e atrasos a menos são o que mais economiza processador.
_BLOCK = 512
# Amostras a 48 kHz que um ouvido adianta e o outro atrasa: 0,65 ms entre os dois,
# a largura de uma cabeça.
_MAX_DELAY = 15.5
_TAP_SPACING = 8
_TAPS = range(-2, 3)
_BASE_DELAY = 16

# O grave não gira: a cabeça quase não o barra e o ouvido não se guia por ele. Passa em
# estéreo, inteiro; girando, perdia força de lado e nas músicas de grave aberto.
_BASS_LIMIT = 160
_HEADROOM_DB = 6
# (limite superior em Hz, dB da sombra da cabeça, dB de frente contra trás). Só a
# primeira faixa tem o atraso: com a divisa mais alta, as duas se desencontrariam
# tanto no ouvido oposto que se cancelariam.
_BANDS = (
    (750, 1.5, 0.0),
    (2600, 4.5, -1.5),
    (6500, 7.0, 4.5),
    (None, 9.5, 5.0),
)
# Os dois canais somados em cada ouvido rendem menos quando são diferentes entre si;
# os médios graves compensam parte disso.
_LOW_MAKEUP_DB = 1.5
_SHADOW_BALANCE = 0.6
_FRONT_BALANCE = 0.4
_DB = math.log(10) / 20
# A sala, com mais volume quando a música está atrás (mais longe) e um pouco mais na
# parede do lado oposto a ela.
_ROOM_LEVEL, _ROOM_REAR, _ROOM_OPPOSITE = 0.5, 0.3, 0.15
# A resposta da sala é ruído que se apaga: milhares de reflexões irregulares, como as
# de verdade. Poucas repetições exatas (aecho) soavam metálicas. Os graves duram mais
# que os agudos, e cada ouvido tem o próprio ruído.
# (filtro, velocidade com que se apaga, nível, sementes do ouvido esquerdo e do direito)
_ROOM_PARTS = (
    ("highpass=f=150,lowpass=f=2500", 7.5, 1.0, (11, 23)),
    ("highpass=f=2500,lowpass=f=9000", 14.0, 0.5, (37, 41)),
)
_ROOM_SECONDS = 0.9
_ROOM_ONSET_SECONDS = 0.012  # as reflexões crescem aos poucos, sem um golpe no começo
_ROOM_PARTITION = 2048


def _angle(sign):
    # Ao abrir, o filtro ainda não sabe o tempo.
    return f"({2 * math.pi * ROTATION_HZ:.6f}*if(isnan(t),0,t){sign * _CHANNEL_ANGLE:+.6f})"


def _ear_gain(side, shadow_db, front_db, angle):
    """Ganho no ouvido *side* (-1 esquerdo, 1 direito) de uma fonte em *angle*."""
    # O quadrado do seno tira mais do lado oposto do que põe no lado da fonte, e o
    # desconto no cosseno tira mais brilho atrás do que põe na frente.
    return (
        f"exp({side * shadow_db * _DB:.5f}*sin({angle}){-_SHADOW_BALANCE * shadow_db * _DB:+.5f}*pow(sin({angle}),2)"
        f"{front_db * _DB:+.5f}*(cos({angle})-{_FRONT_BALANCE}))"
    )


def _volume(gain):
    return f"volume=volume='{gain}':eval=frame:precision=float"


def build_8d_graph():
    splits = " ".join(str(limit) for limit in (_BASS_LIMIT, *(limit for limit, _shadow, _front in _BANDS if limit)))
    parts = [
        f"aformat=sample_rates={_SAMPLE_RATE}:channel_layouts=stereo:sample_fmts=fltp,volume=-{_HEADROOM_DB}dB,"
        f"asetnsamples=n={_BLOCK}:p=0,asplit=2[direct][wet]",
        "[direct]channelsplit=channel_layout=stereo[s0][s1]",
    ]
    ears = {-1: [], 1: []}
    low_taps = [[] for _tap in _TAPS]
    for source, sign in enumerate((-1, 1)):
        angle = _angle(sign)
        parts.append(
            f"[s{source}]acrossover=split={splits}:order=4th[s{source}bass]"
            + "".join(f"[s{source}b{band}]" for band in range(len(_BANDS)))
        )
        parts.append(f"[s{source}bass]volume={_HEADROOM_DB}dB,adelay={_BASE_DELAY}S[bass{source}]")
        ears[sign].append(f"[bass{source}]")
        # Agudos: só o ganho de cada ouvido muda com o ângulo.
        for band, (_limit, shadow, front) in enumerate(_BANDS[1:], start=1):
            name = f"s{source}b{band}"
            parts.append(f"[{name}]adelay={_BASE_DELAY}S,asplit=2[{name}l][{name}r]")
            for side, letter in ((-1, "l"), (1, "r")):
                parts.append(f"[{name}{letter}]{_volume(_ear_gain(side, shadow, front, angle))}[{name}{letter}o]")
                ears[side].append(f"[{name}{letter}o]")
        # Graves: a fonte passa suavemente de um atraso ao vizinho.
        parts.append(f"[s{source}b0]asplit={len(_TAPS)}" + "".join(f"[s{source}t{i}]" for i in range(len(_TAPS))))
        for index, tap in enumerate(_TAPS):
            weight = f"max(0,1-abs({_MAX_DELAY / _TAP_SPACING:.5f}*sin({angle}){-tap:+d}))"
            parts.append(f"[s{source}t{index}]{_volume(weight)}[s{source}w{index}]")
            low_taps[index].append(f"[s{source}w{index}]")

    low_ears = {-1: [], 1: []}
    for index, tap in enumerate(_TAPS):
        shift = tap * _TAP_SPACING
        parts.append("".join(low_taps[index]) + f"amix=inputs=2:normalize=0,asplit=2[k{index}l][k{index}r]")
        for side, letter in ((-1, "l"), (1, "r")):
            parts.append(f"[k{index}{letter}]adelay={_BASE_DELAY - side * shift}S[k{index}{letter}o]")
            low_ears[side].append(f"[k{index}{letter}o]")
    _limit, shadow, front = _BANDS[0]
    for side, letter in ((-1, "l"), (1, "r")):
        parts.append(
            "".join(low_ears[side]) + f"amix=inputs={len(_TAPS)}:normalize=0,volume={_LOW_MAKEUP_DB}dB,"
            + _volume(_ear_gain(side, shadow, front, _angle(0))) + f"[low{letter}]"
        )
        ears[side].append(f"[low{letter}]")

    parts.append("[wet]pan=mono|c0=0.5*c0+0.5*c1,asplit=2[wl][wr]")
    for side, letter in ((-1, "l"), (1, "r")):
        angle = _angle(0)
        level = f"{_ROOM_LEVEL}*(1-{_ROOM_REAR}*cos({angle}){-side * _ROOM_OPPOSITE:+}*sin({angle}))"
        parts.append(f"[w{letter}]{_volume(level)}[v{letter}]")
        for index, (tone, decay, gain, seeds) in enumerate(_ROOM_PARTS):
            envelope = f"{gain}*exp(-{decay}*t)*min(1,t/{_ROOM_ONSET_SECONDS})"
            parts.append(
                f"anoisesrc=r={_SAMPLE_RATE}:d={_ROOM_SECONDS}:c=white:seed={seeds[side > 0]},"
                f"{tone},aeval='val(0)*{envelope}':c=same[n{letter}{index}]"
            )
        parts.append(
            "".join(f"[n{letter}{index}]" for index in range(len(_ROOM_PARTS)))
            + f"amix=inputs={len(_ROOM_PARTS)}:normalize=0,aformat=sample_fmts=fltp:channel_layouts=mono[ir{letter}]"
        )
        # irnorm=2: a resposta tem energia 1, e o nível da sala é só o de cima.
        parts.append(
            f"[v{letter}][ir{letter}]afir=dry=1:wet=1:irnorm=2:minp={_ROOM_PARTITION}:maxp=8192[room{letter}]"
        )
        ears[side].append(f"[room{letter}]")
    for side, letter in ((-1, "l"), (1, "r")):
        parts.append(
            "".join(ears[side]) + f"amix=inputs={len(ears[side])}:normalize=0,aformat=channel_layouts=mono[ear{letter}]"
        )
    parts.append(
        "[earl][earr]join=inputs=2:channel_layout=stereo,alimiter=limit=0.97:attack=5:release=50:level=disabled"
    )
    return ";".join(parts)
