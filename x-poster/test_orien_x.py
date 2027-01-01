"""Checks of the parts that keep a bad post from going out, or one from
going out twice. Nothing here reaches the network.

    python3 -m unittest discover -s x-poster
"""

import io
import json
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import card  # noqa: E402
import orien_x  # noqa: E402
import rules  # noqa: E402

SOURCE = "There are 45 stamps to earn. 1,234,567 ORN (so: more than 1,200,000, or 1.2 million)."
GOOD = "Your wallet has a passport now, and it starts out empty.\n\nThere are 45 stamps to earn in it."


class Checks(unittest.TestCase):
    def wrong(self, text, headline="45 stamps", earlier=(), link=None):
        return " ".join(rules.check(text, headline, SOURCE, list(earlier), link))

    def test_a_good_post_passes(self):
        self.assertEqual(self.wrong(GOOD, link=orien_x.LINK), "")
        self.assertEqual(self.wrong(GOOD.replace("45 stamps", "1.2 million ORN, 1,200,000 in all,")), "")

    def test_what_is_never_said(self):
        for bad in ("no blocks at all", "on the blockchain", "a better price", "worth $5", "coming soon", "send money", "#ORN",
                    "ask @someone", "see orien.network", "fast — and fair", "free ORN for you", "join our Discord", "passive income"):
            self.assertIn("it has", self.wrong(GOOD + " " + bad), bad)

    def test_numbers_must_be_in_the_source(self):
        self.assertIn("46", self.wrong(GOOD.replace("45", "46")))
        self.assertIn("50", self.wrong(GOOD, headline="50 stamps"))

    def test_repeats_and_length(self):
        self.assertIn("earlier post", self.wrong(GOOD, earlier=[GOOD + "\n\nhttps://t.co/abc"]))
        self.assertIn("characters", self.wrong(GOOD + " really" * 40))
        self.assertIn("too long", self.wrong(GOOD, headline="a headline that is far too long for it"))


class Site(unittest.TestCase):
    def test_the_changelog_page_is_read(self):
        markup = ('<article><time dateTime="2027-01-01">January 1</time><span class="x">Orien Wallet</span><span class="num y">2.9.9</span>'
                  '<h2 class="t">Your Passport</h2><ul><li>It&#x27;s <b>new</b></li></ul></article>')
        self.assertEqual(orien_x.changelog(markup), [{
            "date": "2027-01-01", "products": ["Orien Wallet"], "version": "2.9.9", "title": "Your Passport", "changes": ["It's new"]}])
        with self.assertRaises(orien_x.Refused):
            orien_x.changelog("<main>nothing</main>")

    def test_figures_are_rounded_down(self):
        self.assertEqual([orien_x.round_down(n) for n in (87, 189, 2_345_678)], [87, 180, 2_300_000])


class Discord(unittest.TestCase):
    def test_the_channel_is_found_with_an_emoji_before_its_name(self):
        with mock.patch.object(orien_x, "HERE", Path(__file__).resolve().parent.parent / "discord-bot"), mock.patch.object(orien_x, "secret", lambda _: "t"):
            tool, token = orien_x.bot()
        for name, found in (("📡・x-posts", "5"), ("x-posts", "5"), ("not-x-postsy", None), ("ex-posts", None)):
            answers = {"/users/@me/guilds": [{"id": "1"}], "/guilds/1/channels": [{"id": "5", "type": 0, "name": name}]}
            with mock.patch.object(tool, "call", lambda _t, _m, path: answers[path]), mock.patch.object(tool, "REMEMBERED", "/dev/null"):
                if found:
                    self.assertEqual(tool.channel_id(token, fresh=True), found)
                else:
                    self.assertRaises(ValueError, tool.channel_id, token, fresh=True)


class Claude(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.keys = folder.name
        (Path(folder.name) / "claude.token").write_text("plan")

    def answer(self, out, **env):
        ran = mock.Mock(return_value=mock.Mock(stdout=out, stderr=""))
        with mock.patch.object(orien_x, "claude", lambda: "/c"), mock.patch.object(orien_x.subprocess, "run", ran), \
                mock.patch.object(orien_x, "KEYS", Path(self.keys)), mock.patch.dict(orien_x.os.environ, env):
            return orien_x.ask("opus", "system", "words"), ran.call_args.kwargs["env"]

    def test_no_key_from_the_environment_is_passed_on(self):
        said, env = self.answer('{"is_error": false, "result": "hello"}', ANTHROPIC_API_KEY="k", ANTHROPIC_AUTH_TOKEN="t", CLAUDE_CODE_USE_BEDROCK="1")
        self.assertEqual(said, "hello")
        self.assertLessEqual(set(env), {"HOME", "USER", "LANG", "PATH", "DISABLE_AUTOUPDATER", "CLAUDE_CODE_OAUTH_TOKEN"})
        self.assertEqual(env["CLAUDE_CODE_OAUTH_TOKEN"], "plan")

    def test_signing_in_keeps_the_token_and_never_shows_it(self):
        token = "sk-ant-oat01-" + "aB3_-" * 19
        fake = Path(self.keys) / "fake"
        fake.write_text(f"#!/bin/sh\necho open this page\nsleep 0.1\nprintf 'Your token:\\033[32m{token}\\033[0m\\n'\necho bye\n")
        fake.chmod(0o755)
        code = "import sys; sys.path.insert(0, sys.argv[1]); import orien_x; orien_x.claude = lambda: sys.argv[2]; orien_x.ask = lambda *_: 'ok'; orien_x.signin()"
        done = subprocess.run([sys.executable, "-c", code, str(Path(orien_x.__file__).parent), str(fake)], capture_output=True, text=True,
                              stdin=subprocess.DEVNULL, env={**orien_x.os.environ, "ORIEN_X_KEYS": self.keys}, check=False)
        self.assertIn("open this page", done.stdout)
        self.assertIn("Done.", done.stdout, done.stderr)
        self.assertNotIn("sk-ant", done.stdout)
        kept = Path(self.keys) / "claude.token"
        self.assertEqual((kept.read_text(), kept.stat().st_mode & 0o777), (token, 0o600))

    def test_the_newest_copy_in_the_desktop_app_is_found(self):
        home = Path(self.keys)
        for version in ("2.1.99/ab12", "2.1.330/d53a", "2.1.321/ff99"):
            folder = home / ".config/Claude/claude-code" / version
            folder.mkdir(parents=True)
            (folder / "claude").touch(0o755)
        with mock.patch.object(orien_x.Path, "home", lambda: home), mock.patch.object(orien_x.shutil, "which", lambda *_, **__: None):
            self.assertIn("2.1.330", orien_x.claude())

    def test_no_answer_is_said(self):
        for out in ('{"is_error": true, "result": "limit reached"}', '{"is_error": false, "result": ""}', "not json"):
            with self.assertRaises(orien_x.NoClaude):
                self.answer(out)

    def test_a_turn_without_claude_is_tried_again_and_then_dropped(self):
        class Enough(Exception):
            pass

        with tempfile.TemporaryDirectory() as folder, mock.patch.object(orien_x, "STATE", Path(folder)):
            state = orien_x.load()
            now = orien_x.datetime.datetime.now(orien_x.ZONE)
            began = time.time() - 60
            state["plan"] = {"day": now.date().isoformat(), "turns": [{"at": began, "kind": "feature", "done": ""}]}
            state["began"] = time.time()
            orien_x.save(state)
            with (mock.patch.object(orien_x, "turn", side_effect=orien_x.NoClaude("limit")) as turn, mock.patch.object(orien_x, "LAST", 24),
                  mock.patch.object(orien_x.time, "sleep", side_effect=Enough)):
                self.assertRaises(Enough, orien_x.run)
                state = orien_x.load()
                left = state["plan"]["turns"][0]
                self.assertEqual((left["done"], left["first"]), (orien_x.WAIT, began))
                self.assertGreater(left["at"], time.time() + 1700)
                left["at"], left["first"] = time.time() - 1, time.time() - orien_x.LATE - 1
                orien_x.save(state)
                self.assertRaises(Enough, orien_x.run)
                self.assertEqual(orien_x.load()["plan"]["turns"][0]["done"], "skipped: too late")
                self.assertEqual(turn.call_count, 1)


class Photos(unittest.TestCase):
    def test_every_photo_has_its_turn_before_one_comes_back(self):
        with tempfile.TemporaryDirectory() as folder:
            for n in range(6):
                card.Image.new("RGB", (16, 9)).save(Path(folder) / f"{n}.jpg")
            used = ["gone.jpg"]
            for _ in range(6):
                _, used = card.photo(folder, used)
            self.assertEqual(sorted(used), [f"{n}.jpg" for n in range(6)])
            oldest = used[:2]
            _, used = card.photo(folder, used)
            self.assertIn(used[-1], oldest)


class Sending(unittest.TestCase):
    """What X answers decides whether a post is recorded; it is sent once."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        for patch in (mock.patch.object(orien_x, "STATE", Path(folder.name)), mock.patch.object(orien_x, "discord"), mock.patch.object(orien_x.time, "sleep")):
            patch.start()
            self.addCleanup(patch.stop)
        self.state = orien_x.load()
        self.state["me"] = "1"
        self.sent = []

    def publish(self, outcome, seen=()):
        def x(method, path, body=None, query=None):
            if path.endswith("upload"):
                return {"data": {"id": "7"}}
            if method == "GET":
                return {"data": list(seen)}
            self.sent.append(body["text"])
            if isinstance(outcome, Exception):
                raise outcome
            return outcome
        with mock.patch.object(orien_x, "x", x):
            return orien_x.publish({"text": GOOD, "key": "k", "kind": "feature"}, b"", True, self.state)

    def test_posted(self):
        self.assertTrue(self.publish({"data": {"id": "9"}}))
        self.assertEqual(self.state["posts"][-1]["url"], "https://x.com/oriennetwork/status/9")
        self.assertIn("k", self.state["used"])

    def test_an_unclear_answer_is_looked_up_and_never_resent(self):
        self.assertTrue(self.publish(TimeoutError(), seen=[{"id": "9", "text": GOOD + " https://t.co/x"}]))
        self.assertFalse(self.publish(TimeoutError()))
        self.assertEqual(len(self.sent), 2)
        self.assertIsNone(self.state["sending"])

    def test_a_refusal_is_said(self):
        error = urllib.error.HTTPError("u", 402, "", {}, io.BytesIO(json.dumps({"detail": "no credits"}).encode()))
        with self.assertRaisesRegex(orien_x.Refused, "402: no credits"):
            self.publish(error)
        self.assertEqual(self.state["posts"], [])

    def test_a_turn_waits_when_someone_just_posted(self):
        now = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime())
        with mock.patch.object(orien_x, "timeline", lambda *_: [{"id": "1", "text": "hi", "created_at": now}]):
            self.assertEqual(orien_x.turn("feature", self.state, True), orien_x.WAIT)


if __name__ == "__main__":
    unittest.main()
