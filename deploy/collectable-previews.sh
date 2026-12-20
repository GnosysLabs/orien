#!/usr/bin/env bash
# Run from /var/www/orien.network/media/collectables/<collection> with the piece
# count, e.g. bash collectable-previews.sh 35. Keep older preview URLs intact.
set -euo pipefail
count=${1:?Expected the number of pieces}
[[ "$count" =~ ^[1-9][0-9]*$ ]]
dest=preview-v2
if [[ -e $dest ]]; then echo "$dest already exists" >&2; exit 1; fi
stage=$(mktemp -d .preview.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage"/{square,wide}

# Use the same centered crop as object-fit: cover. Crop before scaling so a
# 3x phone has a whole frame of detail instead of a slice of a small video.
encode() {
    local n=$1 name shape scale
    printf -v name '%02d' "$n"
    local -a input=(nice -n 15 ffmpeg -nostdin -v error -xerror -threads 1 -i "large/$name.mp4" -an -filter_threads 1)
    "${input[@]}" -frames:v 1 -vf 'crop=ih:ih,scale=552:552:flags=lanczos,setsar=1' \
        -q:v 2 -update 1 "$stage/square/$name.jpg"
    for shape in square wide; do
        if [[ $shape = square ]]; then
            scale='crop=ih:ih,scale=552:552:flags=lanczos'
        else
            scale='scale=720:406:force_original_aspect_ratio=increase:flags=lanczos,crop=720:406'
        fi
        "${input[@]}" -vf "fps=15,$scale,setsar=1" -c:v libwebp_anim \
            -quality 82 -loop 0 -compression_level 2 "$stage/$shape/$name.webp"
    done
    echo "Encoded $name"
}
export stage
export -f encode
seq 1 "$count" | xargs -n1 -P 2 bash -eu -c 'encode "$1"' _
python3 - "$stage" "$count" <<'PY'
from pathlib import Path
import sys
root = Path(sys.argv[1])
for i in range(1, int(sys.argv[2]) + 1):
    if not (root / 'square' / f'{i:02}.jpg').stat().st_size:
        raise SystemExit(f'Empty poster for {i}')
    for shape, size in [('square', (552, 552)), ('wide', (720, 406))]:
        path = root / shape / f'{i:02}.webp'
        data = path.read_bytes()
        dims = tuple(int.from_bytes(data[k:k+3], 'little') + 1 for k in (24, 27))
        if data[8:16] != b'WEBPVP8X' or dims != size or data.count(b'ANMF') < 2 or b'ANIM' not in data:
            raise SystemExit(f'Invalid animation in {path}')
PY
chmod 755 "$stage" "$stage"/*
chmod 644 "$stage"/*/*
mv -Tn "$stage" "$dest"
test ! -e "$stage"
trap - EXIT
du -sh "$dest"/*
