"""The wallet update key's password, unlocked with Touch ID on the release Mac.

The first time the password is typed (and opens the key), it is sealed to this
Mac's Secure Enclave in ~/.orien-release/wallet-update.touchid, next to the key
and never in git. From then on signing asks for Touch ID (or the Mac's own
password) instead. If Touch ID is refused, or the kept password no longer opens
the key, it falls back to typing, and a typed password that works is kept again.

    python3 update_password.py setup   type the password once and keep it
    python3 update_password.py get     print it, after Touch ID (for shell scripts)
    python3 update_password.py forget  remove the kept copy
"""
from getpass import getpass
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
KEY = Path(os.environ.get("ORIEN_UPDATE_KEY", Path.home()/".orien-release/wallet-update.key"))
KEPT = Path(os.environ.get("ORIEN_UPDATE_KEY_TOUCHID", Path.home()/".orien-release/wallet-update.touchid"))
REASON = "sign the Orien Wallet update"


def say(message):
    print(message, file=sys.stderr, flush=True)


def opens(password, key=KEY):
    """Whether this password opens the update key (signs a scratch file)."""
    with tempfile.TemporaryDirectory() as scratch:
        check = Path(scratch)/"check"
        check.write_text("check\n")
        env = dict(os.environ, TAURI_SIGNING_PRIVATE_KEY_PASSWORD=password)
        env.pop("TAURI_SIGNING_PRIVATE_KEY", None)
        result = subprocess.run(["cargo", "tauri", "signer", "sign", "-f", str(key), str(check)], env=env,
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return result.returncode == 0


class Helper:
    """touchid.swift, compiled for this run only (named Orien, which is
    the name the Touch ID prompt shows)."""

    def __enter__(self):
        self.dir = tempfile.mkdtemp()
        self.path = None
        if sys.platform != "darwin":
            return self
        program = Path(self.dir)/"Orien"
        result = subprocess.run(["xcrun", "swiftc", "-O", "-o", str(program), str(HERE/"touchid.swift")],
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        if result.returncode == 0:
            self.path = program
        else:
            say("Touch ID is unavailable (could not build its helper):\n" + result.stderr.strip()[-600:])
        return self

    def __exit__(self, *_):
        shutil.rmtree(self.dir, ignore_errors=True)

    def open(self, reason=REASON):
        if not self.path or not KEPT.is_file():
            return None
        result = subprocess.run([str(self.path), "open", str(KEPT), reason],
                                stdin=subprocess.DEVNULL, capture_output=True)
        if result.returncode != 0:
            say("Touch ID didn't unlock the update key, so type its password instead.")
            return None
        return result.stdout.decode()

    def keep(self, password):
        if not self.path:
            return False
        result = subprocess.run([str(self.path), "keep", str(KEPT)], input=password.encode(),
                                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        if result.returncode != 0:
            say("Could not keep the password for Touch ID: " + result.stderr.decode().strip())
            return False
        return True


def password(reason=REASON, prompt="Orien update key password (only on this Mac): "):
    """The update key's password: after Touch ID if it is kept, else typed
    (up to three tries, each checked against the key). A typed password that
    works is kept for Touch ID next time."""
    with Helper() as helper:
        kept = helper.open(reason)
        if kept is not None:
            if opens(kept):
                say("Update key unlocked with Touch ID.")
                return kept
            say("The password kept for Touch ID no longer opens the update key. Type the current one.")
        for attempt in range(3):
            typed = getpass(prompt)
            if opens(typed):
                if helper.keep(typed):
                    say("Kept for Touch ID: next time, Touch ID unlocks the update key.")
                return typed
            say("That password doesn't open the update key." + (" Try again." if attempt < 2 else ""))
    raise SystemExit("The update key stayed locked.")


def main():
    action = sys.argv[1] if len(sys.argv) > 1 else ""
    if action == "setup":
        if not KEY.is_file():
            raise SystemExit(f"no update key at {KEY}")
        with Helper() as helper:
            if not helper.path:
                raise SystemExit("Touch ID needs a Mac with Xcode's command line tools.")
            for attempt in range(3):
                typed = getpass("Orien update key password, once: ")
                if opens(typed):
                    break
                say("That password doesn't open the update key." + (" Try again." if attempt < 2 else ""))
            else:
                raise SystemExit("Nothing was kept.")
            if not helper.keep(typed):
                raise SystemExit(1)
            say("Now touch Touch ID once to check it works.")
            back = helper.open("check Touch ID for the Orien Wallet update key")
            if back != typed or not opens(back):
                raise SystemExit("Touch ID check failed; releases will keep asking for the password.")
        say("Done. Releases now unlock the update key with Touch ID.")
    elif action == "get":
        # Prints only the password on standard output; everything else goes to
        # the terminal, so `PASSWORD=$(python3 update_password.py get)` works.
        sys.stdout.write(password())
    elif action == "forget":
        KEPT.unlink(missing_ok=True)
        say("Removed the copy kept for Touch ID; releases ask for the password again.")
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main()
