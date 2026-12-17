"""Stage release numbers only in a disposable build tree."""
import json
import re
import sys
from pathlib import Path

def check(version, build):
    if not re.fullmatch(r'[1-9]\d{0,2}\.(0|[1-9]\d{0,2})\.(0|[1-9]\d{0,2})', version):
        raise ValueError('Expected a three-part release version')
    if not re.fullmatch(r'[1-9]\d{0,5}', str(build)):
        raise ValueError('Expected a positive TestFlight build number')

def set_desktop(root, version):
    base = root / 'apps/wallet/frontend/src-tauri'
    old = json.loads((base / 'tauri.conf.json').read_text())['version']
    for name, pattern in [('tauri.conf.json','"version": "{}"'),('Cargo.toml','version = "{}"'),
                          ('Cargo.lock','name = "orien-wallet"\nversion = "{}"')]:
        path = base / name
        text = path.read_text()
        if pattern.format(old) not in text:
            raise ValueError(f'Missing {old} in {name}')
        path.write_text(text.replace(pattern.format(old),pattern.format(version),1))

if __name__ == '__main__':
    check(*sys.argv[1:])
    set_desktop(Path.cwd(), sys.argv[1])
