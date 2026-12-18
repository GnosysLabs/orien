"""Sign final update bytes only, after platform signing. Never expose the key to CI."""
import base64
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from artifacts import digest, require
import update_password

NAMES = {"darwin-aarch64": "Orien-Wallet.app.tar.gz", "windows-x86_64": "Orien-Wallet-setup.exe",
         "linux-x86_64": "Orien-Wallet.AppImage", "android-aarch64": "Orien-Wallet.apk"}
URL = "https://orien.network/wallet"
TOOLS = Path(__file__).resolve().parent


def sums(folder, names):
    return "".join(f"{digest(folder / name)}  {name}\n" for name in names)


def sign_updates(req, notes):
    require(req["mode"] == "publish" and sys.stdin.isatty(), "Use the Mac Terminal to sign")
    wallet = Path("source/apps/wallet")
    def public(path):
        return json.loads(path.read_text())["plugins"]["updater"]["pubkey"]
    key = public(wallet / "frontend/src-tauri/tauri.conf.json")
    require(key == public(wallet/"tauri.conf.json"), "Mobile and desktop keys disagree")
    Path("wallet.pub").write_bytes(base64.b64decode(key, validate=True))
    subprocess.run(["cargo", "build", "--quiet", "--locked", "--manifest-path", TOOLS/"verify/Cargo.toml",
                    "--target-dir", "verify"], check=True)
    private = os.environ.get("ORIEN_UPDATE_KEY", str(Path.home()/".orien-release/wallet-update.key"))
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    version = req["version"]
    signed = {}
    before = {name: digest(Path("direct" if platform.startswith("android") else "desktop")/name)
              for platform, name in NAMES.items()}
    # Touch ID once it has been set up (update_password.py), else typed.
    password = update_password.password()
    try:
        for platform, name in NAMES.items():
            android = platform.startswith("android")
            path = Path("direct" if android else "desktop") / name
            print(f"Signing {name}", flush=True)
            env = dict(os.environ, TAURI_SIGNING_PRIVATE_KEY_PASSWORD=password)
            env.pop("TAURI_SIGNING_PRIVATE_KEY", None)
            try:
                subprocess.run(["cargo","tauri","signer","sign","-f",private,path],
                               env=env, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            finally:
                env.pop("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
            sig = Path(str(path)+".sig").read_text().strip()
            with tempfile.NamedTemporaryFile() as f:
                f.write(base64.b64decode(sig, validate=True))
                f.flush()
                subprocess.run(["verify/debug/verify-wallet","wallet.pub",path,f.name], check=True)
            require(before[name] == digest(path), "File changed while signing")
            base = URL + ("/android" if android else "")
            signed[platform] = {"signature": sig, "url": f"{base}/{version}/{name}"}
    finally:
        del password
    for folder, android in [(Path("desktop"),False),(Path("direct"),True)]:
        platforms = {k:v for k,v in signed.items() if k.startswith("android") == android}
        names = [NAMES[k] for k in platforms]
        if not android:
            names.append("Orien-Wallet.dmg")
        feed = dict(version=version, notes=notes, pub_date=now, platforms=platforms)
        (folder/"latest.json").write_text(json.dumps(feed, indent=2)+"\n")
        (folder/"SHA256SUMS").write_text(sums(folder,names))
