"""The iPhone part never holds up the others, and never goes out before them.
Nothing here reaches GitHub, Apple or a server:
    python3 -B apps/wallet/tools/release/test_release.py
"""
import json
import os
from pathlib import Path
import tempfile
import threading
import types
import unittest
from unittest import mock

import artifacts
import release


class Release(unittest.TestCase):
    def setUp(self):
        self.home = Path(tempfile.mkdtemp())
        (self.home/".config/orien").mkdir(parents=True)
        (self.home/".config/orien/release-hosts.json").write_text('{"windows":"pc","web":"web"}')
        self.addCleanup(os.chdir, os.getcwd())
        self.did, self.published = [], threading.Event()
        self.fail = {}
        def step(name, then=lambda *a: None):
            def run(*args, **kwargs):
                if name in self.fail:
                    self.fail[name]()
                self.did.append(name)
                return then(*args)
            return run
        def waited(req, stopped=lambda: False):
            step(req["platforms"]+" built")()
        real_run = release.subprocess.run
        def ran(cmd, **options):
            if cmd[0] == "ssh":
                step("published")()
                self.published.set()
                return types.SimpleNamespace(returncode=0)
            return real_run(cmd, **options)
        for target, name, fake in [
            (Path, "home", lambda: self.home), (release.os, "umask", lambda _: None),
            (release, "git", lambda *a: "" if a[0] == "status" else "c0"), (release, "before", lambda req: None),
            (release, "current_ios", lambda: 59), (release.sys.stdin, "isatty", lambda: True),
            (artifacts, "dispatch", step("dispatched", lambda req: 1 if req["platforms"] == "direct" else 2)),
            (artifacts, "await_success", waited), (artifacts, "collect", lambda req, out: None),
            (release, "pack", step("packed")), (release, "pack_iphone", step("iphone packed")),
            (release.sign, "sign_updates", step("signed")), (release, "stage", step("staged")),
            (release, "testflight", step("testflight")), (release, "verify_live", lambda req: None),
            (release.subprocess, "run", ran),
        ]:
            patch = mock.patch.object(target, name, fake)
            patch.start()
            self.addCleanup(patch.stop)

    def run_it(self, *args):
        with mock.patch.object(release.sys, "argv", ["release.py", "2.9.9", *args]), mock.patch("builtins.print"):
            release.run()

    def live(self):
        self.run_it("--publish", "--ios-build", "60", "--notes", "New")

    def test_a_slow_iphone_build_holds_up_nothing(self):
        self.fail["iphone built"] = lambda: self.assertTrue(self.published.wait(20), "waited for the iPhone")
        self.live()
        self.assertLess(self.did.index("published"), self.did.index("iphone built"))
        self.assertEqual(self.did[-1], "testflight")

    def test_testflight_waits_until_the_others_are_signed_and_staged(self):
        packed = threading.Event()
        self.fail["packed"] = lambda: packed.wait(20)
        real = release.pack_iphone
        with mock.patch.object(release, "pack_iphone", lambda req: (real(req), packed.set())):
            self.live()
        self.assertLess(self.did.index("iphone packed"), self.did.index("signed"))
        self.assertLess(self.did.index("staged"), self.did.index("testflight"))

    def test_nothing_goes_to_testflight_when_the_others_fail(self):
        for name in ("packed", "signed", "staged"):
            with self.subTest(name):
                self.did.clear()
                self.fail = {name: self.broken}
                with self.assertRaisesRegex(RuntimeError, "broken"):
                    self.live()
                self.assertNotIn("testflight", self.did)
                self.assertNotIn("published", self.did)

    def broken(self):
        raise RuntimeError("broken")

    def test_a_failed_iphone_build_is_reported_and_can_be_finished_later(self):
        self.fail["iphone built"] = self.broken
        with self.assertRaisesRegex(RuntimeError, "broken"):
            self.live()
        self.assertIn("published", self.did)
        self.assertNotIn("testflight", self.did)
        folder, = self.home.glob(".orien-release/runs/2.9.9-publish-*/iphone")
        self.assertEqual(json.loads((folder/"request.json").read_text())["run"], 2)
        self.fail, self.did[:] = {}, []
        self.run_it("--finish-iphone", str(folder))
        self.assertEqual(self.did, ["iphone built", "iphone packed", "testflight"])
        (folder/"cleared").unlink()
        with self.assertRaisesRegex(RuntimeError, "never signed"):
            self.run_it("--finish-iphone", str(folder))

    def test_a_rehearsal_sends_nothing(self):
        self.run_it("--ios-build", "60")
        self.assertEqual(sorted(self.did), sorted(["dispatched", "dispatched", "direct built", "iphone built", "packed", "iphone packed"]))


class Runs(unittest.TestCase):
    req = dict(run=7, commit="c0", mode="publish", platforms="iphone", version="2.9.9", ios_build="60")

    def wait(self, *states, **options):
        """What await_success does as the run goes through (status, conclusion, attempt)."""
        runs = iter([dict(head_sha="c0", path=".github/workflows/"+artifacts.WORKFLOW, event="workflow_dispatch", head_branch="main",
                          status=s, conclusion=c, run_attempt=n) for s, c, n in states])
        with mock.patch.object(artifacts, "api", lambda route: next(runs)), mock.patch.object(artifacts.time, "sleep"), \
                mock.patch.object(artifacts.subprocess, "run") as gh, mock.patch("builtins.print"):
            try:
                artifacts.await_success(self.req, **options)
            finally:
                self.reruns = gh.call_count

    def test_a_failed_build_runs_once_more(self):
        self.wait(("in_progress", None, 1), ("completed", "failure", 1), ("completed", "failure", 1), ("queued", None, 2), ("completed", "success", 2))
        self.assertEqual(self.reruns, 1)
        with self.assertRaisesRegex(RuntimeError, "iphone build or check failed"):
            self.wait(("completed", "failure", 1), ("completed", "failure", 2))
        self.assertEqual(self.reruns, 1)

    def test_a_cancelled_run_stays_cancelled(self):
        with self.assertRaises(RuntimeError):
            self.wait(("completed", "cancelled", 1))
        self.assertEqual(self.reruns, 0)

    def test_the_wait_ends_with_the_release(self):
        with self.assertRaisesRegex(RuntimeError, "stopped"):
            self.wait(stopped=lambda: True)

    def test_a_run_holds_exactly_its_own_platforms(self):
        def listed(*names):
            return lambda route: {"artifacts": [{"name": n+"-candidate", "digest": n} for n in names]}
        out = tempfile.mkdtemp()
        with mock.patch.object(artifacts, "download") as download:
            with mock.patch.object(artifacts, "api", listed("ios")):
                artifacts.collect(self.req, out)
            self.assertEqual([call.args[1] for call in download.call_args_list], ["ios"])
            for names in (("ios", "mac"), ()):
                with mock.patch.object(artifacts, "api", listed(*names)), self.assertRaises(RuntimeError):
                    artifacts.collect(self.req, out)


if __name__ == "__main__":
    unittest.main()
