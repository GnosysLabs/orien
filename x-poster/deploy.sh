#!/bin/bash
# Puts the X poster on the project's server, or brings it up to date. Run it
# on the Mac, from the repository's top folder:
#
#     bash x-poster/deploy.sh            install, then start (or restart) it
#     bash x-poster/deploy.sh --install  install only; a running one goes on as it was
#
# It copies the program, the Pillow picture library, the five keys it needs
# and, the first time, the texts of earlier posts, so that none is repeated.
# What it has posted (/var/lib/orien-x) is never touched, and nothing else on
# the server is.
set -euo pipefail

HOST=${HOST:-root@cyphers-vps}
CONFIG=~/.config/orien
EARLIER=${EARLIER:-$HOME/Dev/Orien/Token/brand/x-posts}

cd "$(dirname "$0")/.."
python3 -m unittest discover -s x-poster
pack=$(mktemp -d)
trap 'rm -rf "$pack"' EXIT
mkdir -p "$pack/program/lib" "$pack/keys"
cp -R x-poster/orien_x.py x-poster/rules.py x-poster/card.py x-poster/assets discord-bot/post-x-link.py "$pack/program/"
cp x-poster/orien-x.service "$pack/"
# Pillow for the server's own Python (3.12 on x86-64 Linux), not the Mac's.
python3 -m pip install --quiet --disable-pip-version-check --target "$pack/program/lib" --only-binary=:all: \
    --platform manylinux_2_28_x86_64 --platform manylinux2014_x86_64 --python-version 3.12 --implementation cp 'pillow==12.*'
python3 - "$EARLIER" "$pack/program/earlier-posts.json" <<'PY'
import glob, json, sys
posts = [(p["posted"]["at"], p["text"]) for f in glob.glob(sys.argv[1] + "/queue*.json") for p in json.load(open(f)) if p.get("posted")]
json.dump([text for _, text in sorted(posts)], open(sys.argv[2], "w"), ensure_ascii=False)
print(len(posts), "earlier posts")
PY
cp "$CONFIG/x-app.env" "$CONFIG/x-oriennetwork.env" "$CONFIG/openrouter.key" "$CONFIG/discord-bot.token" "$pack/keys/"
cp ~/.config/wavespeed/key "$pack/keys/wavespeed.key"

COPYFILE_DISABLE=1 tar -C "$pack" -czf - program keys orien-x.service | ssh "$HOST" 'set -e
umask 077
new=$(mktemp -d); trap "rm -rf $new" EXIT
tar -C "$new" --no-same-owner -xzf -
id orien-x >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin orien-x
install -d -o orien-x -g orien-x -m 700 /etc/orien-x /var/lib/orien-x
install -o orien-x -g orien-x -m 600 "$new"/keys/* /etc/orien-x/
chmod -R u=rwX,go=rX "$new/program"
rm -rf /opt/orien-x.old; [ ! -d /opt/orien-x ] || mv /opt/orien-x /opt/orien-x.old
mv "$new/program" /opt/orien-x && chown -R root:root /opt/orien-x && rm -rf /opt/orien-x.old
install -m 644 "$new/orien-x.service" /etc/systemd/system/orien-x.service
printf "%s\n" "#!/bin/sh" "exec runuser -u orien-x -- env PYTHONPATH=/opt/orien-x/lib PYTHONDONTWRITEBYTECODE=1 python3 /opt/orien-x/orien_x.py \"\$@\"" > /usr/local/bin/orien-x
chmod 755 /usr/local/bin/orien-x
systemctl daemon-reload
echo installed'
[ "${1:-}" = --install ] && exit 0
ssh "$HOST" 'systemctl enable --quiet orien-x && systemctl restart orien-x && sleep 5 && systemctl is-active orien-x && orien-x status'
