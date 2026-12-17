#!/bin/bash
# Exercise the real Linux switch and error trap with only disposable local files.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export fixture="$work/site"
mkdir -p "$work/bin" "$fixture/wallet/"{1.0.0,android/1.0.1,linux/1.0.1}
cd "$work"
# The fixture never touches a real document root or sends an HTTP request.
sed "s|^root=/var/www/orien.network$|root=$fixture|" "$here/publish.sh" > switch
grep -Fx "root=$fixture" switch
! grep -q /var/www/ switch
cat >bin/curl <<'CURL'
#!/bin/bash
set -eu
cd "$fixture/wallet"
case "${!#}" in
    *os=android) cat android/current/latest.json;;
    *os=linux) if [[ "$failure" == 1 ]]; then echo wrong; elif [[ -f linux/current/latest.json ]]; then cat linux/current/latest.json; else cat latest.json; fi;;
    *) cat latest.json;;
esac
CURL
chmod +x bin/curl
export PATH="$work/bin:$PATH"
cd "$fixture/wallet"
for f in Orien-Wallet.dmg Orien-Wallet-setup.exe; do
    echo old >"1.0.0/$f"
    ln -s "1.0.0/$f" "$f"
done
ln -s 1.0.0/Orien-Wallet-setup.exe Orien-setup.exe
ln -s 1.0.1 android/current
ln -s 1.0.1 linux/current
ln -s android/current/Orien-Wallet.apk Orien-Wallet.apk
ln -s linux/current/Orien-Wallet.AppImage Orien-Wallet.AppImage
echo old-linux >linux/current/Orien-Wallet.AppImage
echo old-android >android/current/Orien-Wallet.apk
echo old >latest.json
echo old-linux >linux/current/latest.json
echo old-android >android/current/latest.json
sha256sum Orien-Wallet* >SHA256SUMS
mkdir -p "$work/image/usr/"{bin,lib}
touch "$work/image/usr/bin/orien-wallet" "$work/image/usr/lib/libwebkit2gtk-4.1.so.0"
for failure in 1 0; do
    export failure
    token=bbbbbbbbbbbbbbb$failure
    stage="$fixture/.wallet-$token"
    mkdir -p "$stage"/{direct,desktop}
    cp latest.json "$stage/previous-desktop.json"
    cp android/current/latest.json "$stage/previous-android.json"
    cp linux/current/latest.json "$stage/previous-linux.json"
    cp "$here/../check-linux-image.py" "$stage/"
    echo new >"$stage/desktop/latest.json"
    echo new-android >"$stage/direct/latest.json"
    for f in Orien-Wallet.dmg Orien-Wallet-setup.exe Orien-Wallet.app.tar.gz; do echo new >"$stage/desktop/$f"; done
    echo new-android >"$stage/direct/Orien-Wallet.apk"
    mksquashfs "$work/image" "$stage/desktop/Orien-Wallet.AppImage" -no-progress -quiet -processors 1
    (cd "$stage/desktop"; sha256sum Orien-Wallet* >SHA256SUMS)
    (cd "$stage/direct"; sha256sum Orien-Wallet* >SHA256SUMS)
    (cd "$stage"; sha256sum previous* check-linux-image.py desktop/* direct/* >manifest)
    if [[ "$failure" == 1 ]]; then
        if bash "$work/switch" 1.0.2 "$token" >"$work/result" 2>&1; then exit 1; fi
        grep 'Restored previous' "$work/result"
        test "$(cat latest.json)" = old
        test "$(cat android/current/latest.json)" = old-android
        test "$(cat linux/current/latest.json)" = old-linux
        sha256sum -c SHA256SUMS
    else
        bash "$work/switch" 1.0.2 "$token"
        test "$(cat latest.json)" = new
        test "$(cat android/current/latest.json)" = new-android
        test ! -L linux/current
        test "$(readlink Orien-Wallet.AppImage)" = 1.0.2/Orien-Wallet.AppImage
    fi
done
