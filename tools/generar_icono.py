"""Dibuja el icono de la app de escritorio de Rutiva en los colores de marca
(rojo y negro) y regenera los .png / .ico que usan Tauri y el instalador.

Mismo diseno que el icono anterior (camion de carga con codigo en la caja),
dibujado a 1024 px y reducido con antialias.

Uso:  python3 tools/generar_icono.py   (requiere Pillow)
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "desktop" / "src-tauri" / "icons"
BUILD = ROOT / "desktop" / "build"

S = 1024
RED_TOP = (236, 34, 48)
RED_BOTTOM = (160, 12, 24)
BLACK = (17, 17, 17)
WHITE = (255, 255, 255)
GRAY = (214, 214, 214)
AMBER = (255, 196, 46)


def draw_icon() -> Image.Image:
    # fondo: cuadrado redondeado con degradado rojo
    grad = Image.new("RGB", (S, S))
    gd = ImageDraw.Draw(grad)
    for y in range(S):
        t = y / (S - 1)
        gd.line([(0, y), (S, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(RED_TOP, RED_BOTTOM)))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=230, fill=255)
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)

    # sombra suave bajo el camion
    sh = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(sh).ellipse([170, 640, 900, 740], fill=(0, 0, 0, 120))
    sh = sh.filter(ImageFilter.GaussianBlur(28))
    img = Image.alpha_composite(img, Image.composite(sh, Image.new("RGBA", (S, S)), mask))

    d = ImageDraw.Draw(img)
    # caja de carga
    d.rounded_rectangle([140, 312, 620, 650], radius=22, fill=WHITE)
    # franja negra de la caja
    d.rectangle([140, 560, 620, 604], fill=BLACK)
    # union caja-cabina
    d.rectangle([616, 420, 636, 650], fill=GRAY)
    # cabina
    d.rounded_rectangle([632, 410, 884, 650], radius=30, fill=WHITE)
    # ventana
    d.rounded_rectangle([676, 448, 860, 532], radius=20, fill=BLACK)
    # faro
    d.rounded_rectangle([852, 562, 884, 600], radius=8, fill=AMBER)

    # codigo (cuadricula 3x3) en la caja
    x0, y0, size = 228, 372, 140
    d.rounded_rectangle([x0, y0, x0 + size, y0 + size], radius=18, fill=BLACK)
    cell, gap = 22, (size - 3 * 22) / 4
    for r in range(3):
        for c in range(3):
            if (r, c) == (1, 1):
                continue
            cx = x0 + gap + c * (cell + gap)
            cy = y0 + gap + r * (cell + gap)
            d.rounded_rectangle([cx, cy, cx + cell, cy + cell], radius=5, fill=WHITE)

    # ruedas
    for wx in (290, 760):
        d.ellipse([wx - 84, 566, wx + 84, 734], fill=BLACK)
        d.ellipse([wx - 34, 616, wx + 34, 684], fill=WHITE)
    return img


def main():
    icon = draw_icon().resize((256, 256), Image.LANCZOS)
    BUILD.mkdir(parents=True, exist_ok=True)
    for p in (ICONS / "icon.png", ICONS / "32x32.png", ICONS / "128x128.png", BUILD / "icon.png"):
        icon.save(p)
    big = draw_icon()
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    for p in (ICONS / "icon.ico", BUILD / "icon.ico"):
        big.save(p, format="ICO", sizes=sizes)
    print("Icono generado en", ICONS, "y", BUILD)


if __name__ == "__main__":
    main()
