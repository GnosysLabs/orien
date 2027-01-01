#!/usr/bin/env python3
"""Keeps @OrienNetwork on X going by itself: it picks a topic, has a model
write a post about it, checks the post, draws its picture, posts it and
drops the link in Discord's #x-posts. Nobody approves anything.

It runs on the founder's always-on desktop computer as the user service
orien-x (see deploy.sh), so the laptop can be closed. A turn missed while the
computer is off is made up afterwards, one at a time.

    orien_x.py run              keep posting, a few times a day
    orien_x.py draft [kind]     write and check one post, and draw it, WITHOUT posting
    orien_x.py rehearse         a day and a half of words in a row, WITHOUT posting
    orien_x.py now [kind]       have the running service write, check and post one now
    orien_x.py pause | resume   stop and start posting
    orien_x.py status           what is planned and what went out
    orien_x.py signin           connect the founder's Claude plan, once a year

Kinds: release, feature, evergreen, numbers, question.

Claude Code writes and checks the posts (`claude -p`), on the founder's own
Claude plan: no model provider is paid by the use. Nothing else costs money
but X's own fee for each post.

What a post may say comes from three public places only: released changelog
entries, pages of orien.network, and the explorer's live figures. Each post
passes rules.py (plain code) and then a second model that sees the source
and looks for anything the source does not say. A post that fails is thrown
away and another is written; if nothing passes, that turn is skipped.
Nothing is ever posted twice: a request whose outcome is unclear is looked
up on the account, and never sent again.
"""

import argparse
import base64
import datetime
import fcntl
import hashlib
import hmac
import html
import html.parser
import importlib.util
import json
import os
import pty
import random
import re
import secrets
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from zoneinfo import ZoneInfo

import card
import rules

HERE = Path(__file__).resolve().parent
KEYS = Path(os.environ.get("ORIEN_X_KEYS", Path.home() / ".config/orien-x"))
STATE = Path(os.environ.get("ORIEN_X_STATE", Path.home() / ".local/state/orien-x"))
SITE = "https://orien.network"
ZONE = ZoneInfo("America/Los_Angeles")

WRITER = os.environ.get("ORIEN_X_WRITER", "opus")
CHECKER = os.environ.get("ORIEN_X_CHECKER", "sonnet")

# When posts go out, Pacific time, each moved by up to JITTER minutes, and
# what each one is about. The last one takes turns.
SLOTS = [("06:30", "feature"), ("10:15", "evergreen"), ("14:00", "feature"), ("18:30", "numbers")]
JITTER = 14
LATE = 5 * 3600  # a turn missed by more than this is dropped
LAST = 22  # nothing goes out from this hour until the morning
GAP = 100 * 60  # the least time between two posts, whoever wrote the other
FRESH = 24  # days a changelog entry stays worth a post of its own
AGAIN = 21  # days before an evergreen topic may come back
TRIES = 4  # topics tried in one turn before it is skipped
SILENT = 36 * 3600  # an alert goes out after this long without a post
LINK = "https://orien.network/?ref=x"  # X charges more for a post with a link, so one or two a day


WAIT = ""  # a turn's outcome when it should be tried again a little later


class Refused(Exception):
    """X or Claude said no; the words are fit for an alert."""


class NoClaude(Refused):
    """Claude can't answer now, as when the plan's limit is used up. Nothing
    was posted, so the turn is tried again later."""


def log(*words):
    print(*words, flush=True)


# --- The web ----------------------------------------------------------------


def fetch(url, data=None, headers=None, timeout=60):
    request = urllib.request.Request(url, data=data, headers={"User-Agent": "orien-x", **(headers or {})})
    with urllib.request.urlopen(request, timeout=timeout) as answer:
        return answer.read()


def secret(name):
    return (KEYS / name).read_text().strip()


class Words(html.parser.HTMLParser):
    """A page's <main> as plain lines."""

    BREAK = {"p", "h1", "h2", "h3", "h4", "li", "section", "div", "tr", "br", "article", "dt", "dd"}

    def __init__(self):
        super().__init__()
        self.out, self.hidden, self.inside = [], 0, 0

    def handle_starttag(self, tag, attrs):
        if tag in ("script", "style", "svg", "nav", "footer", "button"):
            self.hidden += 1
        if tag == "main":
            self.inside += 1
        if tag in self.BREAK:
            self.out.append("\n")

    def handle_endtag(self, tag):
        if tag in ("script", "style", "svg", "nav", "footer", "button"):
            self.hidden = max(0, self.hidden - 1)
        if tag == "main":
            self.inside -= 1
        if tag in self.BREAK:
            self.out.append("\n")

    def handle_data(self, data):
        if self.inside > 0 and not self.hidden:
            self.out.append(data)


def page_words(markup):
    parser = Words()
    parser.feed(markup)
    lines = (re.sub(r"\s+", " ", line).strip() for line in "".join(parser.out).split("\n"))
    return "\n".join(line for line in lines if line)


def page(path):
    return page_words(fetch(f"{SITE}{path}").decode())


def strip(markup):
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", markup))).strip()


def changelog(markup=None):
    """The released entries, newest first, read off the public page, which
    never shows an entry that is not released."""
    markup = markup or fetch(f"{SITE}/changelog/").decode()
    entries = []
    for article in markup.split("<article")[1:]:
        article = article.split("</article>")[0]
        date = re.search(r'dateTime="([\d-]+)"', article, re.I)
        title = re.search(r"<h2[^>]*>(.*?)</h2>", article, re.S)
        if not date or not title:
            continue
        labels = article[: title.start()]
        version = re.search(r'<span class="[^"]*\bnum\b[^"]*"[^>]*>(.*?)</span>', labels, re.S)
        products = [strip(s) for c, s in re.findall(r'<span class="([^"]*)"[^>]*>(.*?)</span>', labels, re.S) if "num" not in c.split()]
        changes = [strip(li) for li in re.findall(r"<li[^>]*>(.*?)</li>", article[title.end():], re.S)]
        if changes:
            entries.append({
                "date": date.group(1),
                "products": [p for p in products if p],
                "version": strip(version.group(1)) if version else "",
                "title": strip(title.group(1)),
                "changes": changes,
            })
    if not entries:
        raise Refused("the changelog page has no entries this can read; its layout may have changed")
    return entries


def round_down(number):
    """A figure to say "more than" about: 2,345,678 gives 2,300,000."""
    if number < 100:
        return int(number)
    step = 10 ** (len(str(int(number))) - 2)
    return int(number) // step * step


def live_facts():
    """The explorer's public figures, in sentences a post can lean on."""
    stats = json.loads(fetch(f"{SITE}/api/explorer/stats"))
    lines = []

    def say(words, number, rough=True):
        if not number:
            return
        line = f"{words}: {int(number):,}"
        if rough and number >= 1000:
            low = round_down(number)
            line += f" (so: more than {low:,}" + (f", or {low / 1e6:g} million" if low >= 1e6 else "") + ")"
        lines.append(line)

    supply = stats.get("supply") or {}
    say("Wallets that mined in the last hour", stats.get("miners"))
    say("Wallets that mined in the last 24 hours", stats.get("miners_day"))
    say("ORN mined so far, since Orien started from zero on November 14, 2026", supply.get("total"))
    say("The most ORN there will ever be", supply.get("max"), rough=False)
    say("New ORN released each hour", supply.get("per_epoch"), rough=False)
    say("Hours the network has closed since it started", (stats.get("latest") or {}).get("epoch"), rough=False)
    try:
        people = json.loads(fetch(f"{SITE}/api/explorer/overview"))
        say("Wallets that hold ORN", (people.get("supply") or {}).get("holding"))
    except (OSError, ValueError):
        pass
    if len(lines) < 3:
        raise Refused("the explorer's figures can't be read")
    days = (datetime.date.today() - datetime.date(2026, 11, 14)).days
    lines.append(f"Days since Orien started: {days}")
    return "\n".join(lines)


# --- The models -------------------------------------------------------------


def claude():
    """Where Claude Code is: its own install, or else the newest copy that the
    Claude desktop app keeps, in a folder named by version."""
    found = shutil.which("claude", path=f"{Path.home()}/.local/bin:{os.environ.get('PATH', os.defpath)}")
    if found:
        return found
    home = Path.home() / ".config/Claude/claude-code"
    copies = [f for f in home.glob("*/**/claude") if f.is_file() and os.access(f, os.X_OK)]
    return str(max(copies, key=lambda f: [int(n) for n in re.findall(r"\d+", f.relative_to(home).parts[0])])) if copies else None


def signin():
    """Runs Claude Code's own sign-in, which opens a page where the founder
    allows it, and keeps the token it prints without showing it. That token
    lasts a year; an ordinary sign-in would end after a month."""
    program = claude()
    if not program:
        return log("Claude Code is not on this computer.")
    log("A page opens where you allow this. If it doesn't, open the link below.\nIf the page then shows a code, paste it here.\n")
    seen = b""

    def show(source):
        nonlocal seen
        data = os.read(source, 4096)
        if not data:
            return data  # the end, as a Mac says it
        seen += data
        return b"\0" if b"sk-ant" in seen else data  # from here on the token is on the screen

    # Wide, so that the token is never broken over two lines.
    pty.spawn(["/bin/sh", "-c", f"stty cols 2000; exec {shlex.quote(program)} setup-token"], show)
    token = re.search(r"sk-ant-oat[A-Za-z0-9_-]{40,}", re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", seen.decode(errors="ignore")))
    if not token:
        return log("\nThat didn't finish, so nothing was changed. You can run it again.")
    KEYS.mkdir(parents=True, exist_ok=True)
    new = KEYS / "claude.token.new"
    with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w") as file:
        file.write(token.group(0))
    os.replace(new, KEYS / "claude.token")
    try:
        ask(CHECKER, "You answer in one word.", "Say ok.")
    except NoClaude as error:
        return log(f"\nSigned in, but a test did not work: {error}")
    return log("\nDone. Claude can write the posts now. You can close this window.")


def ask_openrouter(model, system, words, most=4000):
    """The way posts were written before; it goes once the plan is connected."""
    model = {"opus": "anthropic/claude-opus-5.6", "sonnet": "google/gemini-3.8-flash"}[model]
    body = {"model": model, "max_tokens": most, "messages": [{"role": "system", "content": system}, {"role": "user", "content": words}]}
    try:
        reply = json.loads(fetch("https://openrouter.ai/api/v1/chat/completions", json.dumps(body).encode(), {
            "Authorization": "Bearer " + secret("openrouter.key"), "Content-Type": "application/json",
            "X-Title": "Orien X", "HTTP-Referer": SITE,
        }, timeout=180))
    except urllib.error.HTTPError as error:
        raise Refused(f"OpenRouter answered {error.code}" + (" (its credit has run out)" if error.code == 402 else "")) from None
    if reply.get("error"):
        raise Refused("OpenRouter reported an error: " + str(reply["error"].get("message", ""))[:200])
    return reply["choices"][0]["message"].get("content") or ""


def ask(model, system, words):
    """Claude's answer to one question. It gets no tools, no settings and an
    empty folder, and only the variables named here, so that a key lying in
    the environment can never turn this into paid use."""
    if not (KEYS / "claude.token").exists() and (KEYS / "openrouter.key").exists():
        return ask_openrouter(model, system, words)
    program = claude()
    if not program:
        raise NoClaude("Claude Code is not installed on this computer")
    clean = {k: os.environ[k] for k in ("HOME", "USER", "LANG", "PATH") if k in os.environ}
    clean["DISABLE_AUTOUPDATER"] = "1"
    if not (KEYS / "claude.token").exists():
        raise NoClaude("Claude is not signed in here yet (orien-x signin)")
    clean["CLAUDE_CODE_OAUTH_TOKEN"] = secret("claude.token")
    with tempfile.TemporaryDirectory() as empty:
        try:
            done = subprocess.run(
                [program, "-p", "--safe-mode", "--strict-mcp-config", "--no-session-persistence", "--tools", "", "--model", model,
                 "--output-format", "json", "--system-prompt", system],
                input=words, capture_output=True, text=True, timeout=300, cwd=empty, env=clean, check=False)
            reply = json.loads(done.stdout)
        except subprocess.TimeoutExpired:
            raise NoClaude("Claude took more than five minutes to answer") from None
        except ValueError:
            raise NoClaude("Claude Code gave no answer: " + done.stderr.strip()[-200:]) from None
    if reply.get("is_error") or not reply.get("result"):
        raise NoClaude("Claude Code could not answer: " + str(reply.get("result") or reply.get("subtype"))[:200])
    return reply["result"]


def read_json(text):
    """The JSON object in a model's answer, or None."""
    found = re.search(r"\{.*\}", text, re.S)
    try:
        return json.loads(found.group(0)) if found else None
    except ValueError:
        return None


# --- What to write about ----------------------------------------------------


def days_since(stamp):
    return (time.time() - stamp) / 86400


def topic_key(text):
    return hashlib.sha256(text.encode()).hexdigest()[:16]


def topics(kind, state):
    """Topics for this kind, best first: {key, kind, source, newer, brief}."""
    used = state["used"]
    entries = changelog()

    def newer(index):
        return "\n".join(f"- {c}" for e in entries[:index] for c in [e["title"], *e["changes"]])

    today = datetime.date.today()
    fresh = [(i, e) for i, e in enumerate(entries) if (today - datetime.date.fromisoformat(e["date"])).days <= FRESH]
    public = [(i, e) for i, e in fresh if {"Orien Wallet", "Community", "Network"} & set(e["products"])]

    if kind == "release":
        for i, e in public:
            if "Orien Wallet" in e["products"] and e["version"]:
                key = "release-" + e["version"]
                if key in used or (today - datetime.date.fromisoformat(e["date"])).days > 3:
                    return []
                source = f"Orien Wallet {e['version']}, released {e['date']}: {e['title']}\n" + "\n".join(f"- {c}" for c in e["changes"])
                return [{"key": key, "kind": kind, "source": source, "newer": newer(i), "brief": rules.BRIEFS[kind]}]
        return []

    if kind in ("feature", "question"):
        found = []
        for i, e in public:
            for change in e["changes"]:
                key = topic_key(change)
                if key not in used and not rules.dull(change):
                    found.append({
                        "key": key, "kind": kind, "newer": newer(i), "brief": rules.BRIEFS[kind],
                        "source": f"From the changelog of {e['date']} ({', '.join(e['products'])} {e['version']}), \"{e['title']}\":\n{change}",
                    })
        return pick(found[:40], state)

    if kind == "numbers":
        last = max([at for key, at in used.items() if key.startswith("numbers-")], default=0)
        if days_since(last) < 1.5:
            return []
        facts = live_facts()
        return [{"key": f"numbers-{today}-{n}", "kind": kind, "source": facts, "newer": "", "brief": rules.BRIEFS[kind]} for n in range(2)]

    found = [t for t in rules.EVERGREEN if days_since(used.get("evergreen-" + t["id"], 0)) >= AGAIN]
    found.sort(key=lambda t: (used.get("evergreen-" + t["id"], 0), random.random()))
    return [{
        "key": "evergreen-" + t["id"], "kind": "evergreen", "source": f"{SITE}{t['page']} says:\n{page(t['page'])}", "newer": "",
        "brief": rules.BRIEFS["evergreen"] + "\nThe topic: " + t["about"],
    } for t in found[:TRIES]]


def pick(found, state):
    """Puts the topics most worth a stranger's attention first."""
    if len(found) < 2:
        return found
    listed = "\n".join(f"{n}. {t['source'].split(chr(10), 1)[1]}" for n, t in enumerate(found))
    answer = read_json(ask(CHECKER, rules.PICKER, f"Lately posted:\n{recent(state, 12)}\n\nThe changes:\n{listed}")) or {}
    best = [n for n in answer.get("best", []) if isinstance(n, int) and 0 <= n < len(found)]
    return [found[n] for n in dict.fromkeys(best)]


def recent(state, most):
    return "\n---\n".join(p["text"] for p in state["posts"][-most:]) or "(nothing yet)"


# --- Writing and checking ---------------------------------------------------


def write(topic, state):
    """One checked post for the topic, {text, headline}, or None."""
    link = topic["kind"] in ("release", "evergreen")
    notes = ""
    for _ in range(3):
        words = f"{topic['brief']}\n\n# The source\n\n{topic['source']}\n\n# Our latest posts (say something else, in another shape)\n\n{recent(state, 14)}{notes}"
        reply = read_json(ask(WRITER, rules.WRITER, words))
        if not reply or reply.get("skip"):
            log("  the writer passed on this one")
            return None
        text, headline = str(reply.get("post", "")).strip(), str(reply.get("headline", "")).strip()
        trouble = rules.check(text, headline, topic["source"], [p["text"] for p in state["posts"]], LINK if link else None)
        if not trouble:
            verdict = read_json(ask(
                CHECKER, rules.CHECKER,
                f"# The source\n\n{topic['source']}\n\n# Newer changes, which win over the source\n\n{topic['newer'] or '(none)'}\n\n# Our latest posts\n\n{recent(state, 10)}\n\n# The post\n\n{text}\n\n# The words on its picture\n\n{headline}",
            ))
            if verdict and verdict.get("ok") is True and not verdict.get("problems"):
                return {"text": text + (f"\n\n{LINK}" if link else ""), "headline": headline}
            trouble = [str(p) for p in (verdict or {}).get("problems", [])] or ["the checker gave no clear answer"]
        log("  turned down:", "; ".join(trouble)[:300])
        notes = f"\n\n# Your last try was turned down\n\n{text}\n\nBecause: {'; '.join(trouble)}\nWrite a new one without these problems, or skip."
    return None


def compose(kind, state):
    """The first topic that yields a good post. A kind with nothing left to
    say gives its turn to the next."""
    order = [kind] + [k for k in ("feature", "evergreen") if k != kind]
    left = TRIES
    for k in order:
        for topic in topics(k, state):
            if left == 0:
                return None
            left -= 1
            log(f"  trying {k}: {topic['key']}")
            post = write(topic, state)
            if post:
                return {**post, "key": topic["key"], "kind": k}
            if k in ("feature", "question"):
                state["used"][topic["key"]] = time.time()  # not worth another try
    return None


# --- X ----------------------------------------------------------------------


def env_file(name):
    pairs = (line.split("=", 1) for line in secret(name).splitlines() if "=" in line and not line.lstrip().startswith("#"))
    return {k.strip().removeprefix("export "): v.strip().strip("'\"") for k, v in pairs}


def quote(value):
    return urllib.parse.quote(str(value), safe="~")


def x(method, path, body=None, query=None):
    """One signed request to X (OAuth 1.0a), sent once."""
    app, user = env_file("x-app.env"), env_file("x-oriennetwork.env")
    url = "https://api.x.com" + path
    oauth = {
        "oauth_consumer_key": app["X_API_KEY"], "oauth_token": user["X_ACCESS_TOKEN"],
        "oauth_nonce": secrets.token_hex(16), "oauth_timestamp": str(int(time.time())),
        "oauth_signature_method": "HMAC-SHA1", "oauth_version": "1.0",
    }
    signed = "&".join(f"{quote(k)}={quote(v)}" for k, v in sorted({**oauth, **(query or {})}.items()))
    base = "&".join([method, quote(url), quote(signed)])
    key = f"{quote(app['X_API_SECRET'])}&{quote(user['X_ACCESS_SECRET'])}"
    oauth["oauth_signature"] = base64.b64encode(hmac.new(key.encode(), base.encode(), hashlib.sha1).digest()).decode()
    headers = {"Authorization": "OAuth " + ", ".join(f'{quote(k)}="{quote(v)}"' for k, v in oauth.items()), "Content-Type": "application/json"}
    full = url + ("?" + "&".join(f"{quote(k)}={quote(v)}" for k, v in query.items()) if query else "")
    request = urllib.request.Request(full, method=method, headers=headers, data=json.dumps(body).encode() if body is not None else None)
    with urllib.request.urlopen(request, timeout=90) as answer:
        return json.load(answer)


def refusal(error):
    try:
        said = json.load(error)
        said = said.get("detail") or said.get("title") or ""
    except (ValueError, AttributeError):
        said = ""
    return Refused(f"X answered {error.code}" + (f": {said[:200]}" if said else ""))


def timeline(state, most=10):
    """The account's latest posts, newest first, whoever wrote them."""
    if not state.get("me"):
        state["me"] = x("GET", "/2/users/me")["data"]["id"]
    found = x("GET", f"/2/users/{state['me']}/tweets", query={"max_results": most, "exclude": "replies,retweets", "tweet.fields": "created_at"})
    return found.get("data") or []


def same(a, b):
    """Whether two texts are one post; X rewrites links, so only words count."""
    def words(t):
        return re.sub(r"[^a-z0-9]+", "", re.sub(r"https?://\S+", "", html.unescape(t).lower()))[:120]
    return words(a) == words(b)


def publish(post, picture, made, state):
    """Uploads the picture, then posts once. True when it is out."""
    try:
        media = x("POST", "/2/media/upload", {
            "media": base64.b64encode(picture).decode(), "media_category": "tweet_image", "media_type": "image/jpeg",
        })["data"]["id"]
    except urllib.error.HTTPError as error:
        raise refusal(error) from None

    # Written down before it is sent: after a crash here it is looked up, not resent.
    state["sending"] = {"text": post["text"], "key": post["key"], "kind": post["kind"], "at": time.time()}
    save(state)
    try:
        number = x("POST", "/2/tweets", {
            "text": post["text"], "media": {"media_ids": [media]}, "made_with_ai": made,  # X asks for this about pictures
        })["data"]["id"]
    except urllib.error.HTTPError as error:
        if error.code < 500:
            state["sending"] = None
            save(state)
            raise refusal(error) from None
        return settle(state)
    except (OSError, ValueError, KeyError):
        return settle(state)
    record(state, number)
    return True


def settle(state):
    """Finds out what became of a post whose sending had no clear end."""
    sending = state.get("sending")
    if not sending:
        return False
    time.sleep(20)
    found = next((t for t in timeline(state) if same(t["text"], sending["text"])), None)
    if found:
        record(state, found["id"])
        return True
    log("  X gave no clear answer and the post is not there; it is not sent again")
    state["used"][sending["key"]] = time.time()
    state["sending"] = None
    save(state)
    return False


def record(state, number):
    sending = state["sending"]
    link = f"https://x.com/oriennetwork/status/{number}"
    state["posts"].append({"text": sending["text"], "kind": sending["kind"], "url": link, "at": time.time()})
    state["posts"] = state["posts"][-400:]
    state["used"][sending["key"]] = time.time()
    state["sending"] = None
    save(state)
    log("posted", link)
    discord(link)


def bot():
    """The Discord bot's link tool, and the bot's token."""
    spec = importlib.util.spec_from_file_location("post_x_link", HERE / "post-x-link.py")
    tool = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tool)
    return tool, secret("discord-bot.token")


def discord(link):
    """Drops the link in #x-posts. Trouble here never stops the posting."""
    try:
        tool, token = bot()
        tool.drop(token, link, link.rsplit("/", 1)[1], tool.channel_id(token, fresh=True))
        log("  link is in Discord")
    except Exception as error:  # noqa: BLE001
        log("  Discord:", type(error).__name__, error)


# --- Keeping going ----------------------------------------------------------


def load():
    file = STATE / "state.json"
    state = json.loads(file.read_text()) if file.exists() else {}
    for key, empty in (("posts", []), ("used", {}), ("plan", {}), ("alerts", {}), ("photos", [])):
        state.setdefault(key, empty)
    if not state["posts"] and (HERE / "earlier-posts.json").exists():
        state["posts"] = [{"text": t, "kind": "earlier", "at": 0} for t in json.loads((HERE / "earlier-posts.json").read_text())]
    return state


def save(state):
    file = STATE / "state.json"
    new = file.with_suffix(".new")
    new.write_text(json.dumps(state, ensure_ascii=False, indent=1))
    os.replace(new, file)


def alert(state, what):
    """Tells the founder in Discord's private #network-alerts, once a day at
    most. Only the server's owner and the bot can see that channel."""
    if time.time() - state["alerts"].get("last", 0) < 86400:
        return
    try:
        tool, token = bot()
        guilds = tool.call(token, "GET", "/users/@me/guilds")
        channels = tool.call(token, "GET", f"/guilds/{guilds[0]['id']}/channels")
        found = next(c for c in channels if c["type"] == 0 and c["name"].endswith("network-alerts"))
        tool.call(token, "POST", f"/channels/{found['id']}/messages", {"content": f"🔴 Posts on X have stopped: {what}", "allowed_mentions": {"parse": []}})
    except Exception as error:  # noqa: BLE001
        return log("  alert not sent:", type(error).__name__, error)
    state["alerts"]["last"] = time.time()
    save(state)


def last_post(state):
    """When the latest post went out, or when this began if none has."""
    return max([p["at"] for p in state["posts"]] + [state["began"]])


def plan(state, now):
    """Today's turns, made once a day."""
    today = now.date().isoformat()
    if state["plan"].get("day") != today:
        turns = []
        for clock, kind in SLOTS:
            hour, minute = map(int, clock.split(":"))
            at = now.replace(hour=hour, minute=minute, second=0, microsecond=0).timestamp() + random.randint(-JITTER, JITTER) * 60
            if kind == "numbers" and now.date().toordinal() % 2:
                kind = "question"
            turns.append({"at": at, "kind": kind, "done": ""})
        state["plan"] = {"day": today, "turns": turns}
        save(state)
    return state["plan"]["turns"]


def turn(kind, state, send):
    """One turn: returns what became of it, in a word or two. With `send`
    False it only drafts, and with None it leaves out the picture too."""
    if send:
        if state.get("sending"):
            settle(state)
        latest = timeline(state)
        newest = max([datetime.datetime.fromisoformat(t["created_at"].replace("Z", "+00:00")).timestamp() for t in latest], default=0)
        if time.time() - newest < GAP:
            return WAIT
        known = [p["text"] for p in state["posts"]]
        for t in reversed(latest):  # posts written by hand count as said, too
            if not any(same(t["text"], k) for k in known):
                state["posts"].append({"text": t["text"], "kind": "by hand", "at": newest})
    if kind in ("feature", "evergreen") and topics("release", state):
        kind = "release"
    post = compose(kind, state)
    if not post:
        return "skipped: nothing passed the checks"
    log(f"--- {post['kind']}\n{post['text']}\n--- on the picture: {post['headline']}")
    if send is None:
        return "drafted, without a picture"
    picture, state["photos"] = card.draw(post["headline"], HERE / "backgrounds", HERE / "assets", state["photos"])
    made = state["photos"][-1].startswith("gen-")  # the others are NASA's
    (STATE / "last-card.jpg").write_bytes(picture)
    (STATE / "last-draft.json").write_text(json.dumps(post, ensure_ascii=False, indent=1))
    if not send:
        return "drafted"
    return "posted" if publish(post, picture, made, state) else "unclear: not sent again"


def rehearse():
    """Drafts the words of several turns in a row, each knowing the ones
    before it, as on a real day. Posts nothing and keeps nothing."""
    state = load()
    for kind in ("feature", "evergreen", "feature", "numbers", "feature", "evergreen", "question"):
        if kind != "numbers" and topics("release", state):
            kind = "release"
        post = compose(kind, state)
        if not post:
            log(f"--- {kind}: nothing passed the checks")
            continue
        log(f"--- {post['kind']}\n{post['text']}\n--- on the picture: {post['headline']}\n")
        state["posts"].append({"text": post["text"], "kind": post["kind"], "at": time.time()})
        state["used"][post["key"]] = time.time()


def run():
    log("orien-x is running")
    state = load()
    state.setdefault("began", time.time())
    save(state)
    while True:
        now = datetime.datetime.now(ZONE)
        if not (STATE / "paused").exists():
            turns = plan(state, now)
            asked = STATE / "now"
            if asked.exists():
                turns.append({"at": time.time(), "kind": asked.read_text().strip(), "done": ""})
                asked.unlink()
            for t in turns:
                if t["done"] or t["at"] > time.time():
                    continue
                if time.time() - t.get("first", t["at"]) > LATE or now.hour >= LAST:
                    t["done"] = "skipped: too late"
                    save(state)
                    continue
                t["done"] = "started"  # a crash in the middle never repeats a turn
                save(state)
                why = ""
                try:
                    t["done"] = turn(t["kind"], state, send=True)
                    if t["done"] == WAIT:
                        t["at"] = time.time() + 15 * 60
                        save(state)
                        continue
                except NoClaude as error:
                    log(f"{now:%a %H:%M} {t['kind']}: {error}; trying again in half an hour")
                    t["done"], t["at"], t["first"] = WAIT, time.time() + 30 * 60, t.get("first", t["at"])
                    save(state)
                    if time.time() - last_post(state) > SILENT:
                        alert(state, str(error))
                    continue
                except Refused as error:
                    t["done"] = why = str(error)
                except urllib.error.HTTPError as error:
                    t["done"] = why = f"a service answered {error.code}"
                except Exception as error:  # noqa: BLE001  one bad turn must not end the service
                    t["done"] = why = f"{type(error).__name__}: {error}"[:200]
                log(f"{now:%a %H:%M} {t['kind']}: {t['done']}")
                save(state)
                if time.time() - last_post(state) > SILENT or "credit" in why.lower() or "402" in why:
                    alert(state, why or t["done"])
        time.sleep(30)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("what", choices=["run", "draft", "rehearse", "now", "pause", "resume", "status", "signin"])
    parser.add_argument("kind", nargs="?", default="feature", choices=list(rules.BRIEFS))
    parser.add_argument("--words", action="store_true", help="draft the words alone, without a picture")
    args = parser.parse_args()
    STATE.mkdir(parents=True, exist_ok=True)
    if args.what in ("pause", "resume"):
        flag = STATE / "paused"
        flag.touch() if args.what == "pause" else flag.unlink(missing_ok=True)
        return log("paused" if args.what == "pause" else "posting again")
    if args.what == "status":
        state = load()
        log("paused" if (STATE / "paused").exists() else "on")
        for t in state["plan"].get("turns", []):
            log(f"  {datetime.datetime.fromtimestamp(t['at'], ZONE):%a %H:%M} {t['kind']}: {t['done'] or 'waiting'}")
        for p in state["posts"][-5:]:
            log(" ", p.get("url", p["kind"]), p["text"].split("\n")[0])
        return None
    if args.what == "signin":
        return signin()
    if args.what == "rehearse":
        return rehearse()
    if args.what == "run":
        # One copy at a time, whatever happens: two would post twice.
        lock = open(STATE / "lock", "w")  # noqa: SIM115
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return run()
    if args.what == "now":
        (STATE / "now").write_text(args.kind)
        return log("asked; the service picks it up within a minute")
    return log(turn(args.kind, load(), send=None if args.words else False))


if __name__ == "__main__":
    sys.exit(main())
