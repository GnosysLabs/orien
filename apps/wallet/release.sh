#!/usr/bin/env bash
# Standard five-platform releases use GitHub builds and local signing.
# See tools/release/README.md. The default is an unsigned rehearsal.
#   bash apps/wallet/release.sh VERSION --ios-build NUMBER
#   bash apps/wallet/release.sh VERSION --publish --notes "What changed"
#
# Keep explicit old local *desktop* commands available for development only.
# No automatic fallback to a private workstation for Linux or Windows.
if [[ "${1:-}" != "--local-desktop" ]]; then
    exec python3 -B "$(dirname "$0")/tools/release/release.py" "$@"
fi
shift

# Apple signing uses what is already on this Mac, nothing in this repository:
#   - the "Developer ID Application" certificate in the login keychain,
#     found automatically (or name it in APPLE_SIGNING_IDENTITY);
#   - the notary login saved in the keychain with
#       xcrun notarytool store-credentials AC_NOTARY --team-id <team id>
#     (another name in APPLE_KEYCHAIN_PROFILE).
# The script signs the app, has Apple notarize the .dmg, staples Apple's
# ticket to both, and only then packs and signs the update, so updates carry
# the notarized app too.

set -euo pipefail
# Never ship a test build: it keeps its own profile and Keychain items.
unset ORIEN_TEST_ID
cd "$(dirname "$0")"
APP=$(pwd)
ROOT=$(cd ../.. && pwd)
# Wallet 2.0 is its own Tauri crate: tauri.conf.json, Cargo.toml and the
# build output (target/) are here, not in apps/wallet.
TAURI=$APP/frontend/src-tauri

VERSION=${1:?"say which version, such as: bash apps/wallet/release.sh 0.2.0"}
shift
MINIMUM=""
ANDROID=0
WINDOWS=""
LINUX=""
# --sign-later: build every copy now with no update key, and make the update
# signatures afterwards with sign-release.sh (the only step needing the
# password, asked once). Build only; publishing is separate.
SIGN_LATER=0
SIGN_WINDOW=0
while [ $# -gt 0 ]; do
    case $1 in
        --minimum) MINIMUM=${2:?"--minimum needs a version"}; shift 2 ;;
        --no-publish) :; shift ;;
        --no-android) ANDROID=0; shift ;;
        --sign-later) SIGN_LATER=1; shift ;;
        # --sign-window: --sign-later, plus a Terminal.app window that asks
        # for the password now and signs as soon as every copy is built.
        --sign-window) SIGN_LATER=1; SIGN_WINDOW=1; shift ;;
        --android) echo "Use the standard GitHub release to build Android." >&2; exit 1 ;;
        --windows) WINDOWS=$(cd "$(dirname "${2:?--windows needs a file}")" && pwd)/$(basename "$2"); shift 2 ;;
        --linux) LINUX=$(cd "$(dirname "${2:?--linux needs a file}")" && pwd)/$(basename "$2"); shift 2 ;;
        *) echo "unknown option: $1" >&2; exit 1 ;;
    esac
done
for file in "$WINDOWS" "$LINUX"; do
    [ -z "$file" ] || [ -f "$file" ] || { echo "no file at $file" >&2; exit 1; }
    [ -z "$file" ] || [[ $(basename "$file") == *"$VERSION"* ]] || { echo "$file is not version $VERSION" >&2; exit 1; }
done
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "a version looks like 0.2.0" >&2; exit 1; }
OUT=${TEST_RELEASE_DIR:-$APP/target/release-$VERSION}

# With --sign-later, "sign-release.sh --wait" can be started at the same time
# as this script: it asks for the password at once and signs the moment this
# leaves BUILT_OK in $OUT (or gives up when it finds BUILD_FAILED there).
finish() {
    local status=$?
    if [ $SIGN_LATER = 1 ] && [ $status != 0 ]; then
        mkdir -p "$OUT" && echo "$status" > "$OUT/BUILD_FAILED"
    fi
}
trap finish EXIT
if [ $SIGN_LATER = 1 ]; then
    rm -f "$OUT/BUILT_OK" "$OUT/BUILD_FAILED"
fi
if [ $SIGN_WINDOW = 1 ]; then
    SIGN_COMMAND=$(mktemp -d)/sign-orien-wallet.command
    printf '#!/bin/bash\nexec bash %q --wait %q %q\n' "$APP/sign-release.sh" "$VERSION" "$OUT" > "$SIGN_COMMAND"
    chmod +x "$SIGN_COMMAND"
    open -a Terminal "$SIGN_COMMAND"
    echo "A Terminal window asks for the update key's password now; it signs when the builds finish."
fi

BASE_URL=${TEST_BASE_URL:-https://orien.network/wallet}
TARGET=aarch64-apple-darwin

KEY=${ORIEN_UPDATE_KEY:-$HOME/.orien-release/wallet-update.key}
[ -f "$KEY" ] || { echo "no update key at $KEY" >&2; exit 1; }
echo "Setting the version to $VERSION"
python3 - "$VERSION" "$TAURI" <<'PY'
import json, re, sys
version, tauri = sys.argv[1:]
# One edit that keeps the file as it is written (no reformatting).
path = tauri + "/tauri.conf.json"
text = open(path).read()
text = re.sub(r'(?m)^(\s*"version":\s*)"[^"]*"', lambda m: m.group(1) + f'"{version}"', text, count=1)
open(path, "w").write(text)
json.load(open(path))
cargo = open(tauri + "/Cargo.toml").read()
cargo = re.sub(r'(?m)^version = "[^"]*"', f'version = "{version}"', cargo, count=1)
open(tauri + "/Cargo.toml", "w").write(cargo)
PY

if [ $SIGN_LATER = 1 ]; then
    :
elif [ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]; then
    read -r -s -p "Password for the update key: " TAURI_SIGNING_PRIVATE_KEY_PASSWORD
    echo
fi
if [ $SIGN_LATER = 1 ]; then
    unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
    TEST_CONFIG_NOKEY='{"bundle":{"createUpdaterArtifacts":false}}'
else
    export TAURI_SIGNING_PRIVATE_KEY=$KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
fi
APPLE_SIGNING_IDENTITY=${APPLE_SIGNING_IDENTITY:-}
# TEST_NO_APPLE=1: a local test build only (with --no-publish), signed ad hoc
# with the same entitlements, never sent to Apple.
if [ -z "$APPLE_SIGNING_IDENTITY" ] && [ -z "${TEST_NO_APPLE:-}" ]; then
    # The company's certificate first (Gnosys Labs LLC, since 2026-11-17),
    # then any other Developer ID one.
    APPLE_SIGNING_IDENTITY=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | awk '/Gnosys Labs/ { print; found = 1; exit } { rest[NR] = $0 } END { if (!found && NR) print rest[1] }')
fi
NOTARY=${APPLE_KEYCHAIN_PROFILE:-AC_NOTARY}
if [ -n "$APPLE_SIGNING_IDENTITY" ]; then
    echo "Signing as: $APPLE_SIGNING_IDENTITY"
    export APPLE_SIGNING_IDENTITY
    # Fails early, before the build, if Apple's notary service would refuse.
    xcrun notarytool history --keychain-profile "$NOTARY" >/dev/null || {
        echo "Apple's notary service refused the '$NOTARY' login. Check the agreements at developer.apple.com/account." >&2
        exit 1
    }
else
    echo "Note: no Developer ID certificate on this Mac, so Macs will warn before opening the downloaded app."
fi

echo "Building the Safari extension"
# Built and signed on its own, then placed inside the app (Contents/PlugIns)
# by Tauri, before Tauri signs the app around it.
(cd "$APP/safari" && rm -rf build OrienSafari.xcodeproj && xcodegen -q \
    && xcodebuild -quiet -project OrienSafari.xcodeproj -target OrienWalletSafari -configuration Release SYMROOT=build \
        ${APPLE_SIGNING_IDENTITY:+CODE_SIGN_IDENTITY="$APPLE_SIGNING_IDENTITY"})
# (Paths in this file are relative to the folder of tauri.conf.json.)
# The verification page opens orienwallet://wc on this Mac.
export VITE_ORIEN_MAC_WALLETCONNECT=true
SAFARI='{"plugins":{"deep-link":{"desktop":{"schemes":["orienwallet"]}}},"bundle":{"macOS":{"files":{"PlugIns/Orien Wallet Safari.appex":"../../safari/build/Release/Orien Wallet Safari.appex"}}}}'

echo "Building Orien $VERSION for Macs with Apple chips"
rustup target add $TARGET >/dev/null
# Built for the live network: the genesis file in web/public/network.
# No --target: 2.0's Cargo.toml strips symbols, which with an explicit target
# also strips build-time proc macros ("can't find crate for zerofrom_derive").
# This Mac builds for itself, which is the Apple chip the update is for.
# Tauri signs the app here; notarizing is done below, with the keychain
# login, so Tauri is not given Apple credentials of its own.
(cd "$TAURI" && env -u ORIEN_GENESIS -u APPLE_ID -u APPLE_PASSWORD -u APPLE_API_KEY -u APPLE_API_ISSUER \
    cargo tauri build --config "$SAFARI" ${TEST_CONFIG:+--config "$TEST_CONFIG"} ${TEST_CONFIG_NOKEY:+--config "$TEST_CONFIG_NOKEY"})

BUNDLE=${CARGO_TARGET_DIR:-$TAURI/target}/release/bundle
rm -rf "$OUT" && mkdir -p "$OUT"
plutil -extract CFBundleURLTypes json -o - "$BUNDLE/macos/Orien Wallet.app/Contents/Info.plist" |
    python3 -c 'import json,sys; sys.exit(0 if any("orienwallet" in t.get("CFBundleURLSchemes", []) for t in json.load(sys.stdin)) else "Missing ORIEN WalletConnect URL scheme")'
if [ -n "${TEST_NO_APPLE:-}" ]; then
    # Same RandomX JIT entitlement as a real build.
    codesign --force --deep --sign - --timestamp=none --entitlements "$APP/Entitlements.plist" "$BUNDLE/macos/Orien Wallet.app"
fi
cp "$BUNDLE"/dmg/"Orien Wallet_$VERSION"_*.dmg "$OUT/Orien-Wallet.dmg"
if [ -n "$APPLE_SIGNING_IDENTITY" ]; then
    echo "Sending to Apple for notarization (usually a few minutes)"
    xcrun notarytool submit "$OUT/Orien-Wallet.dmg" --keychain-profile "$NOTARY" --wait | tee "$OUT/notary.log"
    grep -q "status: Accepted" "$OUT/notary.log" || { echo "Apple did not accept it; see $OUT/notary.log" >&2; exit 1; }
    xcrun stapler staple "$OUT/Orien-Wallet.dmg"
    xcrun stapler staple "$BUNDLE/macos/Orien Wallet.app"
    spctl -a -vv "$BUNDLE/macos/Orien Wallet.app"
fi
[ -d "$BUNDLE/macos/Orien Wallet.app/Contents/PlugIns/Orien Wallet Safari.appex" ] || { echo "The Safari extension is missing from the app." >&2; exit 1; }
# The update: the (now notarized) app, packed and signed with the update key.
COPYFILE_DISABLE=1 tar -czf "$OUT/Orien-Wallet.app.tar.gz" -C "$BUNDLE/macos" "Orien Wallet.app"
# The password comes from the environment, not the command line.
SIGNATURE=""
if [ $SIGN_LATER = 0 ]; then
env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/Orien-Wallet.app.tar.gz" >/dev/null
SIGNATURE=$(cat "$OUT/Orien-Wallet.app.tar.gz.sig")
fi
FILES=(Orien-Wallet.dmg Orien-Wallet.app.tar.gz)

# Android: Orien's Android release key signs it as it builds. Its
# certificate must be this one, or phones with Orien Wallet refuse it.
ANDROID_CERT=29720767638d11f583ccaf7ce1651622d8ce7f84a9aae17864ac3fe9dcbd5f7d
ANDROID_SIGNATURE=""
if [ $ANDROID = 1 ]; then
    echo "Building Orien $VERSION for Android"
    export JAVA_HOME=${JAVA_HOME:-/Applications/Android Studio.app/Contents/jbr/Contents/Home}
    export ANDROID_HOME=${ANDROID_HOME:-$HOME/Library/Android/sdk}
    export NDK_HOME=${NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}
    export PATH="$JAVA_HOME/bin:$ANDROID_HOME/platform-tools:$PATH"
    rustup target add aarch64-linux-android >/dev/null
    env -u ORIEN_GENESIS -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
        cargo tauri android build --apk --target aarch64
    cp "$APP/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk" "$OUT/Orien-Wallet.apk"
    APKSIGNER=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)/apksigner
    "$APKSIGNER" verify --print-certs "$OUT/Orien-Wallet.apk" | grep -q "certificate SHA-256 digest: $ANDROID_CERT" \
        || { echo "The Android copy isn't signed with Orien's Android release key, so nothing was published." >&2; exit 1; }
    env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/Orien-Wallet.apk" >/dev/null
    ANDROID_SIGNATURE=$(cat "$OUT/Orien-Wallet.apk.sig")
    FILES+=(Orien-Wallet.apk)
fi
# Windows and Linux: the installer and the AppImage are their own updates.
WINDOWS_SIGNATURE=""
LINUX_SIGNATURE=""
if [ -n "$WINDOWS" ]; then
    cp "$WINDOWS" "$OUT/Orien-Wallet-setup.exe"
    if [ $SIGN_LATER = 0 ]; then
    env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/Orien-Wallet-setup.exe" >/dev/null
    WINDOWS_SIGNATURE=$(cat "$OUT/Orien-Wallet-setup.exe.sig")
    fi
    FILES+=(Orien-Wallet-setup.exe)
fi
if [ -n "$LINUX" ]; then
    cp "$LINUX" "$OUT/Orien-Wallet.AppImage"
    chmod a+rx "$OUT/Orien-Wallet.AppImage"
    if [ $SIGN_LATER = 0 ]; then
    env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/Orien-Wallet.AppImage" >/dev/null
    LINUX_SIGNATURE=$(cat "$OUT/Orien-Wallet.AppImage.sig")
    fi
    FILES+=(Orien-Wallet.AppImage)
fi
(cd "$OUT" && shasum -a 256 "${FILES[@]}" > SHA256SUMS)

if [ $SIGN_LATER = 1 ]; then
    echo "Built in $OUT (not signed: run sign-release.sh $VERSION $OUT)"; cat "$OUT/SHA256SUMS"
    # Last: a waiting sign-release.sh --wait starts signing on this.
    echo "$VERSION" > "$OUT/BUILT_OK"
    exit 0
fi
python3 - "$VERSION" "$MINIMUM" "$SIGNATURE" "$BASE_URL" "$OUT/latest.json" "$WINDOWS_SIGNATURE" "$LINUX_SIGNATURE" "$ANDROID_SIGNATURE" <<'PY'
import json, sys, datetime
version, minimum, signature, base, out, windows, linux, android = sys.argv[1:]
def platform(signature, name):
    return {"signature": signature, "url": f"{base}/{version}/{name}"}
# Macs with Apple chips; Windows and Linux when given.
platforms = {"darwin-aarch64": platform(signature, "Orien-Wallet.app.tar.gz")}
if windows:
    platforms["windows-x86_64"] = platform(windows, "Orien-Wallet-setup.exe")
if linux:
    platforms["linux-x86_64"] = platform(linux, "Orien-Wallet.AppImage")
# Read by the Android app itself (the desktop updater ignores it).
if android:
    platforms["android-aarch64"] = platform(android, "Orien-Wallet.apk")
latest = {
    "version": version,
    "notes": f"Orien Wallet {version}",
    "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": platforms,
}
if minimum:
    latest["minimum"] = minimum
json.dump(latest, open(out, "w"), indent=2)
PY

echo "Built in $OUT:"
cat "$OUT/SHA256SUMS"
echo "Local desktop build finished. Nothing published."
