"""Genera las imagenes BMP del asistente de instalacion (NSIS) de Rutiva,
con los colores de marca (rojo y negro).

  - sidebar.bmp (164x314): panel lateral de las paginas Bienvenida / Finalizar.
  - header.bmp  (150x57):  cabecera de las paginas intermedias.

Uso:  python3 tools/generar_imagenes_instalador.py
      (ejecutar antes tools/generar_icono.py si cambia el icono)
Salida: desktop/src-tauri/windows/{sidebar,header}.bmp
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "desktop" / "src-tauri" / "icons" / "icon.png"
OUT = ROOT / "desktop" / "src-tauri" / "windows"

RED = (220, 25, 40)
BLACK_TOP = (28, 28, 28)
BLACK_BOTTOM = (6, 6, 6)
INK = (17, 17, 17)


def font(size, bold=True):
    name = "DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf"
    for base in ("/usr/share/fonts/truetype/dejavu/", "C:/Windows/Fonts/"):
        try:
            return ImageFont.truetype(base + name, size)
        except OSError:
            pass
    return ImageFont.load_default()


def wordmark(d, x, y, f, first_color):
    """Escribe "Ru" + "tiva" (en rojo) empezando en x."""
    d.text((x, y), "Ru", font=f, fill=first_color)
    d.text((x + d.textlength("Ru", font=f), y), "tiva", font=f, fill=RED)


def sidebar():
    w, h = 164, 314
    img = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(img)
    for y in range(h):
        t = y / (h - 1)
        d.line([(0, y), (w, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(BLACK_TOP, BLACK_BOTTOM)))
    d.rectangle([0, 0, w, 5], fill=RED)

    icon = Image.open(ICON).convert("RGBA").resize((104, 104), Image.LANCZOS)
    img.paste(icon, ((w - 104) // 2, 62), icon)

    f = font(26)
    tw = d.textlength("Rutiva", font=f)
    wordmark(d, (w - tw) / 2, 182, f, (255, 255, 255))
    sub = "Rastreo de carga"
    fs = font(12, bold=False)
    d.text(((w - d.textlength(sub, font=fs)) / 2, 216), sub, font=fs, fill=(190, 190, 190))
    d.line([(52, 246), (112, 246)], fill=RED, width=2)
    img.save(OUT / "sidebar.bmp", "BMP")


def header():
    w, h = 150, 57
    img = Image.new("RGB", (w, h), (255, 255, 255))
    d = ImageDraw.Draw(img)
    icon = Image.open(ICON).convert("RGBA").resize((40, 40), Image.LANCZOS)
    img.paste(icon, (w - 40 - 8, (h - 40) // 2), icon)
    f = font(16)
    tw = d.textlength("Rutiva", font=f)
    wordmark(d, w - 40 - 16 - tw, 18, f, INK)
    img.save(OUT / "header.bmp", "BMP")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    sidebar()
    header()
    print("Imagenes generadas en", OUT)
