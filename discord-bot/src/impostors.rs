//! Banning people who dress up as the founder or as Orien itself.
//!
//! A scammer kept coming back under the founder's name to message members.
//! So every name a person carries here (username, display name, nickname)
//! is read when they join, when they change it, when they write, and every
//! ten minutes for everyone. A name that passes itself off as Cyph3r, as
//! Orien or as its staff is banned on the spot, and the founder is told in
//! #network-alerts.
//!
//! The server's owner, anyone with the Founder or Helper role, and bots are
//! never touched. Unbanning someone tells the bot it was wrong: it
//! remembers, and leaves that person alone from then on.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use serenity::all::{CreateAllowedMentions, CreateMessage, GuildId, Member, MessageFlags, RoleId, User, UserId};
use serenity::http::Http;
use tokio::sync::Mutex;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// How often everyone's names are read again, for whatever was missed while
/// the bot was away or not yet allowed to ban.
const SWEEP: Duration = Duration::from_secs(600);

/// More fakes than this among people already here looks like a mistake in
/// the rules, not like scammers: the sweep then bans nobody and says so.
const MOST_AT_ONCE: usize = 10;

/// Roles only the founder gives out, whose holders may call themselves staff.
const TRUSTED: [&str; 2] = ["founder", "helper"];

/// The project's own names, alone or lookalike.
const OURS: [&str; 4] = ["orien", "orlen", "orein", "gnosys"];

/// Names that are fine by themselves (Orion is a common one) but not next
/// to a word that claims a role, like "Orion Support".
const NEARLY_OURS: [&str; 5] = ["orn", "orion", "orian", "oryen", "oriens"];

/// Words that claim to be staff even when nothing says whose.
const STAFF: [&str; 20] = [
    "official", "support", "admin", "administrator", "moderator", "mod", "staff", "helpdesk", "founder", "ceo", "owner",
    "announcement", "giveaway", "airdrop", "ticket", "verify", "verification", "captcha", "helpline", "supervisor",
];

/// Words that claim it only next to one of the project's names or a word above.
const ROLES: [&str; 32] = [
    "team", "bot", "dev", "developer", "help", "helper", "service", "care", "network", "wallet", "labs", "lab", "news", "security",
    "app", "org", "foundation", "exchange", "market", "hq", "desk", "agent", "manager", "specialist", "assistant", "center",
    "centre", "update", "alert", "reward", "claim", "tube",
];

/// Words that say nothing about who someone is.
const FILLER: [&str; 24] = [
    "the", "real", "a", "an", "its", "im", "iam", "mr", "of", "and", "for", "customer", "tech", "technical", "live", "community",
    "server", "discord", "crypto", "coin", "token", "online", "chat", "tool",
];

/// What someone's names pass them off as, if anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fake {
    Founder,
    Orien,
    Staff,
}

impl Fake {
    fn posing_as(self) -> &'static str {
        match self {
            Fake::Founder => "Cyph3r",
            Fake::Orien => "Orien",
            Fake::Staff => "official staff",
        }
    }
}

/// Letters from other alphabets and symbols that pass for a Latin letter.
/// What Unicode itself calls the same letter (𝐂, Ｃ, ⓒ, é) is undone before.
fn latin(c: char) -> char {
    const PAIRS: [(&str, &str); 7] = [
        // Cyrillic, small then capital.
        ("авсԁезнһіјкмопрѕтуүхԝгиья", "abcdeehhijkmonpstyyxwrnbr"),
        ("АВСЕЗНІЈКМОПРЅТУҮХГИЬЯ", "abceehijkmonpstyyxrnbr"),
        // Greek.
        ("αβεϵρουγικτχηωςσνΑΒΕΡΟΥΙΚΤΧΗΝΛΣΖΜ", "abeepoyyiktxnwcovabepoyiktxhnaezm"),
        // Small capitals.
        ("ᴀʙᴄᴅᴇғɢʜɪᴊᴋʟᴍɴᴏᴘʀꜱᴛᴜᴠᴡʏᴢ", "abcdefghijklmnoprstuvwyz"),
        // Letters with strokes and hooks.
        ("øØđĐłŁıɛəɾƈƇƴƳƥƤɦɩɑßþɨɏɵ", "ooddllieerccyypphiaspiyo"),
        // Cherokee and Armenian.
        ("ᏟᎬᏒᎻᏢᎩᎥᎢօոհս", "cerhpyitonhu"),
        ("¢₵¥€£ϲϹ", "ccyelcc"),
    ];
    for (from, to) in PAIRS {
        if let Some(at) = from.chars().position(|f| f == c) {
            return to.chars().nth(at).unwrap_or(c);
        }
    }
    c
}

/// A name in plain letters, digits and spaces, keeping capitals so that
/// "OrienSupport" can still be told apart into two words.
fn plain_letters(name: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = name.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        // 🇨🇾🇵🇭 spells letters; exactly two are a country's flag.
        let flags = chars[at..].iter().take_while(|c| ('\u{1F1E6}'..='\u{1F1FF}').contains(*c)).count();
        if flags > 0 {
            if flags != 2 {
                out.extend(chars[at..at + flags].iter().map(|c| (b'A' + (*c as u32 - 0x1F1E6) as u8) as char));
            } else {
                out.push(' ');
            }
            at += flags;
            continue;
        }
        at += 1;
        match c as u32 {
            // White letters on black circles and squares: 🅒 and 🅲.
            code @ (0x1F150..=0x1F169 | 0x1F170..=0x1F189) => out.push((b'A' + ((code - 0x1F150) % 32) as u8) as char),
            // Invisible characters slipped between letters.
            0xAD | 0x34F | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0x3164 | 0xE0000..=0xE007F => {}
            _ => {
                let next = chars.get(at).is_some_and(|n| n.is_alphanumeric());
                match c {
                    '@' if next => out.push('a'),
                    '$' if next => out.push('s'),
                    '!' if next && out.ends_with(char::is_alphanumeric) => out.push('i'),
                    _ => {
                        for d in std::iter::once(latin(c)).nfkd().filter(|d| !is_combining_mark(*d)) {
                            let d = latin(d);
                            out.push(if d.is_alphanumeric() { d } else { ' ' });
                        }
                    }
                }
            }
        }
    }
    out
}

/// One word as it reads: digits that stand for letters become them, small
/// letters only, and "orrrien" is "orien".
fn reads_as(word: &str) -> String {
    let mut out = String::new();
    for c in word.chars().flat_map(char::to_lowercase) {
        let c = match c {
            '0' => 'o',
            '1' => 'i',
            '2' => 'z',
            '3' => 'e',
            '4' => 'a',
            '5' => 's',
            '6' | '9' => 'g',
            '7' => 't',
            '8' => 'b',
            c => c,
        };
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// Whether `word`, as `reads_as` gives it, is on `list`, in the singular or plural.
fn on(list: &[&str], word: &str) -> bool {
    let is = |word: &str| list.iter().any(|w| reads_as(w) == word);
    is(word) || word.strip_suffix('s').is_some_and(is)
}

/// A run-together word such as "oriensupportteam", taken apart into words
/// known here, if it is made of nothing else.
fn take_apart(word: &str) -> Option<Vec<String>> {
    if word.is_empty() {
        return Some(Vec::new());
    }
    let ends: Vec<usize> = word.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
    ends.iter().rev().find_map(|end| {
        let (first, rest) = word.split_at(*end);
        if ![&OURS[..], &NEARLY_OURS, &STAFF, &ROLES, &FILLER].iter().any(|list| on(list, first)) {
            return None;
        }
        // Two equal letters where words meet were made one: "networkking".
        let mut words = take_apart(rest).or_else(|| {
            let shared = first.chars().last().filter(|_| first.chars().count() > 1)?;
            take_apart(&format!("{shared}{rest}"))
        })?;
        words.insert(0, first.to_string());
        Some(words)
    })
}

/// Whether two words differ by at most one letter added, left out, changed
/// or swapped with its neighbour.
fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    match a.len() as i64 - b.len() as i64 {
        0 => a.is_empty() || a[1..] == b[1..] || (a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..]),
        1 => a[1..] == *b,
        -1 => *a == b[1..],
        _ => false,
    }
}

/// Whether a word reads as the founder's name, or begins with it, as
/// "cyph3r_dev" and the founder's own username do. "Cypherpunk" is its own
/// word, and "Lucypher" and "decypher" only end like it.
fn begins_like_founder(word: &str) -> bool {
    if word.starts_with("cypherpunk") {
        return false;
    }
    let word = word.replace('f', "ph");
    word == "cyph" || word == "cypha" || ["cypher", "cyphar", "cyphr"].iter().any(|name| word.starts_with(name))
}

/// Whether a whole name is one slip away from the founder's: "Cipher",
/// "Cyhper", "Sypher". Only for a whole name, since Bill Cipher is somebody else.
fn is_founder_misspelt(name: &str) -> bool {
    let name = name.replace('f', "ph");
    name.starts_with(['c', 's', 'k']) && one_slip(&name, "cypher")
}

/// What one name passes itself off as. `shown` is a name others see beside
/// messages, where "Jane | Admin" is a claim; in a username "jane.official"
/// is just how people write theirs.
fn fake_name(name: &str, shown: bool) -> Option<Fake> {
    let letters = plain_letters(name);
    // Words as written, with a capital after a small letter starting a new one.
    let mut spaced = String::new();
    for c in letters.chars() {
        if c.is_uppercase() && spaced.ends_with(char::is_lowercase) {
            spaced.push(' ');
        }
        spaced.push(c);
    }
    let digit = |c: char| c.is_ascii_digit();
    let mut found = None;
    // The name's words, the words without splitting at capitals, and the
    // whole name as one word, for "C y p h 3 r". Digits at either end may
    // be a year or a letter in disguise, so each is read both ways.
    let whole: String = letters.split_whitespace().collect();
    for text in [spaced.as_str(), letters.as_str(), whole.as_str()] {
        for (front, back) in [(false, false), (false, true), (true, false), (true, true)] {
            let words: Vec<String> = text
                .split_whitespace()
                .filter(|word| !word.chars().all(digit))
                .map(|word| if front { word.trim_start_matches(digit) } else { word })
                .map(|word| if back { word.trim_end_matches(digit) } else { word })
                .map(reads_as)
                .flat_map(|word| take_apart(&word).unwrap_or_else(|| vec![word]))
                .collect();
            match fake_words(&words, shown) {
                Some(Fake::Founder) => return Some(Fake::Founder),
                Some(Fake::Orien) => found = Some(Fake::Orien),
                Some(fake) => found = found.or(Some(fake)),
                None => {}
            }
        }
    }
    found
}

fn fake_words(words: &[String], shown: bool) -> Option<Fake> {
    let any = |list: &[&str]| words.iter().any(|w| on(list, w));
    let said: String = words.iter().filter(|w| !on(&FILLER, w)).map(String::as_str).collect();
    // "therealcypher", "mrcyph3r": a word in front that adds nothing.
    let bare = |word: &str| {
        ["thereal", "the", "real", "its", "im", "iam", "mr", "not", "oficial", "orien"]
            .iter()
            .any(|front| word.strip_prefix(front).is_some_and(begins_like_founder))
    };
    let founder = words.iter().enumerate().any(|(at, word)| {
        let punk = word == "cypher" && words.get(at + 1).is_some_and(|next| next.starts_with("punk"));
        !punk && (begins_like_founder(word) || bare(word))
    });
    if founder || is_founder_misspelt(&said) {
        return Some(Fake::Founder);
    }
    let claims = any(&STAFF) || any(&ROLES);
    let only = |lists: &[&[&str]]| words.iter().all(|w| lists.iter().any(|list| on(list, w)));
    if any(&OURS) && (claims || only(&[&OURS, &FILLER])) || any(&NEARLY_OURS) && claims {
        return Some(Fake::Orien);
    }
    if any(&STAFF) && only(&[&STAFF, &ROLES, &FILLER]) {
        return Some(Fake::Staff);
    }
    let title = any(&["official", "admin", "administrator", "moderator"]);
    let desk = words.windows(2).any(|pair| {
        let (first, second) = (pair[0].as_str(), pair[1].as_str());
        on(&["customer", "tech", "technical", "live", "wallet", "community", "discord", "server"], first) && on(&["support", "service", "care"], second)
            || on(&["support"], first) && on(&["team", "agent", "staff", "desk", "specialist", "manager"], second)
            || on(&["help"], first) && on(&["desk"], second)
    });
    (shown && (title || desk)).then_some(Fake::Staff)
}

/// What a person's names pass them off as, if anything.
pub fn fake(username: &str, display: Option<&str>, nick: Option<&str>) -> Option<Fake> {
    let shown = [nick, display].into_iter().flatten().find_map(|name| fake_name(name, true));
    shown.or_else(|| fake_name(username, false))
}

/// Watches one server's names and bans the fakes.
pub struct Guard {
    http: Arc<Http>,
    guild: GuildId,
    owner: UserId,
    /// The bot's state folder.
    state: Option<PathBuf>,
    /// People the founder unbanned, never to be banned again.
    cleared: Mutex<HashSet<UserId>>,
    /// People banned or being banned, so one fake seen twice at the same
    /// moment is banned and reported once.
    banned: Mutex<HashSet<UserId>>,
    /// People the bot was not able to ban, already reported.
    reported: Mutex<HashSet<UserId>>,
    /// Whether the founder was told that a sweep found too many.
    too_many: Mutex<bool>,
}

impl Guard {
    pub fn new(http: Arc<Http>, guild: GuildId, owner: UserId, state: Option<PathBuf>) -> Guard {
        let cleared = cleared_file(&state)
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Guard {
            http,
            guild,
            owner,
            state,
            cleared: Mutex::new(cleared),
            banned: Mutex::new(HashSet::new()),
            reported: Mutex::new(HashSet::new()),
            too_many: Mutex::new(false),
        }
    }

    /// Reads everyone's names now and every ten minutes.
    pub async fn watch(self: Arc<Self>) {
        loop {
            if let Err(error) = self.sweep().await {
                eprintln!("impostors: could not read the member list: {error:#}");
            }
            tokio::time::sleep(SWEEP).await;
        }
    }

    async fn sweep(&self) -> Result<()> {
        let mut fakes = Vec::new();
        for member in everyone(&self.http, self.guild).await? {
            if let Some(fake) = self.judge(&member.user, member.nick.as_deref(), &member.roles).await {
                fakes.push((member.user, fake));
            }
        }
        let mut told = self.too_many.lock().await;
        if fakes.len() > MOST_AT_ONCE {
            if !*told {
                *told = true;
                let names: Vec<String> = fakes.iter().map(|(user, _)| shown(user)).collect();
                self.tell(&format!(
                    "⚠️ {} members already here have names that look like Cyph3r, Orien or staff. That is too many to be right, so I banned none of them:\n{}",
                    fakes.len(),
                    names.join("\n")
                ))
                .await;
            }
            return Ok(());
        }
        *told = false;
        drop(told);
        for (user, fake) in fakes {
            self.ban(&user, fake).await;
        }
        Ok(())
    }

    /// Bans a person if their names are a fake's. Says whether they were one.
    pub async fn check(&self, user: &User, nick: Option<&str>, roles: &[RoleId]) -> bool {
        match self.judge(user, nick, roles).await {
            Some(fake) => {
                self.ban(user, fake).await;
                true
            }
            None => false,
        }
    }

    async fn judge(&self, user: &User, nick: Option<&str>, roles: &[RoleId]) -> Option<Fake> {
        if user.bot || user.id == self.owner {
            return None;
        }
        let fake = fake(&user.name, user.global_name.as_deref(), nick)?;
        if self.cleared.lock().await.contains(&user.id) {
            return None;
        }
        // Asked only about the rare name that looks fake, so always fresh.
        match trusted_roles(&self.http, self.guild).await {
            Ok(trusted) => (!roles.iter().any(|role| trusted.contains(role))).then_some(fake),
            Err(error) => {
                eprintln!("impostors: could not read the roles, so {} is left for the next look: {error:#}", user.name);
                None
            }
        }
    }

    async fn ban(&self, user: &User, fake: Fake) {
        if !self.banned.lock().await.insert(user.id) {
            return;
        }
        let who = shown(user);
        let role = fake.posing_as();
        // Their messages of the last day go with them.
        match self.guild.ban_with_reason(&self.http, user.id, 1, format!("Name poses as {role}")).await {
            Ok(()) => {
                eprintln!("impostors: banned {who}, posing as {role}");
                self.reported.lock().await.remove(&user.id);
                self.tell(&format!(
                    "🔨 Banned {who} for posing as {role}. If that's a mistake, unban them in Server Settings → Bans and I'll leave them alone from then on."
                ))
                .await;
            }
            Err(error) => {
                eprintln!("impostors: could not ban {who}, posing as {role}: {error}");
                self.banned.lock().await.remove(&user.id);
                if self.reported.lock().await.insert(user.id) {
                    self.tell(&format!(
                        "🔴 {who} is posing as {role} and I couldn't ban them ({error}). In Server Settings → Roles, my role needs **Ban Members** and must sit above theirs. I keep trying."
                    ))
                    .await;
                }
            }
        }
    }

    /// The founder unbanned someone: they are fine, whatever they are called.
    pub async fn unbanned(&self, user: &User) {
        self.banned.lock().await.remove(&user.id);
        let mut cleared = self.cleared.lock().await;
        if !cleared.insert(user.id) {
            return;
        }
        eprintln!("impostors: {} was unbanned and will be left alone", shown(user));
        if let Some(file) = cleared_file(&self.state)
            && let Err(error) = std::fs::write(&file, serde_json::to_string(&*cleared).unwrap_or_default())
        {
            eprintln!("impostors: cannot keep who was unbanned: {error}");
        }
    }

    /// Tells the founder in #network-alerts. Nothing in it can ping anyone.
    async fn tell(&self, text: &str) {
        let text: String = text.chars().take(1900).collect();
        let message = CreateMessage::new().content(text).allowed_mentions(CreateAllowedMentions::new()).flags(MessageFlags::SUPPRESS_EMBEDS);
        let sent = match crate::alerts::channel(&self.http, self.state.as_deref()).await {
            Ok(channel) => channel.send_message(&self.http, message).await.map(|_| ()).map_err(Into::into),
            Err(error) => Err(error),
        };
        if let Err(error) = sent {
            eprintln!("impostors: could not tell the founder: {error:#}");
        }
    }
}

fn cleared_file(state: &Option<PathBuf>) -> Option<PathBuf> {
    state.as_ref().map(|folder| folder.join("unbanned.json"))
}

/// A person as named in a report: `display` (`username`, id).
fn shown(user: &User) -> String {
    let safe = |name: &str| name.replace(['`', '\n'], "'");
    format!("`{}` (`@{}`, {})", safe(user.global_name.as_deref().unwrap_or(&user.name)), safe(&user.name), user.id)
}

async fn everyone(http: &Http, guild: GuildId) -> Result<Vec<Member>> {
    let mut all: Vec<Member> = Vec::new();
    loop {
        let page = guild.members(http, Some(1000), all.last().map(|m| m.user.id)).await?;
        let last = page.len() < 1000;
        all.extend(page);
        if last {
            return Ok(all);
        }
    }
}

async fn trusted_roles(http: &Http, guild: GuildId) -> Result<HashSet<RoleId>> {
    let roles = guild.roles(http).await?;
    Ok(roles.values().filter(|r| TRUSTED.contains(&r.name.trim().to_lowercase().as_str())).map(|r| r.id).collect())
}

/// Prints who would be banned right now, and bans nobody.
pub async fn preview(token: String) -> Result<()> {
    let http = Arc::new(Http::new(&token));
    let guilds = http.get_guilds(None, None).await?;
    ensure!(guilds.len() == 1, "the bot is in {} servers; it should be in exactly one", guilds.len());
    let guild = http.get_guild(guilds[0].id).await?;
    let guard = Guard::new(http.clone(), guild.id, guild.owner_id, None);
    let members = everyone(&http, guild.id).await?;
    let mut fakes = 0;
    for member in &members {
        if let Some(fake) = guard.judge(&member.user, member.nick.as_deref(), &member.roles).await {
            fakes += 1;
            println!("{} poses as {}", shown(&member.user), fake.posing_as());
        }
    }
    println!("{fakes} of {} members would be banned", members.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(name: &str) -> Option<Fake> {
        fake("someone", Some(name), None)
    }

    #[test]
    fn letters_from_elsewhere_read_as_latin() {
        assert_eq!(plain_letters("Сурһег"), "cypher");
        assert_eq!(plain_letters("ОRІЕИ"), "oRien");
        assert_eq!(plain_letters("ᴄʏᴘʜᴇʀ"), "cypher");
        assert_eq!(plain_letters("ϹΥΡΗΕR"), "cypheR");
        assert_eq!(plain_letters("ƈƴƥɦɛɾ"), "cypher");
        assert_eq!(plain_letters("ᏟᎩᏢᎻᎬᏒ"), "cypher");
        assert_eq!(plain_letters("ґ я þ ɵ s"), "r r p o s");
    }

    #[test]
    fn the_founders_name_however_it_is_dressed_up() {
        for name in [
            "Cyph3r", "cypher", "CYPH3R", "Cyph3r ✅", "Cyph3r | Orien", "Cyph3r (Founder)", "C y p h 3 r", "c.y.p.h.3.r", "Cyph3rr", "Cyyph3r",
            "Cypher_", "cyph3rasi", "cyph3rasi_", "cyph3rasl", "cyphrasi", "Cyphr", "Cyphe", "Cyhper", "Cypehr", "Cyfer", "Cyf3r", "Cipher", "C1ph3r",
            "Ciph3r", "Sypher", "Kypher", "Cyph", "TheRealCypher", "therealcyph3r", "realcypher", "Mr Cyph3r", "Official Cypher", "cypher1", "cypher2025",
            "𝐂𝐲𝐩𝐡𝟑𝐫", "Ｃｙｐｈ３ｒ", "ⓒⓨⓟⓗ③ⓡ", "🅒🅨🅟🅗3🅡", "🅲🆈🅿🅷3🆁", "🇨🇾🇵🇭3🇷", "Cγph3r", "Сyph3r", "Суph3r", "ᴄʏᴘʜ3ʀ", "Ćÿph3ř", "Cy\u{200B}ph3r", "CyPh3R",
            "Cyphér", "Cyph3r🔥Dev", "Hi I'm Cyph3r",
        ] {
            assert_eq!(seen(name), Some(Fake::Founder), "{name}");
            assert!(fake("someone", None, Some(name)).is_some(), "{name} as a nickname");
        }
        for name in ["cyph3r_", "cyph3rasi.", "_cyph3rasi", "cypher.orien", "realcyph3r", "cyph3r0"] {
            assert_eq!(fake(name, Some("Luna"), None), Some(Fake::Founder), "{name}");
        }
    }

    #[test]
    fn orien_itself_however_it_is_dressed_up() {
        for name in [
            "Orien", "ORIEN", "Orien ✅", "0rien", "Or1en", "0R13N", "0rien99", "Orlen", "Or!en", "Оrien", "𝗢𝗿𝗶𝗲𝗻", "O R I E N", "Orien Support", "OrienSupport",
            "oriensupport", "orien_support_team", "OrienNetwork", "Orien Network", "Orien Official", "officialorien", "The Official Orien", "Orien Team",
            "Orien Bot", "orienbot", "Orien Wallet", "Orien Admin", "Orien | Help Desk", "Orien Dev", "Orien Airdrop", "Orien Announcements", "Gnosys Labs",
            "GnosysLabs", "Orion Support", "ORN Support", "Dave from Orien Support", "Orien HQ", "Orien 🇺🇸",
        ] {
            assert_eq!(seen(name), Some(Fake::Orien), "{name}");
        }
        assert_eq!(fake("orien.support", Some("Luna"), None), Some(Fake::Orien));
    }

    #[test]
    fn staff_of_nobody_in_particular() {
        for name in [
            "Official", "Official Support", "Support Team", "Support", "Admin", "4dmin", "@dmin", "Administrator", "Moderator", "MOD", "Customer Support", "HelpDesk",
            "Discord Support", "Ticket Support", "Captcha Bot", "Announcements", "🎉|community giveaway", "Jane | Admin", "Jane (Moderator)", "Jane Official",
            "Jane - Customer Support", "Server Admin",
        ] {
            assert_eq!(seen(name), Some(Fake::Staff), "{name}");
        }
    }

    #[test]
    fn everyone_else_is_left_alone() {
        for name in [
            "Luna", "Steamboat Willie", "Crypto Luna Own CS Team", "MΛRCUS", "Steamboat", "The hORNets", "Orion", "orion_77", "Lorien", "Lothlorien",
            "Victorien", "Dorien", "Florien", "Orient Express", "Orientation", "Aurorien", "Orien fan", "Orien Miner", "Dave loves Orien", "OrienMiner42", "Orien Validator",
            "cypherpunk", "CypherPunk", "Cypherpunk42", "Lucypher", "lucypher", "Decypher", "Bill Cipher", "Zypher", "SypherPK", "Cyber", "CyberPunk", "Cypress", "Cyrus",
            "Christopher", "Typhoon", "Hyper", "Cooper", "Copper", "Dev", "Dev Patel", "Modest", "Modern Mike", "sysadmin", "Badminton", "Supporter", "Bot", "Robot",
            "Teammate", "Helper", "News", "minty_fresh", "Александр", "Сергей", "Иван", "Дмитрий", "Ольга", "Кирилл", "小明", "矿工", "たろう", "محمد", "Γιώργος", "Νίκος", "123456", "007", "", "🔥🔥", "🇨🇾",
            "Officer", "Office", "X", "a", "The", "Mr T", "coin",
        ] {
            assert_eq!(seen(name), None, "{name}");
        }
        // How people write usernames, not a claim anyone sees.
        assert_eq!(fake("jake.official", Some("Jake"), None), None);
        assert_eq!(fake("admin_dave", Some("Dave"), None), None);
    }
}
