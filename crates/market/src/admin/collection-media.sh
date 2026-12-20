# Executed in an isolated upload directory. Only generated outputs can be served.
set -euo pipefail
ulimit -t 180
input=(-protocol_whitelist file -f mov -i source.mp4)
duration=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "${input[@]}")
awk -v seconds="$duration" 'BEGIN { exit !(seconds >= 1 && seconds <= 30) }'
run() {
    ffmpeg -nostdin -loglevel error -xerror -filter_threads 1 -threads 2 "$@" </dev/null
}
run "${input[@]}" -map 0:v:0 -map_metadata -1 -an -t 30 \
    -vf 'scale=1280:720:force_original_aspect_ratio=increase:flags=lanczos,crop=1280:720,setsar=1,fps=30' \
    -c:v libx264 -threads 2 -preset fast -pix_fmt yuv420p -crf 17 -movflags +faststart output/large.mp4
cd output
run -i large.mp4 -vf scale=384:216 -c:v libx264 -threads 2 -crf 21 -movflags +faststart small.mp4
run -i large.mp4 -frames:v 1 -q:v 2 still.jpg
for shape in square wide; do
    size=552:552
    if [[ $shape == wide ]]; then size=720:406; fi
    filter="scale=$size:force_original_aspect_ratio=increase:flags=lanczos,crop=$size"
    run -i large.mp4 -vf "$filter" -frames:v 1 -q:v 2 "$shape.jpg"
    if ffmpeg -hide_banner -encoders 2>/dev/null | grep 'libwebp_anim' >/dev/null; then
        run -i large.mp4 -vf "fps=15,$filter" -c:v libwebp_anim -threads 1 -quality 82 -compression_level 2 -loop 0 "$shape.webp"
    else
        # Homebrew's minimal FFmpeg can use the separate WebP tools.
        run -i large.mp4 -vf "fps=15,$filter" "../$shape-%04d.png"
        img2webp -loop 0 -lossy -q 82 -m 2 -d 67 ../"$shape"-*.png -o "$shape.webp"
    fi
    grep -aq ANIM "$shape.webp" || exit 1
done
