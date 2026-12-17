#!/usr/bin/env bash
# Builds, signs and publishes a new version of Orien Wallet: the desktop app
# (Wallet 2.0, built from frontend/src-tauri; it replaces 1.x in place, with
# the same name, bundle ID, update key and update file). Android and iPhone
# stay on 1.x: build those from the 1.x branch, and this script leaves
# "android-aarch64" out of latest.json (an Android copy would otherwise be
# offered a 2.x version it cannot install).
#
# Usage, from anywhere:
#   bash apps/wallet/release.sh 0.2.0                 build and publish
#   bash apps/wallet/release.sh 0.2.0 --minimum 0.2.0 also tell older copies
#                                                      they no longer work
#   bash apps/wallet/release.sh 0.2.0 --no-publish    build only, to check
#   bash apps/wallet/release.sh 0.2.0 --sign-window   build only; a Terminal
#                                     window asks for the update key password
#                                     at the start and signs the moment every
#                                     copy is built (sign-release.sh --wait)
#   bash apps/wallet/release.sh 0.2.0 --no-android    (the default; Android is not built here)
#   bash apps/wallet/release.sh 0.2.0 --windows SETUP.exe --linux APP.AppImage
#                                     also publish Windows and Linux copies of
#                                     the same version, built on those systems
#                                     with: cargo tauri build --bundles nsis
#                                     --config windows-signing.json (or
#                                     --bundles appimage --config
#                                     no-updater.json on Linux)
#
# With no --windows or --linux, and a private/wallet-builds.sh in the
# repository (kept out of git: it names the build machines), the Windows and
# Linux copies are built by that script on their own machines while the Mac
# copy builds here, and published with it. It is run as
#   bash private/wallet-builds.sh VERSION SOURCE.tar OUTPUT-FOLDER
# and leaves Orien-Wallet_VERSION_x64-setup.exe and
# Orien-Wallet_VERSION_amd64.AppImage in OUTPUT-FOLDER. Nothing is published
# unless all three build.
#
# Windows copies are signed as they are built, with the Certum code-signing
# certificate (in Matthew Gregorini's name), on a PC where SimplySign Desktop
# is installed and signed in with a code from the SimplySign phone app.
# windows-signing.json has Tauri sign the program, the uninstaller and the
# installer, so the installer reaching this script is already signed and the
# update signature made here covers the signed file.
#
# What it does:
#   1. Sets the version in tauri.conf.json and Cargo.toml.
#   2. Builds Orien Wallet.app and its .dmg for Macs with Apple chips, for the
#      live network. Intel Macs are not supported.
#   3. Signs the update with the Orien update key, which never leaves this
#      Mac: ~/.orien-release/wallet-update.key, or $ORIEN_UPDATE_KEY. It asks
#      for the key's password.
#   4. If Apple signing is set up (see below), signs the app as Orien's and
#      has Apple check it, so Macs open it without a warning.
#   5. Signs the Windows installer and the Linux AppImage given, if any, with
#      the same update key, so those copies update themselves too.
#   6. Builds the Android APK here, signed with Orien's Android release key
#      (~/.config/orien/android-release.p12, set up in
#      gen/android/app/build.gradle.kts; checked here to be that key, as
#      phones refuse updates signed with any other), and signs it with the
#      update key too, which the Android app checks before installing.
#   7. Uploads to https://orien.network/wallet/<version>/, then replaces
#      https://orien.network/wallet/latest.json, which is what copies of the
#      app ask. Until that last step nobody is offered the new version.
#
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
PUBLISH=1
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
        --no-publish) PUBLISH=0; shift ;;
        --no-android) ANDROID=0; shift ;;
        --sign-later) SIGN_LATER=1; PUBLISH=0; shift ;;
        # --sign-window: --sign-later, plus a Terminal.app window that asks
        # for the password now and signs as soon as every copy is built.
        --sign-window) SIGN_LATER=1; SIGN_WINDOW=1; PUBLISH=0; shift ;;
        --android) echo "Android stays on 1.x: build it from the 1.x branch." >&2; exit 1 ;;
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
OTHERS_PID=""
finish() {
    local status=$?
    [ -z "$OTHERS_PID" ] || kill "$OTHERS_PID" 2>/dev/null || true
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

HOST=root@cyphers-vps
WEB_ROOT=/var/www/orien.network
BASE_URL=${TEST_BASE_URL:-https://orien.network/wallet}
SSH="ssh -o BatchMode=yes -o ConnectTimeout=10"
TARGET=aarch64-apple-darwin

KEY=${ORIEN_UPDATE_KEY:-$HOME/.orien-release/wallet-update.key}
[ -f "$KEY" ] || { echo "no update key at $KEY" >&2; exit 1; }
# TEST_CONFIG, TEST_RELEASE_DIR, TEST_BASE_URL and TEST_NO_APPLE are for local
# update tests only, never with publishing.
if [ $PUBLISH = 1 ] && [ -n "${TEST_CONFIG:-}${TEST_RELEASE_DIR:-}${TEST_BASE_URL:-}${TEST_NO_APPLE:-}" ]; then
    echo "The TEST_ settings are for --no-publish builds only." >&2
    exit 1
fi
if [ $PUBLISH = 1 ] && [ -n "$(git -C "$ROOT" status --porcelain -- apps/wallet)" ]; then
    echo "apps/wallet has uncommitted changes; commit them first, so every release is in git" >&2
    exit 1
fi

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

# Windows and Linux, built on their own machines at the same time as the Mac
# copy, from exactly this source (the version just set included).
OTHERS=$APP/target/others-$VERSION
if [ -z "$WINDOWS$LINUX" ] && [ -f "$ROOT/private/wallet-builds.sh" ]; then
    rm -rf "$OTHERS" && mkdir -p "$OTHERS"
    (cd "$ROOT" && git archive -o "$OTHERS/source.tar" "$(git stash create 2>/dev/null || true)" 2>/dev/null \
        || git archive -o "$OTHERS/source.tar" HEAD)
    # 2.0's Svelte frontend is built here, once, and carried in the tar, so the
    # Windows and Linux machines need no node (they build with no-frontend.json).
    (cd "$APP/frontend" && { [ -n "${SKIP_PNPM_INSTALL:-}" ] || pnpm install --frozen-lockfile >/dev/null; } && pnpm build:desktop >/dev/null) || { echo "The Svelte frontend didn't build." >&2; exit 1; }
    tar -rf "$OTHERS/source.tar" -s ',^dist-desktop,apps/wallet/frontend/dist-desktop,' -C "$APP/frontend" dist-desktop
    echo "Building the Windows and Linux copies at the same time (log: $OTHERS/build.log)"
    bash "$ROOT/private/wallet-builds.sh" "$VERSION" "$OTHERS/source.tar" "$OTHERS" >"$OTHERS/build.log" 2>&1 &
    OTHERS_PID=$!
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
if [ -n "$OTHERS_PID" ]; then
    echo "Waiting for the Windows and Linux copies"
    if ! wait "$OTHERS_PID"; then
        OTHERS_PID=""
        tail -20 "$OTHERS/build.log" >&2
        echo "The Windows or Linux build failed, so nothing was published; see $OTHERS/build.log" >&2
        exit 1
    fi
    OTHERS_PID=""
    WINDOWS="$OTHERS/Orien-Wallet_${VERSION}_x64-setup.exe"
    LINUX="$OTHERS/Orien-Wallet_${VERSION}_amd64.AppImage"
    for file in "$WINDOWS" "$LINUX"; do
        [ -f "$file" ] || { tail -20 "$OTHERS/build.log" >&2; echo "no file at $file, so nothing was published" >&2; exit 1; }
    done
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
if [ $PUBLISH = 0 ]; then
    echo "Not published (--no-publish)."
    exit 0
fi

echo "Uploading to $HOST:$WEB_ROOT/wallet/$VERSION"
$SSH "$HOST" "mkdir -p '$WEB_ROOT/wallet/$VERSION'"
rsync -az --chmod=a+rX "${FILES[@]/#/$OUT/}" "$OUT/SHA256SUMS" "$HOST:$WEB_ROOT/wallet/$VERSION/"
rsync -az --chmod=a+rX "$OUT/latest.json" "$HOST:$WEB_ROOT/wallet/latest.json.new"
$SSH "$HOST" bash -s -- "$WEB_ROOT" "$VERSION" <<'REMOTE'
set -euo pipefail
WEB_ROOT=$1
VERSION=$2
chmod -R a+rX "$WEB_ROOT/wallet"
# The download links on the website always point at the newest.
cd "$WEB_ROOT/wallet"
ln -sfn "$VERSION/Orien-Wallet.dmg" Orien-Wallet.dmg
if [ -f "$VERSION/Orien-Wallet-setup.exe" ]; then
    ln -sfn "$VERSION/Orien-Wallet-setup.exe" Orien-Wallet-setup.exe
    ln -sfn "$VERSION/Orien-Wallet-setup.exe" Orien-setup.exe
fi
[ ! -f "$VERSION/Orien-Wallet.AppImage" ] || ln -sfn "$VERSION/Orien-Wallet.AppImage" Orien-Wallet.AppImage
[ ! -f "$VERSION/Orien-Wallet.apk" ] || ln -sfn "$VERSION/Orien-Wallet.apk" Orien-Wallet.apk
ln -sfn "$VERSION/SHA256SUMS" SHA256SUMS
# The website is served from its newest release; link the wallet folder in.
ln -sfn "$WEB_ROOT/wallet" "$WEB_ROOT/current/wallet"
# Before anything sees it: every file arrived exactly as built here, and
# the Linux AppImage unpacks in full on this server. (1.10.0's AppImage was
# damaged on its way from the build machine and went out so: a check on the
# machine that built it isn't enough.)
(cd "$WEB_ROOT/wallet/$VERSION" && sha256sum -c --quiet SHA256SUMS) || { echo "Not published: a file on the server isn't the one built" >&2; rm -f "$WEB_ROOT/wallet/latest.json.new"; exit 1; }
if [ -f "$VERSION/Orien-Wallet.AppImage" ]; then
    T=$(mktemp -d)
    cp "$VERSION/Orien-Wallet.AppImage" "$T/check.AppImage" && chmod +x "$T/check.AppImage"
    (cd "$T" && ./check.AppImage --appimage-extract >/dev/null 2>err) || true
    e=$(cat "$T/err"); n=$(find "$T/squashfs-root" -type f 2>/dev/null | wc -l); rm -rf "$T"
    if [ -n "$e" ] || [ "$n" -lt 1000 ]; then
        echo "Not published: the Linux AppImage doesn't unpack in full on the server ($n files; $e)" >&2
        rm -f "$WEB_ROOT/wallet/latest.json.new"; exit 1
    fi
    echo "The Linux AppImage unpacks in full on the server ($n files)."
fi
# Last, and in one step: copies of the app now see the new version.
mv "$WEB_ROOT/wallet/latest.json.new" "$WEB_ROOT/wallet/latest.json"
# A standalone Linux repair may have its own feed. Once this release
# includes Linux, let nginx fall back to the new shared desktop feed.
if [ -f "$VERSION/Orien-Wallet.AppImage" ] && [ -L linux/current ]; then
    unlink linux/current
fi
REMOTE

# The Discord bot and Orien AI Support answer from the app's User Guide,
# which only reaches them in the bot's knowledge file: bring it up to date.
echo "Updating the User Guide the Discord bot and AI Support answer from"
if (cd "$ROOT" && python3 discord-bot/build-knowledge.py >/dev/null \
    && scp -q discord-bot/knowledge.md "$HOST:/etc/orien-discord/knowledge.md" \
    && $SSH "$HOST" 'chown orien-discord:orien-discord /etc/orien-discord/knowledge.md && chmod 600 /etc/orien-discord/knowledge.md && systemctl restart orien-discord'); then
    echo "The bot knows this version's User Guide."
else
    echo "Note: the bot's User Guide could not be updated; run: bash discord-bot/deploy.sh" >&2
fi

git -C "$ROOT" add apps/wallet/frontend/src-tauri/tauri.conf.json apps/wallet/frontend/src-tauri/Cargo.toml apps/wallet/frontend/src-tauri/Cargo.lock
git -C "$ROOT" commit -q -m "Wallet app $VERSION" || true
echo "Published Orien $VERSION: $BASE_URL/latest.json"
