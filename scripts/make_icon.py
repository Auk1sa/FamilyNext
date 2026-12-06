# -*- coding: utf-8 -*-
"""Generate the Family Next Windows icon."""
import argparse
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUTPUT = ROOT / "build" / "app.ico"

BG_TOP = (16, 49, 74)
BG_BOTTOM = (7, 20, 30)
FG = (76, 194, 255)
SIZES = [256, 128, 64, 48, 40, 32, 24, 20, 16]


def find_font():
    for name in ("seguibl.ttf", "segoeuib.ttf", "arialbd.ttf", "arial.ttf"):
        try:
            ImageFont.truetype(name, 10)
            return name
        except Exception:
            continue
    return None


def render(size):
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    gradient = Image.new("RGB", (1, size))
    for y in range(size):
        ratio = y / max(1, size - 1)
        gradient.putpixel(
            (0, y),
            tuple(
                int(BG_TOP[index] + (BG_BOTTOM[index] - BG_TOP[index]) * ratio)
                for index in range(3)
            ),
        )
    gradient = gradient.resize((size, size))

    radius = int(round(size * 0.225))
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [0, 0, size - 1, size - 1], radius=radius, fill=255
    )
    image.paste(gradient, (0, 0), mask)

    font_name = find_font()
    if not font_name:
        ImageDraw.Draw(image).rectangle(
            [size * 0.3, size * 0.35, size * 0.7, size * 0.65], fill=FG
        )
        return image

    target_width = size * (0.56 if size <= 24 else 0.58)
    best = None
    for pixels in range(max(6, int(size * 0.30)), int(size * 0.75)):
        font = ImageFont.truetype(font_name, pixels)
        box = font.getbbox("FN")
        width = box[2] - box[0]
        if width <= target_width:
            best = (font, box, width)
        else:
            break
    if best is None:
        pixels = max(6, int(size * 0.4))
        best = (ImageFont.truetype(font_name, pixels), (0, 0, 0, 0), 0)
    font, _, _ = best

    draw = ImageDraw.Draw(image)
    kerning = max(1.0, size * 0.04) if size <= 24 else -size * 0.015
    f_box = font.getbbox("F")
    n_box = font.getbbox("N")
    f_width = f_box[2] - f_box[0]
    n_width = n_box[2] - n_box[0]
    total_width = f_width + kerning + n_width
    x = (size - total_width) / 2
    ascent, descent = font.getmetrics()
    y = (size - (ascent + descent)) / 2

    draw.text((x - f_box[0], y), "F", font=font, fill=FG)
    draw.text((x + f_width + kerning - n_box[0], y), "N", font=font, fill=FG)
    return image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    args = parser.parse_args()
    output = args.output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)

    frames = [render(size) for size in SIZES]
    frames[0].save(
        output,
        format="ICO",
        sizes=[(size, size) for size in SIZES],
        append_images=frames[1:],
    )
    print(f"[icon] -> {output} ({output.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
