"""Packs the mini apps kit for orien.network/developers/apps/: the AI skill
(for Claude Code, Codex and other agents) and the starter app (the demo
built into the wallet). Run after changing either, then deploy the site.

    python3 apps/wallet/miniapp-kit/publish.py
"""
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

kit = Path(__file__).resolve().parent
wallet = kit.parent
out = wallet.parent.parent / "web" / "public" / "developers" / "apps"
out.mkdir(parents=True, exist_ok=True)
# A fixed date, so the zips only change when what's in them does.
WHEN = (2026, 11, 30, 0, 0, 0)


def pack(target: Path, files: list[tuple[str, bytes]]) -> None:
    with ZipFile(target, "w", ZIP_DEFLATED) as z:
        for name, data in files:
            z.writestr(ZipInfo(name, date_time=WHEN), data, ZIP_DEFLATED)
    print(f"{target.relative_to(wallet.parent.parent)} ({target.stat().st_size:,} bytes)")


def folder(src: Path, prefix: str) -> list[tuple[str, bytes]]:
    return [(f"{prefix}/{p.relative_to(src).as_posix()}", p.read_bytes())
            for p in sorted(src.rglob("*")) if p.is_file() and not any(part.startswith(".") for part in p.relative_to(src).parts)]


SKILL_README = """Orien mini apps: the AI skill
=============================

Teaches an AI coding agent everything it needs to build, test and submit
Orien mini apps: the manifest, window.orien (payments in ORN and Rays,
Oriens, leaderboards),
checking payments on your server, controllers, Developer Mode and review.

Install it by copying the orien-mini-apps folder (the one with SKILL.md):

  Claude Code:  ~/.claude/skills/orien-mini-apps/
  Codex:        ~/.codex/skills/orien-mini-apps/
  Windows:      the same folders under C:\\Users\\<you>\\

On a Mac or Linux, from where you unzipped it:

  mkdir -p ~/.claude/skills ~/.codex/skills
  cp -R orien-mini-apps ~/.claude/skills/
  cp -R orien-mini-apps ~/.codex/skills/

Then start a new session and ask it to build an Orien mini app.
Other agents: give them SKILL.md to read.

The latest copy is always at https://orien.network/developers/apps/
"""

STARTER_README = """Orien Mini Apps: starter app
============================

A small working mini app: it sells the same thing for Rays or ORN (Orien
Wallet 2.9.7 and later), shows your own Orien pet, and has sign-in where the
wallet has it.
Start from it, or open it to see how window.orien is used.

Try it in Orien Wallet (on a computer):
  1. Settings > Developers > Developer Mode: on.
  2. Apps > In development > Load an app from a folder, and choose this folder.
  3. Open it. Press Store page under it to see its Discover page.

Make it yours:
  - orien-app.json: give it your own id, name, description and category.
  - index.html: your app. Everything it loads must be in this folder.
  - icon.png: square, at least 512 x 512. Add 1 to 8 screenshots.

Rays paid in an app that isn't published yet, or by its own developer, are a
test: nothing moves. Payments in ORN are real: use small amounts, and receive
into another wallet of yours.

To submit: zip these files (with index.html at the top of the zip) and upload
it at https://orien.network/developers/apps/. Plain files like these are their
own source; if you later build the app from other code, add that code in a
folder named source beside them.
"""

pack(out / "orien-mini-apps-skill.zip",
     folder(kit / "orien-mini-apps", "orien-mini-apps") + [("README.txt", SKILL_README.encode())])
pack(out / "orien-mini-app-starter.zip",
     folder(wallet / "miniapp-demo", "orien-mini-app-starter") + [("orien-mini-app-starter/README.txt", STARTER_README.encode())])
