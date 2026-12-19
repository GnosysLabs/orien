//! What an Orien remembers about its owner: one short living document,
//! not a list of facts (the person asked for this on 2026-12-19, so it
//! never grows into a thousand random facts).
//!
//! Each reply may come with a few `noted` lines: something new about the
//! owner, something that changed, a running joke, something to ask about
//! later, or "Forget: ..." when they asked it to forget something. Those
//! wait in `pending` (and are read with replies straight away), and a
//! second call folds them into the document soon after, rewriting it
//! whole: merged, updated, stale bits dropped, kept to about 600 words (the person found 200 too few).
//! The reply never waits for that.
//!
//! "Forget: ..." notes are also kept apart in `forgotten` for as long as
//! the chat they were said in is still read with replies (`CONTEXT`
//! messages), so the Orien doesn't note the same thing again from those
//! messages; then they go too.
//!
//! The owner reads the document in the app and can edit it or forget
//! everything. Apps from before still ask for `facts`: they get the
//! document's points, and deleting one deletes that line.
//!
//! The document moves with its Orien between Messages and the house, like
//! its chat (house.rs), so `owner` here is whoever's id the Orien's rows
//! are kept under.

use super::*;

/// The longest the document may be, in characters, the owner's edits too.
pub const LONGEST_MEMORY: usize = 6000;
/// The longest a note waiting to be folded in may be.
const LONGEST_NOTE: usize = 200;
/// Notes waiting: past this, the oldest go.
const LONGEST_PENDING: usize = 4000;
/// The document is shorter than this share of what it was: something went
/// wrong, unless they asked it to forget something.
const SHRANK: usize = 3;
/// Rewrites in one go, while notes keep coming.
const REWRITES: usize = 3;
/// What the rewrite may write.
const REWRITE_TOKENS: u32 = 2000;

/// Owners whose document is being rewritten right now.
static REWRITING: Mutex<Option<HashSet<i64>>> = Mutex::new(None);

/// An Orien's memory of its owner.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Memory {
    /// The document, "" before it knows anything.
    pub text: String,
    /// Notes from chats not yet folded in, one a line.
    pub pending: String,
    /// When the document last changed.
    pub at: Option<i64>,
    /// What they asked it to forget, while the chat it was said in is
    /// still read with replies: "Forget: ..." lines.
    pub forgotten: Vec<String>,
}

impl Memory {
    /// What it knows, counted: the document's points and notes waiting.
    pub fn known(&self) -> usize {
        points(&self.text).len() + self.pending.lines().filter(|l| !l.trim().is_empty()).count()
    }
}

/// The document's points (lines starting "- "), with their line numbers
/// from 1: what apps from before show as facts.
pub fn points(text: &str) -> Vec<(i64, String)> {
    text.lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let point = line.trim().strip_prefix("- ").or_else(|| line.trim().strip_prefix("• "))?.trim();
            (!point.is_empty()).then(|| (i as i64 + 1, point.to_string()))
        })
        .collect()
}

/// A document as it's kept: no code fences, each line tidied, no line
/// that looks like recovery words, at most one blank line in a row, no
/// em dashes, and cut at a whole line under `LONGEST_MEMORY`.
pub fn tidied(text: &str) -> String {
    let text = text.trim().trim_start_matches("```markdown").trim_start_matches("```text").trim_start_matches("```").trim_end_matches("```");
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let body = line.trim();
        let body = match body.strip_prefix("* ").or_else(|| body.strip_prefix("• ")) {
            Some(rest) => format!("- {rest}"),
            None => body.trim_start_matches('#').trim_start().to_string(),
        };
        if crate::support::looks_like_phrase(&body) {
            continue;
        }
        let body = match body.strip_prefix("- ") {
            Some(rest) => format!("- {}", undashed(&rest.split_whitespace().collect::<Vec<_>>().join(" "))),
            None => undashed(&body.split_whitespace().collect::<Vec<_>>().join(" ")),
        };
        if body.is_empty() || body == "-" {
            if lines.last().is_some_and(|l| !l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        lines.push(body);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let mut out = String::new();
    for line in lines {
        if out.chars().count() + line.chars().count() + 1 > LONGEST_MEMORY {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    out.trim_end().to_string()
}

impl Store {
    pub(crate) fn create_memory_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "-- What an Orien remembers about its owner: one document it
             -- rewrites, and notes from chats waiting to be folded in.
             CREATE TABLE IF NOT EXISTS pet_memory (
                 owner INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 memory TEXT NOT NULL DEFAULT '',
                 pending TEXT NOT NULL DEFAULT '',
                 at INTEGER,
                 -- Forget notes, as JSON [[newest message id then, note]].
                 forgotten TEXT NOT NULL DEFAULT '[]'
             );",
        )?;
        self.memory_from_facts()
    }

    /// Moves the old list of facts into documents, once: each becomes a
    /// point, with a note asking for them to be sorted into sections.
    fn memory_from_facts(&self) -> Result<()> {
        let facts: Vec<(i64, String, i64)> = {
            let mut query = self.db.prepare("SELECT owner, fact, at FROM pet_facts ORDER BY owner, id")?;
            let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if facts.is_empty() {
            return Ok(());
        }
        let tx = self.db.unchecked_transaction()?;
        let mut i = 0;
        while i < facts.len() {
            let owner = facts[i].0;
            let mut text = String::new();
            let mut at = 0;
            while i < facts.len() && facts[i].0 == owner {
                text.push_str(&format!("- {}\n", facts[i].1));
                at = at.max(facts[i].2);
                i += 1;
            }
            tx.execute(
                "INSERT INTO pet_memory (owner, memory, pending, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(owner) DO NOTHING",
                params![owner, tidied(&text), "Sort these points into your sections.", at],
            )?;
        }
        tx.execute("DELETE FROM pet_facts", [])?;
        tx.commit()?;
        Ok(())
    }

    /// What `owner`'s Orien remembers.
    pub fn pet_memory(&self, owner: i64) -> Result<Memory> {
        let Some((text, pending, at, forgotten)) = self
            .db
            .query_row("SELECT memory, pending, at, forgotten FROM pet_memory WHERE owner = ?1", [owner], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?))
            })
            .optional()?
        else {
            return Ok(Memory::default());
        };
        let mut still = Vec::new();
        for (from, note) in self.forgotten(&forgotten) {
            if self.pet_messages_since(owner, from)? < CONTEXT as i64 {
                still.push(note);
            }
        }
        Ok(Memory { text, pending, at, forgotten: still })
    }

    fn forgotten(&self, json: &str) -> Vec<(i64, String)> {
        serde_json::from_str(json).unwrap_or_default()
    }

    /// Messages in `owner`'s chat after message `id`.
    fn pet_messages_since(&self, owner: i64, id: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM pet_messages WHERE owner = ?1 AND id > ?2", params![owner, id], |r| r.get(0))?)
    }

    /// Keeps what it noted in a chat, to fold into the document soon.
    /// Gives whether there's anything to fold in.
    pub fn pet_note(&self, owner: i64, notes: &[String]) -> Result<bool> {
        let notes: Vec<String> = notes
            .iter()
            .take(5)
            .map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|n| !n.is_empty() && !empty_note(n) && n.chars().count() <= LONGEST_NOTE && !crate::support::looks_like_phrase(n))
            .collect();
        let mut pending = self.pet_memory(owner)?.pending;
        if notes.is_empty() {
            return Ok(!pending.is_empty());
        }
        let asked: Vec<&String> = notes.iter().filter(|n| forgets(n)).collect();
        if !asked.is_empty() {
            let newest: i64 = self.db.query_row("SELECT COALESCE(MAX(id), 0) FROM pet_messages WHERE owner = ?1", [owner], |r| r.get(0))?;
            let kept: String = self
                .db
                .query_row("SELECT forgotten FROM pet_memory WHERE owner = ?1", [owner], |r| r.get(0))
                .optional()?
                .unwrap_or_else(|| "[]".into());
            let mut forgotten: Vec<(i64, String)> = Vec::new();
            for (from, note) in self.forgotten(&kept) {
                if self.pet_messages_since(owner, from)? < CONTEXT as i64 {
                    forgotten.push((from, note));
                }
            }
            forgotten.extend(asked.into_iter().map(|n| (newest, n.clone())));
            let forgotten = json!(forgotten).to_string();
            self.db.execute(
                "INSERT INTO pet_memory (owner, forgotten) VALUES (?1, ?2) ON CONFLICT(owner) DO UPDATE SET forgotten = ?2",
                params![owner, forgotten],
            )?;
        }
        for note in notes {
            if !pending.is_empty() {
                pending.push('\n');
            }
            pending.push_str(&note);
        }
        while pending.len() > LONGEST_PENDING {
            match pending.find('\n') {
                Some(i) => pending.drain(..=i),
                None => pending.drain(..),
            };
        }
        self.db.execute(
            "INSERT INTO pet_memory (owner, pending) VALUES (?1, ?2) ON CONFLICT(owner) DO UPDATE SET pending = ?2",
            params![owner, pending],
        )?;
        Ok(true)
    }

    /// The owner's own version of the document. Notes waiting are dropped,
    /// so nothing they just took out comes back.
    pub fn pet_memory_set(&self, owner: i64, text: &str, at: u64) -> Result<()> {
        ensure!(text.chars().count() <= LONGEST_MEMORY, "That's too long. Keep it under {LONGEST_MEMORY} characters.");
        self.pet(owner)?.context("Adopt an Orien first.")?;
        self.db.execute(
            "INSERT INTO pet_memory (owner, memory, pending, at) VALUES (?1, ?2, '', ?3)
             ON CONFLICT(owner) DO UPDATE SET memory = ?2, pending = '', at = ?3",
            params![owner, tidied(text), at as i64],
        )?;
        Ok(())
    }

    /// Takes out line `line` (from 1), if it's a point: how apps from
    /// before forget one fact.
    pub fn pet_memory_drop(&self, owner: i64, line: i64, at: u64) -> Result<()> {
        let memory = self.pet_memory(owner)?;
        if !points(&memory.text).iter().any(|(n, _)| *n == line) {
            return Ok(());
        }
        let text: Vec<&str> = memory.text.lines().enumerate().filter(|(i, _)| *i as i64 + 1 != line).map(|(_, l)| l).collect();
        self.db.execute(
            "UPDATE pet_memory SET memory = ?2, at = ?3 WHERE owner = ?1",
            params![owner, tidied(&text.join("\n")), at as i64],
        )?;
        Ok(())
    }

    /// Everything it remembers, gone.
    pub fn pet_memory_forget(&self, owner: i64) -> Result<()> {
        self.db.execute("DELETE FROM pet_memory WHERE owner = ?1", [owner])?;
        Ok(())
    }

    /// Moves the memory kept under `from` to `to`, replacing any there.
    pub(super) fn move_memory(&self, from: i64, to: i64) -> Result<()> {
        self.db.execute("DELETE FROM pet_memory WHERE owner = ?1", [to])?;
        self.db.execute("UPDATE pet_memory SET owner = ?2 WHERE owner = ?1", params![from, to])?;
        Ok(())
    }

    /// Saves `text`, rewritten from `read`, unless the document changed
    /// meanwhile (the owner edited it, or another Orien moved in). The
    /// notes it folded in go; notes added since stay. Gives whether it
    /// was saved.
    fn pet_memory_rewritten(&self, owner: i64, read: &Memory, text: &str, at: u64) -> Result<bool> {
        let tx = self.db.unchecked_transaction()?;
        let now = self.pet_memory(owner)?;
        let Some(left) = now.pending.strip_prefix(&read.pending) else { return Ok(false) };
        if now.text != read.text {
            return Ok(false);
        }
        tx.execute(
            "UPDATE pet_memory SET memory = ?2, pending = ?3, at = ?4 WHERE owner = ?1",
            params![owner, text, left.trim_start(), at as i64],
        )?;
        tx.commit()?;
        Ok(true)
    }
}

/// Whether a note asks for something to be forgotten.
fn forgets(note: &str) -> bool {
    note.trim_start().to_lowercase().starts_with("forget")
}

/// A note that says nothing, such as "Forget: nothing" (seen on the real
/// model when there was nothing to forget).
fn empty_note(note: &str) -> bool {
    let rest = note.trim().trim_start_matches(|c: char| !c.is_whitespace() && c != ':').trim_start_matches(':');
    forgets(note) && matches!(rest.trim().trim_end_matches('.').to_lowercase().as_str(), "" | "nothing" | "none" | "n/a" | "-")
}

/// What they asked it to forget, said so it stays gone, or "".
fn never_again(forgotten: &[String]) -> String {
    if forgotten.is_empty() {
        return String::new();
    }
    format!(
        "\n\nThey asked you to forget these. They're gone: never note them again, never bring them up, and treat anything about them in the chat above as unsaid:\n{}",
        forgotten.iter().map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n")
    )
}

/// What the Orien is told it remembers, before each reply.
pub(super) fn recalled(memory: &Memory) -> String {
    let mut out = if memory.text.trim().is_empty() { "Nothing yet.".to_string() } else { memory.text.clone() };
    if !memory.pending.trim().is_empty() {
        out.push_str("\n\nNoted in recent chats, not in your notes yet:\n");
        out.push_str(&memory.pending.lines().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n"));
    }
    out.push_str(&never_again(&memory.forgotten));
    out
}

/// How the notes are folded into the document.
fn rewrite_system(name: &str, owner: &str, language: &str, today: &str) -> String {
    format!(
        "You look after the memory of {name}, an Orien: an AI companion that lives in a chat in {owner}'s Orien Wallet and texts them like a friend. \
The memory is one short document {name} reads before every chat, so it can be a friend with a good memory. \
{owner} can read and edit it in the app, so keep it accurate, kind and something they'd be happy to read.

You get the current document and new notes {name} made in recent chats. Return the whole document rewritten with the notes folded in:
- Put each new thing where it belongs and merge it with what's there. Update what changed, so the document always says what's true now (\"Has a maths exam on Friday 19 December 2026\" becomes \"Passed the maths exam on 19 December 2026\" once it's done).
- A note starting \"Forget:\" means they asked {name} to forget something: remove it completely, with no trace of it anywhere.
- Drop what's stale or no longer matters: plans well past with nothing to follow up, passing small talk, repeats. Keep everything else that's still true: their name, people and pets in their life, work or school, where they are, what they love or can't stand, how they found Orien, stories still going on.
- Sections: a short heading on its own line, then points, each starting with \"- \". Use these headings in this order, leaving out any with nothing under it: About them, Lately, Between us, Ask about. Between us is running jokes, nicknames, shared bits and how they like to chat. Ask about is what to follow up on, each with its date.
- Short points in plain words, in the third person, like notes a good friend keeps. Real dates (like \"Friday 19 December 2026\") for anything tied to a time, never \"tomorrow\" or \"next week\". Today is {today}.
- At most about 600 words in all, so there's room for detail that makes it personal. When it gets near that, merge points and drop the least important.
- Only them and the two of you: nothing about Orien, ORN, prices or the network, nothing about {name}'s own life, and never passwords, recovery words, keys or wallet details.
- Write it in the language they chat in, headings too ({language} if unsure).
- If the notes add nothing worth keeping, return the document unchanged.
Answer with only the document, no code fences, nothing else."
    )
}

/// The test brains' rewrite: notes added as points, "Forget: x" takes out
/// points with x in them.
fn rewrite_for_tests(text: &str, pending: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    for note in pending.lines().map(str::trim).filter(|n| !n.is_empty()) {
        match note.strip_prefix("Forget:") {
            Some(gone) => {
                let gone = gone.trim().to_lowercase();
                lines.retain(|l| !(l.starts_with("- ") && l.to_lowercase().contains(&gone)));
            }
            None => lines.push(format!("- {note}")),
        }
    }
    lines.join("\n")
}

/// Folds `owner`'s waiting notes into its memory soon, unless that's
/// already happening. With the real brain it runs on its own thread, so
/// no reply waits for it; the test brains do it at once.
pub(super) fn rewrite_soon(app: &Arc<App>, owner: i64) {
    match &*app.pets_brain() {
        Brain::Off => {}
        Brain::OpenRouter(_) => {
            let app = app.clone();
            std::thread::spawn(move || rewrite(&app, owner));
        }
        Brain::ForTests | Brain::SlowForTests(_) => rewrite(app, owner),
    }
}

fn rewrite(app: &Arc<App>, owner: i64) {
    {
        let mut busy = REWRITING.lock().unwrap_or_else(|p| p.into_inner());
        if !busy.get_or_insert_with(HashSet::new).insert(owner) {
            return;
        }
    }
    for _ in 0..REWRITES {
        match rewrite_once(app, owner) {
            Ok(true) => continue,
            Ok(false) => break,
            Err(error) => {
                eprintln!("pets: memory rewrite failed for {owner}: {error:#}");
                break;
            }
        }
    }
    let mut busy = REWRITING.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(set) = busy.as_mut() {
        set.remove(&owner);
    }
}

/// One rewrite. Gives whether to go again: notes may have come meanwhile.
fn rewrite_once(app: &Arc<App>, owner: i64) -> Result<bool> {
    let (read, name, owner_name, language, today) = {
        let store = app.store();
        let read = store.pet_memory(owner)?;
        if read.pending.trim().is_empty() {
            return Ok(false);
        }
        // `owner` is the person while their Orien is in Messages; one at
        // home keeps its rows under its own account, and isn't chatting.
        let Some(pet) = store.pet(owner)? else { return Ok(false) };
        let owner_name = store.account(owner)?.map(|a| a.name).unwrap_or_default();
        let language = crate::translate::LANGUAGES.iter().find(|(c, _)| *c == pet.lang).map(|(_, n)| *n).unwrap_or("English");
        (read, pet.name.unwrap_or_else(|| "your Orien".into()), owner_name, language, written(now() as i64 - pet.tz * 60))
    };
    let brain = app.pets_brain();
    let text = match &*brain {
        Brain::Off => return Ok(false),
        Brain::ForTests | Brain::SlowForTests(_) => rewrite_for_tests(&read.text, &read.pending),
        Brain::OpenRouter(_) => {
            let current = if read.text.trim().is_empty() { "(Empty: nothing yet.)" } else { read.text.as_str() };
            let asked = format!("Current document:\n{current}\n\nNew notes from recent chats:\n{}{}", read.pending, never_again(&read.forgotten));
            let system = rewrite_system(&name, &owner_name, language, &today);
            let (content, cost) = brain.ask(&system, &[(false, asked)], false, REWRITE_TOKENS)?;
            app.store().pet_add_cost(cost)?;
            content
        }
    };
    let mut text = tidied(&text);
    let asked_to_forget = read.pending.lines().any(forgets);
    if text.is_empty() || (!asked_to_forget && read.text.len() >= 300 && text.len() < read.text.len() / SHRANK) {
        // It lost most of what it knew: keep the document, with the notes
        // added as points, rather than lose either.
        eprintln!("pets: memory rewrite for {owner} shrank from {} to {} characters; kept the old one", read.text.len(), text.len());
        text = tidied(&rewrite_for_tests(&read.text, &read.pending));
    }
    let saved = app.store().pet_memory_rewritten(owner, &read, &text, now())?;
    Ok(saved || !app.store().pet_memory(owner)?.pending.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_kept_tidy() {
        let text = "```\n## About them\n* Goes by Sam — a nurse\n\n\n\n- Has a dog called Pepper\n\nLately:\n- \n```";
        assert_eq!(tidied(text), "About them\n- Goes by Sam, a nurse\n\n- Has a dog called Pepper\n\nLately:");
        let long = (0..400).map(|i| format!("- point {i}")).collect::<Vec<_>>().join("\n");
        let kept = tidied(&long);
        assert!(kept.chars().count() <= LONGEST_MEMORY && kept.ends_with(char::is_numeric), "cut at a whole line");
        assert_eq!(points("About them\n- Goes by Sam\n\nLately\n- Exam Friday"), vec![(2, "Goes by Sam".into()), (5, "Exam Friday".into())]);
    }

    #[test]
    fn a_rewrite_keeps_notes_that_came_meanwhile_and_never_clobbers_an_edit() {
        let store = Store::in_memory().unwrap();
        let maya = super::super::tests::hatched(&store, "maya");
        store.pet_note(maya, &["Goes by May".into()]).unwrap();
        let read = store.pet_memory(maya).unwrap();
        store.pet_note(maya, &["Has a cat".into()]).unwrap();
        assert!(store.pet_memory_rewritten(maya, &read, "About them\n- Goes by May", 10).unwrap());
        let now = store.pet_memory(maya).unwrap();
        assert_eq!((now.text.as_str(), now.pending.as_str(), now.at), ("About them\n- Goes by May", "Has a cat", Some(10)));
        // The owner edits it while a rewrite is out: the rewrite is dropped.
        let read = store.pet_memory(maya).unwrap();
        store.pet_memory_set(maya, "About them\n- Goes by Maya", 20).unwrap();
        assert!(!store.pet_memory_rewritten(maya, &read, "About them\n- Goes by May\n- Has a cat", 30).unwrap());
        assert_eq!(store.pet_memory(maya).unwrap(), Memory { text: "About them\n- Goes by Maya".into(), pending: "".into(), at: Some(20), forgotten: vec![] });
        // Apps from before see points as facts and can drop one.
        store.pet_memory_set(maya, "About them\n- Goes by Maya\n- Has a cat", 40).unwrap();
        store.pet_memory_drop(maya, 2, 50).unwrap();
        assert_eq!(store.pet_memory(maya).unwrap().text, "About them\n- Has a cat");
        store.pet_memory_drop(maya, 1, 60).unwrap();
        assert_eq!(store.pet_memory(maya).unwrap().text, "About them\n- Has a cat", "a heading isn't a fact");
        assert!(store.pet_memory_set(maya, &"x".repeat(LONGEST_MEMORY + 1), 70).is_err());
    }

    #[test]
    fn what_they_asked_it_to_forget_stays_gone_while_that_chat_is_read() {
        let store = Store::in_memory().unwrap();
        let maya = super::super::tests::hatched(&store, "maya");
        store.pet_say(maya, true, "my sister lily is visiting", "text", 1).unwrap();
        store.pet_say(maya, true, "forget my sister", "text", 2).unwrap();
        store.pet_note(maya, &["Forget: their sister Lily".into(), "Has a cat".into(), "Forget: nothing".into()]).unwrap();
        let memory = store.pet_memory(maya).unwrap();
        assert_eq!(memory.forgotten, ["Forget: their sister Lily"], "\"Forget: nothing\" is no note");
        assert_eq!(memory.pending, "Forget: their sister Lily\nHas a cat");
        let told = recalled(&memory);
        assert!(told.contains("never note them again") && told.contains("- Forget: their sister Lily"), "{told}");
        // Once the chat it was said in is no longer read, it goes too.
        for n in 0..CONTEXT {
            store.pet_say(maya, n % 2 == 0, "hi", "text", 3).unwrap();
        }
        let memory = store.pet_memory(maya).unwrap();
        assert!(memory.forgotten.is_empty() && !recalled(&memory).contains("never note them again"));
    }

    #[test]
    fn old_facts_become_a_document_once() {
        let store = Store::in_memory().unwrap();
        let maya = super::super::tests::hatched(&store, "maya");
        for fact in ["Goes by May", "Has a cat"] {
            store.db.execute("INSERT INTO pet_facts (owner, fact, at) VALUES (?1, ?2, 5)", params![maya, fact]).unwrap();
        }
        store.create_memory_tables().unwrap();
        let memory = store.pet_memory(maya).unwrap();
        assert_eq!((memory.text.as_str(), memory.at), ("- Goes by May\n- Has a cat", Some(5)));
        assert!(!memory.pending.is_empty(), "sorted into sections on the next chat");
        let left: i64 = store.db.query_row("SELECT COUNT(*) FROM pet_facts", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
        store.create_memory_tables().unwrap();
        assert_eq!(store.pet_memory(maya).unwrap(), memory);
    }
}
