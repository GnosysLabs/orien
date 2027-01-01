#!/bin/bash
# Puts the X poster on the founder's desktop computer, or brings it up to
# date. Run it on the Mac, from the repository's top folder, with the ssh
# name the Mac knows the desktop by:
#
#     HOST=christopher@<desktop> bash x-poster/deploy.sh --install   install only
#     HOST=christopher@<desktop> bash x-poster/deploy.sh             and (re)start it
#
# It copies the program, the Pillow picture library, the space photos named
# in backgrounds.txt, the three keys it needs and the texts of earlier posts,
# so that none is repeated. Claude Code there writes the posts, once
# `orien-x signin` has connected the founder's own plan. Everything goes
# into the user's own folders, with no sudo. What it has posted
# (~/.local/state/orien-x) is never touched, nor is anything else there.
set -euo pipefail

: "${HOST:?say which computer, for example HOST=christopher@christopher-desktop.local}"
CONFIG=~/.config/orien
EARLIER=${EARLIER:-$HOME/Dev/Orien/Token/brand/x-posts}

cd "$(dirname "$0")/.."
version=$(ssh "$HOST" 'python3 -c "import sys; print(\"%d.%d\" % sys.version_info[:2])"')
pack=$(mktemp -d)
trap 'rm -rf "$pack"' EXIT
mkdir -p "$pack/program/lib" "$pack/keys"
chmod 700 "$pack/keys"
python3 -m venv "$pack/python"
"$pack/python/bin/python3" -m pip install --quiet --disable-pip-version-check 'pillow==12.*'
"$pack/python/bin/python3" -m unittest discover -s x-poster
cp -R x-poster/orien_x.py x-poster/rules.py x-poster/card.py x-poster/assets discord-bot/post-x-link.py "$pack/program/"
cp x-poster/orien-x.service "$pack/"
"$pack/python/bin/python3" - "$EARLIER/images/backgrounds" "$pack/program/backgrounds" x-poster/backgrounds.txt <<'PY'
import pathlib, sys
from PIL import Image
home, out = map(pathlib.Path, sys.argv[1:3])
out.mkdir()
names = open(sys.argv[3]).read().split()
for name in names:
    photo = Image.open(home / name).convert("RGB")
    photo.thumbnail((1920, 1920), Image.Resampling.LANCZOS)
    photo.save(out / name, "JPEG", quality=90)
print(len(names), "space photos")
PY
# Pillow for the desktop's Python, not the Mac's.
python3 -m pip install --quiet --disable-pip-version-check --target "$pack/program/lib" --only-binary=:all: \
    --platform manylinux_2_28_x86_64 --platform manylinux2014_x86_64 --python-version "$version" --implementation cp 'pillow==12.*'
python3 - "$EARLIER" "$pack/program/earlier-posts.json" <<'PY'
import glob, json, sys
posts = []
for name in glob.glob(sys.argv[1] + "/queue*.json"):
    for post in json.load(open(name)):
        out = post.get("posted")
        if out:
            posts.append((out.get("at") or out.get("time") or "", post["text"]))
json.dump([text for _, text in sorted(posts)], open(sys.argv[2], "w"), ensure_ascii=False)
print(len(posts), "earlier posts")
PY
cp "$CONFIG/x-app.env" "$CONFIG/x-oriennetwork.env" "$CONFIG/discord-bot.token" "$pack/keys/"

COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$pack" -czf - program keys orien-x.service | ssh "$HOST" 'set -e
umask 077
new=$(mktemp -d); trap "rm -rf $new" EXIT
tar -C "$new" --no-same-owner -xzf -
app=$HOME/.local/share/orien-x
mkdir -p "$app" "$HOME/.config/orien-x" "$HOME/.local/state/orien-x" "$HOME/.local/bin" "$HOME/.config/systemd/user"
install -m 600 "$new"/keys/* "$HOME/.config/orien-x/"
rm -rf "$app/program.old"; [ ! -d "$app/program" ] || mv "$app/program" "$app/program.old"
mv "$new/program" "$app/program" && rm -rf "$app/program.old"
install -m 644 "$new/orien-x.service" "$HOME/.config/systemd/user/orien-x.service"
printf "%s\n" "#!/bin/sh" "PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=$app/program/lib exec /usr/bin/python3 $app/program/orien_x.py \"\$@\"" > "$HOME/.local/bin/orien-x"
chmod 755 "$HOME/.local/bin/orien-x"
export XDG_RUNTIME_DIR=/run/user/$(id -u)
systemctl --user daemon-reload
echo installed'
[ "${1:-}" = --install ] && exit 0
ssh "$HOST" 'export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user enable --quiet orien-x && systemctl --user restart orien-x && sleep 5 && systemctl --user is-active orien-x && ~/.local/bin/orien-x status'
