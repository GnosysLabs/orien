#!/usr/bin/env python3
"""Gives an iPhone build of Orien Wallet to the external TestFlight testers.

Run it only after the build has been tried and the go has been given: adding a
build to the external group is a release.

Usage, from anywhere on the Mac:
  python3 apps/wallet/testflight.py --check        show the newest build, its
                                                   state and the tester groups;
                                                   changes nothing
  python3 apps/wallet/testflight.py                give the newest 1.8.11 build
                                                   to the external testers
  python3 apps/wallet/testflight.py --build 42     that build number instead
  python3 apps/wallet/testflight.py --notes "Copy and Paste fixed"
                                                   also set "What to Test"
  python3 apps/wallet/testflight.py --group NAME   a group other than the only
                                                   external one

TestFlight builds always carry version 1.8.11 with a new build number: Apple
reviewed 1.8.11 for beta testing once, so later builds of it are approved for
external testers at once instead of after a day-long review.

What it does:
  1. Finds the build (the newest 1.8.11 one, unless --build says which).
  2. Waits until Apple has finished processing it (usually 5 to 30 minutes).
  3. Adds it to the external tester group.
  4. Sends it for beta review if Apple asks for that. For 1.8.11 it is
     approved straight away and testers are offered it.

It uses an App Store Connect API key that stays on this Mac, nothing in this
repository:
  - the key itself at ~/.appstoreconnect/private_keys/AuthKey_<KEY_ID>.p8
    (where xcrun altool also looks for it), readable only by you;
  - ~/.appstoreconnect/orien.env, two lines:
        KEY_ID=...
        ISSUER_ID=...
    (or ASC_KEY_ID and ASC_ISSUER_ID in the environment).
It needs only python3 and openssl, both already on a Mac.
"""

import argparse
import base64
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BUNDLE_ID = "network.orien.wallet"
TESTFLIGHT_VERSION = "1.8.11"
API = "https://api.appstoreconnect.apple.com/v1"
HOME = os.path.expanduser("~")


def fail(message):
    print(message, file=sys.stderr)
    sys.exit(1)


# ---- The API key and its token ------------------------------------------

def load_key():
    key_id = os.environ.get("ASC_KEY_ID")
    issuer = os.environ.get("ASC_ISSUER_ID")
    env_file = os.path.join(HOME, ".appstoreconnect", "orien.env")
    if (not key_id or not issuer) and os.path.exists(env_file):
        with open(env_file) as f:
            for line in f:
                name, _, value = line.strip().partition("=")
                value = value.strip().strip('"').strip("'")
                if name == "KEY_ID" and not key_id:
                    key_id = value
                elif name == "ISSUER_ID" and not issuer:
                    issuer = value
    if not key_id or not issuer:
        fail("No App Store Connect key set up. Put KEY_ID=... and ISSUER_ID=... in " + env_file)
    path = os.path.join(HOME, ".appstoreconnect", "private_keys", "AuthKey_%s.p8" % key_id)
    if not os.path.exists(path):
        fail("The key file is missing: " + path)
    return key_id, issuer, path


def b64url(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def der_to_raw(der):
    """openssl gives an ECDSA signature as DER; a JWT wants r and s, 32 bytes each."""
    def read_int(at):
        if der[at] != 0x02:
            fail("Unexpected signature from openssl")
        length = der[at + 1]
        value = der[at + 2:at + 2 + length]
        return value.lstrip(b"\0").rjust(32, b"\0"), at + 2 + length
    at = 2 if der[1] < 0x80 else 2 + (der[1] & 0x7F)
    r, at = read_int(at)
    s, _ = read_int(at)
    return r + s


def make_token(key_id, issuer, key_path):
    now = int(time.time())
    header = {"alg": "ES256", "kid": key_id, "typ": "JWT"}
    claims = {"iss": issuer, "iat": now, "exp": now + 15 * 60, "aud": "appstoreconnect-v1"}
    signing_input = (b64url(json.dumps(header).encode()) + "." + b64url(json.dumps(claims).encode())).encode()
    der = subprocess.run(["openssl", "dgst", "-sha256", "-sign", key_path],
                         input=signing_input, capture_output=True, check=True).stdout
    return signing_input.decode() + "." + b64url(der_to_raw(der))


class Api:
    def __init__(self):
        self.key = load_key()
        self.token, self.made = None, 0

    def call(self, method, path, params=None, body=None):
        if time.time() - self.made > 10 * 60:
            self.token, self.made = make_token(*self.key), time.time()
        url = API + path
        if params:
            url += "?" + urllib.parse.urlencode(params)
        request = urllib.request.Request(url, method=method,
                                         data=json.dumps(body).encode() if body is not None else None)
        request.add_header("Authorization", "Bearer " + self.token)
        request.add_header("Content-Type", "application/json")
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                text = response.read()
        except urllib.error.HTTPError as error:
            detail = error.read().decode(errors="replace")
            try:
                errors = json.loads(detail).get("errors", [])
                detail = "; ".join(e.get("detail") or e.get("title", "") for e in errors) or detail
            except ValueError:
                pass
            raise ApiError(error.code, "%s %s: %s %s" % (method, path, error.code, detail))
        return json.loads(text) if text else {}


class ApiError(Exception):
    def __init__(self, status, message):
        Exception.__init__(self, message)
        self.status = status


# ---- The steps ----------------------------------------------------------

def find_app(api):
    apps = api.call("GET", "/apps", {"filter[bundleId]": BUNDLE_ID})["data"]
    if not apps:
        fail("App Store Connect has no app " + BUNDLE_ID + " for this key")
    return apps[0]


def find_build(api, app_id, number):
    params = {"filter[app]": app_id, "sort": "-uploadedDate", "limit": "1",
              "filter[preReleaseVersion.version]": TESTFLIGHT_VERSION}
    if number:
        # Tauri numbers builds "1.8.11.23", so a bare "23" means that one.
        if "." not in number:
            number = "%s.%s" % (TESTFLIGHT_VERSION, number)
        params["filter[version]"] = number
    builds = api.call("GET", "/builds", params)["data"]
    if not builds:
        fail("No %s build%s on App Store Connect yet" % (TESTFLIGHT_VERSION, " " + number if number else ""))
    return builds[0]


def external_groups(api, app_id):
    groups = api.call("GET", "/apps/%s/betaGroups" % app_id, {"limit": "200"})["data"]
    return [g for g in groups if not g["attributes"].get("isInternalGroup")]


def pick_group(groups, name):
    if name:
        chosen = [g for g in groups if g["attributes"]["name"] == name]
        if not chosen:
            fail("No external group called %r. There are: %s" % (name, names(groups)))
        return chosen[0]
    if len(groups) != 1:
        fail("Say which group with --group. External groups: %s" % (names(groups) or "none"))
    return groups[0]


def names(groups):
    return ", ".join(g["attributes"]["name"] for g in groups)


def beta_state(api, build_id):
    detail = api.call("GET", "/builds/%s/buildBetaDetail" % build_id)["data"]
    return detail["attributes"].get("externalBuildState")


def wait_until_processed(api, build):
    started = time.time()
    while build["attributes"]["processingState"] == "PROCESSING":
        if time.time() - started > 90 * 60:
            fail("Apple is still processing it after 90 minutes. Run this again later.")
        print("  Apple is still processing it; checking again in a minute")
        time.sleep(60)
        build = api.call("GET", "/builds/" + build["id"])["data"]
    state = build["attributes"]["processingState"]
    if state != "VALID":
        fail("Apple did not accept this build (%s). See App Store Connect." % state)
    return build


def set_notes(api, build_id, notes):
    found = api.call("GET", "/builds/%s/betaBuildLocalizations" % build_id)["data"]
    english = [l for l in found if l["attributes"].get("locale", "").startswith("en")]
    if english:
        api.call("PATCH", "/betaBuildLocalizations/" + english[0]["id"], body={"data": {
            "type": "betaBuildLocalizations", "id": english[0]["id"],
            "attributes": {"whatsNew": notes}}})
    else:
        api.call("POST", "/betaBuildLocalizations", body={"data": {
            "type": "betaBuildLocalizations",
            "attributes": {"locale": "en-US", "whatsNew": notes},
            "relationships": {"build": {"data": {"type": "builds", "id": build_id}}}}})


def main():
    parser = argparse.ArgumentParser(description="Give an iPhone build to the external TestFlight testers.")
    parser.add_argument("--check", action="store_true", help="show where things stand; change nothing")
    parser.add_argument("--build", help="build number (default: the newest %s build)" % TESTFLIGHT_VERSION)
    parser.add_argument("--group", help="external tester group (default: the only one)")
    parser.add_argument("--notes", help='"What to Test" text for testers')
    args = parser.parse_args()

    api = Api()
    app = find_app(api)
    build = find_build(api, app["id"], args.build)
    number = build["attributes"]["version"]
    groups = external_groups(api, app["id"])
    print("Orien Wallet %s (%s): %s, uploaded %s" % (TESTFLIGHT_VERSION, number,
          build["attributes"]["processingState"], build["attributes"].get("uploadedDate", "?")))

    if args.check:
        print("  For external testers: %s" % beta_state(api, build["id"]))
        for group in groups:
            members = api.call("GET", "/betaGroups/%s/relationships/builds" % group["id"],
                               {"limit": "200"})["data"]
            has = any(m["id"] == build["id"] for m in members)
            print("  External group %r: %s" % (group["attributes"]["name"],
                  "has this build" if has else "does not have this build yet"))
        if not groups:
            print("  No external tester groups")
        return

    group = pick_group(groups, args.group)
    build = wait_until_processed(api, build)

    if build["attributes"].get("usesNonExemptEncryption") is None:
        # Info.ios.plist already says so; this only covers a build made without it.
        api.call("PATCH", "/builds/" + build["id"], body={"data": {
            "type": "builds", "id": build["id"], "attributes": {"usesNonExemptEncryption": False}}})

    if args.notes:
        set_notes(api, build["id"], args.notes)
        print("  Set What to Test")

    api.call("POST", "/betaGroups/%s/relationships/builds" % group["id"],
             body={"data": [{"type": "builds", "id": build["id"]}]})
    print("  Added to %r" % group["attributes"]["name"])

    state = beta_state(api, build["id"])
    if state == "READY_FOR_BETA_SUBMISSION":
        try:
            api.call("POST", "/betaAppReviewSubmissions", body={"data": {
                "type": "betaAppReviewSubmissions",
                "relationships": {"build": {"data": {"type": "builds", "id": build["id"]}}}}})
        except ApiError as error:
            if error.status != 409:  # already submitted
                raise
        time.sleep(5)
        state = beta_state(api, build["id"])
    print("  For external testers: %s" % state)
    if state in ("IN_BETA_TESTING", "BETA_APPROVED"):
        print("Done: external testers are offered build %s." % number)
    elif state == "WAITING_FOR_BETA_REVIEW" or state == "IN_BETA_REVIEW":
        print("Sent for Apple's beta review. Testers are offered it once Apple approves.")


if __name__ == "__main__":
    try:
        main()
    except ApiError as error:
        fail(str(error))
