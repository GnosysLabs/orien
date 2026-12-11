#!/usr/bin/env bash
# Builds, signs and publishes a new version of Orien Wallet: the desktop app,
# and the Android app (an APK from orien.network, not the Play Store).
#
# Usage, from anywhere:
#   bash apps/wallet/release.sh 0.2.0                 build and publish
#   bash apps/wallet/release.sh 0.2.0 --minimum 0.2.0 also tell older copies
#                                                      they no longer work
#   bash apps/wallet/release.sh 0.2.0 --no-publish    build only, to check
#   bash apps/wallet/release.sh 0.2.0 --no-android    leave Android out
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
#      for the key's password once, only after every other check has passed
#      (files, tools, disk space, Apple's notary login, the build machines,
#      the upload server), and reuses it for every signature in the run. If
#      the login keychain holds an "orien-update-key" item, it is read from
#      there instead and nothing is asked:
#        security add-generic-password -a "$USER" -s orien-update-key -w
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
# Files named on the command line are relative to where it was run from,
# not to this folder.
CALLER=$(pwd)
cd "$(dirname "$0")"
APP=$(pwd)
ROOT=$(cd ../.. && pwd)
absolute() { case $1 in /*) echo "$1" ;; *) echo "$CALLER/$1" ;; esac; }

VERSION=${1:?"say which version, such as: bash apps/wallet/release.sh 0.2.0"}
shift
MINIMUM=""
PUBLISH=1
ANDROID=1
WINDOWS=""
LINUX=""
while [ $# -gt 0 ]; do
    case $1 in
        --minimum) MINIMUM=${2:?"--minimum needs a version"}; shift 2 ;;
        --no-publish) PUBLISH=0; shift ;;
        --no-android) ANDROID=0; shift ;;
        --windows) WINDOWS=$(absolute "${2:?--windows needs a file}"); shift 2 ;;
        --linux) LINUX=$(absolute "${2:?--linux needs a file}"); shift 2 ;;
        *) echo "unknown option: $1" >&2; exit 1 ;;
    esac
done

HOST=root@cyphers-vps
WEB_ROOT=/var/www/orien.network
BASE_URL=https://orien.network/wallet
SSH="ssh -o BatchMode=yes -o ConnectTimeout=10"
TARGET=aarch64-apple-darwin
KEY=${ORIEN_UPDATE_KEY:-$HOME/.orien-release/wallet-update.key}
# Optional: the update key's password kept in the login keychain, so a release
# never asks for it. Nothing stores it there but you:
#   security add-generic-password -a "$USER" -s orien-update-key -w
KEYCHAIN_ITEM=${ORIEN_UPDATE_KEY_KEYCHAIN:-orien-update-key}

# Every check that can fail runs here, before the password is asked for, so
# the password is never typed for a run that then stops.
echo "Checking everything before the build"
PROBLEMS=()
problem() { PROBLEMS+=("$1"); }
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || problem "a version looks like 0.2.0, not $VERSION"
[ -z "$MINIMUM" ] || [[ $MINIMUM =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || problem "--minimum looks like 0.2.0, not $MINIMUM"
for file in "$WINDOWS" "$LINUX"; do
    [ -z "$file" ] && continue
    [ -f "$file" ] || { problem "no file at $file"; continue; }
    [[ $(basename "$file") == *"$VERSION"* ]] || problem "$file is not version $VERSION"
done
[ -f "$KEY" ] || problem "no update key at $KEY"
if [ $PUBLISH = 1 ] && [ -n "$(git -C "$ROOT" status --porcelain -- apps/wallet)" ]; then
    problem "apps/wallet has uncommitted changes; commit them first, so every release is in git"
fi
for tool in cargo rustup python3 xcodegen xcodebuild shasum rsync ssh; do
    command -v "$tool" >/dev/null || problem "$tool is not installed or not on PATH"
done
cargo tauri --version >/dev/null 2>&1 || problem "the Tauri CLI is missing (cargo install tauri-cli)"
FREE_GB=$(df -g "$APP" | awk 'NR == 2 { print $4 }')
[ "${FREE_GB:-0}" -ge 15 ] || problem "only ${FREE_GB:-0} GB free on this Mac; a release needs at least 15 GB"
if [ $ANDROID = 1 ]; then
    export JAVA_HOME=${JAVA_HOME:-/Applications/Android Studio.app/Contents/jbr/Contents/Home}
    export ANDROID_HOME=${ANDROID_HOME:-$HOME/Library/Android/sdk}
    [ -x "$JAVA_HOME/bin/java" ] || problem "no Java at $JAVA_HOME (Android Studio)"
    [ -d "$ANDROID_HOME" ] || problem "no Android SDK at $ANDROID_HOME"
    if [ -z "${NDK_HOME:-}" ]; then
        NDK_HOME=$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1 || true)
    fi
    export NDK_HOME
    [ -n "$NDK_HOME" ] && [ -d "$NDK_HOME" ] || problem "no Android NDK in $ANDROID_HOME/ndk"
    ls -d "$ANDROID_HOME"/build-tools/* >/dev/null 2>&1 || problem "no Android build-tools in $ANDROID_HOME"
    [ -f "$HOME/.config/orien/android-release.p12" ] || problem "no Android release key at ~/.config/orien/android-release.p12"
fi
if [ -z "${APPLE_SIGNING_IDENTITY:-}" ]; then
    # The company's certificate first (Gnosys Labs LLC, since 2026-11-17),
    # then any other Developer ID one.
    APPLE_SIGNING_IDENTITY=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | awk '/Gnosys Labs/ { print; found = 1; exit } { rest[NR] = $0 } END { if (!found && NR) print rest[1] }')
fi
NOTARY=${APPLE_KEYCHAIN_PROFILE:-AC_NOTARY}
if [ -n "$APPLE_SIGNING_IDENTITY" ]; then
    xcrun notarytool history --keychain-profile "$NOTARY" >/dev/null 2>&1 \
        || problem "Apple's notary service refused the '$NOTARY' login. Check the agreements at developer.apple.com/account."
fi
BUILD_OTHERS=0
if [ -z "$WINDOWS$LINUX" ] && [ -f "$ROOT/private/wallet-builds.sh" ]; then
    BUILD_OTHERS=1
    # The build machines must answer now, not twenty minutes into the build.
    if grep -q -- '--check' "$ROOT/private/wallet-builds.sh"; then
        CHECK=$(bash "$ROOT/private/wallet-builds.sh" --check 2>&1) || problem "a Windows or Linux build machine isn't ready: $CHECK"
    fi
fi
if [ $PUBLISH = 1 ]; then
    $SSH "$HOST" true 2>/dev/null || problem "can't reach $HOST to upload (is the SSH agent, such as Secretive, unlocked?)"
fi
if [ ${#PROBLEMS[@]} -gt 0 ]; then
    echo "Nothing was built, and no password was asked for, because:" >&2
    printf '  - %s\n' "${PROBLEMS[@]}" >&2
    exit 1
fi
if [ -n "$APPLE_SIGNING_IDENTITY" ]; then
    echo "Signing as: $APPLE_SIGNING_IDENTITY"
    export APPLE_SIGNING_IDENTITY
else
    echo "Note: no Developer ID certificate on this Mac, so Macs will warn before opening the downloaded app."
fi

# The password, once per run: from the environment, else the keychain item
# above if you made one, else asked here. Checked straight away by signing a
# scratch file, so a mistyped password stops the run now, before any build,
# and every signing step below reuses it.
PASSWORD_FROM=environment
if [ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]; then
    if TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$(security find-generic-password -s "$KEYCHAIN_ITEM" -w 2>/dev/null); then
        PASSWORD_FROM=keychain
    else
        read -r -s -p "Password for the update key: " TAURI_SIGNING_PRIVATE_KEY_PASSWORD
        echo
        PASSWORD_FROM=typed
    fi
fi
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
PROBE=$(mktemp -d)
echo probe >"$PROBE/probe"
if ! env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$PROBE/probe" >/dev/null 2>&1; then
    rm -rf "$PROBE"
    echo "That password doesn't open the update key ($PASSWORD_FROM). Nothing was built." >&2
    exit 1
fi
rm -rf "$PROBE"
export TAURI_SIGNING_PRIVATE_KEY=$KEY
echo "Update key unlocked; it won't be asked for again in this run."

echo "Setting the version to $VERSION"
python3 - "$VERSION" <<'PY'
import json, re, sys
version = sys.argv[1]
config = json.load(open("tauri.conf.json"))
config["version"] = version
with open("tauri.conf.json", "w") as f:
    json.dump(config, f, indent=2)
    f.write("\n")
cargo = open("Cargo.toml").read()
cargo = re.sub(r'(?m)^version = "[^"]*"', f'version = "{version}"', cargo, count=1)
open("Cargo.toml", "w").write(cargo)
PY

# Windows and Linux, built on their own machines at the same time as the Mac
# copy, from exactly this source (the version just set included).
OTHERS_PID=""
OTHERS=$APP/target/others-$VERSION
if [ $BUILD_OTHERS = 1 ]; then
    rm -rf "$OTHERS" && mkdir -p "$OTHERS"
    (cd "$ROOT" && git archive -o "$OTHERS/source.tar" "$(git stash create 2>/dev/null || true)" 2>/dev/null \
        || git archive -o "$OTHERS/source.tar" HEAD)
    echo "Building the Windows and Linux copies at the same time (log: $OTHERS/build.log)"
    bash "$ROOT/private/wallet-builds.sh" "$VERSION" "$OTHERS/source.tar" "$OTHERS" >"$OTHERS/build.log" 2>&1 &
    OTHERS_PID=$!
    trap '[ -n "$OTHERS_PID" ] && kill "$OTHERS_PID" 2>/dev/null' EXIT
fi

echo "Building the Safari extension"
# Built and signed on its own, then placed inside the app (Contents/PlugIns)
# by Tauri, before Tauri signs the app around it.
(cd "$APP/safari" && rm -rf build OrienSafari.xcodeproj && xcodegen -q \
    && xcodebuild -quiet -project OrienSafari.xcodeproj -target OrienWalletSafari -configuration Release SYMROOT=build \
        ${APPLE_SIGNING_IDENTITY:+CODE_SIGN_IDENTITY="$APPLE_SIGNING_IDENTITY"})
SAFARI='{"bundle":{"macOS":{"files":{"PlugIns/Orien Wallet Safari.appex":"safari/build/Release/Orien Wallet Safari.appex"}}}}'

echo "Building Orien $VERSION for Macs with Apple chips"
rustup target add $TARGET >/dev/null
# Built for the live network: the genesis file in web/public/network.
# Tauri signs the app here; notarizing is done below, with the keychain
# login, so Tauri is not given Apple credentials of its own.
env -u ORIEN_GENESIS -u APPLE_ID -u APPLE_PASSWORD -u APPLE_API_KEY -u APPLE_API_ISSUER \
    cargo tauri build --target $TARGET --config "$SAFARI"

BUNDLE=$APP/target/$TARGET/release/bundle
OUT=$APP/target/release-$VERSION
rm -rf "$OUT" && mkdir -p "$OUT"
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
env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/Orien-Wallet.app.tar.gz" >/dev/null
SIGNATURE=$(cat "$OUT/Orien-Wallet.app.tar.gz.sig")
FILES=(Orien-Wallet.dmg Orien-Wallet.app.tar.gz)

# Android: Orien's Android release key signs it as it builds. Its
# certificate must be this one, or phones with Orien Wallet refuse it.
ANDROID_CERT=29720767638d11f583ccaf7ce1651622d8ce7f84a9aae17864ac3fe9dcbd5f7d
ANDROID_SIGNATURE=""
if [ $ANDROID = 1 ]; then
    echo "Building Orien $VERSION for Android"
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
    env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/Orien-Wallet-setup.exe" >/dev/null
    WINDOWS_SIGNATURE=$(cat "$OUT/Orien-Wallet-setup.exe.sig")
    FILES+=(Orien-Wallet-setup.exe)
fi
if [ -n "$LINUX" ]; then
    cp "$LINUX" "$OUT/Orien-Wallet.AppImage"
    chmod a+rx "$OUT/Orien-Wallet.AppImage"
    env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/Orien-Wallet.AppImage" >/dev/null
    LINUX_SIGNATURE=$(cat "$OUT/Orien-Wallet.AppImage.sig")
    FILES+=(Orien-Wallet.AppImage)
fi
(cd "$OUT" && shasum -a 256 "${FILES[@]}" > SHA256SUMS)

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

git -C "$ROOT" add apps/wallet/tauri.conf.json apps/wallet/Cargo.toml apps/wallet/Cargo.lock
git -C "$ROOT" commit -q -m "Wallet app $VERSION" || true
echo "Published Orien $VERSION: $BASE_URL/latest.json"
