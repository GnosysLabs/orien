#!/usr/bin/env bash
# Run beside a collection's small/ and large/ directories, e.g. for Genesis:
#   cd /var/www/orien.network/media/collectables/1
#   bash /path/to/collectable-previews.sh 35
# New collections get a complete, immutable preview set before the app lists them.
set -euo pipefail
count=${1:?Expected the number of pieces}
[[ "$count" =~ ^[1-9][0-9]*$ ]]
if [[ -e preview ]]; then echo "preview already exists" >&2; exit 1; fi
stage=$(mktemp -d .preview.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
for ((n=1; n<=count; ++n)); do
    printf -v name '%02d' "$n"
    nice -n 12 ffmpeg -nostdin -v error -xerror -threads 1 -i "small/$name.mp4" \
        -an -filter_threads 1 -vf 'fps=15,scale=384:-2:flags=lanczos' \
        -c:v libwebp_anim -quality 58 -loop 0 -compression_level 3 "$stage/$name.webp"
    python3 - "$stage/$name.webp" <<'PY'
from pathlib import Path
import sys
data = Path(sys.argv[1]).read_bytes()
if data[8:12] != b'WEBP' or data.count(b'ANMF') < 2 or b'ANIM' not in data:
    raise SystemExit(f"Missing animation in {sys.argv[1]}")
PY
done
chmod 755 "$stage"
chmod 644 "$stage"/*.webp
mv -Tn "$stage" preview
test ! -e "$stage"
trap - EXIT
du -sh preview
