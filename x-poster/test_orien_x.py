"""Checks of the parts that keep a bad post from going out, or one from
going out twice. Nothing here reaches the network.

    python3 -m unittest discover -s x-poster
"""

import io
import json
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
