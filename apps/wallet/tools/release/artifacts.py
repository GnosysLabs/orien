"""One source revision per release. Only fetch artifacts from the requested run."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import time
import zipfile

REPO = "GnosysLabs/orien"
WORKFLOW = "wallet-release.yml"
FILES = {
    "linux": {"Orien-Wallet.AppImage", "render.txt", "integrity.txt"},
    "mac": {"mac.zip", "build.json"},
    "ios": {"libapp.a", "ios.plist", "build.json"},
    "android": {"android.apk", "badging.txt", "build.json"},
    "windows": {"orien-wallet.exe", "build.json"},
}
# Each release has two runs, so that computers and Android never wait for the
# iPhone build, and a failed one can be run again without the other.
PARTS = {"direct": ("linux", "mac", "android", "windows"), "iphone": ("ios",)}


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def command(*cmd, **opts):
    return subprocess.check_output(cmd, text=True, **opts).strip()


def digest(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def github_read(route, destination=None):
    """Retry transient failures only on read-only GitHub requests."""
    cmd = ["gh", "api", "--method", "GET", f"repos/{REPO}/actions/{route}"]
    transient = ("timeout", "timed out", "connection reset", "unexpected eof",
                 "temporary failure", "http 502", "http 503", "http 504")
    for delay in (3, 8, 20, 0):
        if destination is None:
            result = subprocess.run(cmd, capture_output=True)
        else:
            # Truncate any partial download before each attempt.
            with destination.open("wb") as out:
                result = subprocess.run(cmd, stdout=out, stderr=subprocess.PIPE)
        if result.returncode == 0:
            return result.stdout
        error = result.stderr.decode(errors="replace").strip()
        if not delay or not any(cause in error.lower() for cause in transient):
            raise RuntimeError(f"GitHub read failed for {route}. {error}")
        print(f"Interrupted GitHub read. Retrying in {delay} seconds.", flush=True)
        time.sleep(delay)


def api(route):
    return json.loads(github_read(route))


def dispatch(req):
    title = f"Wallet {req['version']} / iOS {req['ios_build']} / {req['ticket']} / {req['platforms']}"
    cmd = ["gh", "workflow", "run", WORKFLOW, "-R", REPO, "--ref", "main"]
    for key in ("version", "ios_build", "ticket", "apple_runner", "speed", "platforms"):
        cmd.extend(["-f", f"{key}={req[key]}"])
    subprocess.run(cmd, check=True)
    for _ in range(30):
        for run in api(f"workflows/{WORKFLOW}/runs?event=workflow_dispatch&branch=main&per_page=25")["workflow_runs"]:
            if run["display_title"] == title:
                require(run["head_sha"] == req["commit"], "Main changed during dispatch")
                return run["id"]
        time.sleep(3)
    raise RuntimeError("GitHub did not return the requested run")


def await_success(req, stopped=lambda: False):
    """Waits for the run. Jobs that failed get one more try by themselves: most
    failures are a GitHub machine that lost its connection."""
    run_id = req["run"]
    again = False
    print(f"https://github.com/{REPO}/actions/runs/{run_id}", flush=True)
    while True:
        require(not stopped(), "The release stopped")
        run = api(f"runs/{run_id}")
        require(run["head_sha"] == req["commit"] and run["path"] == ".github/workflows/" + WORKFLOW,
                "Workflow or source mismatch")
        if req["mode"] == "publish":
            require(run["event"] == "workflow_dispatch" and run["head_branch"] == "main", "Expected a main release")
        if run["status"] == "completed":
            if run["conclusion"] == "success":
                return
            first = run["conclusion"] == "failure" and run["run_attempt"] == 1
            require(first, f"The {req['platforms']} build or check failed. Nothing from it will be signed or published.")
            if not again:
                print(f"A {req['platforms']} build failed. Running the failed jobs once more.", flush=True)
                subprocess.run(["gh", "run", "rerun", str(run_id), "--failed", "-R", REPO], check=True)
                again = True
        time.sleep(20)


def download(req, platform, item, out):
    name = item["name"]
    require(name == platform + "-candidate" and not item["expired"], "Invalid or expired artifact")
    require(item["workflow_run"]["head_sha"] == req["commit"] and item["workflow_run"]["id"] == req["run"],
            "Artifact from a different run")
    target = Path(out) / platform
    target.mkdir(exist_ok=True)
    archive = target / "download.zip"
    github_read(f"artifacts/{item['id']}/zip", archive)
    require("sha256:" + digest(archive) == item["digest"], "GitHub artifact digest mismatch")
    with zipfile.ZipFile(archive) as z:
        expected = FILES[platform] | {"SHA256SUMS"}
        require(sorted(z.namelist()) == sorted(expected), f"Unexpected files in {name}")
        for filename in expected:
            with z.open(filename) as src, (target / filename).open("wb") as dst:
                shutil.copyfileobj(src, dst)
    archive.unlink()
    if platform == "linux":
        require("Verified two distinct colors" in (target / "render.txt").read_text(), "No WebKit pixel check")
        require(digest(target/"Orien-Wallet.AppImage") in (target/"integrity.txt").read_text(), "No Linux integrity check")
        hashed = {"Orien-Wallet.AppImage"}
    else:
        info = json.loads((target / "build.json").read_text())
        require(info == {"platform": platform, **{k:req[k] for k in ("commit","version","ios_build")}},
                f"{platform} provenance mismatch")
        hashed = FILES[platform]
    check = {f"{digest(target / f)}  {f}" for f in hashed}
    require(set((target / "SHA256SUMS").read_text().splitlines()) == check, f"{name} checksum mismatch")
    print(f"Verified {platform} from GitHub", flush=True)


def collect(req, out):
    platforms = PARTS[req["platforms"]]
    artifacts = api(f"runs/{req['run']}/artifacts")["artifacts"]
    by_name = {x["name"]: x for x in artifacts}
    require(len(artifacts) == len(by_name) == len(platforms), "Expected one artifact per platform")
    for platform in platforms:
        download(req, platform, by_name[platform + "-candidate"], out)
    (Path(out) / "artifacts.json").write_text(json.dumps({k:v["digest"] for k,v in by_name.items()}, indent=2))
