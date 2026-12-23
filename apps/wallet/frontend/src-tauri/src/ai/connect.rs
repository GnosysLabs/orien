//! Adds Orien Wallet to an AI app's own settings, and takes it out again.
//!
//! Each AI app keeps a list of programs it may start for its tools. One
//! click adds this program to that list, started with `--mcp <app>`
//! (`stdio`), so nobody has to find and edit a settings file by hand.
//!
//! Those files are someone else's and hold far more than our entry, so only
//! our entry ever changes: everything else stays exactly as it was written.
//! A file that can't be read is left alone, and the first time we change one
//! a copy is kept beside it (`<file>.before-orien`). The entry holds no
//! secret, so sharing the file gives nothing away.

use super::Result;
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::Serialize;
use serde_json::{Value, json, value::RawValue};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Our entry's name in every app's list.
const NAME: &str = "orien";

/// How long a running app gets to save its own copy over ours, before we
/// look again.
const MOMENT: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 700 });

/// What the person can do when we can't change a file.
const ADD_BY_HAND: &str = "Use the line under Another app instead.";
const REMOVE_BY_HAND: &str = "Remove \"orien\" in that app's own settings.";

/// An AI app, as Settings lists it.
pub struct Found {
    pub id: &'static str,
    pub name: &'static str,
    /// Which programs one click covers, where that isn't plain from the name.
    pub note: &'static str,
    /// It is on this computer.
    pub found: bool,
    /// Our entry is in every settings file it has here.
    #[cfg(test)]
    added: bool,
}

/// Every AI app we can add ourselves to: id, name and note. Each one's file
/// and format come from its own documentation, named in `Places::files`.
const APPS: [(&str, &str, &str); 8] = [
    ("claude", "Claude", "Claude app and Claude Code"),
    ("codex", "Codex", "Codex and the ChatGPT app"),
    ("cursor", "Cursor", ""),
    ("vscode", "VS Code", "VS Code and Copilot CLI"),
    ("antigravity", "Antigravity", ""),
    ("gemini", "Gemini CLI", ""),
    ("windsurf", "Windsurf", "Windsurf and Devin Desktop"),
    ("lmstudio", "LM Studio", ""),
];

/// How an app writes one entry.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// JSON, under `mcpServers`: the command and its arguments.
    Plain,
    /// The same, naming how the two talk (Claude Code writes it so itself).
    Typed,
    /// The same again, saying which of our tools to offer: all.
    Copilot,
    /// TOML, a table under `mcp_servers`.
    Codex,
}

pub fn apps() -> Vec<Found> {
    Places::here().map(|places| places.apps()).unwrap_or_default()
}

/// The name of an app we can add ourselves to.
pub fn known(id: &str) -> Option<&'static str> {
    APPS.iter().find(|(known, ..)| *known == id).map(|(_, name, _)| *name)
}

/// Adds our entry. Takes about a second: an app that is running may write
/// its own copy back, so the file is looked at again after a moment.
pub fn add(id: &str) -> Result<()> {
    let program = program().ok_or("Orien couldn't tell where it is on this computer.")?;
    Places::here().ok_or("Orien couldn't find your home folder.")?.add(id, &program)
}

/// Takes our entry out again.
pub fn remove(id: &str) -> Result<()> {
    Places::here().ok_or("Orien couldn't find your home folder.")?.remove(id)
}

/// Keeps the entries pointing at this program when it has moved, for the
/// apps the person connected. One they took out by hand stays out.
pub fn refresh(connected: &[String]) {
    if let (Some(places), Some(program)) = (Places::here(), program()) {
        places.refresh(connected, &program);
    }
}

/// What an app must start, for one the person sets up by hand.
pub fn line(id: &str) -> (String, Vec<String>) {
    (program().unwrap_or_else(|| "orien-wallet".into()), vec!["--mcp".into(), id.into()])
}

/// Where this program is. Linux marks a program that an update has replaced
/// while it runs; the new one is at the same place without the mark.
fn program() -> Option<String> {
    crate::firefox::program().map(|program| program.strip_suffix(" (deleted)").unwrap_or(&program).to_string())
}

/// Where programs keep this person's settings.
struct Places {
    home: PathBuf,
    /// %APPDATA%, ~/Library/Application Support or ~/.config.
    config: PathBuf,
    /// Windows only: where packaged apps keep their private copies.
    packages: Option<PathBuf>,
    // Folders a person can move with a setting of the app's own.
    claude_code: PathBuf,
    codex: PathBuf,
    copilot: PathBuf,
    devin: PathBuf,
}

impl Places {
    fn here() -> Option<Self> {
        let named = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        Some(Self::new(dirs::home_dir()?, dirs::config_dir()?, named))
    }

    fn new(home: PathBuf, config: PathBuf, named: impl Fn(&str) -> Option<PathBuf>) -> Self {
        let or = |name: &str, usual: &str| named(name).unwrap_or_else(|| home.join(usual));
        Self {
            packages: named("LOCALAPPDATA").map(|local| local.join("Packages")),
            claude_code: or("CLAUDE_CONFIG_DIR", ""),
            codex: or("CODEX_HOME", ".codex"),
            copilot: or("COPILOT_HOME", ".copilot"),
            devin: if cfg!(windows) { config.clone() } else { or("XDG_CONFIG_HOME", ".config") }.join("devin"),
            home,
            config,
        }
    }

    /// The settings files of one app, only where that app really is.
    fn files(&self, id: &str) -> Vec<(PathBuf, Shape)> {
        let home = |path: &str| self.home.join(path);
        let mut files = Vec::new();
        let mut file = |there: bool, path: PathBuf, shape: Shape| {
            if there {
                files.push((path, shape));
            }
        };
        match id {
            "claude" => {
                // modelcontextprotocol.io/docs/develop/connect-local-servers
                let app = self.config.join("Claude");
                file(app.exists(), app.join("claude_desktop_config.json"), Shape::Plain);
                // Windows gives a packaged app, as Claude's now is there, a
                // private copy of that folder, and the app reads the copy.
                let packages = self.packages.as_ref().and_then(|p| p.read_dir().ok());
                for package in packages.into_iter().flatten().flatten() {
                    if package.file_name().to_string_lossy().starts_with("Claude_") {
                        let app = package.path().join("LocalCache").join("Roaming").join("Claude");
                        file(app.exists(), app.join("claude_desktop_config.json"), Shape::Plain);
                    }
                }
                // code.claude.com/docs/en/mcp (user scope)
                let code = self.claude_code.join(".claude.json");
                file(code.exists(), code, Shape::Typed);
            }
            // learn.chatgpt.com/docs/extend/mcp
            "codex" => file(self.codex.exists(), self.codex.join("config.toml"), Shape::Codex),
            // cursor.com/docs/mcp
            "cursor" => file(home(".cursor").exists(), home(".cursor/mcp.json"), Shape::Plain),
            // code.visualstudio.com/docs/agents/reference/mcp-configuration:
            // Copilot's own file, which VS Code reads too. The `mcp.json` of
            // a VS Code profile is the older way, and both would list us twice.
            "vscode" => {
                let there = self.copilot.exists() || self.config.join("Code/User").exists();
                file(there, self.copilot.join("mcp-config.json"), Shape::Copilot);
            }
            // antigravity.google/docs/mcp: one file for its app, editor and
            // command line. The folder is shared with the Gemini CLI.
            "antigravity" => {
                let signs = ["config", "antigravity", "antigravity-ide", "antigravity-cli"];
                let there = signs.iter().any(|sign| home(".gemini").join(sign).exists());
                file(there, home(".gemini/config/mcp_config.json"), Shape::Plain);
            }
            // geminicli.com/docs/tools/mcp-server
            "gemini" => file(home(".gemini/settings.json").exists(), home(".gemini/settings.json"), Shape::Plain),
            // docs.devin.ai/cli/extensibility/mcp/configuration: Windsurf is
            // now Devin Desktop. A Windsurf from before has only the old folder.
            "windsurf" => {
                let old = home(".codeium/windsurf");
                let folder = if self.devin.exists() || !old.exists() { &self.devin } else { &old };
                file(folder.exists(), folder.join("mcp_config.json"), Shape::Plain);
            }
            // lmstudio.ai/blog/mcp
            "lmstudio" => file(home(".lmstudio").exists(), home(".lmstudio/mcp.json"), Shape::Plain),
            _ => {}
        }
        files
    }

    fn apps(&self) -> Vec<Found> {
        let found = |(id, name, note)| {
            let files = self.files(id);
            #[cfg(test)]
            let ours = |(file, shape): &(PathBuf, Shape)| read(file).is_some_and(|text| has(&text, *shape));
            Found {
                id,
                name,
                note,
                found: !files.is_empty(),
                #[cfg(test)]
                added: !files.is_empty() && files.iter().all(ours),
            }
        };
        APPS.into_iter().map(found).collect()
    }

    fn add(&self, id: &str, program: &str) -> Result<()> {
        let files = self.files(id);
        if files.is_empty() {
            return Err(format!("Orien couldn't find {} on this computer.", name(id)));
        }
        change(id, &files, ADD_BY_HAND, |text, shape| with(text, shape, id, program))
    }

    fn remove(&self, id: &str) -> Result<()> {
        // One at a time, so a file we can't read doesn't keep us in another.
        let gone: Vec<_> = self.files(id).into_iter().map(|file| change(id, &[file], REMOVE_BY_HAND, without)).collect();
        gone.into_iter().collect()
    }

    fn refresh(&self, connected: &[String], program: &str) {
        for id in connected {
            for file in self.files(id) {
                let _ = change(id, &[file], ADD_BY_HAND, |text, shape| if has(text, shape) { with(text, shape, id, program) } else { Some(text.into()) });
            }
        }
    }
}

fn name(id: &str) -> &str {
    APPS.iter().find(|app| app.0 == id).map_or(id, |app| app.1)
}

/// Makes one change in each of an app's files. `edit` gives the text as it
/// should be, or None when it can't make sense of it.
///
/// The app may be running and save the same file at any time: Claude Code
/// does so often, and a copy it read earlier would undo ours. So each file is
/// read again right before it is written, and looked at once more after a
/// moment.
fn change(id: &str, files: &[(PathBuf, Shape)], by_hand: &str, edit: impl Fn(&str, Shape) -> Option<String>) -> Result<()> {
    let name = name(id);
    for round in 0..4 {
        if round > 0 {
            std::thread::sleep(MOMENT);
        }
        // All of them first: when one can't be read, none is changed.
        let mut changes = Vec::new();
        for (file, shape) in files {
            let text = read(file);
            let new = text.as_deref().and_then(|text| edit(text, *shape));
            let (Some(text), Some(new)) = (text, new) else {
                return Err(format!("Orien couldn't read {name}'s settings file, so nothing was changed. {by_hand}"));
            };
            if new != text {
                changes.push((file, text, new));
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        for (file, text, new) in changes {
            // Saved by the app since: the next round starts from that.
            if read(file).as_deref() == Some(text.as_str()) {
                replace(file, &new).map_err(|_| format!("Orien couldn't change {name}'s settings file. {by_hand}"))?;
            }
        }
    }
    Err(format!("{name} keeps saving its settings file. Close {name}, then try again."))
}

/// A settings file's text: empty when there is none yet, None when it can't
/// be read (or is a link to nowhere).
fn read(file: &Path) -> Option<String> {
    match std::fs::read_to_string(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && file.symlink_metadata().is_err() => Some(String::new()),
        text => text.ok(),
    }
}

/// Puts the new text in place in one step, so the app never sees half of it.
/// A link stays a link, and who may read the file stays the same.
fn replace(file: &Path, text: &str) -> std::io::Result<()> {
    let target = if file.symlink_metadata().is_ok() { file.canonicalize()? } else { file.to_owned() };
    let folder = target.parent().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(folder)?;
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    new.write_all(text.as_bytes())?;
    if let Ok(now) = target.metadata() {
        if now.permissions().readonly() {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        let mut kept = file.as_os_str().to_owned();
        kept.push(".before-orien");
        if !Path::new(&kept).exists() {
            std::fs::copy(&target, &kept)?;
        }
        new.as_file().set_permissions(now.permissions())?;
    }
    new.as_file().sync_all()?;
    new.persist(&target)?;
    Ok(())
}

fn has(text: &str, shape: Shape) -> bool {
    match shape {
        Shape::Codex => text.parse::<toml_edit::DocumentMut>().is_ok_and(|all| all.get("mcp_servers").and_then(|servers| servers.get(NAME)).is_some()),
        _ => find(text, &["mcpServers", NAME]).is_some(),
    }
}

/// The text with our entry in it. In an entry that is there already only the
/// program and its arguments are ours: the app keeps the person's own choices
/// in it, such as which tools it may use without asking.
fn with(text: &str, shape: Shape, id: &str, program: &str) -> Option<String> {
    let args = ["--mcp", id];
    if shape == Shape::Codex {
        return with_toml(text, args, program);
    }
    let text = if text.trim().is_empty() { "{}\n" } else { text };
    if find(text, &["mcpServers", NAME]).is_some() {
        let text = set(text, &["mcpServers", NAME, "command"], &json!(program))?;
        return set(&text, &["mcpServers", NAME, "args"], &json!(args));
    }
    let mut entry = json!({ "command": program, "args": args });
    if shape != Shape::Plain {
        entry["type"] = "stdio".into();
    }
    if shape == Shape::Copilot {
        entry["tools"] = json!(["*"]);
    }
    set(text, &["mcpServers", NAME], &entry)
}

/// The text without our entry.
fn without(text: &str, shape: Shape) -> Option<String> {
    if shape == Shape::Codex {
        return without_toml(text);
    }
    if text.trim().is_empty() {
        return Some(text.into());
    }
    // Checked first, so a file we can't read isn't taken for one without us.
    items(text, whole(text))?;
    let Some(servers) = find(text, &["mcpServers"]) else { return Some(text.into()) };
    let all = items(text, servers.clone())?;
    let Some(at) = all.iter().rposition(|(name, _)| name == NAME) else { return Some(text.into()) };
    // Out go the entry and the one comma that goes with it.
    let gone = if at > 0 {
        all[at - 1].1.end..all[at].1.end
    } else if let Some(next) = text[all[0].1.end..].find(',').filter(|_| all.len() > 1) {
        servers.start + 1..all[0].1.end + next + 1
    } else {
        servers.start + 1..servers.end - 1
    };
    Some(format!("{}{}", &text[..gone.start], &text[gone.end..]))
}

fn with_toml(text: &str, args: [&str; 2], program: &str) -> Option<String> {
    let mut all: toml_edit::DocumentMut = text.parse().ok()?;
    let args: toml_edit::Array = args.into_iter().collect();
    if let Some(entry) = all.get_mut("mcp_servers").and_then(|servers| servers.as_table_like_mut()?.get_mut(NAME)) {
        let entry = entry.as_table_like_mut()?;
        let words = |list: &toml_edit::Array| list.iter().map(|arg| arg.as_str().map(str::to_string)).collect::<Vec<_>>();
        let now = (entry.get("command").and_then(|now| now.as_str()), entry.get("args").and_then(|now| now.as_array()).map(words));
        if now == (Some(program), Some(words(&args))) {
            return Some(text.into());
        }
        entry.insert("command", toml_edit::value(program));
        entry.insert("args", toml_edit::value(args));
        return Some(ended_as(text, &all.to_string()));
    }
    // Put after everything else, so not a letter of the rest changes. Codex
    // gives up on a call after a minute; the person may need longer than
    // that to answer the wallet's question.
    let gap = if text.is_empty() { "" } else if text.ends_with('\n') { "\n" } else { "\n\n" };
    let program = toml_edit::Value::from(program);
    let ours = format!("{gap}[mcp_servers.{NAME}]\ncommand = {program}\nargs = {args}\ntool_timeout_sec = 180\n");
    let new = format!("{text}{}", ended_as(text, &ours));
    // A list written on one line can't be added to this way.
    has(&new, Shape::Codex).then_some(new)
}

fn without_toml(text: &str) -> Option<String> {
    let mut all: toml_edit::DocumentMut = text.parse().ok()?;
    let Some(ours) = all.get_mut("mcp_servers").and_then(|servers| servers.as_table_like_mut()?.remove(NAME)) else { return Some(text.into()) };
    // Words of the person's own that stood above our part go with it, as the
    // parser sees it. They stay, at the end.
    let words = above(&ours);
    if words.contains('#') {
        let end = all.trailing().as_str().unwrap_or("").to_string();
        all.set_trailing(format!("{}\n{end}", words.trim_end()));
    }
    Some(ended_as(text, &all.to_string()))
}

/// What is written above a table and the tables in it.
fn above(item: &toml_edit::Item) -> String {
    let Some(table) = item.as_table() else { return String::new() };
    let own = table.decor().prefix().and_then(|words| words.as_str()).unwrap_or("").to_string();
    table.iter().fold(own, |all, (_, inner)| all + &above(inner))
}

/// `new` with lines that end as those of `text` do (Windows has its own way).
fn ended_as(text: &str, new: &str) -> String {
    if text.contains("\r\n") { new.replace("\r\n", "\n").replace('\n', "\r\n") } else { new.into() }
}

// JSON, changed in place. Reading it all and writing it back would sort the
// names and lose the person's layout, so only the text of our own entry is
// replaced; where it is comes from the parser itself.

/// An object's items, each value as it stands in the text.
struct Items<'a>(Vec<(String, &'a RawValue)>);
impl<'de> Deserialize<'de> for Items<'de> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> std::result::Result<Self, D::Error> {
        struct Each;
        impl<'de> Visitor<'de> for Each {
            type Value = Items<'de>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> std::result::Result<Items<'de>, M::Error> {
                let mut all = Vec::new();
                while let Some(item) = map.next_entry()? {
                    all.push(item);
                }
                Ok(Items(all))
            }
        }
        from.deserialize_map(Each)
    }
}

/// The items of the object at `at`, by name and by where each value is in
/// the text. None when it isn't an object.
fn items(text: &str, at: Range<usize>) -> Option<Vec<(String, Range<usize>)>> {
    let Items(all) = serde_json::from_str(&text[at]).ok()?;
    let place = |value: &RawValue| {
        let start = value.get().as_ptr() as usize - text.as_ptr() as usize;
        start..start + value.get().len()
    };
    Some(all.into_iter().map(|(name, value)| (name, place(value))).collect())
}

/// The file's one object, without the space around it.
fn whole(text: &str) -> Range<usize> {
    text.len() - text.trim_start().len()..text.trim_end().len()
}

/// Where the value at `path` is. Of two with one name, apps read the last.
fn find(text: &str, path: &[&str]) -> Option<Range<usize>> {
    path.iter().try_fold(whole(text), |at, name| items(text, at)?.into_iter().rfind(|item| item.0 == *name).map(|item| item.1))
}

/// The text with `value` at `path`, every other character as it was. None
/// when it isn't JSON, or something on the way isn't an object.
fn set(text: &str, path: &[&str], value: &Value) -> Option<String> {
    let mut at = whole(text);
    for (depth, name) in path.iter().enumerate() {
        let all = items(text, at.clone())?;
        if let Some((_, value)) = all.iter().rfind(|item| item.0 == *name) {
            at = value.clone();
            continue;
        }
        // Not there: the rest of the path goes in as one new item, last.
        let value = path[depth + 1..].iter().rev().fold(value.clone(), |inner, name| json!({ (*name): inner }));
        let style = Style::of(text);
        let item = format!("{}{}: {}", style.line(depth + 1), json!(name), style.write(&value, depth + 1)?);
        return Some(match all.last() {
            Some((_, last)) => format!("{},{item}{}", &text[..last.end], &text[last.end..]),
            None => format!("{}{{{item}{}}}{}", &text[..at.start], style.line(depth), &text[at.end..]),
        });
    }
    if serde_json::from_str::<Value>(&text[at.clone()]).is_ok_and(|now| now == *value) {
        return Some(text.into());
    }
    Some(format!("{}{}{}", &text[..at.start], Style::of(text).write(value, path.len())?, &text[at.end..]))
}

/// How a file is laid out, so that ours looks like the rest of it.
struct Style<'a> {
    newline: &'a str,
    /// One step in. None: the file is all on one line.
    step: Option<&'a str>,
}

impl<'a> Style<'a> {
    fn of(text: &'a str) -> Self {
        // The space before the first name, unless there is none yet.
        let inside = text.trim_start().trim_start_matches('{');
        let first = inside.trim_start();
        let space = &inside[..inside.len() - first.len()];
        let step = if first.starts_with('}') { Some("  ") } else { space.rfind('\n').map(|at| &space[at + 1..]) };
        Self { newline: if text.contains("\r\n") { "\r\n" } else { "\n" }, step }
    }

    /// A new line, `depth` steps in.
    fn line(&self, depth: usize) -> String {
        self.step.map_or_else(String::new, |step| format!("{}{}", self.newline, step.repeat(depth)))
    }

    fn write(&self, value: &Value, depth: usize) -> Option<String> {
        let Some(step) = self.step else { return Some(value.to_string()) };
        let mut out = Vec::new();
        let pretty = serde_json::ser::PrettyFormatter::with_indent(step.as_bytes());
        value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, pretty)).ok()?;
        Some(String::from_utf8(out).ok()?.replace('\n', &self.line(depth)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "/old/orien-wallet";
    const HERE: &str = r"C:\Program Files\Orien Wallet\orien-wallet.exe";

    /// Never the real home: a folder of its own, gone after the test.
    fn places() -> (tempfile::TempDir, Places) {
        let home = tempfile::tempdir().unwrap();
        let places = Places::new(home.path().into(), home.path().join("config"), |_| None);
        (home, places)
    }

    fn put(file: PathBuf, text: &str) -> PathBuf {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        file
    }

    fn json(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn only_apps_that_are_here_are_found_and_written() {
        let (home, places) = places();
        assert!(places.apps().iter().all(|app| !app.found && !app.added));
        assert_eq!(places.add("claude", HERE).unwrap_err(), "Orien couldn't find Claude on this computer.");
        assert_eq!(home.path().read_dir().unwrap().count(), 0);

        // The Gemini CLI and Antigravity share a folder: neither is taken
        // for the other.
        put(home.path().join(".gemini/settings.json"), "{}");
        let found = |places: &Places| places.apps().into_iter().filter(|app| app.found).map(|app| app.id).collect::<Vec<_>>();
        assert_eq!(found(&places), ["gemini"]);
        for folder in [".codex", ".cursor", ".lmstudio", ".codeium/windsurf", ".gemini/config", "config/Code/User", "config/Claude"] {
            std::fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        assert_eq!(found(&places), APPS.map(|app| app.0));
        for (id, file) in [
            ("claude", "config/Claude/claude_desktop_config.json"),
            ("codex", ".codex/config.toml"),
            ("cursor", ".cursor/mcp.json"),
            ("vscode", ".copilot/mcp-config.json"),
            ("antigravity", ".gemini/config/mcp_config.json"),
            ("gemini", ".gemini/settings.json"),
            ("windsurf", ".codeium/windsurf/mcp_config.json"),
            ("lmstudio", ".lmstudio/mcp.json"),
        ] {
            places.add(id, HERE).unwrap();
            let file = home.path().join(file);
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(text.contains("--mcp") && text.contains(id), "{id}: {text}");
            assert!(places.apps().iter().any(|app| app.id == id && app.added), "{id}");
            places.remove(id).unwrap();
            assert!(!std::fs::read_to_string(&file).unwrap().contains("orien"), "{id}");
        }
        assert!(places.apps().iter().all(|app| !app.added));
        // Devin Desktop, which Windsurf became, reads another file.
        std::fs::create_dir_all(&places.devin).unwrap();
        assert_eq!(places.files("windsurf")[0].0, home.path().join(".config/devin/mcp_config.json"));
    }

    #[test]
    fn claude_is_added_everywhere_it_is() {
        let home = tempfile::tempdir().unwrap();
        let at = |path: &str| home.path().join(path);
        let places = Places::new(at(""), at("Roaming"), |name| (name == "LOCALAPPDATA").then(|| at("Local")));
        let store = "Local/Packages/Claude_pzs8sxrjxfjjc/LocalCache/Roaming/Claude";
        for folder in ["Roaming/Claude", store, "Local/Packages/Other_1/LocalCache/Roaming/Claude"] {
            std::fs::create_dir_all(at(folder)).unwrap();
        }
        let code = put(at(".claude.json"), r#"{"numStartups":3}"#);
        places.add("claude", HERE).unwrap();
        let plain = json!({ "command": HERE, "args": ["--mcp", "claude"] });
        for folder in ["Roaming/Claude", store] {
            let text = std::fs::read_to_string(at(folder).join("claude_desktop_config.json")).unwrap();
            assert_eq!(json(&text), json!({ "mcpServers": { "orien": plain } }));
        }
        assert!(!at("Local/Packages/Other_1/LocalCache/Roaming/Claude/claude_desktop_config.json").exists());
        assert_eq!(json(&std::fs::read_to_string(code).unwrap())["mcpServers"]["orien"]["type"], "stdio");

        // One file broken: none is changed, and it says so plainly.
        places.remove("claude").unwrap();
        let broken = put(at("Roaming/Claude/claude_desktop_config.json"), "{ \"mcpServers\": {}, // mine\n}");
        let why = places.add("claude", HERE).unwrap_err();
        assert_eq!(why, "Orien couldn't read Claude's settings file, so nothing was changed. Use the line under Another app instead.");
        assert_eq!(std::fs::read_to_string(broken).unwrap(), "{ \"mcpServers\": {}, // mine\n}");
        assert!(!std::fs::read_to_string(at(".claude.json")).unwrap().contains("orien"));
        assert!(places.remove("claude").unwrap_err().ends_with(REMOVE_BY_HAND));
    }

    #[test]
    fn json_keeps_its_order_layout_and_everything_else() {
        let before = "{\n\t\"zeta\": 1.0,\n\t\"mcpServers\": {\n\t\t\"files\": { \"command\": \"npx\", \"args\": [ \"-y\" ] }\n\t},\n\t\"alpha\": \"\\u00e9 é\"\n}\n";
        let added = with(before, Shape::Typed, "claude", OLD).unwrap();
        let ours = "\"files\": { \"command\": \"npx\", \"args\": [ \"-y\" ] },\n\t\t\"orien\": {\n\t\t\t\"args\": [\n\t\t\t\t\"--mcp\",\n\t\t\t\t\"claude\"\n\t\t\t],\n\t\t\t\"command\": \"/old/orien-wallet\",\n\t\t\t\"type\": \"stdio\"\n\t\t}\n\t},\n\t\"alpha\": \"\\u00e9 é\"\n}\n";
        assert!(added.ends_with(ours), "{added}");
        assert!(added.starts_with("{\n\t\"zeta\": 1.0,"));
        assert_eq!(without(&added, Shape::Typed).unwrap(), before);

        // Moved: only the program changes, and choices kept in our entry stay.
        let chosen = added.replace("\"type\"", "\"disabledTools\": [\"post\"],\n\t\t\t\"type\"");
        assert_eq!(with(&chosen, Shape::Typed, "claude", HERE).unwrap(), chosen.replace("\"/old/orien-wallet\"", &json!(HERE).to_string()));
        assert_eq!(with(&chosen, Shape::Typed, "claude", OLD).unwrap(), chosen);
    }

    /// Wherever our entry stands and however the file is laid out, adding and
    /// removing it leaves the rest the same.
    #[test]
    fn json_of_any_layout_is_still_the_same_json() {
        for before in [
            "", " \n", "{}", "{ }\n", "{\r\n    \"a\": 1\r\n}\r\n", r#"{"a":[1,{"b":"}"}],"c":"mcpServers"}"#, r#"{"mcpServers":{}}"#, r#"{"mcpServers":{"x":{"command":"y"}},"z":null}"#,
            "{\n\"a\": 1\n}", "\n{\n  \"mcpServers\": {\n  },\n  \"a\": {\"mcpServers\": {\"orien\": 1}}\n}", r#"{"mcpServers":{"old":1},"mcpServers":{"new":2}}"#, r#"{"mcpServers":{"a":1}}"#,
        ] {
            let added = with(before, Shape::Plain, "cursor", HERE).unwrap();
            let mut wanted = if before.trim().is_empty() { json!({}) } else { json(before) };
            assert!(has(&added, Shape::Plain));
            let gone = without(&added, Shape::Plain).unwrap();
            assert!(!has(&gone, Shape::Plain), "{gone}");
            if wanted.get("mcpServers").is_none() {
                wanted["mcpServers"] = json!({});
            }
            assert_eq!(json(&gone), wanted, "{before}");
            wanted["mcpServers"][NAME] = json!({ "command": HERE, "args": ["--mcp", "cursor"] });
            assert_eq!(json(&added), wanted, "{before}");
            assert_eq!(added.contains("\r\n"), before.contains("\r\n"));
            assert!(before.trim().is_empty() || before.contains('\n') || before == "{}" || !added.contains('\n'), "{added}");
        }
        // Ours first, in the middle and last.
        let three = r#"{"mcpServers": {"orien": {"args": ["a,b"]}, "b": 2, "c": 3}}"#;
        assert_eq!(without(three, Shape::Plain).unwrap(), r#"{"mcpServers": { "b": 2, "c": 3}}"#);
        assert_eq!(without(r#"{"mcpServers": {"a": 1, "orien": 0, "c": 3}}"#, Shape::Plain).unwrap(), r#"{"mcpServers": {"a": 1, "c": 3}}"#);
        assert_eq!(without(r#"{"mcpServers": {"orien": 0}}"#, Shape::Plain).unwrap(), r#"{"mcpServers": {}}"#);
        for bad in ["{\"a\": 1,}", "// hi\n{}", "[]", "nope", r#"{"mcpServers": null}"#, r#"{"mcpServers": []}"#, r#"{"mcpServers": {"orien": 1}}"#] {
            assert_eq!(with(bad, Shape::Plain, "cursor", HERE), None, "{bad}");
        }
        assert_eq!(without("{\"a\": 1,}", Shape::Plain), None);
    }

    #[test]
    fn codex_keeps_its_comments_and_its_choices() {
        let before = "# mine\nmodel = \"gpt\" # the good one\n\n[mcp_servers.docs]\ncommand = 'npx'\n\n[projects.\"/work\"]\ntrust_level = \"trusted\"\n# the end\n";
        let added = with(before, Shape::Codex, "codex", HERE).unwrap();
        assert!(added.starts_with(before));
        let read: toml_edit::DocumentMut = added.parse().unwrap();
        let entry = &read["mcp_servers"]["orien"];
        assert_eq!(entry["command"].as_str(), Some(HERE));
        assert_eq!(entry["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect::<Vec<_>>(), ["--mcp", "codex"]);
        assert_eq!(entry["tool_timeout_sec"].as_integer(), Some(180));
        assert_eq!(read["mcp_servers"]["docs"]["command"].as_str(), Some("npx"));
        assert_eq!(read["projects"]["/work"]["trust_level"].as_str(), Some("trusted"));
        assert_eq!(without(&added, Shape::Codex).unwrap(), before);

        let chosen = format!("{added}\n[mcp_servers.orien.tools.cancel_order]\napproval_mode = \"approve\"\n");
        assert_eq!(with(&chosen, Shape::Codex, "codex", HERE).unwrap(), chosen);
        let moved = with(&chosen, Shape::Codex, "codex", OLD).unwrap();
        assert!(moved.contains(OLD) && !moved.contains(HERE) && moved.contains("approval_mode = \"approve\""), "{moved}");
        assert_eq!(without(&chosen, Shape::Codex).unwrap(), before);
        assert_eq!(with("mcp_servers = 1", Shape::Codex, "codex", HERE), None);
        assert_eq!(with("[broken", Shape::Codex, "codex", HERE), None);
        assert_eq!(with("mcp_servers = { a = { command = \"x\" } }\n", Shape::Codex, "codex", HERE), None);
        for other in ["", "a = 1", "[mcp_servers]\n", "# only words\n", "# a\r\n[b]\r\nc = 1 # d\r\n# e\r\n"] {
            let added = with(other, Shape::Codex, "codex", HERE).unwrap();
            assert!(added.starts_with(other) && has(&added, Shape::Codex), "{added}");
            assert_eq!(added.contains("\r\n"), other.contains("\r\n"));
            assert_eq!(without(&added, Shape::Codex).unwrap().trim_end(), other.trim_end());
        }
        // Ours in the middle, with words above it.
        let middle = "[a]\nb = 1\n# mine\n[mcp_servers.orien]\ncommand = \"x\"\n\n[c]\nd = 1\n";
        assert_eq!(without(middle, Shape::Codex).unwrap(), "[a]\nb = 1\n\n[c]\nd = 1\n# mine\n");
    }

    #[test]
    fn a_moved_program_is_followed_but_nothing_is_put_back() {
        let (home, places) = places();
        let cursor = put(home.path().join(".cursor/mcp.json"), "{}");
        let codex = put(home.path().join(".codex/config.toml"), "");
        places.add("cursor", OLD).unwrap();
        places.refresh(&["cursor".into(), "codex".into(), "nothing".into()], HERE);
        assert_eq!(json(&std::fs::read_to_string(&cursor).unwrap())["mcpServers"]["orien"]["command"], HERE);
        assert_eq!(std::fs::read_to_string(&codex).unwrap(), "");
        places.refresh(&[], OLD);
        assert!(!std::fs::read_to_string(&cursor).unwrap().contains(OLD));
    }

    /// Claude Code saves its own copy of the file while it runs.
    #[test]
    fn an_app_that_saves_over_us_is_asked_again() {
        let (home, places) = places();
        let code = put(home.path().join(".claude.json"), "{}");
        let turns = std::cell::Cell::new(0);
        let files = places.files("claude");
        change("claude", &files, ADD_BY_HAND, |text, shape| {
            turns.set(turns.get() + 1);
            if turns.get() == 2 {
                // Its old copy, with something new of its own.
                std::fs::write(&code, r#"{"theirs":1}"#).unwrap();
                return with(r#"{"theirs":1}"#, shape, "claude", HERE);
            }
            with(text, shape, "claude", HERE)
        })
        .unwrap();
        let now = json(&std::fs::read_to_string(&code).unwrap());
        assert_eq!((&now["theirs"], &now["mcpServers"]["orien"]["command"]), (&json!(1), &json!(HERE)));

        // One that never stops is told on, not fought.
        let count = std::cell::Cell::new(0);
        let why = change("claude", &files, ADD_BY_HAND, |_, _| {
            count.set(count.get() + 1);
            Some(format!("{{\"n\":{}}}", count.get()))
        });
        assert_eq!(why.unwrap_err(), "Claude keeps saving its settings file. Close Claude, then try again.");
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_stay_and_the_first_copy_is_kept() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let (home, places) = places();
        let before = "{\n  \"secret\": 1\n}\n";
        let real = put(home.path().join("dotfiles/claude.json"), before);
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = home.path().join(".claude.json");
        symlink(&real, &link).unwrap();
        places.add("claude", HERE).unwrap();
        assert!(link.symlink_metadata().unwrap().is_symlink());
        let mode = |file: &Path| file.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&real), 0o600);
        assert!(std::fs::read_to_string(&real).unwrap().contains("--mcp"));
        let kept = home.path().join(".claude.json.before-orien");
        assert_eq!((std::fs::read_to_string(&kept).unwrap().as_str(), mode(&kept)), (before, 0o600));
        places.remove("claude").unwrap();
        places.add("claude", OLD).unwrap();
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), before);
        // Nothing half-written is left behind.
        assert_eq!(home.path().join("dotfiles").read_dir().unwrap().count(), 1);

        // A link to nowhere is not ours to repair.
        std::fs::remove_file(&real).unwrap();
        std::fs::create_dir_all(home.path().join(".cursor")).unwrap();
        symlink("nowhere", home.path().join(".cursor/mcp.json")).unwrap();
        assert!(places.add("cursor", HERE).unwrap_err().contains("nothing was changed"));
        // Nor is one made read-only.
        let mine = put(home.path().join(".lmstudio/mcp.json"), "{}");
        std::fs::set_permissions(&mine, std::fs::Permissions::from_mode(0o444)).unwrap();
        assert!(places.add("lmstudio", HERE).unwrap_err().contains("couldn't change"));
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "{}");
    }
}
