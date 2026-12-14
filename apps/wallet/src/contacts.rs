//! The address book: nicknames for addresses, kept in `contacts.json` in
//! the app's folder, and kept in step across devices through the open
//! wallet's vault (see `vault.rs`), sealed so only that wallet can read it.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Clone, Serialize, Deserialize)]
pub struct Contact {
    pub name: String,
    /// An Orien address (64 lowercase hex characters) or a Solana address
    /// (base58, as given: capitals matter there).
    pub address: String,
    /// When it was last added or changed, in seconds since 1970: across
    /// devices, the newest version of a contact wins.
    #[serde(default)]
    pub updated: u64,
}

/// A person on Orien Network saved as a contact: by their account, so the
/// card shows every wallet they verify, now or later. `name` is their name
/// when saved, shown until their profile is fetched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub updated: u64,
    /// Their verified wallets as their profile last listed them, so Send
    /// knows them without asking the network. Each is also in the address
    /// book, under their name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wallets: Vec<MemberWallet>,
}

/// One wallet a member verifies: its ORN address, its name in their wallet
/// ("Savings"), and the Solana address linked with it, if any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberWallet {
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solana: Option<String>,
}

/// The whole book as devices share it: contacts, and when each removed one
/// was removed, so a removal on one device isn't undone by another.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Book {
    pub contacts: Vec<Contact>,
    #[serde(default)]
    pub deleted: std::collections::BTreeMap<String, u64>,
    /// Wallets' icons (an emoji, or "" for the first letter), by address,
    /// so a wallet looks the same on every device it's opened on.
    #[serde(default)]
    pub icons: std::collections::BTreeMap<String, Icon>,
    /// The person's choices that follow them to every device, such as the
    /// app's theme, by name.
    #[serde(default)]
    pub prefs: std::collections::BTreeMap<String, Pref>,
    /// Orien Network members saved as contacts. A removed one is in
    /// `deleted` as "member:ID".
    #[serde(default)]
    pub members: Vec<Member>,
}

/// One such choice and when it was made: the newest wins across devices.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pref {
    pub value: String,
    pub updated: u64,
}

fn prefs_file(dir: &Path) -> std::path::PathBuf {
    dir.join("prefs.json")
}

pub fn prefs(dir: &Path) -> std::collections::BTreeMap<String, Pref> {
    fs::read(prefs_file(dir)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn store_prefs(dir: &Path, prefs: &std::collections::BTreeMap<String, Pref>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(prefs).map_err(|error| error.to_string())?;
    fs::write(prefs_file(dir), text).map_err(|error| error.to_string())
}

/// Sets one of the person's choices, now. Most are a word; the themes the
/// person built (names, bases and colours, no pictures) are a short list.
pub fn set_pref(dir: &Path, name: &str, value: &str) -> Result<(), String> {
    let mut all = prefs(dir);
    let room = if name == "themes" { 4000 } else { 64 };
    all.insert(name.to_string(), Pref { value: value.chars().take(room).collect(), updated: now() });
    store_prefs(dir, &all)
}

/// A wallet's icon and when it was picked: the newest wins across devices.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icon {
    pub emoji: String,
    pub updated: u64,
}

fn icons_file(dir: &Path) -> std::path::PathBuf {
    dir.join("wallet-icons.json")
}

/// The wallets' icons this device knows.
pub fn icons(dir: &Path) -> std::collections::BTreeMap<String, Icon> {
    fs::read(icons_file(dir)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn store_icons(dir: &Path, icons: &std::collections::BTreeMap<String, Icon>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(icons).map_err(|error| error.to_string())?;
    fs::write(icons_file(dir), text).map_err(|error| error.to_string())
}

/// Sets a wallet's icon, now.
pub fn set_icon(dir: &Path, address: &str, emoji: &str) -> Result<(), String> {
    let mut all = icons(dir);
    all.insert(address.trim().to_lowercase(), Icon { emoji: emoji.chars().take(8).collect(), updated: now() });
    store_icons(dir, &all)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn deleted(dir: &Path) -> std::collections::BTreeMap<String, u64> {
    fs::read(dir.join("contacts-deleted.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// The book, with removals, as this device has it.
pub fn book(dir: &Path) -> Book {
    Book { contacts: list(dir), deleted: deleted(dir), icons: icons(dir), prefs: prefs(dir), members: members(dir) }
}

/// Takes in another device's book: for each address, the newest of its
/// versions there and here, or its removal if that's newer. True if this
/// device's book changed.
pub fn merge(dir: &Path, other: &Book) -> Result<bool, String> {
    let mine = book(dir);
    let mut removed = mine.deleted.clone();
    for (address, at) in &other.deleted {
        let entry = removed.entry(address.clone()).or_insert(0);
        *entry = (*entry).max(*at);
    }
    let mut newest: std::collections::BTreeMap<String, Contact> = std::collections::BTreeMap::new();
    for contact in mine.contacts.iter().chain(&other.contacts) {
        match newest.get(&contact.address) {
            Some(kept) if kept.updated >= contact.updated => {}
            _ => {
                newest.insert(contact.address.clone(), contact.clone());
            }
        }
    }
    let merged: Vec<Contact> =
        newest.into_values().filter(|c| removed.get(&c.address).is_none_or(|at| *at < c.updated)).collect();
    // Icons: the newest of each.
    let mut icons = mine.icons.clone();
    for (address, icon) in &other.icons {
        if icons.get(address).is_none_or(|kept| kept.updated < icon.updated) {
            icons.insert(address.clone(), icon.clone());
        }
    }
    if icons != mine.icons {
        store_icons(dir, &icons)?;
    }
    // Choices: the newest of each.
    let mut prefs = mine.prefs.clone();
    for (name, pref) in &other.prefs {
        if prefs.get(name).is_none_or(|kept| kept.updated < pref.updated) {
            prefs.insert(name.clone(), pref.clone());
        }
    }
    if prefs != mine.prefs {
        store_prefs(dir, &prefs)?;
    }
    // Members: the newest of each, unless removed since.
    let mut people: std::collections::BTreeMap<i64, Member> = std::collections::BTreeMap::new();
    for member in mine.members.iter().chain(&other.members) {
        if people.get(&member.id).is_none_or(|kept| kept.updated < member.updated) {
            people.insert(member.id, member.clone());
        }
    }
    let people: Vec<Member> =
        people.into_values().filter(|m| removed.get(&member_key(m.id)).is_none_or(|at| *at < m.updated)).collect();
    let mut sorted_mine = mine.members.clone();
    sorted_mine.sort_by_key(|m| m.id);
    if people != sorted_mine {
        store_members(dir, &people)?;
    }
    let changed = merged.len() != mine.contacts.len()
        || merged.iter().any(|c| !mine.contacts.iter().any(|m| m.address == c.address && m.name == c.name))
        || removed != mine.deleted;
    if changed {
        store(dir, &merged)?;
        store_deleted(dir, &removed)?;
    }
    Ok(changed)
}

fn store_deleted(dir: &Path, deleted: &std::collections::BTreeMap<String, u64>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(deleted).map_err(|error| error.to_string())?;
    fs::write(dir.join("contacts-deleted.json"), text).map_err(|error| error.to_string())
}

fn member_key(id: i64) -> String {
    format!("member:{id}")
}

/// The members saved as contacts, by id.
pub fn members(dir: &Path) -> Vec<Member> {
    let mut members: Vec<Member> =
        fs::read(dir.join("members.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    members.sort_by_key(|m| m.id);
    members
}

fn store_members(dir: &Path, members: &[Member]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(members).map_err(|error| error.to_string())?;
    let temporary = dir.join("members.json.new");
    fs::write(&temporary, text).map_err(|error| error.to_string())?;
    fs::rename(temporary, dir.join("members.json")).map_err(|error| error.to_string())
}

/// Saves a member as a contact (again, if removed before).
pub fn save_member(dir: &Path, id: i64, name: &str) -> Result<(), String> {
    if id <= 0 {
        return Err("That isn't an Orien Network member.".into());
    }
    let mut all = members(dir);
    let wallets = all.iter().find(|m| m.id == id).map(|m| m.wallets.clone()).unwrap_or_default();
    all.retain(|m| m.id != id);
    all.push(Member { id, name: name.trim().chars().take(40).collect(), updated: now(), wallets });
    all.sort_by_key(|m| m.id);
    let mut removed = deleted(dir);
    if removed.remove(&member_key(id)).is_some() {
        store_deleted(dir, &removed)?;
    }
    store_members(dir, &all)
}

/// How one of a member's addresses is named in the address book: their
/// name, with the wallet's own name after it when it has one.
fn member_label(name: &str, wallet: Option<&str>) -> String {
    let label = match wallet.map(str::trim).filter(|w| !w.is_empty()) {
        Some(wallet) => format!("{name} – {wallet}"),
        None => name.to_owned(),
    };
    label.chars().take(40).collect()
}

/// Saves an Orien Network member as a contact by their profile: their name,
/// and every wallet they verify with its Solana address, each in the address
/// book under their name ("Maya", or "Maya – Savings"). Their profile's name
/// replaces any name an address was saved under before: it isn't chosen
/// here. Wallets they no longer verify stay saved, as plain contacts, and an
/// address belongs to one member only. True if anything changed. (Wallet 2.0
/// saves members this way; 1.x reads them.)
#[allow(dead_code)]
pub fn save_person(dir: &Path, id: i64, name: &str, wallets: &[MemberWallet]) -> Result<bool, String> {
    let name = name.trim();
    if id <= 0 || name.is_empty() || name.chars().count() > 40 {
        return Err("That isn't an Orien Network member.".into());
    }
    let mut wanted: Vec<(String, String)> = Vec::new();
    for wallet in wallets {
        if !is_orien(&wallet.address) || wallet.address != wallet.address.to_lowercase() {
            return Err("That is not an Orien address.".into());
        }
        let label = member_label(name, wallet.name.as_deref());
        wanted.push((wallet.address.clone(), label.clone()));
        if let Some(solana) = &wallet.solana {
            if orien_swap::solana::address(solana).is_err() {
                return Err("That is not a Solana address.".into());
            }
            wanted.push((solana.clone(), label));
        }
    }
    let at = now();
    let mut contacts = list(dir);
    let mut book_changed = false;
    for (address, label) in &wanted {
        match contacts.iter_mut().find(|c| &c.address == address) {
            Some(saved) if saved.name == *label => {}
            Some(saved) => {
                saved.name = label.clone();
                saved.updated = at;
                book_changed = true;
            }
            None => {
                contacts.push(Contact { name: label.clone(), address: address.clone(), updated: at });
                book_changed = true;
            }
        }
    }
    let mut removed = deleted(dir);
    let mut removals_changed = removed.remove(&member_key(id)).is_some();
    for (address, _) in &wanted {
        removals_changed |= removed.remove(address).is_some();
    }
    let mut all = members(dir);
    let mut members_changed = false;
    for other in all.iter_mut().filter(|m| m.id != id) {
        let before = other.wallets.len();
        other.wallets.retain(|w| !wallets.iter().any(|mine| mine.address == w.address));
        if other.wallets.len() != before {
            other.updated = at;
            members_changed = true;
        }
    }
    if !all.iter().any(|m| m.id == id && m.name == name && m.wallets == wallets) {
        all.retain(|m| m.id != id);
        all.push(Member { id, name: name.to_owned(), updated: at, wallets: wallets.to_vec() });
        all.sort_by_key(|m| m.id);
        members_changed = true;
    }
    if book_changed {
        store(dir, &contacts)?;
    }
    if removals_changed {
        store_deleted(dir, &removed)?;
    }
    if members_changed {
        store_members(dir, &all)?;
    }
    Ok(book_changed || removals_changed || members_changed)
}

/// Removes a member from the contacts.
pub fn delete_member(dir: &Path, id: i64) -> Result<(), String> {
    let mut all = members(dir);
    all.retain(|m| m.id != id);
    let mut removed = deleted(dir);
    removed.insert(member_key(id), now());
    store_deleted(dir, &removed)?;
    store_members(dir, &all)
}

pub fn list(dir: &Path) -> Vec<Contact> {
    let mut contacts: Vec<Contact> =
        fs::read(dir.join("contacts.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    contacts.sort_by_key(|contact| contact.name.to_lowercase());
    contacts
}

fn store(dir: &Path, contacts: &[Contact]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(contacts).map_err(|error| error.to_string())?;
    let temporary = dir.join("contacts.json.new");
    fs::write(&temporary, text).map_err(|error| error.to_string())?;
    fs::rename(temporary, dir.join("contacts.json")).map_err(|error| error.to_string())
}

/// Whether `address` is an Orien address: 64 letters and digits, 0-9 and a-f.
pub fn is_orien(address: &str) -> bool {
    address.len() == 64 && address.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Adds a contact, or renames the one with this address. `previous` is the
/// address being edited, when the edit changes it. The address is an Orien
/// one or a Solana one, such as an exchange's SOL deposit address.
pub fn save(dir: &Path, name: &str, address: &str, previous: Option<&str>) -> Result<(), String> {
    let name = name.trim();
    let address = if is_orien(address.trim()) { address.trim().to_lowercase() } else { address.trim().to_owned() };
    if name.is_empty() {
        return Err("Give the contact a name.".into());
    }
    if name.chars().count() > 40 {
        return Err("Keep the name under 40 characters.".into());
    }
    if !is_orien(&address) && orien_swap::solana::address(&address).is_err() {
        return Err("That is not an Orien or Solana address.".into());
    }
    let mut contacts = list(dir);
    if let Some(previous) = previous {
        contacts.retain(|contact| contact.address != previous);
        if previous != address {
            let mut removed = deleted(dir);
            removed.insert(previous.to_string(), now());
            store_deleted(dir, &removed)?;
        }
    }
    // With the contact being edited set aside, no other may share its
    // address or its name.
    if let Some(other) = contacts.iter().find(|contact| contact.address == address) {
        return Err(format!("That address is already saved as {}.", other.name));
    }
    if let Some(other) = contacts.iter().find(|contact| contact.name.to_lowercase() == name.to_lowercase()) {
        return Err(format!("{} is already the name of another address. Choose a different name.", other.name));
    }
    let mut removed = deleted(dir);
    if removed.remove(&address).is_some() {
        store_deleted(dir, &removed)?;
    }
    contacts.push(Contact { name: name.to_owned(), address, updated: now() });
    store(dir, &contacts)
}

pub fn delete(dir: &Path, address: &str) -> Result<(), String> {
    let mut contacts = list(dir);
    contacts.retain(|contact| contact.address != address);
    let mut removed = deleted(dir);
    removed.insert(address.to_string(), now());
    store_deleted(dir, &removed)?;
    store(dir, &contacts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn saves_renames_and_deletes() {
        let dir = std::env::temp_dir().join(format!("orien-contacts-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("contacts.json"));
        let bob = "01487c022b1d56bcff496df629ddca5c1488e6dcffec284311c228eecdea321b";
        let carol = "25e6dcd54bf195cb5a9fa522ed03db563254fab0898e37d440498086e1995b91";

        save(&dir, "Bob", bob, None).unwrap();
        save(&dir, "carol", &carol.to_uppercase(), None).unwrap();
        assert!(save(&dir, "Bobby", bob, None).is_err(), "one address, one name");
        assert!(save(&dir, "bob", carol, Some(carol)).is_err(), "names stay unique");
        assert!(save(&dir, "", bob, None).is_err());
        assert!(save(&dir, "X", "1234", None).is_err());

        save(&dir, "Robert", bob, Some(bob)).unwrap(); // rename
        let names: Vec<String> = list(&dir).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["carol", "Robert"]);
        assert_eq!(list(&dir)[0].address, carol, "addresses are kept in lowercase");

        delete(&dir, bob).unwrap();
        assert_eq!(list(&dir).len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_solana_address_is_saved_as_given() {
        let dir = std::env::temp_dir().join(format!("orien-contacts-sol-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exchange = "DAeXj31NAoSgno7SiFX7t4tWoMDBtpN9rn8c2X7WNtYE";
        save(&dir, "My exchange", &format!("  {exchange} "), None).unwrap();
        assert_eq!(list(&dir)[0].address, exchange, "capitals are part of a Solana address");
        assert!(save(&dir, "Again", exchange, None).is_err(), "one address, one name");
        // Not an address of either kind: too short, or letters base58 never uses.
        assert!(save(&dir, "Short", &exchange[..30], None).is_err());
        assert!(save(&dir, "Odd", "0OIl000000000000000000000000000000000000000", None).is_err());
        save(&dir, "Exchange", exchange, Some(exchange)).unwrap(); // rename
        assert_eq!(list(&dir)[0].name, "Exchange");
        delete(&dir, exchange).unwrap();
        assert!(list(&dir).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_member_is_saved_with_every_wallet_under_their_profile_name() {
        let dir = std::env::temp_dir().join(format!("orien-person-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let main = "01487c022b1d56bcff496df629ddca5c1488e6dcffec284311c228eecdea321b";
        let savings = "25e6dcd54bf195cb5a9fa522ed03db563254fab0898e37d440498086e1995b91";
        let sol = "DAeXj31NAoSgno7SiFX7t4tWoMDBtpN9rn8c2X7WNtYE";
        let other = "3f".repeat(32);
        // Saved before, under a name of the user's own.
        save(&dir, "Mom", savings, None).unwrap();
        save(&dir, "Someone", &other, None).unwrap();
        let wallets = [
            MemberWallet { address: main.into(), name: None, solana: Some(sol.into()) },
            MemberWallet { address: savings.into(), name: Some("Savings".into()), solana: None },
        ];
        assert!(save_person(&dir, 7, "maya", &wallets).unwrap());
        let book: BTreeMap<String, String> = list(&dir).into_iter().map(|c| (c.address, c.name)).collect();
        assert_eq!(book[main], "maya");
        assert_eq!(book[sol], "maya", "their Solana address too");
        assert_eq!(book[savings], "maya – Savings", "the profile's name replaces the one given before");
        assert_eq!(book[&other], "Someone");
        assert_eq!(members(&dir), [Member { id: 7, name: "maya".into(), updated: members(&dir)[0].updated, wallets: wallets.to_vec() }]);
        // Nothing new: nothing written.
        assert!(!save_person(&dir, 7, "maya", &wallets).unwrap());

        // They rename, and stop verifying Savings: it stays, as a plain contact.
        assert!(save_person(&dir, 7, "maya_k", &wallets[..1]).unwrap());
        let book: BTreeMap<String, String> = list(&dir).into_iter().map(|c| (c.address, c.name)).collect();
        assert_eq!((book[main].as_str(), book[sol].as_str(), book[savings].as_str()), ("maya_k", "maya_k", "maya – Savings"));
        assert_eq!(members(&dir)[0].wallets.len(), 1);

        // A wallet belongs to one member: verified by someone else now, it moves.
        save_person(&dir, 9, "sam", &[MemberWallet { address: main.into(), name: None, solana: None }]).unwrap();
        assert!(members(&dir).iter().find(|m| m.id == 7).unwrap().wallets.is_empty());
        assert_eq!(list(&dir).iter().filter(|c| c.address == main).count(), 1, "never saved twice");

        // Removed before: saving them again brings them back.
        delete_member(&dir, 9).unwrap();
        save_person(&dir, 9, "sam", &[MemberWallet { address: main.into(), name: None, solana: None }]).unwrap();
        assert!(!deleted(&dir).contains_key("member:9"));
        assert!(save_person(&dir, 0, "x", &[]).is_err());
        assert!(save_person(&dir, 3, "x", &[MemberWallet { address: main.to_uppercase(), name: None, solana: None }]).is_err());
        // A book written before members kept wallets still reads.
        fs::write(dir.join("members.json"), r#"[{"id":4,"name":"old","updated":1}]"#).unwrap();
        assert!(members(&dir)[0].wallets.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn members_merge_across_devices_and_stay_removed() {
        let here = std::env::temp_dir().join(format!("orien-members-a-{}", std::process::id()));
        let there = std::env::temp_dir().join(format!("orien-members-b-{}", std::process::id()));
        for dir in [&here, &there] {
            let _ = fs::remove_dir_all(dir);
            fs::create_dir_all(dir).unwrap();
        }
        save_member(&here, 7, "Maya").unwrap();
        save_member(&there, 9, "Sam").unwrap();
        merge(&here, &book(&there)).unwrap();
        assert_eq!(members(&here).iter().map(|m| m.id).collect::<Vec<_>>(), [7, 9]);
        // A book from before members were kept leaves them alone.
        let old = Book { members: Vec::new(), ..book(&there) };
        merge(&here, &old).unwrap();
        assert_eq!(members(&here).len(), 2);
        // Removed on one device: gone on the other too, until saved again.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        delete_member(&there, 7).unwrap();
        merge(&there, &book(&here)).unwrap();
        merge(&here, &book(&there)).unwrap();
        assert_eq!(members(&here).iter().map(|m| m.id).collect::<Vec<_>>(), [9]);
        assert!(save_member(&here, 0, "Nobody").is_err());
        for dir in [&here, &there] {
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
