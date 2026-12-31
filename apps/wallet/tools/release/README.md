# Orien Wallet releases

Start on the release Mac, in a clean checkout of the latest merged main revision. Use the existing Mac Terminal for a live release. The default action is a rehearsal. The scripts never operate an installed wallet or read a user profile.

## Rehearse without signing or publishing

```sh
bash apps/wallet/release.sh 2.0.17 --ios-build 39
```

Use the desired desktop and direct Android version plus a separate TestFlight build number. This starts two read-only GitHub Actions runs, one for computers and Android and one for the iPhone, and downloads the verified artifacts to a unique directory under `~/.orien-release/runs`. Signed builds cannot reuse a rehearsal. To inspect an existing successful rehearsal within the two-day artifact retention window, add `--rehearse-run RUN_ID --rehearse-iphone-run RUN_ID` with the same version and build number.

The Mac fetches only reviewed source from Git, checks the GitHub archive digests, source IDs, versions and checksums, then checks packaging on the Mac and Windows PC. No credentials used for distributing apps are needed for this path. It needs authenticated GitHub CLI and SSH access to the packaging PC. The checks include WebKit drawing known pixels, Android's minified startup bridge, Apple architectures and versions, and Windows installer packaging. They do not prove that the full application launches on real devices.

## Publish an authorized release

Sign in to SimplySign Desktop on the Windows PC when packaging approaches. Run the following in the Mac Terminal with the approved version and notes. The iPhone build number defaults to the next number on TestFlight.

```sh
bash apps/wallet/release.sh VERSION --publish --notes "Approved release notes"
```

The Mac asks once for the updater password after platform packaging, or for Touch ID once it is set up (see below). The GitHub workflow itself has no signing or publication step. It never receives private signing keys. The Mac builds the small Safari extension and packages and notarizes the Mac application. It relinks the GitHub iOS library into a locally signed Xcode archive for TestFlight. The Android APK uses the existing Android key. The Windows PC signs the app, uninstaller and installer. Only then does the Mac sign and independently verify the four direct updates. This workflow does not submit an App Store release or a Google Play bundle.

The Mac stages files outside the download directory and checks them against the local manifest. TestFlight distribution to the existing Beta Testers group is a real release. After staging, direct downloads and TestFlight publish in parallel. Either channel can succeed independently if the other fails.

The iPhone has its own GitHub run and its own `iphone` folder in the release folder. Computers and Android are packaged, signed and published without waiting for it. Nothing goes to TestFlight before they are signed and staged. If a build fails, its failed jobs run once more by themselves. If the iPhone build fails again, the rest still goes out and the release ends with an error; fix or rerun its run, then go on with `bash apps/wallet/release.sh VERSION --finish-iphone RELEASE_FOLDER/iphone`. The builds are kept for two days. Signing the iPhone app can come after the Touch ID, so leave the Mac unlocked until TestFlight has it.

 Inspect the run directory, current feeds and App Store Connect before retrying. Do not reuse an uploaded iPhone build number. The website uses a lock, restores previous feeds on an origin check failure, and the Mac confirms the public downloads. A public verification failure after the switch requires checking the live state.

## Touch ID for the update key

The first time the update key's password is typed during a release (and opens the key), it is sealed to the Mac's Secure Enclave in `~/.orien-release/wallet-update.touchid`, next to the key. Later releases ask for Touch ID (or the Mac's own password) instead. The sealed copy only opens on that Mac after Touch ID; no plain copy is written and nothing goes in git. To set it up without a release, run `python3 apps/wallet/tools/release/update_password.py setup` in the Mac Terminal (type the password once, then touch Touch ID once). If Touch ID is refused or the password changes, signing falls back to typing it and keeps the new one. `update_password.py forget` removes the kept copy.

## Local prerequisites

- Keep the existing Apple Developer ID, notarization profile, Xcode provisioning, App Store Connect credentials, Android release keystore and update key on the release Mac. Keep SimplySign and the Windows SDK on the Windows PC. Configure SSH host aliases in the private `~/.config/orien/release-hosts.json` file using fields `windows` and `web`.
- Use Python 3.11 or newer, GitHub CLI, Rust and Tauri CLI, Xcode and XcodeGen, Android build tools 35 with Java 21, rsync and SSH on the Mac. The deployment host uses the existing Orien layout, nginx feed map, flock, Python and unsquashfs. A desktop-only development build can still be made with `--local-desktop VERSION`. It cannot publish or contact the old Linux build PC.
- Linux hotfixes and Android have independent feeds. Every full release must be newer than all public desktop and Android versions. The iPhone stays on the existing TestFlight version train. The standard release does not modify the source checkout to bump versions. Each release records the exact commit, run, platform checksums and build number.

Builds run on the free standard GitHub hosts by default. For a rush release add `--fast`, which uses paid GitHub larger runners: `orien-linux-16core` (Linux and Android) and `orien-windows-16core` (created in the GnosysLabs organization settings under Actions > Runners) and GitHub's `macos-26-xlarge` (M2 Pro) for the Apple jobs. The standard Mac host defaults to `macos-26-intel` (macos-15 has Xcode 16, which failed the iOS check).

If GitHub cancels a Mac job before assigning a host, retry just the failed jobs for the same run, before the release tool sees it fail. During an Apple silicon capacity shortage, a fresh rehearsal can use `--apple-runner macos-26-intel`. The Intel runner still compiles for Apple silicon. Both Apple jobs check the target architecture. Combine only the two runs of one release, never files of different source revisions.
