//! Upgrading the network without waiting for validators that don't.
//!
//! A release that changes the rules switches them on at an epoch it names.
//! A validator still on an older release works out a different checkpoint
//! from then on and stops agreeing. Before this, it kept its weight until
//! six checkpoints had gone by without it (see `attendance`), and if the
//! validators that had not upgraded held more than a third of the vote, no
//! checkpoint could be made at all: the network stopped until they did.
//!
//! So the validators that have not upgraded leave the vote before the
//! switch, not after:
//!
//! 1. **Every statement names the release its validator runs.** The state
//!    keeps the latest each validator named in a statement a checkpoint was
//!    built from.
//! 2. **A release that changes the rules says so ahead of time.** It carries
//!    a notice, signed with the Orien release key (the key that signs every
//!    release), that from epoch N on validators need release X or later. Its
//!    validators put the notice in their statements, and the first
//!    checkpoint built from one of them notes it in the state. A validator
//!    on an older release reads and notes it too: it knows nothing of what
//!    the new release changes, only that it is coming.
//! 3. **At the checkpoint before epoch N, everyone still on an older release
//!    leaves the vote.** It keeps its place, with a weight of one, as a
//!    validator that stopped signing does, so that checkpoint is one the old
//!    and the new releases agree on. From epoch N only the upgraded
//!    validators carry the vote, so the new rules start without a stall.
//! 4. **It comes back by itself.** Once a checkpoint is built from a
//!    statement of its own that names release X or later, its weight is
//!    back from the next epoch (unless it is out of the vote for missing
//!    checkpoints too, and so waits for six in a row, as before).
//!
//! One limit: if the validators still on an older release hold more than
//! two thirds of the vote, nobody leaves and the upgrade is called off.
//! They are the network then, and they carry on under the old rules.
//! Without this, the release key and one validator naming a release nobody
//! else runs could take the whole vote. Either way nothing stalls: with at
//! most two thirds left behind, they leave and the rest carry on; with
//! more, they carry on themselves.
//!
//! Everything here is decided from the statements a checkpoint was built
//! from, so every validator works out the same answer. The record is one
//! more leaf of the state root, after everything else, and a state without
//! one has the root and the snapshot it always had.

use crate::attendance::Who;
use crate::genesis::Member;
use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::keytree::{self, KeyTree, TreeSignature};
use orien_crypto::{Hash32, Tag, hash};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// A release of Orien, by its version number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

impl Version {
    pub const fn new(major: u16, minor: u16, patch: u16) -> Version {
        Version { major, minor, patch }
    }

    /// Reads "1.12.0", with or without a leading "v". Anything after a "-"
    /// or "+" (a test build's suffix) is left aside.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim().trim_start_matches('v');
        let core = text.split(['-', '+']).next()?;
        let mut parts = core.split('.').map(|part| part.parse::<u16>().ok());
        let version = Version::new(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// The release this program was built as.
    pub fn this_build() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the package version is three numbers")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The key a network's notices must be signed with: on the live network,
/// the Orien release key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseKey {
    pub root: Hash32,
    pub height: u8,
}

/// "From epoch `from` on, validators need release `version` or later",
/// signed with the network's release key.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Notice {
    pub from: u64,
    pub version: Version,
    pub signature: TreeSignature,
}

/// What the release key signs for a notice. Bound to one network, so a
/// notice for a test network means nothing on the live one.
pub fn notice_item(network: &Hash32, from: u64, version: Version) -> Hash32 {
    hash(
        Tag::Upgrade,
        &[
            network.as_bytes(),
            &from.to_le_bytes(),
            &version.major.to_le_bytes(),
            &version.minor.to_le_bytes(),
            &version.patch.to_le_bytes(),
        ],
    )
}

impl Notice {
    /// Signs a notice with one-time key `leaf` of the release key `tree`.
    pub fn sign(tree: &KeyTree, leaf: u32, network: &Hash32, from: u64, version: Version) -> Notice {
        let signature = tree.sign_with_leaf(leaf, notice_item(network, from, version).as_bytes());
        Notice { from, version, signature }
    }

    /// Whether `key` signed this notice for `network`.
    pub fn holds(&self, network: &Hash32, key: &ReleaseKey) -> bool {
        key.height <= keytree::MAX_HEIGHT
            && keytree::verify(&key.root, key.height, &self.signature, notice_item(network, self.from, self.version).as_bytes())
    }
}

/// What a validator's statement says about its release: the version it
/// runs, and the notices of upgrades that release knows are coming.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Release {
    pub version: Version,
    pub notices: Vec<Notice>,
}

/// The most notices one statement may carry.
pub const MOST_NOTICES: usize = 4;

/// The record kept in the state.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Versions {
    /// The release each validator named in its latest statement that a
    /// checkpoint was built from.
    pub named: BTreeMap<Who, Version>,
    /// Upgrades announced and not yet begun: the epoch each begins at, and
    /// the release needed from then on.
    pub coming: BTreeMap<u64, Version>,
    /// The oldest release a validator may run and keep its weight, once an
    /// upgrade has begun.
    pub needed: Option<Version>,
}

impl Versions {
    pub fn is_empty(&self) -> bool {
        self.named.is_empty() && self.coming.is_empty() && self.needed.is_none()
    }

    /// The release `member` last named, if any.
    pub fn named_by(&self, member: &Member) -> Option<Version> {
        Who::of(member).and_then(|who| self.named.get(&who)).copied()
    }

    /// Whether `member` last named a release older than `needed`. One that
    /// has named none yet, such as a validator new to the list, is given
    /// the benefit of the doubt.
    pub fn behind_of(&self, member: &Member, needed: Version) -> bool {
        self.named_by(member).is_some_and(|named| named < needed)
    }

    /// Whether `member` runs a release older than the network needs, and so
    /// votes with next to nothing.
    pub fn behind(&self, member: &Member) -> bool {
        self.needed.is_some_and(|needed| self.behind_of(member, needed))
    }
}

/// Where a node running release `running` stands against the upgrades the
/// network has noted: what its operator, and anyone staking behind it,
/// must be told loudly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lag {
    /// An upgrade it is not ready for begins with epoch `from`: unless it
    /// runs `version` or later by then, it leaves the vote at the
    /// checkpoint before (weight 1, no pay) and stops agreeing with the
    /// network from `from` on.
    Coming { from: u64, version: Version },
    /// An upgrade it was not ready for has begun: it votes with next to
    /// nothing and earns nothing until it runs `version` or later.
    Begun { version: Version },
}

impl Versions {
    /// What a node running `running` is behind, if anything: an upgrade
    /// that has begun first, as it bites already, and otherwise the
    /// soonest still to come that needs a newer release.
    pub fn lag(&self, running: Version) -> Option<Lag> {
        if let Some(version) = self.needed.filter(|needed| running < *needed) {
            return Some(Lag::Begun { version });
        }
        self.coming
            .iter()
            .find(|(_, version)| running < **version)
            .map(|(from, version)| Lag::Coming { from: *from, version: *version })
    }
}

/// The record once the checkpoint closing `epoch` is noted.
///
/// `members` are the validators of that epoch, with the weights they voted
/// with. `said(place)` is the release named in the statement of the
/// validator at `place`, where the checkpoint was built from one that names
/// one, and `holds` says whether a notice carries the release key's
/// signature.
///
/// Each validator's latest release is kept; a validator no longer in the
/// list loses its entry. Notices of upgrades still to come, and newer than
/// what is needed already, are noted. An upgrade that begins with the next
/// epoch begins here: from then on the validators behind it vote with next
/// to nothing, unless together they hold more than two thirds of the vote,
/// in which case it is called off.
pub fn noted<'a>(
    before: &Versions,
    epoch: u64,
    members: &[Member],
    said: impl Fn(u16) -> Option<&'a Release>,
    holds: impl Fn(&Notice) -> bool,
) -> Versions {
    let mut after = Versions { named: BTreeMap::new(), coming: before.coming.clone(), needed: before.needed };
    for (place, member) in members.iter().enumerate() {
        let Some(who) = Who::of(member) else { continue };
        let release = said(place as u16);
        if let Some(version) = release.map(|release| release.version).or_else(|| before.named.get(&who).copied()) {
            after.named.insert(who, version);
        }
        for notice in release.map_or(&[][..], |release| &release.notices).iter().take(MOST_NOTICES) {
            let newer = before.needed.is_none_or(|needed| notice.version > needed);
            if notice.from > epoch && newer && holds(notice) {
                let entry = after.coming.entry(notice.from).or_insert(notice.version);
                *entry = (*entry).max(notice.version);
            }
        }
    }
    // What begins with the next epoch. Nothing earlier is left: each began
    // at the checkpoint before it, or was called off there.
    let later = after.coming.split_off(&(epoch + 2));
    let begins = std::mem::replace(&mut after.coming, later).into_values().max();
    if let Some(version) = begins {
        let total: u128 = members.iter().map(|member| member.stake as u128).sum();
        let behind: u128 =
            members.iter().filter(|member| after.behind_of(member, version)).map(|member| member.stake as u128).sum();
        let they_are_the_network = 3 * behind > 2 * total;
        if !they_are_the_network {
            after.needed = Some(after.needed.map_or(version, |needed| needed.max(version)));
        }
    }
    after
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_read_and_compare_as_numbers() {
        assert_eq!(Version::parse("1.12.0"), Some(Version::new(1, 12, 0)));
        assert_eq!(Version::parse("v1.11.10"), Some(Version::new(1, 11, 10)));
        assert_eq!(Version::parse("1.12.0-rc.1"), Some(Version::new(1, 12, 0)));
        assert_eq!(Version::parse("1.12"), None);
        assert_eq!(Version::parse("1.12.0.1"), None);
        assert!(Version::new(1, 11, 10) > Version::new(1, 11, 9));
        assert!(Version::new(1, 12, 0) > Version::new(1, 11, 10));
        assert_eq!(Version::new(1, 12, 0).to_string(), "1.12.0");
        assert!(Version::parse(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn a_node_is_told_what_it_is_behind() {
        let old = Version::new(1, 12, 0);
        let new = Version::new(1, 13, 0);
        let mut versions = Versions::default();
        assert_eq!(versions.lag(old), None, "nothing announced");
        versions.coming.insert(900, new);
        assert_eq!(versions.lag(old), Some(Lag::Coming { from: 900, version: new }));
        assert_eq!(versions.lag(new), None, "ready for it");
        assert_eq!(versions.lag(Version::new(1, 13, 2)), None, "newer still");
        versions.coming.insert(950, Version::new(1, 14, 0));
        assert_eq!(versions.lag(old), Some(Lag::Coming { from: 900, version: new }), "the soonest first");
        assert_eq!(versions.lag(new), Some(Lag::Coming { from: 950, version: Version::new(1, 14, 0) }));
        versions.needed = Some(new);
        assert_eq!(versions.lag(old), Some(Lag::Begun { version: new }), "one that has begun bites already");
    }
}
