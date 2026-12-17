#!/bin/bash
set -euo pipefail
export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home}
export ANDROID_HOME=${ANDROID_HOME:-"$HOME/Library/Android/sdk"}
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/build-tools/35.0.0:$PATH"
apk=android/android.apk
zipalign -c -P 16 4 "$apk" || {
    zipalign -P 16 4 "$apk" android/aligned.apk
    apk=android/aligned.apk
}
if [[ "$MODE" = publish ]]; then
    store=${ORIEN_ANDROID_KEYSTORE:-"$HOME/.config/orien/android-release.p12"}
    pass=${ORIEN_ANDROID_KEYPASS:-"$HOME/.config/orien/android-release.pass"}
    # This PKCS12 store uses the same password for the store and its key.
    # Passing the same file twice makes apksigner request a second line.
    apksigner sign --ks "$store" --ks-type PKCS12 --ks-key-alias orien --ks-pass "file:$pass" \
        --out direct/Orien-Wallet.apk "$apk"
    apk=direct/Orien-Wallet.apk
    apksigner verify --print-certs "$apk" >android/cert
    grep -Fx 'Signer #1 certificate SHA-256 digest: 29720767638d11f583ccaf7ce1651622d8ce7f84a9aae17864ac3fe9dcbd5f7d' android/cert
fi
zipalign -c -P 16 4 "$apk"
aapt dump badging "$apk" >android/verified.txt
grep -F "package: name='network.orien.wallet' versionCode='$ANDROID_CODE' versionName='$VERSION'" android/verified.txt
aapt dump xmltree "$apk" AndroidManifest.xml |grep android:scheme |grep -F orienwallet
bash source/apps/wallet/tools/check-android-startup.sh "$apk"
