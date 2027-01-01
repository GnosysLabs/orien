"""Draws a post's picture: the ORIEN wordmark and a short line over one of
our own deep-space photos, 1600 x 900, the way brand/x-posts/images/make.py
draws them in Chrome. The photos take turns, each turned or mirrored by
chance, so none comes back the same soon."""

import io
import random
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageOps

WIDE, HIGH = 1600, 900


def photo(folder, used):
    """One of the photos used longest ago, and the list of used ones, newest last."""
    names = sorted(f.name for f in Path(folder).glob("*.jpg"))
    if not names:
        raise OSError(f"there are no photos in {folder}")
    used = [n for n in used if n in names]
    waiting = [n for n in names if n not in used] or used[: max(1, len(used) // 3)]
    name = random.choice(waiting)
    back = Image.open(Path(folder) / name).convert("RGB")
    back = random.choice([lambda p: p, ImageOps.mirror, ImageOps.flip])(back)
    return back, [n for n in used if n != name] + [name]


def compose(back, headline, assets):
    """Puts the wordmark and the line on a photo."""
    scale = max(WIDE / back.width, HIGH / back.height)
    back = back.resize((round(back.width * scale), round(back.height * scale)), Image.Resampling.LANCZOS)
    left, top = (back.width - WIDE) // 2, (back.height - HIGH) // 2
    back = back.crop((left, top, left + WIDE, top + HIGH))
    # Darker towards the bottom, as the earlier cards are.
    shade = Image.linear_gradient("L").resize((WIDE, HIGH)).point(lambda v: round(255 * (0.27 + 0.2 * v / 255)))
    back.paste((11, 11, 15), (0, 0), shade)

    logo = Image.open(Path(assets) / "logo.png").convert("RGBA")
    lines = "\n".join(line.strip() for line in headline.split("\n") if line.strip())
    size = 104
    brush = ImageDraw.Draw(back)
    while True:
        font = ImageFont.truetype(str(Path(assets) / "Geist-Bold.ttf"), size)
        box = brush.multiline_textbbox((0, 0), lines, font=font, align="center", spacing=size * 0.1)
        if box[2] - box[0] <= 1300 or size <= 60:
            break
        size -= 4
    at = ((WIDE - (box[2] - box[0])) / 2 - box[0], (HIGH - (box[3] - box[1])) / 2 - box[1] + 20)

    shadow = Image.new("L", (WIDE, HIGH), 0)
    ImageDraw.Draw(shadow).multiline_text((at[0], at[1] + 3), lines, font=font, fill=255, align="center", spacing=size * 0.1)
    wide_shadow = shadow.filter(ImageFilter.GaussianBlur(14)).point(lambda v: min(255, round(v * 1.1)))
    back.paste((0, 0, 0), (0, 0), wide_shadow)
    back.paste((0, 0, 0), (0, 0), shadow.filter(ImageFilter.GaussianBlur(2)).point(lambda v: v // 2))
    brush.multiline_text(at, lines, font=font, fill=(244, 244, 248), align="center", spacing=size * 0.1)
    back.paste(logo, ((WIDE - logo.width) // 2, 74), logo)
    out = io.BytesIO()
    back.save(out, "JPEG", quality=92)
    return out.getvalue()


def draw(headline, folder, assets, used):
    """The finished picture, and the list of used photos with this one added."""
    back, used = photo(folder, used)
    return compose(back, headline, assets), used
