# Orien Wallet for Android

| Channel | Android application ID | Package | On-device mining |
| --- | --- | --- | --- |
| Direct download | `network.orien.wallet` | APK | Included |
| Google Play | `network.orien.wallet.play` | AAB | Excluded |

The existing direct APK release workflow still uses `tauri.android.conf.json`, which enables the Rust mining engine. The Play build uses a separate staging directory and excludes RandomX, the mining and rig commands, the Android mining service, and the APK self-updater. The two apps use separate Android storage and can coexist.

## Direct APK updates

Before distributing an APK, put the Android SDK build-tools directory on PATH and run `bash tools/check-android-startup.sh path/to/Orien-Wallet.apk`. This checks the JNI startup method in the final DEX after shrinking. Confirm a cold launch on a test device as well.

Build with `cargo tauri android build --ci --apk --features android-mining --target aarch64`. Check the release certificate and increasing version code, then sign the APK with the wallet update key. Stage the APK, its checksums and its signed update metadata in `wallet/android/<version>/`. The metadata must include `platforms.android-aarch64` and the immutable APK URL for that version.

The app checks `/wallet/latest.json?…&os=android`. Nginx serves `wallet/android/current/latest.json` for that query and falls back to the shared feed when the Android file is absent. The download link `wallet/Orien-Wallet.apk` points to `android/current/Orien-Wallet.apk`. After verifying the upload, atomically switch the `android/current` symlink to the version directory to update both paths. Keep the desktop feed independent.

## Google Play bundle

From this directory, use Terminal on macOS. The helper uses the default Android SDK location, SDK 36, Build Tools 35.0.0, NDK 28.2.13676358, an installed JDK, Rust 1.96.1 with the arm64 Android standard library, and Gradle 8.14.3 with cached dependencies. It fails if a required tool is absent and cannot provision it.

To check staging and installed tools without compiling or packaging, run:

```sh
python3 tools/build-android-play.py --version 2.0.6 --preflight
```

Build the unsigned bundle with:

```sh
python3 tools/build-android-play.py --version 2.0.6
```

The script writes the verified bundle to `target/play-output/`. Sign it with the Play upload key using your normal release process. The build does not use the APK signing key or publish the bundle. Firebase push is not configured for the separate Play application ID.

The helper stages copies of sources, Cargo caches and the required Gradle cache under `/private/tmp/orien-android-play-*`. Build processes receive a minimal environment. The macOS process sandbox confines writes to staging and allows network traffic only over loopback, which Tauri and Gradle need for interprocess communication. Rustup, SDK auto-provisioning and the downloading Gradle wrapper are disabled for this build. Missing cached dependencies cause an error. If the process sandbox or its loopback check fails, the helper stops before copying caches. The staging directory is removed on normal exit and handled failure.
