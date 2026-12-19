#!/usr/bin/env python3
"""Samples the Orien memories document on the real model (DeepSeek V4.1 Flash on
OpenRouter, thinking high, same hosts as the Market) with the exact prompts
pets.rs builds (prompts.json next to this script). Each owner line: a reply
call (JSON with "noted"), then the rewrite call folding the notes into the
document, as memory.rs does. Reads ~/.config/orien/openrouter.key and never
prints it. Writes results.json next to this script."""
import json, pathlib, re, time, urllib.request, concurrent.futures

HERE = pathlib.Path(__file__).resolve().parent
KEY = (pathlib.Path.home() / ".config/orien/openrouter.key").read_text().strip()
ENDPOINT = "https://openrouter.ai/api/v1/chat/completions"
P = json.loads((HERE / "prompts.json").read_text())

import sys
SCRIPTS = {
    "Sam (long chat)": ("dry-humoured", [
        "hey. call me sam", "i'm a nurse, nights mostly", "found orien through a friend on discord",
        "my dog pepper is judging me right now", "lol", "i have my driving test on tuesday, kinda nervous",
        "i always stall on hills", "ok", "what's your favourite film", "nah i hate sci fi honestly, give me a good heist film",
        "my sister lily is visiting this weekend", "she's 9, obsessed with horses", "haha", "update: PASSED the driving test!!",
        "first drive alone tomorrow, taking pepper to the beach", "also forget that i told you about my sister, she'd kill me",
        "i'm thinking of switching to day shifts", "my manager is impossible though", "idk", "pepper ate a sock",
        "she's fine lol", "can you remember my favourite snack is salt and vinegar crisps", "k night shift time"]),
    "Lu (Spanish)": ("warm", [
        "hola! soy lucía pero dime lu", "trabajo en un café en valencia", "me encanta el fútbol, soy del valencia cf",
        "jaja", "el sábado tengo un partido con mis amigas", "perdimos 3-1 jaja", "mi gato se llama churro",
        "estoy aprendiendo inglés para un viaje a londres en marzo"]),
    "Ben (low effort)": ("dry-humoured", ["hey", "nm", "lol", "sure", "idk", "ben", "k", "elden ring mostly", "lol", "hm"]),
}


def post(body):
    req = urllib.request.Request(ENDPOINT, data=json.dumps(body).encode(), headers={
        "Authorization": f"Bearer {KEY}", "Content-Type": "application/json",
        "HTTP-Referer": "https://orien.network", "X-Title": "Orien pets"})
    err = None
    for _ in range(3):
        try:
            t0 = time.time()
            with urllib.request.urlopen(req, timeout=180) as r:
                a = json.load(r)
            c = a["choices"][0]["message"]["content"].strip()
            if c:
                return c, a.get("usage", {}).get("cost", 0) or 0, time.time() - t0
        except Exception as e:  # noqa: BLE001
            err = e
    raise RuntimeError(f"OpenRouter failed: {err}")


def body(system, messages, json_out, max_tokens):
    b = {"model": "deepseek/deepseek-v4.1-flash", "temperature": 0.9, "max_tokens": max_tokens + 8000,
         "reasoning": {"effort": "high", "exclude": True}, "usage": {"include": True},
         "provider": {"order": ["deepinfra", "fireworks"], "allow_fallbacks": False, "data_collection": "deny"},
         "messages": [{"role": "system", "content": system}] + messages}
    if json_out:
        b["response_format"] = {"type": "json_object"}
    return b


def points(doc):
    return [l for l in doc.splitlines() if l.strip().startswith("- ")]


def never_again(forgotten):
    if not forgotten:
        return ""
    return ("\n\nThey asked you to forget these. They're gone: never note them again, never bring them up, "
            "and treat anything about them in the chat above as unsaid:\n" + "\n".join(f"- {f}" for f in forgotten))


def reply_prompt(trait, doc, n, forgotten):
    key = f"reply_{trait}_{'many' if n >= 4 else 'few'}"
    p = P[key]
    mem = (doc.strip() or "Nothing yet.") + never_again(forgotten)
    p = re.sub(r"@@MEM@@\n\nNoted in recent chats, not in your notes yet:\n(- x\n?)+", lambda _: mem + "\n", p)
    return p.replace("@@MEM@@", mem)


def run(name, trait, lines):
    doc, turns, steps, forgotten = "", [], [], []
    for line in lines:
        turns.append({"role": "user", "content": line})
        msgs, last = [], None
        for t in turns[-30:]:
            if msgs and msgs[-1]["role"] == t["role"]:
                msgs[-1]["content"] += "\n" + t["content"]
            else:
                msgs.append(dict(t))
        if msgs[0]["role"] == "assistant":
            msgs.insert(0, {"role": "user", "content": "(The chat starts.)"})
        content, cost, secs = post(body(reply_prompt(trait, doc, len(points(doc)), [f for f, at in forgotten if len(turns) - at < 30]), msgs, True, 400))
        try:
            v = json.loads(content.strip().strip("`").removeprefix("json"))
        except Exception:  # noqa: BLE001
            v = {"reply": [content], "noted": []}
        reply = v.get("reply") or []
        reply = [reply] if isinstance(reply, str) else reply
        noted = [n for n in (v.get("noted") or []) if isinstance(n, str) and n.strip()][:5]
        for r in reply:
            turns.append({"role": "assistant", "content": r})
        forgotten += [(n, len(turns)) for n in noted if n.lower().startswith("forget")]
        live = [f for f, at in forgotten if len(turns) - at < 30]
        step = {"them": line, "reply": reply, "noted": noted, "reply_secs": round(secs, 1), "reply_cost": cost}
        if noted:
            asked = f"Current document:\n{doc or '(Empty: nothing yet.)'}\n\nNew notes from recent chats:\n" + "\n".join(noted) + never_again(live)
            new, c2, s2 = post(body(P["rewrite"], [{"role": "user", "content": asked}], False, 900))
            new = new.strip().strip("`").strip()
            step.update(rewrite_secs=round(s2, 1), rewrite_cost=c2)
            doc = new
        step["doc"] = doc
        step["words"] = len(doc.split())
        steps.append(step)
        print(f"[{name}] {line!r} -> noted {noted} | {len(doc.split())} words", flush=True)
    return name, steps


JOBS = [(f"{k} #{i}", *v) for k, v in SCRIPTS.items() for i in (1, 2) if k.startswith("Sam")]
with concurrent.futures.ThreadPoolExecutor(6) as pool:
    out = dict(pool.map(lambda j: run(*j), JOBS))
(HERE / "results2.json").write_text(json.dumps(out, indent=1, ensure_ascii=False))
print("done")
summary = {}
for name, steps in out.items():
    f = next(i for i, s in enumerate(steps) if s["them"].startswith("also forget"))
    summary[name] = {
        "noted": [s["noted"] for s in steps],
        "words": [s["words"] for s in steps],
        "after_forget": steps[f]["doc"],
        "final": steps[-1]["doc"],
        "lily_after_forget": [i for i, s in enumerate(steps) if i >= f and "lily" in s["doc"].lower()],
        "replies_after_forget": [s["reply"] for s in steps[f:f + 4]],
        "reply_secs_median": sorted(s["reply_secs"] for s in steps)[len(steps) // 2],
        "rewrite_secs": [s.get("rewrite_secs") for s in steps if s.get("rewrite_secs")],
        "cost": round(sum(s["reply_cost"] + s.get("rewrite_cost", 0) for s in steps), 5),
    }
(HERE / "summary2.json").write_text(json.dumps(summary, indent=1, ensure_ascii=False))
print("SUMMARY-START")
print(json.dumps(summary, ensure_ascii=False))
print("SUMMARY-END")
