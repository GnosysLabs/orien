#!/usr/bin/env python3
"""Write Bunny Stream settings outside the checkout. Run in a private terminal."""
import argparse
import getpass
import json
import os
from pathlib import Path
import re
import sys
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


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library-id", help="Numeric Bunny Stream library ID")
    parser.add_argument("--cdn-hostname", help="Default library hostname ending in .b-cdn.net")
    args = parser.parse_args()
    try:
        setup(Path.home() / ".config" / "orien" / "orientube.json", args.library_id, args.cdn_hostname)
    except getpass.GetPassWarning:
        sys.exit("Cannot hide key input. Run this command directly in a private terminal.")
