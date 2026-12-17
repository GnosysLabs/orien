#!/usr/bin/env python3
"""Build an unsigned, arm64 Play AAB using the locally installed toolchain."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from tempfile import NamedTemporaryFile, TemporaryDirectory
from zipfile import ZipFile

APP = Path(__file__).resolve().parents[1]
REPO = APP.parents[1]
GENESIS = "web/public/network/genesis.json"
TARGET = "aarch64-linux-android"
RUST_RELEASE = "1.96.1"
RUST_HOST = "aarch64-apple-darwin"
GRADLE_VERSION = "8.14.3"
NDK_VERSION = "28.2.13676358"
SDK_PLATFORM = "android-36"
BUILD_TOOLS = "35.0.0"
SANDBOX = "/usr/bin/sandbox-exec"
SYSTEM_PATH = "/usr/bin:/bin:/usr/sbin:/sbin"
SOURCE_DIRS = (
    "apps/wallet/src/", "apps/wallet/ui/", "apps/wallet/icons/",
    "apps/wallet/capabilities/", "apps/wallet/gen/android/",
    "crates/", "third_party/",
)
SOURCE_FILES = {
    "Cargo.toml", "Cargo.lock", GENESIS,
    "apps/wallet/frontend/src-tauri/src/youtube.rs",
    *(f"apps/wallet/{name}" for name in (
        "Cargo.toml", "Cargo.lock", "build.rs", "tauri.conf.json", "tauri.android.conf.json",
    )),
}
CREDENTIAL_EXTENSIONS = {".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".pass", ".wallet"}


def stage_source(stage, env):
    files = subprocess.check_output(
        ["/usr/bin/git", "-c", "core.fsmonitor=false", "-C", str(REPO), "ls-files",
         "-z", "--cached", "--others", "--exclude-standard"],
        env=env,
    )
    for path in sorted(set(os.fsdecode(files).split("\0"))):
        if not (path.startswith(SOURCE_DIRS) or path in SOURCE_FILES):
            continue
        name = Path(path).name.lower()
        if (name == "google-services.json" or name == "local.properties"
                or name.startswith((".env", "credentials", "secrets"))
                or Path(name).suffix in CREDENTIAL_EXTENSIONS):
            continue
        source = REPO / path
        if source.is_file() and source.resolve() == source:
            destination = stage / path
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, destination)


def require(path, condition):
    if not condition:
        raise SystemExit(f"Required installed input is missing: {path}")
    return path


def installed_tools(home):
    sdk = (home / "Library/Android/sdk").resolve()
    require(sdk / f"platforms/{SDK_PLATFORM}/android.jar",
            (sdk / f"platforms/{SDK_PLATFORM}/android.jar").is_file())
    aapt2 = sdk / "build-tools" / BUILD_TOOLS / "aapt2"
    require(aapt2, aapt2.is_file())
    ndks = sorted((sdk / "ndk").iterdir()) if (sdk / "ndk").is_dir() else []
    ndk = sdk / "ndk" / NDK_VERSION
    # Tauri selects the last entry in the SDK NDK directory, regardless of
    # NDK_HOME. Refuse a different selection before either build stage runs.
    if not ndks or ndks[-1] != ndk:
        raise SystemExit(f"Tauri must select the installed NDK {NDK_VERSION} for this Play build.")
    require(ndk, (ndk / "source.properties").is_file() and
            any(ndk.glob(f"toolchains/llvm/prebuilt/*/bin/{TARGET}24-clang")))
    java_choices = (
        Path("/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home"),
        Path("/usr/local/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home"),
        Path("/Applications/Android Studio.app/Contents/jbr/Contents/Home"),
    )
    java = next((path.resolve() for path in java_choices if (path / "bin/java").is_file()), None)
    if java is None:
        raise SystemExit("No installed JDK was found in the supported locations.")
    toolchains = home / ".rustup/toolchains"
    rust_choices = (toolchains / f"{RUST_RELEASE}-{RUST_HOST}", toolchains / f"stable-{RUST_HOST}")
    rust = next((path.resolve() for path in rust_choices
                 if (path / "bin/cargo").is_file() and (path / "bin/rustc").is_file()
                 and any((path / f"lib/rustlib/{TARGET}/lib").glob("libstd-*.rlib"))), None)
    if rust is None:
        raise SystemExit(f"Rust {RUST_RELEASE} and its {TARGET} standard library must already be installed.")
    cargo = home / ".cargo"
    cli = require(cargo / "bin/cargo-tauri", (cargo / "bin/cargo-tauri").is_file())
    gradle_home = home / ".gradle"
    dist = next((path.parent.parent for path in sorted(
        (gradle_home / f"wrapper/dists/gradle-{GRADLE_VERSION}-bin").glob(
            f"*/gradle-{GRADLE_VERSION}/bin/gradle"
        )
    ) if path.is_file()), None)
    if dist is None:
        raise SystemExit(f"Gradle {GRADLE_VERSION} must already be unpacked in the default Gradle cache.")
    return {"sdk": sdk, "ndk": ndk, "java": java, "rust": rust, "cargo": cargo, "cli": cli,
            "gradle": dist, "gradle_home": gradle_home}


def build_env(stage, tools):
    # Start with an allowlist. Caller variables, including signing tokens,
    # Java options, Gradle init settings and Cargo wrappers, are not inherited.
    for name in ("bin", "home", "tmp", "cargo-home", "gradle-home", "android-home"):
        (stage / name).mkdir()
    return {
        "PATH": f"{stage / 'bin'}:{tools['rust'] / 'bin'}:{tools['java'] / 'bin'}:{SYSTEM_PATH}",
        "HOME": str(stage / "home"),
        "TMPDIR": str(stage / "tmp"),
        "TMP": str(stage / "tmp"),
        "TEMP": str(stage / "tmp"),
        "LANG": "en_US.UTF-8",
        "JAVA_HOME": str(tools["java"]),
        "JAVA_TOOL_OPTIONS": f"-Duser.home={stage / 'home'} -Djava.io.tmpdir={stage / 'tmp'}",
        "GRADLE_USER_HOME": str(stage / "gradle-home"),
        "ANDROID_HOME": str(tools["sdk"]),
        "ANDROID_SDK_ROOT": str(tools["sdk"]),
        "ANDROID_USER_HOME": str(stage / "android-home"),
        "NDK_HOME": str(tools["ndk"]),
        "CARGO_HOME": str(stage / "cargo-home"),
        "CARGO_NET_OFFLINE": "true",
        "CARGO_TARGET_DIR": str(stage / "target"),
        "RUSTC": str(tools["rust"] / "bin/rustc"),
        "RUSTUP_HOME": str(stage / "no-rustup"),
        "ORIEN_ANDROID_PLAY": "1",
        "ORIEN_PLAY_GRADLE": str(stage / "gradle/bin/gradle"),
    }


def sandbox_profile(outer, stage, home, tools):
    # Deny external sockets and writes outside this build. Reads from the
    # user's actual home are limited to the installed SDK and Rust/JDK files.
    profile = outer / "play.sb"
    tool_reads = "\n".join(f"(allow file-read* (subpath {json.dumps(str(tools[k]))}))"
                           for k in ("sdk", "rust", "java"))
    # NDK Clang resolves its executable through each SDK parent. Without
    # metadata on those directories it loses its builtin headers and linker.
    sdk_parents = "\n".join(
        f"(allow file-read-metadata (literal {json.dumps(str(parent))}))"
        for parent in tools["sdk"].parents if parent == home or home in parent.parents
    )
    profile.write_text(f"""(version 1)
(allow default)
(deny file-write*)
(allow file-write* (subpath {json.dumps(str(stage))}))
(allow file-write-data (literal "/dev/null"))
(deny file-read* (subpath {json.dumps(str(home))}))
{sdk_parents}
{tool_reads}
(deny network*)
(allow network-bind)
(allow network-inbound (local ip "localhost:*"))
(allow network-outbound (remote ip "localhost:*"))
""")
    return [SANDBOX, "-f", str(profile)]


def check_sandbox(sandbox, stage, env):
    # The blocked write targets our own throwaway directory, never user data.
    # UDP connect checks the socket policy without sending a datagram.
    probe = """
import errno, pathlib, socket

def denied(action):
    try:
        action()
    except OSError as error:
        if error.errno in (errno.EPERM, errno.EACCES):
            return
        raise
    raise SystemExit("Expected the operation to be denied")

work = pathlib.Path.cwd()
(work / "write-probe").write_text("ok")
denied(lambda: (work.parent / "blocked-write-probe").write_text("unexpected"))
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as external:
    denied(lambda: external.connect(("192.0.2.1", 9)))
with socket.socket() as server:
    server.bind(("127.0.0.1", 0))
    server.listen()
    with socket.create_connection(server.getsockname(), timeout=2) as client:
        with server.accept()[0] as peer:
            client.sendall(b"x")
            assert peer.recv(1) == b"x"
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as receiver:
    receiver.bind(("127.0.0.1", 0))
    receiver.settimeout(2)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
        sender.sendto(b"ok", receiver.getsockname())
    assert receiver.recv(2) == b"ok"
"""
    result = subprocess.run([*sandbox, sys.executable, "-I", "-B", "-S", "-c", probe],
                            cwd=stage, env=env)
    if result.returncode:
        raise SystemExit("Play build stopped before staging caches: the required process sandbox "
                         "could not restrict writes and external sockets while allowing loopback.")


def clone_cached(source, target, env):
    require(source, source.is_dir())
    # macOS cp uses APFS cloning when available. Preserve symlinks as such;
    # the sandbox still controls access to their targets.
    target.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["/bin/cp", "-cRP", str(source), str(target)], env=env, check=True)


def stage_caches(stage, tools, env):
    cargo_registry = tools["cargo"] / "registry"
    for name in ("index", "cache", "src"):
        clone_cached(cargo_registry / name, stage / "cargo-home/registry" / name, env)
    for name in ("bin", "lib"):
        clone_cached(tools["gradle"] / name, stage / "gradle" / name, env)
    clone_cached(tools["gradle_home"] / "caches/modules-2", stage / "gradle-home/caches/modules-2", env)
    shutil.copy2(tools["cli"], stage / "bin/cargo-tauri")
    blocked = stage / "bin/rustup"
    blocked.write_text('#!/bin/sh\nprintf "%s\\n" "Rustup is disabled for the offline Play build." >&2\nexit 1\n')
    blocked.chmod(0o700)


def stage_android(app):
    project = app / "gen/android"
    # Tauri expects gradlew. Use the private, already-unpacked distribution
    # directly so there is no wrapper download path, even before Settings.
    wrapper = project / "gradlew"
    wrapper.write_text('#!/bin/sh\nexec "$ORIEN_PLAY_GRADLE" --offline --no-daemon --no-watch-fs "$@"\n')
    wrapper.chmod(0o700)
    properties = project / "gradle.properties"
    with properties.open("a") as config:
        config.write("\nandroid.builder.sdkDownload=false\n"
                     "org.gradle.java.installations.auto-download=false\n"
                     "kotlin.compiler.execution.strategy=in-process\n")
    gradle = project / "app/build.gradle.kts"
    text = gradle.read_text()
    declaration = "    compileSdk = 36\n"
    if text.count(declaration) != 1:
        raise SystemExit("Could not pin the installed NDK in the staged Android build.")
    android_tools = f'    buildToolsVersion = "{BUILD_TOOLS}"\n    ndkVersion = "{NDK_VERSION}"\n'
    gradle.write_text(text.replace(declaration, declaration + android_tools))


def check_staged_rust(app, tools, env, sandbox):
    lines = subprocess.check_output([*sandbox, "rustc", "-vV"], cwd=app, env=env, text=True).splitlines()
    if f"release: {RUST_RELEASE}" not in lines or f"host: {RUST_HOST}" not in lines:
        raise SystemExit(f"Expected installed rustc {RUST_RELEASE} ({RUST_HOST}); no update was attempted.")
    sysroot = Path(subprocess.check_output(
        [*sandbox, "rustc", "--print", "sysroot"], cwd=app, env=env, text=True
    ).strip()).resolve()
    libs = sysroot / f"lib/rustlib/{TARGET}/lib"
    if sysroot != tools["rust"] or not any(libs.glob("libstd-*.rlib")):
        raise SystemExit(f"The pinned compiler is missing its installed {TARGET} standard library.")


def verify_native(library):
    if not library.startswith(b"\x7fELF"):
        raise SystemExit("The Play library is not an Android ELF binary.")
    for symbol in (b"randomx_calculate_hash", b"randomx_create_vm", b"randomx_init_dataset"):
        if symbol in library:
            raise SystemExit(f"Unexpected RandomX code in Play library: {symbol.decode()}")


def verify(bundle):
    with ZipFile(bundle) as archive:
        manifest = archive.read("base/manifest/AndroidManifest.xml")
        if b"network.orien.wallet.play" not in manifest:
            raise SystemExit("AAB is missing the Play application ID.")
        for entry in (b"MineService", b"FOREGROUND_SERVICE_SPECIAL_USE", b"REQUEST_INSTALL_PACKAGES"):
            if entry in manifest:
                raise SystemExit(f"Unexpected capability in Play manifest: {entry.decode()}")
        for path in archive.namelist():
            if re.fullmatch(r"base/dex/classes[0-9]*\.dex", path):
                dex = archive.read(path)
                for klass in (b"Mine", b"MineService", b"Power", b"Updates"):
                    if b"Lnetwork/orien/wallet/" + klass + b";" in dex:
                        raise SystemExit(f"Unexpected direct APK class in Play DEX: {klass.decode()}")
        library = archive.read("base/lib/arm64-v8a/liborien_wallet_lib.so")
        verify_native(library)
        if any(re.fullmatch(r"META-INF/[^/]+\.(?:RSA|DSA|EC)", name) for name in archive.namelist()):
            raise SystemExit("Expected an unsigned AAB.")



def set_version(app, version):
    for file in ("Cargo.toml", "Cargo.lock"):
        path = app / file
        text, changed = re.subn(r'(name = "orien-wallet"\nversion = ")[^"]+(")', rf"\g<1>{version}\2", path.read_text())
        if changed != 1:
            raise SystemExit(f"Expected one orien-wallet package version in {file}.")
        path.write_text(text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", default="2.0.6")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--preflight", action="store_true", help="stage and check tools without building")
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version):
        parser.error("--version must be a numeric MAJOR.MINOR.PATCH")
    if sys.platform != "darwin" or not Path(SANDBOX).is_file():
        raise SystemExit("The offline Play build requires the macOS process sandbox.")
    output = (args.output or APP / "target" / "play-output" / f"Orien-Wallet-Play-{args.version}-unsigned.aab").resolve()
    if not args.preflight and output.exists():
        parser.error(f"Output already exists: {output}")
    home = Path.home().resolve()
    tools = installed_tools(home)
    with TemporaryDirectory(prefix="orien-android-play-", dir="/private/tmp") as scratch:
        outer = Path(scratch)
        stage = outer / "work"
        stage.mkdir()
        env = build_env(stage, tools)
        sandbox = sandbox_profile(outer, stage, home, tools)
        check_sandbox(sandbox, stage, env)
        stage_source(stage, env)
        stage_caches(stage, tools, env)
        app = stage / "apps/wallet"
        set_version(app, args.version)
        stage_android(app)
        check_staged_rust(app, tools, env, sandbox)
        if args.preflight:
            subprocess.run([*sandbox, "cargo", "tree", "--offline", "--locked", "--target", TARGET, "--depth", "0"],
                           cwd=app, env=env, check=True)
            subprocess.run([*sandbox, str(env["ORIEN_PLAY_GRADLE"]), "--offline", "--version"],
                           cwd=app / "gen/android", env=env, check=True)
            print("Play preflight passed. No bundle was built.")
            return
        config = {"version": args.version, "build": {"features": []}}
        built = subprocess.run([*sandbox, "cargo", "tauri", "android", "build", "--ci", "--aab",
                                "--target", "aarch64", "--config", json.dumps(config), "--", "--locked"],
                               cwd=app, env=env)
        if built.returncode:
            native = stage / f"target/{TARGET}/release/liborien_wallet_lib.so"
            if native.is_file():
                verify_native(native.read_bytes())
                print("The arm64 native library compiled without RandomX. AAB packaging failed.")
            raise SystemExit(built.returncode)
        bundles = list((app / "gen/android/app/build/outputs/bundle").glob("universalRelease/*.aab"))
        if len(bundles) != 1:
            raise SystemExit(f"Expected one Play AAB, found {len(bundles)}.")
        verify(bundles[0])
        output.parent.mkdir(parents=True, exist_ok=True)
        with bundles[0].open("rb") as source, NamedTemporaryFile(
            dir=output.parent, prefix=".orien-play-"
        ) as destination:
            shutil.copyfileobj(source, destination)
            destination.flush()
            os.link(destination.name, output)
    print(output)


if __name__ == "__main__":
    main()
