"""Genera las imagenes BMP del asistente de instalacion (NSIS) de Rutiva.

  - sidebar.bmp (164x314): panel lateral de las paginas Bienvenida / Finalizar.
  - header.bmp  (150x57):  cabecera de las paginas intermedias.

Uso:  python3 tools/generar_imagenes_instalador.py
Salida: desktop/src-tauri/windows/{sidebar,header}.bmp
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "desktop" / "src-tauri" / "icons" / "icon.png"
OUT = ROOT / "desktop" / "src-tauri" / "windows"

BLUE_TOP = (47, 107, 255)
BLUE_BOTTOM = (18, 52, 170)


def font(size, bold=True):
    names = ["DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf"]
    for n in names:
        for base in ("/usr/share/fonts/truetype/dejavu/", "C:/Windows/Fonts/"):
            try:
                return ImageFont.truetype(base + n, size)
            except OSError:
                pass
    return ImageFont.load_default()


def centered(draw, y, text, f, fill, width):
    w = draw.textlength(text, font=f)
    draw.text(((width - w) / 2, y), text, font=f, fill=fill)


def sidebar():
    w, h = 164, 314
    img = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(img)
    for y in range(h):
        t = y / (h - 1)
        c = tuple(round(a + (b - a) * t) for a, b in zip(BLUE_TOP, BLUE_BOTTOM))
        d.line([(0, y), (w, y)], fill=c)

    icon = Image.open(ICON).convert("RGBA").resize((104, 104), Image.LANCZOS)
    img.paste(icon, ((w - 104) // 2, 62), icon)

    centered(d, 182, "Rutiva", font(26), (255, 255, 255), w)
    centered(d, 216, "Rastreo de carga", font(12, bold=False), (215, 226, 255), w)
    d.line([(52, 246), (112, 246)], fill=(140, 170, 255), width=2)
    img.save(OUT / "sidebar.bmp", "BMP")


def header():
    w, h = 150, 57
    img = Image.new("RGB", (w, h), (255, 255, 255))
    d = ImageDraw.Draw(img)
    icon = Image.open(ICON).convert("RGBA").resize((40, 40), Image.LANCZOS)
    img.paste(icon, (w - 40 - 8, (h - 40) // 2), icon)
    f = font(16)
    tw = d.textlength("Rutiva", font=f)
    d.text((w - 40 - 16 - tw, 18), "Rutiva", font=f, fill=BLUE_BOTTOM)
    img.save(OUT / "header.bmp", "BMP")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    sidebar()
    header()
    print("Imagenes generadas en", OUT)
