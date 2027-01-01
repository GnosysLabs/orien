#!/bin/bash
# Puts the X poster on this Mac, or brings it up to date. Run it from the
# repository's top folder:
#
#     bash x-poster/install.sh            install it, and start (or restart) it
#     bash x-poster/install.sh --no-start install only, switched off
#     bash x-poster/install.sh --remove   stop it and take it out of launchd
#
# Everything lives in ~/Library/Application Support/Orien X Poster. The keys
# stay where they are in ~/.config and are not copied. What it has posted
# (the state folder) is never touched.
set -euo pipefail

HOME_DIR="$HOME/Library/Application Support/Orien X Poster"
LABEL=network.orien.x-poster
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
EARLIER=${EARLIER:-$HOME/Dev/Orien/Token/brand/x-posts}

launchctl bootout "gui/$UID/$LABEL" 2>/dev/null || true
if [ "${1:-}" = --remove ]; then rm -f "$PLIST"; echo "stopped and removed"; exit 0; fi

cd "$(dirname "$0")/.."
mkdir -p "$HOME_DIR/program" "$HOME_DIR/state" "$HOME/Library/LaunchAgents"
chmod 700 "$HOME_DIR" "$HOME_DIR/state"
[ -x "$HOME_DIR/python/bin/python3" ] || python3 -m venv "$HOME_DIR/python"
PYTHON="$HOME_DIR/python/bin/python3"
"$PYTHON" -m pip install --quiet --disable-pip-version-check --only-binary=:all: 'pillow==12.*'
"$PYTHON" -m unittest discover -s x-poster
cp -R x-poster/orien_x.py x-poster/rules.py x-poster/card.py x-poster/assets discord-bot/post-x-link.py "$HOME_DIR/program/"
"$PYTHON" - "$EARLIER" "$HOME_DIR/program/earlier-posts.json" <<'PY'
import glob, json, sys
posts = [(p["posted"]["at"], p["text"]) for f in glob.glob(sys.argv[1] + "/queue*.json") for p in json.load(open(f)) if p.get("posted")]
json.dump([text for _, text in sorted(posts)], open(sys.argv[2], "w"), ensure_ascii=False)
print(len(posts), "earlier posts")
PY
cat > "$HOME_DIR/orien-x" <<SH
#!/bin/sh
exec "$PYTHON" "$HOME_DIR/program/orien_x.py" "\$@"
SH
chmod 755 "$HOME_DIR/orien-x"
if [ "${1:-}" = --no-start ]; then rm -f "$PLIST"; echo "installed, switched off"; exit 0; fi

cat > "$PLIST" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array><string>$HOME_DIR/orien-x</string><string>run</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>60</integer>
  <key>ProcessType</key><string>Background</string>
  <key>StandardOutPath</key><string>$HOME_DIR/log.txt</string>
  <key>StandardErrorPath</key><string>$HOME_DIR/log.txt</string>
</dict></plist>
XML
launchctl bootstrap "gui/$UID" "$PLIST"
sleep 3
launchctl print "gui/$UID/$LABEL" | grep -E "state =|pid ="
"$HOME_DIR/orien-x" status
