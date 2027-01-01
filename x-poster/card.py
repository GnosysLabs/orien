"""Draws a post's picture: the ORIEN wordmark and a short line over a fresh
deep-space photo, 1600 x 900, the way brand/x-posts/images/make.py draws
them in Chrome. The photo is made new for each post with WaveSpeed; when
that fails, one of the earlier photos is used, so a post is never held up
by its picture."""

import io
import json
import random
import time
import urllib.request
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

WIDE, HIGH = 1600, 900
API = "https://api.wavespeed.ai/api/v3"
MODEL = "black-forest-labs/flux-3/text-to-image"
KEEP = 60  # earlier photos kept for the times WaveSpeed can't be reached

SUBJECTS = [
    "an emission nebula with towering pillars of dust", "a grand spiral galaxy seen at an angle", "a dark nebula drifting before a dense star field",
    "the glowing ring of a planetary nebula", "two galaxies passing close to each other", "a young star cluster wrapped in thin gas",
    "a reflection nebula around bright young stars", "the veil of an old supernova remnant", "the band of a galaxy rising through dust lanes",
    "a cavern of glowing gas carved by stellar winds", "an edge-on galaxy with a dark dust lane", "a globular cluster, dense and sparkling",
    "a crescent of a distant planet lit from behind, with its thin atmosphere", "wisps of hydrogen like smoke across a star field",
]
COLOURS = [
    "teal and amber", "deep crimson and violet", "ice blue and silver", "emerald and gold", "rose and indigo", "copper and turquoise",
    "soft lavender and peach", "midnight blue with warm orange cores", "magenta and cyan, muted", "honey gold and charcoal",
]


def call(url, key, body=None):
    request = urllib.request.Request(url, data=json.dumps(body).encode() if body else None)
    request.add_header("Authorization", "Bearer " + key)
    request.add_header("Content-Type", "application/json")
    with urllib.request.urlopen(request, timeout=60) as answer:
        reply = json.load(answer)
    return reply.get("data", reply)


def fresh_photo(key):
    """A new photo. It is asked for once: a second try would be billed too."""
    prompt = (
        f"Deep space photograph from a large telescope: {random.choice(SUBJECTS)}, in {random.choice(COLOURS)}. "
        "Dark, rich and detailed, thousands of fine stars, calm darker area in the middle. No text, no letters, no logo, no people, no spacecraft."
    )
    task = call(f"{API}/{MODEL}", key, {"prompt": prompt, "aspect_ratio": "16:9", "resolution": "2k", "output_format": "jpeg"})
    poll = (task.get("urls") or {}).get("get") or f"{API}/predictions/{task['id']}/result"
    for _ in range(90):
        time.sleep(2)
        task = call(poll, key)
        if task.get("status") == "completed":
            with urllib.request.urlopen(task["outputs"][0], timeout=120) as picture:
                return picture.read()
        if task.get("status") in ("failed", "cancelled", "timeout", "deleted"):
            raise OSError(f"WaveSpeed: {task.get('status')}")
    raise OSError("WaveSpeed took more than three minutes")


def photo(key_file, folder):
    """A photo, and whether a model made it."""
    folder.mkdir(parents=True, exist_ok=True)
    try:
        data = fresh_photo(key_file.read_text().strip())
        made = Image.open(io.BytesIO(data)).convert("RGB")
        (folder / f"{int(time.time())}.jpg").write_bytes(data)
        for old in sorted(folder.glob("*.jpg"))[:-KEEP]:
            old.unlink()
        return made, True
    except (OSError, ValueError, KeyError) as error:
        print("  no new photo, using an earlier one:", error, flush=True)
    had = sorted(folder.glob("*.jpg"))
    if had:
        return Image.open(random.choice(had[: max(1, len(had) // 2)])).convert("RGB"), True
    return Image.new("RGB", (WIDE, HIGH), (18, 16, 32)), False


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


def draw(headline, key_file, folder, assets):
    """The finished picture, and whether a model made its photo."""
    back, made = photo(Path(key_file), Path(folder))
    return compose(back, headline, assets), made
