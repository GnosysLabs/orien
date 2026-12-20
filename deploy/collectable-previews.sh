#!/usr/bin/env bash
# Run from /var/www/orien.network/media/collectables/<collection> with the piece
# count, e.g. bash collectable-previews.sh 35. Keep older preview URLs intact.
# Existing preview-v2 assets can add --posters-only or --openings-only.
set -euo pipefail
count=${1:?Expected the number of pieces}
[[ "$count" =~ ^[1-9][0-9]*$ ]]
dest=preview-v2

# Each ANMF chunk is one complete frame. Copy the first 12 (0.8 s at 15 fps)
# with the original animation header, pixels and timings. Only the size changes.
extract() {
    python3 - "$1" "$2" "$count" "$3" <<'PY'
from pathlib import Path
import sys
src, out = map(Path, sys.argv[1:3])
for shape in ('square', 'wide'):
    (out / shape).mkdir(parents=True)
    for i in range(1, int(sys.argv[3]) + 1):
        name = f'{i:02}.webp'
        path = src / shape / name
        data = path.read_bytes()
        if data[:4] != b'RIFF' or data[8:16] != b'WEBPVP8X' or len(data) != 8 + int.from_bytes(data[4:8], 'little'):
            raise SystemExit(f'Invalid WebP: {path}')
        poster = sys.argv[4] == 'first'
        pos, frames, loop = 12, 0, False
        while pos + 8 <= len(data) and frames < 12:
            tag = data[pos:pos+4]
            size = int.from_bytes(data[pos+4:pos+8], 'little')
            if tag == b'ANIM':
                loop = size == 6 and data[pos+12:pos+14] == bytes(2)
            if tag == b'ANMF':
                if poster:
                    # Rewrap the exact first frame without decoding or recompressing it.
                    frame = data[pos+8:pos+8+size]
                    if (len(frame) != size or frame[:12] != bytes(6) + data[24:30]
                            or frame[16:20] not in (b'VP8 ', b'VP8L')):
                        raise SystemExit(f'Expected a complete opaque first frame: {path}')
                    still = b'WEBP' + frame[16:]
                    (out / shape / name).write_bytes(b'RIFF' + len(still).to_bytes(4, 'little') + still)
                    break
                frames += 1
            pos += 8 + size + (size & 1)
        if poster:
            if not (out / shape / name).is_file():
                raise SystemExit(f'Missing first frame: {path}')
            continue
        if not loop or frames != 12 or pos > len(data):
            raise SystemExit(f'Incomplete animation: {path}')
        (out / shape / name).write_bytes(b'RIFF' + (pos - 8).to_bytes(4, 'little') + data[8:pos])
PY
    chmod 755 "$2" "$2"/*
    chmod 644 "$2"/*/*.webp
}

if [[ ${2:-} == --openings-only || ${2:-} == --posters-only ]]; then
    part=start
    if [[ $2 == --posters-only ]]; then part=first; fi
    [[ -d $dest && ! -e $dest/$part ]] || { echo "Expected $dest without $part" >&2; exit 1; }
    stage=$(mktemp -d .openings.XXXXXXXX)
    trap 'rm -rf "$stage"' EXIT
    extract "$dest" "$stage" "$part"
    mv -Tn "$stage" "$dest/$part"
    test ! -e "$stage"
    trap - EXIT
    du -sh "$dest/$part"/*
    exit 0
fi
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
extract "$stage" "$stage/start" start
extract "$stage" "$stage/first" first
mv -Tn "$stage" "$dest"
test ! -e "$stage"
trap - EXIT
du -sh "$dest"/*
