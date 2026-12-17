#!/bin/bash
# Called on the web host under the same lock as standalone repairs.
set -euo pipefail
version=$1
token=$2
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$token" =~ ^[a-f0-9]{16}$ ]]
root=/var/www/orien.network
cd "$root/wallet"
stage="$root/.wallet-$token"
exec 9>"$root/.wallet-release.lock"
flock -n 9
cd "$stage"
sha256sum -c --quiet manifest
for d in direct desktop; do
    (cd "$d" && sha256sum -c SHA256SUMS)
    chmod 755 "$d"
    chmod 644 "$d"/*
done
chmod 755 desktop/Orien-Wallet.AppImage desktop/Orien-Wallet-setup.exe
# Full extraction, not just a checksum on an unreadable image.
python3 - <<'PY'
import pathlib, runpy, tempfile
p = pathlib.Path
with tempfile.TemporaryDirectory(dir='.') as work:
    out = p(work)/'root'
    runpy.run_path('check-linux-image.py')['extract'](p('desktop/Orien-Wallet.AppImage'),out)
    if not (out/'usr/bin/orien-wallet').is_file() or not (out/'usr/lib/libwebkit2gtk-4.1.so.0').is_file():
        raise SystemExit('Missing Linux components')
PY
cd "$root/wallet"
test ! -e "$version"
test ! -e "android/$version"
cmp latest.json "$stage/previous-desktop.json"
cmp android/current/latest.json "$stage/previous-android.json"
if test -e linux/current/latest.json; then
    cmp linux/current/latest.json "$stage/previous-linux.json"
else
    cmp latest.json "$stage/previous-linux.json"
fi
mkdir "$stage/before"
links=(Orien-Wallet.dmg Orien-Wallet-setup.exe Orien-setup.exe Orien-Wallet.AppImage android/current)
for name in "${links[@]}"; do
    test -L "$name"
    readlink "$name" >"$stage/before/${name##*/}.link"
done
if test -L linux/current; then readlink linux/current >"$stage/before/linux.link"; fi
test "$(readlink Orien-Wallet.apk)" = android/current/Orien-Wallet.apk
cp -p latest.json SHA256SUMS "$stage/before/"
cp "$stage/desktop/latest.json" "$stage/feed"
cat "$stage/desktop/SHA256SUMS" "$stage/direct/SHA256SUMS" > "$stage/combined"
chmod 644 "$stage/feed" "$stage/combined"
swap() {
    ln -s "$1" "$stage/link"
    mv -Tf "$stage/link" "$2"
}
rollback() {
    trap - ERR
    set +e
    rm -f "$stage/link"
    for name in "${links[@]}"; do swap "$(cat "$stage/before/${name##*/}.link")" "$name"; done
    if test -s "$stage/before/linux.link"; then swap "$(cat "$stage/before/linux.link")" linux/current; fi
    for file in SHA256SUMS latest.json; do cp -p "$stage/before/$file" "$stage/restore"; mv -Tf "$stage/restore" "$file"; done
    if test -d "$version"; then mv -T "$version" "$stage/desktop"; fi
    if test -d "android/$version"; then mv -T "android/$version" "$stage/direct"; fi
    echo 'Restored previous download links and feeds' >&2
    exit 1
}
trap rollback ERR
mv -T "$stage/desktop" "$version"
mv -T "$stage/direct" "android/$version"
for name in Orien-Wallet.dmg Orien-Wallet-setup.exe Orien-Wallet.AppImage; do swap "$version/$name" "$name"; done
swap "$version/Orien-Wallet-setup.exe" Orien-setup.exe
swap "$version" android/current
mv -Tf "$stage/combined" SHA256SUMS
grep -v 'app.tar.gz' SHA256SUMS | sha256sum -c -
mv -Tf "$stage/feed" latest.json
if test -L linux/current; then unlink linux/current; fi
for os in linux windows darwin android; do
    feed=latest.json
    if test "$os" = android; then feed=android/current/latest.json; fi
    curl --max-time 15 --resolve orien.network:443:127.0.0.1 -fsS "https://orien.network/wallet/latest.json?v=$version&os=$os" |cmp - "$feed"
done
trap - ERR
echo "Published wallet $version"
