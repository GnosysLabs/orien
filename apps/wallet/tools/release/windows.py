"""Send the exact candidate and source to the Windows PC for local NSIS packaging."""
import base64
from pathlib import Path
import re
import secrets
import subprocess
import tarfile

from artifacts import command, digest, require


def package(req, host):
    def powershell(script):
        encoded = base64.b64encode(("$ErrorActionPreference='Stop';" + script).encode("utf-16le")).decode()
        return command("ssh", "-o", "BatchMode=yes", host,
                       "powershell.exe -NoProfile -NonInteractive -EncodedCommand " + encoded)

    token = "orien-sign-" + secrets.token_hex(8)
    archive = Path("windows") / (token + ".tar")
    binary = Path("windows/orien-wallet.exe")
    with tarfile.open(archive, "w", format=tarfile.PAX_FORMAT) as tar:
        tar.add("source", arcname=".")
        tar.add(binary, arcname="apps/wallet/frontend/src-tauri/target/release/orien-wallet.exe")
    # Verify both the full transfer and the inner executable before invoking the signer.
    mode = " -Publish" if req["mode"] == "publish" else ""
    remote = f"""
    Set-Location $HOME
    if ((Get-FileHash {token}.tar).Hash -ne '{digest(archive)}') {{ throw 'Source transfer mismatch' }}
    New-Item -ItemType Directory {token} | Out-Null
    tar.exe -xf {token}.tar -C {token}
    if ($LASTEXITCODE -ne 0) {{ throw 'Extraction failed' }}
    Copy-Item {token}/apps/wallet/tools/release/windows.ps1 {token}/bundle.ps1
    & ./{token}/bundle.ps1 -Version '{req["version"]}' -Expected '{digest(binary)}'{mode}
    """
    scp = ["scp", "-q", "-o", "BatchMode=yes"]
    subprocess.run([*scp, archive, f"{host}:{token}.tar"], check=True)
    try:
        output = powershell(remote)
        found = re.search(r"(?m)^SETUP=([0-9a-f]{64})$", output)
        require(found, "Windows packaging failed")
        if mode:
            signed = re.search(r"(?m)^SIGNEDAPP=([0-9a-f]{64})$", output)
            require(signed, "Missing signed Windows app checksum")
            Path("windows/signed-app.sha256").write_text(signed[1] + "\n")
        setup = Path("desktop/Orien-Wallet-setup.exe")
        subprocess.run([*scp, f"{host}:{token}/setup.exe", setup], check=True)
        require(digest(setup) == found[1], "Windows transfer mismatch")
    finally:
        powershell(f"Set-Location $HOME; Remove-Item -LiteralPath '{token}.tar' -Force; "
                   f"if (Test-Path '{token}') {{ Remove-Item -LiteralPath '{token}' -Recurse -Force }}")
        archive.unlink()
