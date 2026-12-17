#!/usr/bin/env python3
"""Verify the packed AppImage against original code on the Linux builder.

Run after bundling, before signing. Never start the wallet. linuxdeploy modifies
ELF headers, paths and dynamic sections, so compare executable sections by
address instead of whole files. Failure must prevent signing the image.
"""
import argparse
import hashlib
import mmap
from pathlib import Path
import struct
import subprocess
import tempfile


def code(path):
    with path.open('rb') as src:
        if src.read(4) != b'\x7fELF':
            return None
        with mmap.mmap(src.fileno(), 0, access=mmap.ACCESS_READ) as elf:
            if elf[4:6] != b'\x02\x01':
                raise ValueError(f'Unsupported ELF format in {path}')
            start = struct.unpack_from('<Q', elf, 40)[0]
            stride, count = struct.unpack_from('<HH', elf, 58)
            sections = {}
            for i in range(count):
                flags, va, offset, size = struct.unpack_from('<QQQQ', elf, start + i * stride + 8)
                if flags & 4 and size:
                    if offset + size > len(elf):
                        raise ValueError(f'Truncated ELF in {path}')
                    sections[va, size] = hashlib.sha256(elf[offset:offset + size]).digest()
            if not sections:
                raise ValueError(f'No executable sections in {path}')
            return sections


def extract(image, root):
    with image.open('rb') as src:
        with mmap.mmap(src.fileno(), 0, access=mmap.ACCESS_READ) as data:
            # An AppImage runtime can itself contain the magic string.
            pos = data.find(b'hsqs')
            while pos >= 0:
                if data[pos + 28:pos + 32] == b'\x04\0\0\0':
                    break
                pos = data.find(b'hsqs', pos + 1)
            if pos < 0:
                raise ValueError('Missing SquashFS')
    subprocess.run(['unsquashfs', '-strict-errors', '-no-progress', '-processors', '3',
                    '-o', str(pos), '-d', root, image], check=True, stdout=subprocess.DEVNULL)


def check(root, wallet):
    libraries = Path('/usr/lib/x86_64-linux-gnu')
    required = {'libwebkit2gtk-4.1.so.0', 'libjavascriptcoregtk-4.1.so.0',
                'WebKitWebProcess', 'WebKitNetworkProcess'}
    if wallet:
        required.add('orien-wallet')
    matched = set()
    missing = []
    damaged = []
    for packed in sorted((root / 'usr').rglob('*')):
        if packed.is_symlink() or not packed.is_file():
            continue
        bundled = code(packed)
        if bundled is None:
            continue
        name = packed.name
        candidates = [Path('/') / packed.relative_to(root), libraries / name,
                      libraries / 'webkit2gtk-4.1' / name, Path('/usr/lib') / name,
                      libraries / packed.parent.name / name]
        if name == 'orien-wallet':
            candidates = [wallet] if wallet else []
        original = next((p for p in candidates if p.is_file()), None)
        if original is None:
            missing.append(name)
        elif code(original) != bundled:
            damaged.append(str(packed.relative_to(root)))
        else:
            matched.add(name)
    print(f'{len(matched)} executable files matched. No local reference for {len(missing)}: {", ".join(missing)}')
    if damaged:
        raise SystemExit('Executable code mismatch: ' + ', '.join(damaged))
    if required - matched:
        raise SystemExit('Missing verified files: ' + ', '.join(sorted(required - matched)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('image', type=Path)
    parser.add_argument('--wallet', type=Path, required=True, help='original target/release/orien-wallet')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        root = Path(work) / 'image'
        extract(args.image, root)
        check(root, args.wallet)
    with args.image.open('rb') as f:
        print(hashlib.file_digest(f, 'sha256').hexdigest(), args.image.name)


if __name__ == '__main__':
    main()
