#!/usr/bin/env python3
"""Coordinate a release from the Mac. Default mode cannot sign or publish."""
import argparse
import concurrent.futures
import fcntl
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import sys
import time

import artifacts
from artifacts import command, digest, require
import sign
import version
import windows

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parents[3]
SSH = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=15"]
WEB = "/var/www/orien.network"
MAC = "Orien-Wallet.app.tar.gz"
LINUX = "Orien-Wallet.AppImage"
WIN = "Orien-Wallet-setup.exe"
DMG = "Orien-Wallet.dmg"
APK = "Orien-Wallet.apk"


def git(*args):
    return command("git", "-C", REPO, *args)


def download(name, dest):
    subprocess.run(["curl","--proto","=https","--proto-redir","=https","--max-time","240",
                    "--retry","2","-fsSL",sign.URL+"/"+name, "-o",dest], check=True)


def before(req):
    wanted = tuple(map(int, req["version"].split(".")))
    for platform, os_name in [("desktop","darwin"),("linux","linux"),("android","android")]:
        dest = Path(f"previous-{platform}.json")
        download(f"latest.json?v={req['version']}&os={os_name}", dest)
        current = json.loads(dest.read_text())["version"]
        require(tuple(map(int, current.split("."))) < wanted, f"{platform} is already at {current} or newer")


def apple_cli(*args):
    return command(sys.executable, TOOLS.parents[1]/"testflight.py", *args)


def current_ios():
    result = apple_cli("--check")
    match = re.search(r"\(1\.8\.11\.(\d+)\)",result)
    require(match, "Check the TestFlight version before proceeding")
    return int(match[1])


def pack(req, hosts):
    os.environ.update(VERSION=req["version"], IOS_BUILD=req["ios_build"], MODE=req["mode"])
    major,minor,patch = map(int,req["version"].split("."))
    os.environ["ANDROID_CODE"] = str(major * 1000000 + minor * 1000 + patch)
    Path("desktop").mkdir()
    Path("direct").mkdir()
    Path("source").mkdir()
    subprocess.run(["git","-C",REPO,"archive","-o",Path.cwd()/"source.tar",req["commit"]],check=True)
    subprocess.run(["tar","-xf","source.tar","-C","source"],check=True)
    Path("source.tar").unlink()
    version.set_desktop(Path("source"), req["version"])
    shutil.copyfile(Path("linux")/LINUX,Path("desktop")/LINUX)
    require(digest(Path("desktop")/LINUX) == digest(Path("linux")/LINUX), "Linux copy changed")
    # Windows receives only the clean git archive, before local packaging writes into it.
    windows.package(req,hosts["windows"])
    print("Windows package returned and verified",flush=True)
    def local(platform):
        script = ["bash",TOOLS/"android.sh"] if platform=="android" else ["bash",TOOLS/"apple.sh",platform]
        with open(platform+".log","w") as log:
            code = subprocess.run(script,stdout=log,stderr=subprocess.STDOUT).returncode
        require(code==0, f"{platform} packaging failed. See {platform}.log")
        print(f"Local {platform} packaging passed",flush=True)
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        list(pool.map(local,["ios","mac","android"]))
    for name in (WIN,DMG,MAC,LINUX):
        require((Path("desktop")/name).stat().st_size > 1000000, "Missing or truncated "+name)
    if req["mode"] == "publish":
        require(Path("ios/export/Orien Wallet.ipa").is_file(), "No signed iPhone package")
        require(Path("direct",APK).is_file(), "No signed Android package")


def stage(req, host):
    folder = WEB + "/.wallet-" + req["ticket"]
    shutil.copyfile(TOOLS.parent/"check-linux-image.py","check-linux-image.py")
    files = [*Path("desktop").iterdir(), *Path("direct").iterdir(),
             *Path(".").glob("previous-*.json"), Path("check-linux-image.py")]
    Path("manifest").write_text("".join(f"{digest(p)}  {p}\n" for p in sorted(files)))
    subprocess.run([*SSH,host,"mkdir -m 700 "+folder],check=True)
    subprocess.run(["rsync","-rt","--checksum","-e","ssh -o BatchMode=yes","desktop","direct",
                    "check-linux-image.py","manifest",*sorted(Path(".").glob("previous-*.json")),host+":"+folder+"/"],check=True)
    subprocess.run([*SSH,host,f"cd {folder} && echo '{digest('manifest')}  manifest' | sha256sum -c - && sha256sum -c manifest"],check=True)


def testflight(req, notes):
    # Only the publish path ever uploads an IPA or assigns external testers.
    number = req["ios_build"]
    require(current_ios() < int(number), "This iPhone build number is already in use")
    with open("upload.log","w") as log:
        subprocess.run(["bash","-ec",'''
            source "$HOME/.appstoreconnect/orien.env"
            xcrun altool --upload-app --type ios -f "$PWD/ios/export/Orien Wallet.ipa" --apiKey "$KEY_ID" --apiIssuer "$ISSUER_ID"
        '''],check=True,stdout=log,stderr=subprocess.STDOUT)
    for _ in range(120):
        status = subprocess.run([sys.executable,TOOLS.parents[1]/"testflight.py","--check","--build",number],
                                capture_output=True,text=True)
        if status.returncode == 0:
            if ": VALID," in status.stdout:
                break
            require("PROCESSING" in status.stdout,"Apple rejected the build")
        else:
            require("on App Store Connect yet" in status.stderr,"Unable to read TestFlight status")
        time.sleep(30)
    else:
        raise RuntimeError("TestFlight processing pending. Check before retrying.")
    Path("testflight.log").write_text(apple_cli("--build",number,"--group","Beta Testers","--notes",notes))
    state = apple_cli("--check","--build",number)
    Path("testflight-state.log").write_text(state)
    require("IN_BETA_TESTING" in state and "'Beta Testers': has this build" in state, "TestFlight pending Apple review")


def verify_live(req):
    for platform, group in (("linux","desktop"),("windows","desktop"),("darwin","desktop"),("android","direct")):
        old = json.loads(Path("previous-"+("android" if group=="direct" else "desktop")+".json").read_text())["version"]
        download(f"latest.json?v={old}&os={platform}", "public.json")
        require(digest("public.json")==digest(Path(group)/"latest.json"),"Unexpected public feed on "+platform)
    for folder in ("desktop","direct"):
        metadata = json.loads(Path(folder,"latest.json").read_text())
        for item in metadata["platforms"].values():
            suffix = item["url"].removeprefix(sign.URL+"/")
            download(suffix,"public-download")
            require(digest("public-download")==digest(Path(folder,Path(suffix).name)), "Public update changed")
        for path in Path(folder).iterdir():
            if path.name in (WIN,LINUX,DMG,APK):
                download(path.name,"public-download")
                require(digest("public-download")==digest(path), "Public installer changed")
    Path("public-download").unlink()
    Path("published").write_text(req["commit"]+"\n")


def run():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("--ios-build", help="Defaults to the next TestFlight number for a live release")
    parser.add_argument("--apple-runner",choices=("macos-26-intel","macos-26","macos-15"),default="macos-26-intel",
                        help="Standard Mac host; ignored with --fast")
    parser.add_argument("--fast",action="store_true",help="Build on paid GitHub larger runners (for rush releases)")
    parser.add_argument("--publish",action="store_true",help="Sign, distribute to TestFlight and publish downloads")
    parser.add_argument("--notes",help="Release notes and TestFlight instructions")
    parser.add_argument("--rehearse-run",type=int,help="Inspect an existing unsigned build without publishing")
    args=parser.parse_args()
    if args.ios_build is None:
        require(args.publish, "Supply --ios-build for an unsigned rehearsal")
        args.ios_build=str(current_ios()+1)
    version.check(args.version,args.ios_build)
    require(not args.publish or (not args.rehearse_run and args.notes and args.notes.strip()),
            "A live release needs notes and its own fresh main run")
    os.umask(0o077)
    config=Path.home()/".config/orien/release-hosts.json"
    hosts=json.loads(config.read_text())
    for host in (hosts["windows"],hosts["web"]):
        require(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.@-]*",host), "Invalid SSH destination")
    mode="publish" if args.publish else "rehearsal"
    ticket=secrets.token_hex(8)
    root=Path.home()/".orien-release"/"runs"
    root.mkdir(exist_ok=True,parents=True)
    lock=(root/"release.lock").open("a")
    fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
    work=root/f"{args.version}-{mode}-{ticket}"
    work.mkdir()
    print(f"Release folder {work}",flush=True)
    os.chdir(work)
    require(shutil.disk_usage(work).free >= 2*1024**3, "Free at least 2 GiB for packaging")
    if args.rehearse_run:
        sha=artifacts.api("runs/"+str(args.rehearse_run))["head_sha"]
        require(git("rev-parse",sha+"^{commit}") == sha and git("merge-base",sha,"HEAD")==sha,
                "Rehearse only reviewed commits in this checkout")
    else:
        git("fetch","--quiet","origin","main")
        sha=git("rev-parse","origin/main")
        require(git("rev-parse","HEAD")==sha, "Use the current merged main revision")
        require(not git("status","--porcelain","--untracked-files=no"),"Commit tracked changes first")
    req=dict(version=args.version, ios_build=args.ios_build, ticket=ticket,commit=sha,mode=mode,apple_runner=args.apple_runner,
             speed="fast" if args.fast else "standard")
    if args.publish:
        require(sys.stdin.isatty(), "Start the release in your Mac Terminal")
        before(req)
        require(current_ios()<int(args.ios_build),"Use the next iPhone build number")
    req["run"] = args.rehearse_run or artifacts.dispatch(req)
    Path("request.json").write_text(json.dumps(req,indent=2))
    artifacts.await_success(req)
    artifacts.collect(req,work)
    pack(req,hosts)
    if not args.publish:
        print("Rehearsal complete. No keys used, no app installed and nothing published.")
        return
    sign.sign_updates(req,args.notes)
    stage(req,hosts["web"])
    # Both channels have passed packaging and signing. Apple processing
    # must not hold back the independently verified direct downloads.
    with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
        beta = pool.submit(testflight, req, args.notes)
        with (TOOLS/"publish.sh").open() as script:
            subprocess.run([*SSH,hosts["web"],"bash","-se","--",args.version,ticket],stdin=script,check=True)
        verify_live(req)
        print("Direct downloads published and verified", args.version, flush=True)
        beta.result()
    print("Published and verified",args.version)


if __name__ == "__main__":
    run()
