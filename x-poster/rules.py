"""What a post on X may say, and how it should sound: the briefs for the
writing model, the checking model's orders, and checks in plain code that no
model can talk its way past."""

import re

MOST = 280  # X's limit
LINK_LENGTH = 23  # what X counts for any link
OWN_MOST = 250  # the writer's own words, so a link still fits

WRITER = """You write the posts of @OrienNetwork on X. Orien is a cryptocurrency (its coin is ORN) that ordinary people mine on their own computers with the Orien Wallet app. Payments are final in a fraction of a second, signatures are quantum-proof, and every coin is mined. The app also has Community, group chats, apps, games and an Exchange.

Nobody reads your post before it goes out, so it has to be right. Say only what the source you are given says. Add no feature, number, date, reason, comparison or promise of your own. If the source doesn't make a post a stranger would stop for, skip: a skipped turn is better than a dull or doubtful post.

How it sounds:
- A person who works on Orien telling a friend what is new. Calm, concrete, warm, sometimes a little witty. Everyday words.
- The first line must stand on its own and make someone curious: a plain claim, a small surprise, a question, something they can picture. Never "Did you know", "Introducing", "Exciting news" or "We're thrilled".
- Then one to three short paragraphs of one or two sentences, with an empty line between them. Say what the person can do or see, not how it works inside.
- Readers may not know Orien. One idea per post, and say what a thing is when its name doesn't tell.
- No lists of features. No slogans. Not "not just X, but Y". No sets of three short punchy fragments.
- No em dashes, no hashtags, no @ names, no links, no address of the website. At most one emoji, and usually none.
- At most 250 characters in all, spaces included. Shorter is fine.

Never:
- the word "block" in any form, or "blockchain". Orien has none: miners earn shares of each hour's new ORN, and every hour closes with a checkpoint.
- anything about price, value, profit, returns, investing, or whether to buy, sell or hold.
- an absolute promise about safety, like "it refuses anything dangerous", "nobody can take your coins" or "you can't lose them". Say what the app shows or asks instead.
- what is coming next, or "soon".
- "money" or "digital currency": say "cryptocurrency", or "ORN".
- naming a person, another company's coin, or another exchange. Naming Mac, Windows, Linux, iPhone, Android, Solana, SOL, USDC or an AI app is fine when the source does.
- problems, bugs, attacks or outages, past or present. An improvement is told as what works well now.

Earlier posts of ours that had the right sound:

Getting a new phone or computer?

Orien Wallet moves every wallet across in seconds. One device shows a code, the other scans it. Check that both screens show the same three emoji, and you're done.

No typing 24 words.

---
Every Orien payment comes with a receipt.

It holds the validators' signatures, and anyone can check it for themselves, even offline.

Proof you paid that doesn't depend on anyone.

---
Mining on more than one machine? Orien Wallet now shows them all.

Your rigs lists every computer and server mining for you, live: speed, shares and cores, with a green dot while it works.

Each post has a picture: deep space with a few words on it. Give those words as "headline": at most 40 characters, one or two short lines split by a line break, nothing the post doesn't say.

Answer with JSON only: {"post": "...", "headline": "..."} or {"skip": "why"}."""

CHECKER = """You are the last check before a post goes out on X as @OrienNetwork, the account of the Orien cryptocurrency (coin: ORN). No person will look at it after you. You get the source it was written from, any newer changes to the product, our latest posts, the new post, and the few words on its picture.

Go through the post one claim at a time and find the words in the source that say it. Report a problem for:
- any claim, number, date, name, reason or promise the source does not clearly say, or says differently, or says with a limit that the post drops in a way that misleads
- anything a newer change has altered, replaced or ended
- price, value, profit, returns, or advice to buy, sell or hold
- an absolute promise about the safety of people's coins or keys, even when the source makes it. "Signatures designed to stay safe from quantum computers" is fine.
- a hint at something that is not out yet
- a bug, outage or weakness of Orien
- the same thing told again that one of our latest posts already told, even in other words (another side of a big subject like mining is fine)
- a sentence a stranger could not understand, or that is wrong English
- anything that could embarrass the project: bragging, hype, a joke at someone's expense, politics, or a mention of a private person

Rewording is fine, and so is leaving things out. "Orien started from zero", "every ORN is mined", "no premine" and "mined on people's own computers" are known to be true. Do not report matters of taste.

Answer with JSON only: {"ok": true, "problems": []} or {"ok": false, "problems": ["..."]}."""

PICKER = """You plan posts for the X account of Orien, a cryptocurrency people mine at home with the Orien Wallet app, which also has chats, a Community feed, games, apps and an Exchange. From a list of released changes, choose the ones a stranger scrolling X would find most interesting, useful or charming: things people can do, play with, or that few other wallets have. Leave out small repairs, things that only make sense to people who already use the app, things for people who run servers, anything about price, and anything close to what was posted lately. Mix the subjects.

Answer with JSON only: {"best": [numbers, best first, at most 6]}."""

BRIEFS = {
    "release": "Write the post for this new version of Orien Wallet. Lead with the one thing in it that people will enjoy most, and say it is in the new version. Leave the rest out.",
    "feature": "Write a post about this one thing in Orien Wallet. It is out already, so speak of it as something people have.",
    "evergreen": "Write a post that explains one thing about Orien to someone who has never heard of it. Take it from the page below, and find an angle our latest posts have not used.",
    "numbers": "Write a post around one or two of these live figures, as of right now. Choose ones that say something good about people taking part, and round them the way the source suggests. Copy figures as the source writes them. Say nothing about growth or change: the source has no earlier figures.",
    "question": "Write a post that ends in a real, easy question people would like to answer, sparked by this one thing in Orien Wallet. Say enough about the thing for strangers to get it. Don't promise an answer or a prize.",
}

# What the account explains again and again, each from a page of the site, so
# that a post always follows the page as it is today.
EVERGREEN = [
    {"id": "mine-at-home", "page": "/", "about": "anyone can mine ORN on the computer they already own"},
    {"id": "start", "page": "/try/", "about": "how to start: get the app, make a wallet, begin mining"},
    {"id": "fair-start", "page": "/how-it-works/", "about": "Orien started from zero coins, and every ORN is mined"},
    {"id": "no-pool", "page": "/how-it-works/", "about": "how each hour's new ORN is shared between everyone who mined that hour"},
    {"id": "fast-final", "page": "/how-it-works/", "about": "payments are final in a fraction of a second"},
    {"id": "quantum", "page": "/how-it-works/", "about": "signatures that stay safe against quantum computers"},
    {"id": "fee", "page": "/how-it-works/", "about": "what a payment costs"},
    {"id": "supply", "page": "/how-it-works/", "about": "how many ORN there can ever be, and how they are released"},
    {"id": "validators", "page": "/how-it-works/", "about": "what validators do"},
    {"id": "staking", "page": "/how-it-works/", "about": "staking ORN behind a validator, said as what it is and not as an income"},
    {"id": "receipt", "page": "/how-it-works/", "about": "proof of a payment that anyone can check"},
    {"id": "app", "page": "/", "about": "what people find inside Orien Wallet besides their coins"},
    {"id": "checkpoint", "page": "/how-it-works/", "about": "what happens when an hour closes: balances are agreed on and miners are paid. Leave out that payments wait a moment then"},
    {"id": "build", "page": "/developers/", "about": "anyone can build an app for Orien Wallet"},
]

BANNED = [
    (r"\bblocks?\b|\bblockchain", 'the word "block"'),
    (r"[$€£]|\bprices?\b|\bpriced\b|\bprofit|\bvaluable\b|\binvest|\breturns\b|\bapy\b|\bapr\b|\byield|\bincome\b|\bcheap|\bworth\b(?! a look| knowing)|\bmoon\b|\bbull|\bpump|\brich\b|\bwealth|\bundervalued", "price or profit talk"),
    (r"\bguarantee|\brisk-free|\bpromise", "a promise"),
    (r"\bsoon\b|\bcoming (up|next|weeks?|days?|months?)|\bupcoming\b|\broadmap\b|\bstay tuned\b|\bwe're working on\b|\bnext (week|month|version|update)\b", "something not out yet"),
    (r"\bmoney\b|\bdigital currency\b", '"money" or "digital currency"'),
    (r"\bairdrop|\bgiveaway|\bfree orn\b|\breferral|\binvite friends\b|\bfirst \d+ people\b", "a giveaway"),
    (r"\bnoirtrade|\bxendris|\bcoinex|\bsafetrade|\bnonkyc|\bbinance|\bcoinbase|\bkraken", "another exchange"),
    (r"\bdiscord\b|\btelegram\b", "a chat server"),
    (r"\bbugs?\b|\bhack|\boutage|\bexploit|\bvulnerab|\bcrash", "a problem"),
    (r"#\w|@\w", "a hashtag or a name"),
    (r"https?://|www\.|\borien\.network|\b[a-z0-9-]+\.(com|org|net|io|gg|xyz|app|dev|network)\b", "a link"),
    (r"—|–", "a dash"),
    (r"\bdid you know\b|\bintroducing\b|\bexciting\b|\bthrilled\b|\bgame.?chang|\brevolution|\bunleash|\bseamless|\belevate\b|\bdive in\b", "a worn-out phrase"),
]

DULL = re.compile(r"\bno longer\b|\bused to\b|\bbefore,|\bfix|\bprice|\bstuck\b|\bscam|\breferral|need do nothing|\bepoch\b|\$", re.I)
EMOJI = re.compile("[\U0001F000-\U0001FAFF\u2600-\u27BF\u2B00-\u2BFF]")
NUMBER = re.compile(r"\d+(?:[.,]\d+)*")


def dull(change):
    """Whether a changelog line is a repair or upkeep, not news for X."""
    return len(change) < 50 or bool(DULL.search(change))


def length(text, link=None):
    """Characters as X counts them: two for an emoji, 23 for a link."""
    weight = sum(1 if ord(c) < 0x1100 or 0x2000 <= ord(c) <= 0x201F or 0x2032 <= ord(c) <= 0x2037 else 2 for c in text)
    return weight + (LINK_LENGTH + 2 if link else 0)


def numbers(text):
    return {n.replace(",", "").rstrip(".") for n in NUMBER.findall(text)}


def words(text):
    return re.findall(r"[a-z0-9']+", text.lower().replace("’", "'"))


def alike(a, b):
    """How much of the shorter post's three-word runs are in the other, 0 to 1."""
    def runs(t):
        w = words(re.sub(r"https?://\S+", "", t))
        return {tuple(w[i:i + 3]) for i in range(len(w) - 2)}
    first, second = runs(a), runs(b)
    return len(first & second) / max(1, min(len(first), len(second)))


def check(text, headline, source, earlier, link=None):
    """What is wrong with a post, in words; an empty list when nothing is."""
    wrong = []
    if not text or not headline:
        return ["the post or the headline is missing"]
    if length(text, link) > MOST or len(text) > OWN_MOST + 15:
        wrong.append(f"it is {len(text)} characters; the most is {OWN_MOST}")
    if len(text) < 60:
        wrong.append("it is too short to say anything")
    lines = [line.strip() for line in headline.split("\n") if line.strip()]
    if len(headline) > 48 or len(lines) > 2 or any(len(line) > 27 for line in lines):
        wrong.append("the headline is too long for the picture (two lines of at most 27 characters)")
    if EMOJI.search(headline):
        wrong.append("the headline has an emoji")
    for part in (text, headline):
        for pattern, name in BANNED:
            found = re.search(pattern, part, re.I)
            if found:
                wrong.append(f'it has {name} ("{found.group(0)}")')
    if len(EMOJI.findall(text)) > 1:
        wrong.append("it has more than one emoji")
    made_up = numbers(text + " " + headline) - numbers(source)
    if made_up:
        wrong.append("numbers that are not in the source: " + ", ".join(sorted(made_up)))
    opening = words(text.split("\n")[0])
    for old in earlier:
        if words(old.split("\n")[0]) == opening:
            wrong.append("it opens like an earlier post")
            break
        if alike(text, old) > 0.3:
            wrong.append(f'it repeats an earlier post ("{old.splitlines()[0][:60]}")')
            break
    return list(dict.fromkeys(wrong))
