"""Gera crates/keytune/assets/keytune.ico (e os keytune-N.rgba da janela e da bandeja): a nota musical do aplicativo do Android
(fundo #1F4E8C, nota branca) em vários tamanhos.

Uso: python -I rust/tools/make_icon.py
Só é preciso rodar de novo para mudar o desenho; o .ico gerado fica no repositório.
"""

from pathlib import Path

from PIL import Image, ImageDraw

BACKGROUND = (0x1F, 0x4E, 0x8C, 255)
NOTE = (255, 255, 255, 255)
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
# Os que o programa desenha sozinho (janela e bandeja): RGBA cru, sem precisar ler o .ico.
RAW_SIZES = (16, 24, 32, 48)
OUTPUT = Path(__file__).resolve().parents[1] / "crates" / "keytune" / "assets" / "keytune.ico"
SUPERSAMPLE = 8


def draw(size: int) -> Image.Image:
    """Um quadrado arredondado com a nota (o desenho "music_note" de 24x24, caixa x 6..18, y 3..21)."""
    big = size * SUPERSAMPLE
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    canvas = ImageDraw.Draw(image)
    canvas.rounded_rectangle((0, 0, big - 1, big - 1), radius=big * 0.22, fill=BACKGROUND)
    scale = big * 0.62 / 18  # a nota ocupa 62% da altura
    left, top = (big - 12 * scale) / 2, (big - 18 * scale) / 2

    def at(x: float, y: float) -> tuple[float, float]:
        return left + (x - 6) * scale, top + (y - 3) * scale

    canvas.rectangle((*at(12, 3), *at(14, 17)), fill=NOTE)  # a haste
    canvas.rectangle((*at(14, 3), *at(18, 7)), fill=NOTE)  # a bandeira
    canvas.ellipse((*at(6, 13), *at(14, 21)), fill=NOTE)  # a cabeça
    return image.resize((size, size), Image.LANCZOS)


def main() -> None:
    images = [draw(size) for size in SIZES]
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    images[-1].save(OUTPUT, format="ICO", sizes=[(size, size) for size in SIZES], append_images=images[:-1])
    print(f"{OUTPUT} ({OUTPUT.stat().st_size} bytes)")
    for image in images:
        if image.width in RAW_SIZES:
            raw = OUTPUT.with_name(f"keytune-{image.width}.rgba")
            raw.write_bytes(image.convert("RGBA").tobytes())
            print(f"{raw} ({raw.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
