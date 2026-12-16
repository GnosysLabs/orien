"""Audit or trim compiler intermediates while keeping the runnable bundles."""
import argparse
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import re
import shutil
import subprocess

GIB = 1024**3
TAG = b"Signature: 8a477f597d28d172789f06886806bc55"
TARGETS = ("target", "apps/wallet/target", "apps/wallet/frontend/src-tauri/target")
PROFILES = ("debug", "release")
LOCKS = (".cargo-lock", ".cargo-artifact-lock", ".cargo-build-lock")
UNITS = re.compile(r"[\w-]+-[0-9a-f]{16}", re.ASCII)
CODEGEN_OBJECT = re.compile(r"[\w.-]+\.rcgu\.o", re.ASCII)
RUSTC_TEMP = re.compile(r"(?:rmeta|rustc)[0-9a-zA-Z]{6}")
UNHASHED_LIB = re.compile(r"(?:lib)?(?:orien_wallet_lib|randomx_rs)\.(?:rlib|a|so|dylib|d)", re.ASCII)
DEP = re.compile(r"[\w-]+-[0-9a-f]{16}(?:\.(?:d|rmeta|rlib|a|so|dylib|dll|lib|exp|exe|pdb|dSYM))?", re.ASCII)
TRIPLE = re.compile(r"(?:aarch64|x86_64|armv7|i686)-(?:apple|unknown|pc|linux)-[\w-]+", re.ASCII)


def rust_binary(path):
    with path.open("rb") as binary:
        magic = binary.read(4)
    return magic in (b"\x7fELF", b"\xcf\xfa\xed\xfe", b"\xce\xfa\xed\xfe") or magic.startswith(b"MZ")


def directory(path):
    return not path.is_symlink() and path.is_dir()


def cargo_profiles(repo):
    for relative in TARGETS:
        target = repo / relative
        if not directory(target) or target != target.resolve():
            continue
        manifest = target.parent / "Cargo.toml"
        lockfile = target.parent / "Cargo.lock"
        if not manifest.is_file() or not lockfile.is_file():
            continue
        tag = target / "CACHEDIR.TAG"
        # Some copied targets lack the tag. Require Cargo's rustc metadata
        # as well as the profile lock and compiler-generated layout below.
        if tag.is_file():
            if tag.is_symlink() or not tag.read_bytes().startswith(TAG):
                continue
        elif not (target / ".rustc_info.json").is_file():
            continue
        for parent in [target, *(p for p in target.iterdir() if TRIPLE.fullmatch(p.name) and directory(p))]:
            for name in PROFILES:
                profile = parent / name
                if directory(profile) and any((profile / lock).is_file() for lock in LOCKS):
                    yield profile


def candidates(profile):
    for name in (".fingerprint", "build", "incremental", "deps"):
        group = profile / name
        if not directory(group):
            continue
        for entry in group.iterdir():
            if entry.is_symlink():
                continue
            if name in (".fingerprint", "build"):
                if not directory(entry) or not UNITS.fullmatch(entry.name):
                    continue
                if name == ".fingerprint" and any(entry.glob("*.json")):
                    yield entry
                if name == "build" and any(
                    child.name in ("out", "output", "invoked.timestamp", "build-script-build")
                    or child.name.startswith("build_script_build-")
                    for child in entry.iterdir()
                ):
                    yield entry
            elif name == "incremental":
                if directory(entry) and re.fullmatch(r"[\w-]+-[0-9a-z]+", entry.name, re.ASCII):
                    if any(re.fullmatch(r"s-[\w-]+(?:\.lock)?", p.name, re.ASCII) for p in entry.iterdir()):
                        yield entry
            elif any(pattern.fullmatch(entry.name) for pattern in (DEP, CODEGEN_OBJECT, RUSTC_TEMP, UNHASHED_LIB)):
                if entry.suffix or RUSTC_TEMP.fullmatch(entry.name) or (entry.is_file() and rust_binary(entry)):
                    yield entry


def git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, check=False)


def safe_profile(repo, profile):
    for name in (".fingerprint", "build", "incremental", "deps"):
        relative = str((profile / name).relative_to(repo))
        tracked = git(repo, "ls-files", "-z", "--", relative)
        if tracked.returncode or tracked.stdout:
            return False
        if git(repo, "check-ignore", "-q", "--", relative + "/").returncode:
            return False
    return True


def allocated(path, seen):
    # Count disk blocks, since a sparse or cloned file's logical size can differ.
    stat = path.lstat()
    identity = (stat.st_dev, stat.st_ino)
    if identity in seen:
        return 0
    seen.add(identity)
    return stat.st_blocks * 512 + (sum(allocated(child, seen) for child in path.iterdir()) if directory(path) else 0)


def inspect(repos):
    for repo in repos:
        repo = repo.resolve()
        git_root = git(repo, "rev-parse", "--show-toplevel")
        if git_root.returncode or Path(os.fsdecode(git_root.stdout.rstrip())).resolve() != repo:
            raise ValueError(f"Expected a Git checkout at {repo}")
        for profile in cargo_profiles(repo):
            if not safe_profile(repo, profile):
                continue
            entries = list(candidates(profile))
            if entries:
                seen = set()
                yield profile, sum(allocated(entry, seen) for entry in entries)


def trim(profile):
    with ExitStack() as stack:
        locked = False
        for name in LOCKS:
            lock = profile / name
            try:
                fd = os.open(lock, os.O_RDONLY | os.O_NOFOLLOW)
            except FileNotFoundError:
                continue
            stack.callback(os.close, fd)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                print(f"Skipping busy profile {profile}")
                return False
            locked = True
        if not locked:
            return False
        for entry in candidates(profile):
            if directory(entry):
                shutil.rmtree(entry)
            else:
                entry.unlink()
        return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repos", nargs="*", type=Path, default=[Path(__file__).resolve().parents[4]])
    parser.add_argument("--apply", action="store_true", help="remove the listed intermediates")
    parser.add_argument("--keep-gib", type=int, default=0, help="keep up to this many GiB of compiler cache")
    args = parser.parse_args()
    if args.keep_gib < 0:
        parser.error("--keep-gib must be nonnegative")
    profiles = sorted(inspect(args.repos), key=lambda item: item[0].stat().st_mtime)
    total = sum(size for _, size in profiles)
    removed = 0
    for profile, size in profiles:
        if total - removed <= args.keep_gib * GIB:
            break
        if not args.apply or trim(profile):
            print(f"{'Trimmed' if args.apply else 'Would trim'} {size / GIB:.2f} GiB from {profile}")
            removed += size
    print(f"{removed / GIB:.2f} GiB {'estimated reclaimed' if args.apply else 'eligible'}")


if __name__ == "__main__":
    main()
