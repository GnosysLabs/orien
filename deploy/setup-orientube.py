#!/usr/bin/env python3
"""Write Bunny Stream settings outside the checkout. Run in a private terminal."""
import argparse
import getpass
import http.client
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import warnings


def setup(path, library_id=None, cdn_hostname=None):
    if path.exists():
        sys.exit(f"{path} already exists. Edit that private file to change settings.")
    library = (library_id or input("Bunny Stream library ID: ")).strip()
    if not re.fullmatch(r"[1-9][0-9]{0,17}", library):
        sys.exit("Enter the numeric Stream library ID.")
    host = (cdn_hostname or input("Default CDN hostname (vz-….b-cdn.net): ")).strip().lower()
    if not re.fullmatch(r"[a-z0-9-]+\.b-cdn\.net", host):
        sys.exit("Enter the library's default .b-cdn.net hostname without https:// or a path.")
    print(f"Setting up Bunny Stream library {library} ({host})")
    codes = input("OrienTube creator codes, comma separated (blank for read-only): ")
    creators = [code.strip().lower() for code in codes.split(",") if code.strip()]
    if any(not re.fullmatch(r"[a-f0-9]{20}", code) for code in creators):
        sys.exit("Open OrienTube in your wallet and select Upload to see your 20-character creator code.")
    warnings.simplefilter("error", getpass.GetPassWarning)
    key = getpass.getpass("Stream library API key (hidden): ").strip()
    token = getpass.getpass("Embed token authentication key (hidden): ").strip()
    cdn = getpass.getpass("Separate CDN token key (hidden, blank if shared with embed): ").strip()
    for value in (key, token, cdn or token):
        if not value or not value.isascii() or not value.isprintable() or " " in value:
            sys.exit("Invalid key.")
    if key in (token, cdn):
        sys.exit("Use the token authentication key for playback, distinct from the library API key.")
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as f:
        json.dump(dict(library_id=int(library), cdn_hostname=host,
                       creator_codes=creators, api_key=key, token_key=token,
                       cdn_token_key=cdn or None), f, indent=2)
        f.write("\n")
    print(f"Saved private configuration at {path}. Start orien-market with --orientube-config {path}")


def check_library(config):
    library = config["library_id"]
    if not re.fullmatch(r"[1-9][0-9]{0,17}", str(library)):
        sys.exit("Invalid library ID.")
    # No redirects, media transfers, video creation or printing API responses.
    conn = http.client.HTTPSConnection("video.bunnycdn.com", timeout=12)
    try:
        conn.request("GET", f"/library/{library}/videos?page=1&itemsPerPage=1",
                     headers={"AccessKey": config["api_key"]})
        response = conn.getresponse()
        if response.status != 200:
            sys.exit(f"Bunny returned HTTP {response.status}. Check the library ID and Stream API key.")
        data = json.loads(response.read(1_000_000))
        if not isinstance(data, dict) or not isinstance(data.get("items"), list):
            sys.exit("Unexpected response from Bunny. No changes made.")
    except (OSError, http.client.HTTPException, ValueError) as error:
        sys.exit(f"Could not verify Bunny ({type(error).__name__}). No changes made.")
    finally:
        conn.close()
    print(f"Bunny confirmed read access to library {library}.")


# Only the creator codes leave the Market server. The private Bunny
# configuration stays on the operator's computer throughout this step.
LOOKUP = """
import hashlib, json, sqlite3, sys
db = sqlite3.connect("file:/var/lib/orien-market/market.db?mode=ro", uri=True)
db.execute("BEGIN")
codes = []
for name in sys.argv[1:]:
    rows = db.execute(
        "SELECT handle FROM accounts WHERE lower(name)=lower(?) "
        "AND id NOT IN (SELECT account FROM suspended)", (name,)
    ).fetchall()
    if len(rows) != 1 or not rows[0][0]:
        sys.exit("Could not find one active account for @" + name)
    codes.append(hashlib.sha256(("orientube/" + rows[0][0]).encode()).hexdigest()[:20])
print(json.dumps(codes))
"""


def invite_codes(names):
    if not all(re.fullmatch(r"[a-zA-Z0-9_]{1,64}", name) for name in names):
        sys.exit("Enter usernames with letters, digits and underscores only.")
    try:
        result = subprocess.run(
            ["ssh", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
             "-o", "ConnectTimeout=10", "root@cyphers-vps", "python3", "-", *names],
            input=LOOKUP, stdout=subprocess.PIPE, text=True, timeout=30, check=True)
        codes = json.loads(result.stdout)
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit("Account lookup failed. Check Tailscale and the usernames. No changes made.")
    if (not isinstance(codes, list) or len(codes) != len(names)
            or not all(isinstance(c, str) and re.fullmatch(r"[a-f0-9]{20}", c) for c in codes)):
        sys.exit("Invalid creator lookup response. No changes made.")
    return codes


def verify(path, names):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077:
        sys.exit("Use an owner-only private configuration file.")
    original = path.read_bytes()
    config = json.loads(original)
    check_library(config)
    if not names:
        return
    codes = invite_codes(names)
    combined = list(dict.fromkeys(config["creator_codes"] + codes))
    if combined != config["creator_codes"]:
        config["creator_codes"] = combined
        out = tempfile.NamedTemporaryFile(dir=path.parent, mode="w", delete=False)
        tmp = Path(out.name)
        try:
            with out:
                json.dump(config, out, indent=2)
                out.write("\n")
            if path.read_bytes() != original:
                sys.exit("Configuration changed during lookup. Retry with the current file.")
            os.replace(tmp, path)
        finally:
            tmp.unlink(missing_ok=True)
    print("Local creator list includes " + ", ".join("@" + name for name in names) + ".")
    print("The live server has not been changed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library-id", help="Numeric Bunny Stream library ID")
    parser.add_argument("--cdn-hostname", help="Default library hostname ending in .b-cdn.net")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Verify read access to the saved Bunny library")
    mode.add_argument("--invite", nargs="+", metavar="NAME",
                      help="Check Bunny and add existing Market accounts to the local creator list")
    args = parser.parse_args()
    path = Path.home() / ".config" / "orien" / "orientube.json"
    try:
        if args.check or args.invite:
            verify(path, args.invite)
        else:
            setup(path, args.library_id, args.cdn_hostname)
    except getpass.GetPassWarning:
        sys.exit("Cannot hide key input. Run this command directly in a private terminal.")
    except (ValueError, OSError, KeyError, TypeError) as error:
        sys.exit(f"Could not use the private configuration ({type(error).__name__}).")
