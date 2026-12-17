#!/bin/bash
# Run on a clean Ubuntu runner with libwebkit2gtk-4.1-dev, squashfs-tools and Xvfb.
set -euo pipefail
tools=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ulimit -c 0
python3 - "$tools/check-linux-image.py" "$1" "$tmp/image" <<'PY'
import runpy, sys
from pathlib import Path
runpy.run_path(sys.argv[1])['extract'](Path(sys.argv[2]), Path(sys.argv[3]))
PY
cc -O2 -o "$tmp/probe" "$tools/linux-webkit-check.c" $(pkg-config --cflags --libs webkit2gtk-4.1)
mkdir -m 700 "$tmp/home" "$tmp/runtime"
cd "$tmp/image/usr"
libs="$PWD/lib:$PWD/lib/x86_64-linux-gnu"
helpers="$PWD/lib/x86_64-linux-gnu/webkit2gtk-4.1"
LD_LIBRARY_PATH="$libs" ldd "$tmp/probe" > "$tmp/libs"
grep -F "libwebkit2gtk-4.1.so.0 => $PWD/lib/libwebkit2gtk-4.1.so.0" "$tmp/libs"
grep -F "libjavascriptcoregtk-4.1.so.0 => $PWD/lib/libjavascriptcoregtk-4.1.so.0" "$tmp/libs"
test -x "$helpers/WebKitWebProcess" && test -x "$helpers/WebKitNetworkProcess" || exit 1
env -i HOME="$tmp/home" PATH=/usr/bin:/bin XDG_RUNTIME_DIR="$tmp/runtime" XDG_SESSION_TYPE=x11 \
    timeout 40s xvfb-run -a dbus-run-session -- env LD_LIBRARY_PATH="$libs" \
    WEBKIT_EXEC_PATH="$helpers" WEBKIT_INJECTED_BUNDLE_PATH="$helpers/injected-bundle" "$tmp/probe"
