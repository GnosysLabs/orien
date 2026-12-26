#!/usr/bin/env bash
# GitHub only. No signing, no release service credentials, no user profile.
set -euo pipefail
unset ORIEN_GENESIS ORIEN_TEST_ID ORIEN_ANDROID_PLAY
root="$PWD"
out="$root/candidate"
cd apps/wallet
if [[ "$PLATFORM" == windows || "$PLATFORM" == mac ]]; then
    cd frontend
    pnpm install --frozen-lockfile
    if [[ "$PLATFORM" == mac ]]; then export VITE_ORIEN_MAC_WALLETCONNECT=true; fi
    pnpm build:desktop
    cd src-tauri
    if [[ "$PLATFORM" == windows ]]; then
        tauri build --ci --no-bundle --config no-updater.json --config no-frontend.json -- --locked
        # RandomX's checks, kept as UTF-16 text by Visual Studio, are left out
        # only when it is built optimized. A
        # wallet that still has them mines at down to half speed.
        if python3 -c 'import sys; sys.exit("outputSize % 64 == 0".encode("utf-16-le") not in open("target/release/orien-wallet.exe", "rb").read())'; then
            echo 'RandomX was built without optimization: see third_party/randomx-rs/build.rs' >&2
            exit 1
        fi
        cp target/release/orien-wallet.exe "$out/"
    else
        target=target/release
        cpu=()
        if [[ "$(uname -m)" != arm64 ]]; then
            rustup target add aarch64-apple-darwin
            cpu=(--target aarch64-apple-darwin)
            target=target/aarch64-apple-darwin/release
        fi
        tauri build --ci ${cpu[@]+"${cpu[@]}"} --bundles app --no-sign --config no-updater.json --config no-frontend.json \
            --config '{"plugins":{"deep-link":{"desktop":{"schemes":["orienwallet"]}}}}' -- --locked
        app="$target/bundle/macos/Orien Wallet.app"
        test "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "$VERSION"
        lipo "$app/Contents/MacOS/orien-wallet" -verify_arch arm64
        plutil -extract CFBundleURLTypes json -o - "$app/Contents/Info.plist" | grep -F orienwallet
        ditto -c -k --keepParent "$app" "$out/mac.zip"
    fi
else
    # The checked-in Gradle and Xcode hooks invoke cargo tauri. Keep them on
    # the exact same CLI as their parent, including the Tauri build session.
    mkdir -p "$HOME/.cargo/bin"
    cat > "$HOME/.cargo/bin/cargo-tauri" <<'SH'
#!/bin/bash
set -eu
if [ "${1:-}" = tauri ]; then shift; fi
exec tauri "$@"
SH
    chmod +x "$HOME/.cargo/bin/cargo-tauri"
    export PATH="$HOME/.cargo/bin:$PATH"
    cargo tauri --version
    if [[ "$PLATFORM" == android ]]; then
        export JAVA_HOME="$JAVA_HOME_21_X64"
        export PATH="$JAVA_HOME/bin:$ANDROID_HOME/build-tools/35.0.0:$PATH"
        export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
        "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" 'platforms;android-36' 'build-tools;35.0.0' 'ndk;28.2.13676358'
        rustup target add aarch64-linux-android
        chmod +x gen/android/gradlew
        cargo tauri android build --ci --apk --features android-mining --target aarch64 --config "{\"version\":\"$VERSION\"}"
        apk=gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk
        aapt dump badging "$apk" > "$out/badging.txt"
        grep -F "versionName='$VERSION'" "$out/badging.txt"
        bash tools/check-android-startup.sh "$apk"
        cp "$apk" "$out/android.apk"
    elif [[ "$PLATFORM" == ios ]]; then
        rustup target add aarch64-apple-ios
        mkdir -p gen/apple/assets gen/apple/Externals/arm64/release
        xcodebuild -version
        cargo tauri ios build --ci --target aarch64 --no-sign --archive-only --config '{"version":"1.8.11"}' --build-number "$IOS_BUILD"
        cd gen/apple
        app='build/orien-wallet_iOS.xcarchive/Products/Applications/Orien Wallet.app'
        test "$(plutil -extract CFBundleVersion raw "$app/Info.plist")" = "1.8.11.$IOS_BUILD"
        test "$(plutil -extract CFBundleIdentifier raw "$app/Info.plist")" = network.orien.wallet
        lib=Externals/arm64/release/libapp.a
        test -s "$lib"
        lipo "$lib" -verify_arch arm64
        # The Mac links this precompiled library in a fresh signed Xcode archive.
        cp "$lib" "$out/"
        cp "$app/Info.plist" "$out/ios.plist"
    else
        exit 1
    fi
fi
cd "$out"
python3 - "$PLATFORM" "$GITHUB_SHA" "$VERSION" "$IOS_BUILD" <<'PY'
import hashlib, json, sys
from pathlib import Path
Path('build.json').write_text(json.dumps(dict(zip(('platform','commit','version','ios_build'),sys.argv[1:]))))
with open('SHA256SUMS','w') as sums:
    for p in sorted(Path('.').iterdir()):
        if p.name != sums.name:
            with p.open('rb') as data:
                print(hashlib.file_digest(data, 'sha256').hexdigest(), p.name, sep='  ', file=sums)
PY
