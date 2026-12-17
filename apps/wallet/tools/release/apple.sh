#!/bin/bash
# Run only from the exact source archive, outside the checkout.
set -euo pipefail
root="$PWD"
wallet="$root/source/apps/wallet"
out="$root/desktop"
tools="$wallet/tools/release"
export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
test -s "$root/request.json"
case "$1" in
mac)
    ditto -x -k mac/mac.zip mac
    app="$root/mac/Orien Wallet.app"
    info="$app/Contents/Info.plist"
    test "$(plutil -extract CFBundleShortVersionString raw "$info")" = "$VERSION"
    test "$(plutil -extract CFBundleIdentifier raw "$info")" = network.orien.wallet
    plutil -extract CFBundleURLTypes json -o - "$info" | grep -F orienwallet
    lipo "$app/Contents/MacOS/orien-wallet" -verify_arch arm64
    cd "$wallet/safari"
    xcodegen -q
    flags=(CODE_SIGNING_ALLOWED=NO)
    if [[ "$MODE" = publish ]]; then
        identity=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: Gnosys Labs.*\)"/\1/p' | head -1)
        test -n "$identity"
        flags=("CODE_SIGN_IDENTITY=$identity")
    fi
    xcodebuild -quiet -project OrienSafari.xcodeproj -target OrienWalletSafari -configuration Release SYMROOT=build "${flags[@]}"
    mkdir -p "$app/Contents/PlugIns"
    ditto "build/Release/Orien Wallet Safari.appex" "$app/Contents/PlugIns/Orien Wallet Safari.appex"
    if [[ "$MODE" = publish ]]; then
        codesign --force --timestamp --options runtime --entitlements "$wallet/Entitlements.plist" --sign "$identity" "$app"
        codesign --verify --strict --deep "$app"
    fi
    mkdir "$root/disk"
    ditto "$app" "$root/disk/Orien Wallet.app"
    ln -s /Applications "$root/disk/Applications"
    hdiutil create -quiet -fs HFS+ -format UDZO -volname 'Orien Wallet' -srcfolder "$root/disk" "$out/Orien-Wallet.dmg"
    hdiutil verify -quiet "$out/Orien-Wallet.dmg"
    if [[ "$MODE" = publish ]]; then
        codesign --timestamp --sign "$identity" "$out/Orien-Wallet.dmg"
        xcrun notarytool submit "$out/Orien-Wallet.dmg" --keychain-profile "${APPLE_KEYCHAIN_PROFILE:-AC_NOTARY}" --wait | tee "$root/notary.log"
        grep -q 'status: Accepted' "$root/notary.log"
        for f in "$out/Orien-Wallet.dmg" "$app"; do xcrun stapler staple "$f"; xcrun stapler validate "$f"; done
        spctl -a -vv "$app"
    fi
    COPYFILE_DISABLE=1 tar -czf "$out/Orien-Wallet.app.tar.gz" -C "$root/mac" 'Orien Wallet.app'
    ;;
ios)
    cd "$wallet/gen/apple"
    mkdir -p assets Externals/arm64/release
    cp "$root/ios/libapp.a" Externals/arm64/release/
    lipo Externals/arm64/release/libapp.a -verify_arch arm64
    python3 - "$root/ios/ios.plist" "$IOS_BUILD" <<'PY'
import plistlib, sys, re
from pathlib import Path
app=Path('orien-wallet_iOS/Info.plist')
ci=plistlib.loads(Path(sys.argv[1]).read_bytes())
info=plistlib.loads(app.read_bytes())
for key, value in [('CFBundleShortVersionString', '1.8.11'),('CFBundleVersion', '1.8.11.'+sys.argv[2])]:
    if ci[key]!=value: raise SystemExit('Incorrect iOS version')
    info[key]=value
info.update(plistlib.loads(Path('../../Info.ios.plist').read_bytes()))
app.write_bytes(plistlib.dumps(info))
# The release library was compiled by GitHub. Avoid invoking a second Rust build.
proj=Path('orien-wallet.xcodeproj/project.pbxproj')
s,n=re.subn(r'(?m)^([ \t]*)shellScript = .*cargo tauri ios xcode-script.*$',r'\1shellScript = "test -s Externals/arm64/release/libapp.a";',proj.read_text())
if n!=1: raise SystemExit('Unexpected Xcode build phases')
proj.write_text(s)
PY
    archive="$root/ios/Wallet.xcarchive"
    flags=(CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO)
    if [[ "$MODE" = publish ]]; then flags=(-allowProvisioningUpdates); fi
    xcodebuild -quiet -project orien-wallet.xcodeproj -scheme orien-wallet_iOS -configuration release \
        -destination 'generic/platform=iOS' -derivedDataPath "$root/ios/derived" -archivePath "$archive" "${flags[@]}" archive
    app="$archive/Products/Applications/Orien Wallet.app"
    test "$(plutil -extract CFBundleVersion raw "$app/Info.plist")" = "1.8.11.$IOS_BUILD"
    if [[ "$MODE" = publish ]]; then
        # Xcode's /usr/bin/rsync must find the matching Apple helper on PATH.
        PATH=/usr/bin:/bin:/usr/sbin:/sbin xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist "$tools/ExportOptions.plist" -exportPath "$root/ios/export" -allowProvisioningUpdates
        cd "$root/ios"
        ditto -x -k 'export/Orien Wallet.ipa' package
        app='package/Payload/Orien Wallet.app'
        codesign --verify --deep --strict "$app"
        codesign -dv --verbose=4 "$app" 2>&1 | grep '^Authority=Apple Distribution:'
        codesign -d --entitlements - --xml "$app" > signed.plist
        test "$(plutil -extract aps-environment raw signed.plist)" = production
        test "$(plutil -extract application-identifier raw signed.plist)" = 4PDUNTF69S.network.orien.wallet
        test "$(plutil -extract CFBundleVersion raw "$app/Info.plist")" = "1.8.11.$IOS_BUILD"
        test "$(plutil -extract CFBundleShortVersionString raw "$app/Info.plist")" = 1.8.11
        test "$(plutil -extract ITSAppUsesNonExemptEncryption raw "$app/Info.plist")" = false
        plutil -extract CFBundleURLTypes json -o - "$app/Info.plist" |grep -F orienwallet
    fi
    ;;
*) exit 2;;
esac
