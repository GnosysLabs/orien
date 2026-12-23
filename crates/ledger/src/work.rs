//! The math a work share is judged by.
//!
//! At launch a share was judged by BLAKE3: fast, and just as fast for a
//! graphics card, which could have taken mining from every ordinary
//! computer. From an announced epoch on, shares are judged by RandomX, the
//! proof of work Monero has used since 2019: each try runs a small random
//! program over 2 GB of memory, the work an ordinary processor is built for
//! and a graphics card or custom chip gains little at.
//!
//! RandomX's key is the epoch's seed, the checkpoint that opened it, so
//! nobody can prepare for an epoch before it begins. Miners build the full
//! 2 GB dataset for each key (a few seconds to a minute, once an hour).
//! Validators check shares in light mode, with a 256 MB cache: slower per
//! share, so each share is checked once and the answer remembered.

use crate::close::Share;
use orien_crypto::Hash32;
use orien_crypto::{Tag, hash};
#[cfg(feature = "randomx")]
use randomx_rs::{RandomXCache, RandomXDataset, RandomXFlag, RandomXVM};
use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex};

// Without the `randomx` feature (the iPhone wallet, which neither mines nor
// checks shares), RandomX's types stand empty and asking for it stops.
#[cfg(feature = "randomx")]
type Dataset = Shared<RandomXDataset>;
#[cfg(feature = "randomx")]
type Cache = Shared<RandomXCache>;
#[cfg(feature = "randomx")]
type Machine = RandomXVM;
#[cfg(not(feature = "randomx"))]
enum Dataset {}
#[cfg(not(feature = "randomx"))]
enum Cache {}
#[cfg(not(feature = "randomx"))]
enum Machine {}

#[cfg(not(feature = "randomx"))]
fn no_randomx() -> ! {
    panic!("this build of Orien leaves out RandomX, so it can neither mine nor check RandomX shares")
}

/// Which math judges an epoch's shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Math {
    Blake3,
    RandomX,
}

/// The Orien network that went live on 2026-11-14.
pub const LIVE_NETWORK: &str = "8f1833742a76431b7e0912ebbab49f3669dd423fb2fbbf0612b8ade911ac1452";

/// The first epoch on the live network whose shares RandomX judges: epoch
/// 21, which begins at 2026-11-15 18:11 UTC. Release 1.5.0, which brings
/// RandomX, reaches every validator before epoch 20 closes and sets 21's
/// target.
pub const LIVE_RANDOMX_FROM: u64 = 21;

/// The live network's target for its first RandomX epoch: about one try in
/// 400,000 makes a share. Its whole network did about 1.2 billion BLAKE3
/// tries a second before the switch, which on processors is in the order
/// of 100,000 RandomX tries a second, so about 1,000 shares an hour. From
/// there the target moves each epoch, as before.
pub const LIVE_RANDOMX_TARGET: u64 = u64::MAX / 400_000;

/// The first epoch in which the live network's four launch seats are
/// reached by name rather than at 217.77.11.197, so that each can move to
/// its own server by changing its name record. Set to an epoch the release
/// bringing it reaches every validator before.
pub const LIVE_SEAT_NAMES_FROM: u64 = 117;

/// The first epoch on the live network that aims for
/// `LIVE_MORE_SHARES` shares instead of the genesis file's 1,000: epoch
/// 112, which begins at 2026-11-19 13:13 UTC. With ten times the shares a
/// small miner finds one ten times as often, so its pay arrives each hour
/// instead of in rare lumps; on average every miner earns the same as
/// before. The release bringing it reaches every validator before epoch
/// 111 closes and sets 112's target.
pub const LIVE_MORE_SHARES_FROM: u64 = 112;

/// How many shares an epoch aims for on the live network from
/// `LIVE_MORE_SHARES_FROM`.
pub const LIVE_MORE_SHARES: u64 = 10_000;

/// The first epoch on the live network that aims for `LIVE_MOST_SHARES`
/// shares instead of `LIVE_MORE_SHARES`: epoch 123, which begins at
/// 2026-11-20 00:13 UTC. The release bringing it reaches every validator
/// in the first minutes of epoch 122, so 122 closes under the new rule and
/// sets 123's target five times easier.
pub const LIVE_MOST_SHARES_FROM: u64 = 123;

/// How many shares an epoch aims for on the live network from
/// `LIVE_MOST_SHARES_FROM`: with five times the shares, a small miner is
/// paid in finer steps. Proposals write each share once, so the number
/// does not have to come down as validators join.
pub const LIVE_MOST_SHARES: u64 = 50_000;

/// The first epoch on the live network in which coins may be staked behind
/// someone else's validator (see `delegation`): epoch 664, which begins at
/// about 2026-12-12 13:25 UTC. Release 1.11.0, which names it, must reach the
/// launch seats, and the servers that read state snapshots, before it
/// begins: a validator still on an older release then stops agreeing with
/// the rest at the checkpoint that closes 664, the first to pay stakers.
pub const LIVE_DELEGATION_FROM: u64 = 664;

/// The first epoch on the live network whose checkpoint keeps the network
/// going when validators go down (see `attendance`): it starts noting who
/// signed, no staked validator votes with more than an eighth of the whole,
/// a validator whose statement is in none of six checkpoints in a row leaves
/// the vote until it is in six in a row again, and the launch seats stay
/// until ten staked validators have signed reliably for 720 checkpoints.
///
/// Epoch 779, which begins at about 2026-12-17 08:30 UTC. Release
/// 1.11.4, which names it, must reach the launch seats, and the servers that
/// read state snapshots, before it begins: a validator still on an older
/// release stops agreeing with the rest at the checkpoint that closes it,
/// whose state root then holds the first attendance records. It cannot hold
/// up the others, who hold more than two thirds of the vote without it.
pub const LIVE_RESILIENCE_FROM: u64 = 779;

/// The first epoch on the live network whose statements name the release
/// their validator runs, and whose checkpoints note them (see `versions`):
/// from then on, a release that changes the rules can announce the epoch it
/// changes them at, and every validator still on an older release leaves
/// the vote at the checkpoint before, rather than holding the network up.
///
/// Never, until the release that brings it is out: set it then to an epoch
/// about three hours on, which that release must reach the launch seats,
/// and the servers that read state snapshots, before. A validator still on
/// an older release stops agreeing with the rest at the checkpoint that
/// closes it, whose state root then holds the first record of releases.
///
/// Epoch 881, which begins at about 2026-12-21 14:35 UTC, with release 1.12.0.
pub const LIVE_VERSIONS_FROM: u64 = 881;

/// The first epoch on the live network whose checkpoint gives stake 25% of
/// the coins it releases (`delegation::RAISED_STAKERS_SHARE`) rather than
/// 7%, and work the other 75%.
///
/// Never, until the release that brings it is out. It ships in the same
/// release as `LIVE_VERSIONS_FROM` and switches on at the same epoch: set
/// both to one epoch then, which that release must reach the launch seats,
/// and the servers that read state snapshots, before. No notice is needed
/// or possible for it: validators on releases from before named releases
/// name none, so a notice could not move them out of the vote. As with any
/// rule change, a validator still on an older release stops agreeing with
/// the rest at the checkpoint that closes that epoch, the first to pay 25%.
///
/// Epoch 881, which begins at about 2026-12-21 14:35 UTC, with release 1.12.0:
/// the checkpoint closing it, at about 15:35 UTC, is the first to pay 25%.
pub const LIVE_STAKERS_25_FROM: u64 = 881;

/// The first epoch on the live network in which coins may be locked for sale
/// (`Kind::Sell`, docs/locked-sell-orders.md).
///
/// Epoch 932, which begins at about 2026-12-23 17:38 UTC, with release 1.13.0.
/// A validator on an older release cannot read these orders, so
/// `LIVE_NOTICES` announces the same epoch with that release: whoever has not
/// updated then leaves the vote at the checkpoint before. The servers that read state snapshots must run it
/// before then too.
pub const LIVE_SALES_FROM: u64 = 932;

/// The public half of the Orien release key, which signs every release and
/// the live network's notices of upgrades (see `versions`).
pub const LIVE_RELEASE_ROOT: &str = "58f7ebd7712eeeca98f1a66d23046345b462f1a1f500443d362f5a94c116d25f";

/// The height of the Orien release key's tree: 1,024 one-time keys.
pub const LIVE_RELEASE_HEIGHT: u8 = 10;

/// The Orien release key, as the live network checks notices against it.
pub fn live_release_key() -> crate::versions::ReleaseKey {
    crate::versions::ReleaseKey {
        root: LIVE_RELEASE_ROOT.parse().expect("the release key's root is 64 hexadecimal characters"),
        height: LIVE_RELEASE_HEIGHT,
    }
}

/// The upgrades this release announces to the live network: the epoch each
/// begins at, the oldest release that keeps its validator's weight from
/// then on, and the notice's signature (`orien release notice`, written as
/// hexadecimal). Validators running this release carry each in their
/// statements until it begins. A release that changes the rules at an
/// epoch adds one here, naming that epoch and itself.
pub const LIVE_NOTICES: &[(u64, &str, &str)] = &[
    (932, "1.13.0", "2c00000055e3763bf121b84871bdf747c06396ce1575a381a32143408c3a4f3e7f7e6266cb4d7926b238f447f8d47dd01e063efd44cc8e125c81a62c4135e58851060ebc514373a007b15bce1bdbf6e53e8bd6b368ec0f9b964d598991ee8934fb9e11d8f32baba24809a007c58889055e83ac5ab8106e3c42ba843b399f69e877f86f82ba4ac04989c9f88b608f079e6d049bd63e13cd82e1320abd95aa6d5f93c106b68ecb38f635908c2b78faf25213539e98205342160b3e06326e64d77d6f33e5f115359e92e63f71a6e433a1c0bf6ba82ba1d46acc7aa7d9ec70b99ca6ab439fc87b56e2bfc397ccaeccae5b41fb5e20ad34ff3b3d393f2efab98420dd5c30219c3ea2ee3f0c713dee19a4445c03f8579f360ca6704067f86b2e1d50311629a09861f15783508f3b7a715cc6c40948388497369840c887029fe2a8a2a836ac329cefe7ec58e8aea59f1c54ff55012e3c2c49f0a5e3e39fe4796139ffe0056c78abd6e9c019bde41fefe98c9efcd63d6d1c98d69c627dc2401ce0e685caf47d222cb5f2ed283f3fcb10510e1ec65c6b61954edb870603747fdbe9e1e9bb0a42a10e279331e71852b0bccb38e105e3899b5cdb5ae4f231c4de80837f67f46c15369b6f0cb2a2df7eff3d0f94eb2290bfbc96b029b544ef12539eceb4913189d93b3a39693c4b9ccd206a1d02a15222659acf8b98785aaab28e878b6f83c665f203391d1c47595fc450c9611ce1a168c8b9f4bfacd0d51b7036dd48f5d075bdbfee4ffc4753e14dda83e797de7c4fef4d1b78443d49072435d2f2ab80bbe7ad0d504a3acd403a2acea82f3331de0988f3bb605e86b528aed5c9379091aa0b9f1706e11d9a2d1bb4130fb61bab83eff93c8306934a7c79c67c47152123b4ddbbe017e2d4e3b0474298834318203bb6087bb739e5773c1efa39c7ea7b26ef8e010be369951db5ab3c21b121a476b42eaa17cd0c29de4d85bf559e6cb45e49add0b0c7f5dd50347ff4c1ebf95b3eecd7633d2b6741c86ccb8353776e785e3f20b521436a7ee072b860d5cf24b526debab90fc3cd4eeecb766706a3f4e805d1fdf76218e3976173e394cf10ba9b8ef08ea6f6e398036e59f299e30197b3d54fedc43ba537e961c1176e71b35c77f194525e56c430a0d9856f19ecaf061117189025a7a1b4935113d94b71a91dcc6e641130ad006a1d61c1157e4a0d9c0e63829d09178adb2b83d87c31d02d1c202b4265770e84fc224fb592e670cb93b412f237971993c7d0fbc05ce0959984cbb7120753f61b649ff61f9e7191fbb45863f08fe2c0c06fcd25ca6f9b489327b037dfd4dad532fdb6f04abdee484b6f0b494c8843d22ee73ed6ba82b38b7127177c23eed328bb3b1502bedd3a84e00a130dbfbbd8cb0a050cdafac27b2ee73af2a3363d50ccc81cc833bc983ed020e19cdd9106f9ebfc3b080fa2f41d2f50360447effa201dbfc6afc8944d99ca4132acbb2e92e48d282e585b253097c0335a09d8229f52ae796e9521525ed5f756746f68bdf3672d30ea4716ad186f2e71c0736655f4933840468aed0863bf6d4422872811411bf690db9dd005f4ee545daee0bca399c87b9683f996104c5581defee282d6b06d4537a76da6ff3dfe200e5da6750c8498383793cfa083ec69e661c0561a1865bb3bc95bf431d511ee9ebce9c14b0f922195b706c40311fbbd97626a2176f58589d8127f19999812e8b0f82613cf582eb0a60824d1de4a33e6525cb9340f39301cb773bb0a000000b4da72b1117468fa629bd177dc6d0c1373ffa676d46f106d54f5f162df3e2c44d4c250bb1dbfb1f90011409540117a244d70849f6d41683fe5c309f81c74f303dcaa52506f3cc673faaa351a25cf48854f6ffeb8032d91799106ea7e102f5019bcd0b3468eaf4dbb6512c0216972ed344ef5c8412b446c3ca929692c37fddc85e8f0b5c9788ea076d02e1087ec3815f515572a5e970a03580f99eaf2b1ed5145c52bff953a066b26e06374cc73401a5f4e957271b0acdce1c052ab5d582e39e8ba83b5f567cf51be13757784221fdaf226696ffeddd87d887c5ef54a4062ca53c4a0fc02f969fd6c1dd9d68d355db2fac24a2d4c661b9ec1e4bc1096eb55ad5d64df0da8d90533270984d82a3c7c30bc9182fd3f50df3c05a01336bc5b65386fe29354c51547b26294a910fe02e35ccc54f731295102f9caa94d2c4d91f8c35f"),
];

/// The live network's launch seats' names, in genesis order.
pub const LIVE_SEAT_NAMES: [&str; 4] =
    ["v1.orien.network:7101", "v2.orien.network:7102", "v3.orien.network:7103", "v4.orien.network:7104"];

/// What RandomX hashes for a share: the seed, the account and the nonce.
#[cfg(feature = "randomx")]
fn input(seed: &Hash32, share: &Share) -> [u8; 72] {
    let mut bytes = [0u8; 72];
    bytes[..32].copy_from_slice(seed.as_bytes());
    bytes[32..64].copy_from_slice(share.account.as_bytes());
    bytes[64..].copy_from_slice(&share.nonce.to_le_bytes());
    bytes
}

/// A hash read as a number: its first eight bytes.
fn number(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[..8].try_into().expect("a hash has at least 8 bytes"))
}

/// A share's number by BLAKE3, as at launch.
pub fn blake3(seed: &Hash32, share: &Share) -> u64 {
    let digest = hash(Tag::Work, &[seed.as_bytes(), share.account.as_bytes(), &share.nonce.to_le_bytes()]);
    number(&digest.0)
}

/// A RandomX cache or dataset, which RandomX lets many threads read at
/// once once it is made: each thread runs its own machine over it.
#[cfg(feature = "randomx")]
struct Shared<T>(T);
// SAFETY: RandomX caches and datasets are written only while they are made
// and only read afterwards, by any number of machines on any threads; the
// wrapper's reference count is atomic.
#[cfg(feature = "randomx")]
unsafe impl<T> Send for Shared<T> {}
#[cfg(feature = "randomx")]
unsafe impl<T> Sync for Shared<T> {}

/// The light cache for the key validators are checking against now.
#[cfg(feature = "randomx")]
static LIGHT: Mutex<Option<(Hash32, Shared<RandomXCache>)>> = Mutex::new(None);

/// Shares already judged, by seed: each is checked once however often it
/// arrives. Holds a couple of epochs at most.
/// How many judged shares are remembered before an old epoch's are dropped:
/// more than two epochs' worth at the most a validator takes in one.
const JUDGED_KEPT: usize = 1_000_000;

static JUDGED: Mutex<Option<HashMap<(Hash32, Share), u64>>> = Mutex::new(None);

/// Shares being judged right now. A share reaches a validator from its
/// miner and again from every other validator, often all at once; a copy
/// that arrives while the first is being checked waits for that answer
/// instead of working it out again. Without this, a validator that had
/// fallen behind checked the same share several times over, which kept it
/// behind (orien-3, 13 December 2026).
static JUDGING: Mutex<Option<HashSet<(Hash32, Share)>>> = Mutex::new(None);
static JUDGED_NOW: Condvar = Condvar::new();

/// Whether `share` is being judged right now, so that a copy of it costs
/// nothing more than a short wait.
pub fn judging(seed: &Hash32, share: &Share) -> bool {
    JUDGING.lock().unwrap_or_else(|p| p.into_inner()).as_ref().is_some_and(|j| j.contains(&(*seed, *share)))
}

/// Light machines not in use, each with the key it was made for. Shares are
/// checked on whatever thread a connection runs on, and connections come and
/// go many times a second: a machine made for each such thread was set up
/// and torn down as often, and on a validator with a couple of hundred
/// threads that bookkeeping made every check several times slower. Now a
/// thread borrows one and gives it back.
#[cfg(feature = "randomx")]
static MACHINES: Mutex<Vec<(Hash32, Shared<RandomXVM>)>> = Mutex::new(Vec::new());

/// How many idle light machines are kept: more than a validator checks
/// shares on at once.
#[cfg(feature = "randomx")]
const MACHINES_KEPT: usize = 16;

#[cfg(feature = "randomx")]
fn light_flags() -> RandomXFlag {
    RandomXFlag::get_recommended_flags()
}

/// The light cache for `seed`, made if it is not the current one.
#[cfg(feature = "randomx")]
fn light_cache(seed: &Hash32) -> RandomXCache {
    let mut light = LIGHT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((key, cache)) = light.as_ref()
        && key == seed
    {
        return cache.0.clone();
    }
    let cache = RandomXCache::new(light_flags(), seed.as_bytes()).expect("RandomX cannot allocate its 256 MB cache");
    *light = Some((*seed, Shared(cache.clone())));
    cache
}

/// A share's number by RandomX, in light mode, as validators check it.
#[cfg(not(feature = "randomx"))]
fn randomx_light(_: &Hash32, _: &Share) -> u64 {
    no_randomx()
}

/// A share's number by RandomX, in light mode, as validators check it.
#[cfg(feature = "randomx")]
fn randomx_light(seed: &Hash32, share: &Share) -> u64 {
    let borrowed = {
        let mut idle = MACHINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        idle.iter().position(|(key, _)| key == seed).map(|place| idle.swap_remove(place).1)
    };
    let vm = borrowed.unwrap_or_else(|| {
        Shared(RandomXVM::new(light_flags(), Some(light_cache(seed)), None).expect("RandomX cannot make a machine"))
    });
    let found = number(&vm.0.calculate_hash(&input(seed, share)).expect("RandomX hashes any input"));
    let mut idle = MACHINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Machines for an earlier key are of no more use.
    idle.retain(|(key, _)| key == seed);
    if idle.len() < MACHINES_KEPT {
        idle.push((*seed, vm));
    }
    found
}

/// Takes `number` as what RandomX makes of `share` under `seed`, without
/// checking it: for a validator reading back the shares it checked itself
/// before a restart.
pub fn remember(seed: &Hash32, share: &Share, number: u64) {
    let mut judged = JUDGED.lock().unwrap_or_else(|p| p.into_inner());
    let judged = judged.get_or_insert_with(HashMap::new);
    if judged.len() >= JUDGED_KEPT {
        judged.retain(|(other, _), _| other == seed);
    }
    judged.insert((*seed, *share), number);
}

/// A share's number if it has been judged already, or is cheap to judge:
/// whether checking it would cost nothing.
pub fn judged(math: Math, seed: &Hash32, share: &Share) -> Option<u64> {
    match math {
        Math::Blake3 => Some(blake3(seed, share)),
        Math::RandomX => JUDGED.lock().unwrap_or_else(|p| p.into_inner()).as_ref().and_then(|j| j.get(&(*seed, *share)).copied()),
    }
}

/// A share's number under `math`, as a validator judges it. RandomX
/// answers are remembered, so a share that arrives again costs nothing.
pub fn judge(math: Math, seed: &Hash32, share: &Share) -> u64 {
    match math {
        Math::Blake3 => blake3(seed, share),
        Math::RandomX => {
            let key = (*seed, *share);
            let known = || JUDGED.lock().unwrap_or_else(|p| p.into_inner()).as_ref().and_then(|j| j.get(&key)).copied();
            if let Some(known) = known() {
                return known;
            }
            // Claim it, or wait for whoever has.
            {
                let mut judging = JUDGING.lock().unwrap_or_else(|p| p.into_inner());
                while judging.get_or_insert_with(HashSet::new).contains(&key) {
                    judging = JUDGED_NOW.wait(judging).unwrap_or_else(|p| p.into_inner());
                }
                // Judged while this one waited.
                if let Some(known) = known() {
                    return known;
                }
                judging.get_or_insert_with(HashSet::new).insert(key);
            }
            // Given up however this ends, so nobody waits on it for ever.
            struct Claim((Hash32, Share));
            impl Drop for Claim {
                fn drop(&mut self) {
                    if let Some(judging) = JUDGING.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
                        judging.remove(&self.0);
                    }
                    JUDGED_NOW.notify_all();
                }
            }
            let _claim = Claim(key);
            #[cfg(test)]
            tests::HASHED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let found = randomx_light(seed, share);
            let mut held = JUDGED.lock().unwrap_or_else(|p| p.into_inner());
            let judged = held.get_or_insert_with(HashMap::new);
            // Far more than two epochs' worth means an old epoch's are in it.
            if judged.len() >= JUDGED_KEPT {
                judged.retain(|(other, _), _| other == seed);
            }
            judged.insert(key, found);
            // Remembered before the claim is given up.
            drop(held);
            found
        }
    }
}

/// How many threads a validator may give to checking many shares at once,
/// as at a close: all its cores but one, which keeps answering.
pub fn spare_cores() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1)).max(1)
}

/// Judges every share in `shares` not judged yet, on up to `threads`
/// threads at once, so that a validator holding many it has not seen, as
/// one started partway through an epoch does at the close, checks them in a
/// fraction of the time. Afterwards `judge` answers each from memory.
pub fn judge_many(math: Math, seed: &Hash32, shares: &[Share], threads: usize) {
    if math != Math::RandomX {
        return;
    }
    let todo: Vec<Share> = {
        let judged = JUDGED.lock().unwrap_or_else(|p| p.into_inner());
        let known = |share: &Share| judged.as_ref().is_some_and(|j| j.contains_key(&(*seed, *share)));
        shares.iter().filter(|share| !known(share)).copied().collect()
    };
    if todo.is_empty() {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, todo.len()) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(share) = todo.get(i) else { break };
                    judge(math, seed, share);
                }
            });
        }
    });
}

/// What a miner prepares for an epoch: nothing for BLAKE3; for RandomX the
/// full dataset if this computer can hold it, or else the light cache.
pub struct Prepared {
    math: Math,
    seed: Hash32,
    dataset: Option<Dataset>,
    cache: Option<Cache>,
    /// Whether the dataset sits in large pages, which makes RandomX faster.
    large: bool,
    /// Large pages claimed for the mining threads before the dataset took
    /// its 2 GB, each handed over as a thread starts (Windows).
    spare: std::sync::Mutex<Vec<spare::Block>>,
    /// Set when a thread's 2 MB still had to go in plain memory.
    plain_threads: std::sync::atomic::AtomicBool,
}

/// On Windows, memory that has been in use for hours is scattered, and few
/// unbroken 2 MB blocks are left for large pages: the dataset could take
/// the last of them and leave the threads' scratchpads in plain memory,
/// about 15% slower. So a block per processor thread is claimed first,
/// right after the cache (whose large pages switch on the right to lock
/// memory), and each is freed the moment a thread asks for its own.
mod spare {
    #[cfg(all(feature = "randomx", target_os = "windows"))]
    pub struct Block(*mut std::ffi::c_void);
    #[cfg(not(all(feature = "randomx", target_os = "windows")))]
    pub struct Block;

    #[cfg(all(feature = "randomx", target_os = "windows"))]
    mod win {
        use std::ffi::c_void;
        pub const MEM_COMMIT: u32 = 0x1000;
        pub const MEM_RESERVE: u32 = 0x2000;
        pub const MEM_LARGE_PAGES: u32 = 0x2000_0000;
        pub const MEM_RELEASE: u32 = 0x8000;
        pub const PAGE_READWRITE: u32 = 0x04;
        unsafe extern "system" {
            pub fn VirtualAlloc(address: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
            pub fn VirtualFree(address: *mut c_void, size: usize, kind: u32) -> i32;
            pub fn GetLargePageMinimum() -> usize;
        }
    }

    // SAFETY: the block is only ever freed, from whichever thread holds it.
    #[cfg(all(feature = "randomx", target_os = "windows"))]
    unsafe impl Send for Block {}

    #[cfg(all(feature = "randomx", target_os = "windows"))]
    impl Drop for Block {
        fn drop(&mut self) {
            // SAFETY: allocated by VirtualAlloc below, freed once.
            unsafe { win::VirtualFree(self.0, 0, win::MEM_RELEASE) };
        }
    }

    /// Up to `count` blocks of 2 MB in large pages, as many as there are.
    #[cfg(all(feature = "randomx", target_os = "windows"))]
    pub fn claim(count: usize) -> Vec<Block> {
        // SAFETY: plain Windows calls; a null result means none was given.
        let page = unsafe { win::GetLargePageMinimum() };
        if page == 0 {
            return Vec::new();
        }
        let size = (2usize << 20).div_ceil(page) * page;
        let mut blocks = Vec::new();
        for _ in 0..count {
            let address = unsafe {
                win::VirtualAlloc(std::ptr::null_mut(), size, win::MEM_COMMIT | win::MEM_RESERVE | win::MEM_LARGE_PAGES, win::PAGE_READWRITE)
            };
            if address.is_null() {
                break;
            }
            blocks.push(Block(address));
        }
        blocks
    }

    #[cfg(not(all(feature = "randomx", target_os = "windows")))]
    pub fn claim(_count: usize) -> Vec<Block> {
        Vec::new()
    }
}

/// Flags for mining machines and their memory: large pages first where the
/// system can give them (Windows with the "Lock pages in memory" right,
/// Linux with huge pages set aside), plain memory if not.
#[cfg(feature = "randomx")]
fn mining_flags(large: bool) -> RandomXFlag {
    let flags = RandomXFlag::get_recommended_flags();
    if large { flags | RandomXFlag::FLAG_LARGE_PAGES } else { flags }
}

/// Whether the 2 GB dataset fits. Computers say so by failing to allocate
/// it; Android hands the memory out anyway and then closes the app when
/// it runs short, so there it must be free beforehand: the dataset's 2,080
/// MB plus a little over 300 MB to spare.
#[cfg(feature = "randomx")]
fn room_for_dataset() -> bool {
    #[cfg(target_os = "android")]
    {
        let free_kb = std::fs::read_to_string("/proc/meminfo").ok().and_then(|info| {
            info.lines().find(|l| l.starts_with("MemAvailable:"))?.split_whitespace().nth(1)?.parse::<u64>().ok()
        });
        return free_kb.is_some_and(|kb| kb >= 2_400 * 1024);
    }
    #[cfg(not(target_os = "android"))]
    true
}

/// Whether to try large pages at all: Macs cannot use them for RandomX.
#[cfg(feature = "randomx")]
const TRY_LARGE: bool = cfg!(any(target_os = "windows", target_os = "linux"));

impl Prepared {
    /// Makes ready to mine against `seed`. For RandomX this takes a few
    /// seconds to a minute and 2 GB of memory; with less memory it falls
    /// back to light mode, which is several times slower.
    pub fn for_mining(math: Math, seed: &Hash32) -> Prepared {
        #[cfg(feature = "randomx")]
        return Prepared::prepare(math, seed, TRY_LARGE);
        #[cfg(not(feature = "randomx"))]
        Prepared::prepare(math, seed, false)
    }

    /// `for_mining`, trying large pages first only if `try_large`.
    fn prepare(math: Math, seed: &Hash32, try_large: bool) -> Prepared {
        Self::prepare_with(math, seed, try_large, 1, &|_| {})
    }

    /// The miner may place first touches on distinct CPUs within a socket.
    #[cfg(all(target_os = "linux", feature = "randomx"))]
    pub fn for_socket(seed: &Hash32, workers: usize, setup: &(dyn Fn(usize) + Sync)) -> Prepared {
        Self::prepare_with(Math::RandomX, seed, TRY_LARGE, workers, setup)
    }

    fn prepare_with(math: Math, seed: &Hash32, try_large: bool, workers: usize, setup: &(dyn Fn(usize) + Sync)) -> Prepared {
        let _ = (try_large, workers, setup);
        #[allow(unused_mut)]
        let (mut dataset, mut cache, mut large) = (None, None, false);
        #[allow(unused_mut)]
        let mut spare: Vec<spare::Block> = Vec::new();
        #[cfg(not(feature = "randomx"))]
        if math == Math::RandomX {
            no_randomx();
        }
        #[cfg(feature = "randomx")]
        if math == Math::RandomX {
            let cache_in = |large| RandomXCache::new(mining_flags(large), seed.as_bytes()).ok();
            let made = try_large
                .then(|| cache_in(true))
                .flatten()
                .or_else(|| cache_in(false))
                .expect("RandomX cannot allocate its 256 MB cache");
            if try_large {
                spare = spare::claim(std::thread::available_parallelism().map_or(8, |n| n.get()));
            }
            let build = |large| {
                let flags = mining_flags(large) | RandomXFlag::FLAG_FULL_MEM;
                #[cfg(target_os = "linux")]
                if workers > 1 {
                    return RandomXDataset::new_parallel(flags, made.clone(), workers, setup);
                }
                RandomXDataset::new(flags, made.clone(), 0)
            };
            let in_large = || build(true).ok();
            let mut full_large = if try_large { in_large() } else { None };
            // The blocks set aside may be what the dataset lacked: it comes
            // first, so give them back and try again.
            if try_large && full_large.is_none() && !spare.is_empty() {
                spare.clear();
                full_large = in_large();
            }
            if let Some(full) = full_large {
                dataset = Some(Shared(full));
                large = true;
            } else if !room_for_dataset() {
                cache = Some(Shared(made));
            } else {
                match build(false) {
                    Ok(full) => dataset = Some(Shared(full)),
                    Err(_) => cache = Some(Shared(made)),
                }
            }
        }
        if !large {
            spare.clear();
        }
        Prepared { math, seed: *seed, dataset, cache, large, spare: std::sync::Mutex::new(spare), plain_threads: Default::default() }
    }

    /// Makes ready to mine in light mode only: no 2 GB dataset, a quick
    /// start, several times slower per try. For tests and small machines.
    pub fn light_only(math: Math, seed: &Hash32) -> Prepared {
        #[cfg(feature = "randomx")]
        let cache = (math == Math::RandomX).then(|| Shared(light_cache(seed)));
        #[cfg(not(feature = "randomx"))]
        let cache = if math == Math::RandomX { no_randomx() } else { None };
        Prepared { math, seed: *seed, dataset: None, cache, large: false, spare: Default::default(), plain_threads: Default::default() }
    }

    pub fn math(&self) -> Math {
        self.math
    }

    /// Whether RandomX runs in light mode here, short of memory.
    pub fn light(&self) -> bool {
        self.math == Math::RandomX && self.dataset.is_none()
    }

    /// Whether the dataset sits in large pages: RandomX runs faster so.
    pub fn large_pages(&self) -> bool {
        self.large
    }

    /// Whether every mining thread so far also has its 2 MB in large pages.
    pub fn threads_in_large_pages(&self) -> bool {
        self.large && !self.plain_threads.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// How many tries to make between looks at whether to stop.
    pub fn batch(&self) -> u64 {
        match self.math {
            Math::Blake3 => 4096,
            Math::RandomX => RANDOMX_BATCH as u64,
        }
    }

    /// A hasher for one thread.
    pub fn hasher(&self) -> Hasher {
        #[cfg(not(feature = "randomx"))]
        let vm: Option<Machine> = match (&self.dataset, &self.cache) {
            (Some(never), _) => match *never {},
            (None, Some(never)) => match *never {},
            (None, None) => None,
        };
        #[cfg(feature = "randomx")]
        let flags = RandomXFlag::get_recommended_flags();
        #[cfg(feature = "randomx")]
        let vm = match (&self.dataset, &self.cache) {
            // Each machine's 2 MB scratchpad goes in a large page too when the
            // dataset does (much faster), and in plain memory when no large
            // page is left: RandomX then can't make the machine, which our
            // randomx-rs reports instead of crashing on the first hash.
            (Some(dataset), _) => {
                let full = flags | RandomXFlag::FLAG_FULL_MEM;
                let large = if self.large {
                    // The block claimed for this thread, freed for its machine.
                    drop(self.spare.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).pop());
                    RandomXVM::new(full | RandomXFlag::FLAG_LARGE_PAGES, None, Some(dataset.0.clone())).ok()
                } else {
                    None
                };
                if self.large && large.is_none() {
                    self.plain_threads.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                Some(large.unwrap_or_else(|| RandomXVM::new(full, None, Some(dataset.0.clone())).expect("RandomX cannot make a machine")))
            }
            (None, Some(cache)) => Some(RandomXVM::new(flags, Some(cache.0.clone()), None).expect("RandomX cannot make a machine")),
            (None, None) => None,
        };
        Hasher { seed: self.seed, vm }
    }
}

/// One mining thread's hasher.
pub struct Hasher {
    seed: Hash32,
    vm: Option<Machine>,
}

/// Keep the existing stop-check cadence when pipelining RandomX.
pub const RANDOMX_BATCH: usize = 8;

impl Hasher {
    /// Pipelined mining only. Return results in nonce order, including across wraparound.
    #[cfg(feature = "randomx")]
    pub fn randomx_batch(&mut self, first: Share, stride: u64) -> [u64; RANDOMX_BATCH] {
        let mut inputs = [input(&self.seed, &first); RANDOMX_BATCH];
        let mut nonce = first.nonce;
        for bytes in &mut inputs[1..] {
            nonce = nonce.wrapping_add(stride);
            bytes[64..].copy_from_slice(&nonce.to_le_bytes());
        }
        let mut outputs = [[0; 32]; RANDOMX_BATCH];
        self.vm.as_mut().expect("RandomX worker").hash_batch(&inputs, &mut outputs);
        outputs.map(|bytes| number(&bytes))
    }

    /// The share's number: below the target, it counts.
    pub fn number(&self, share: &Share) -> u64 {
        match &self.vm {
            None => blake3(&self.seed, share),
            #[cfg(feature = "randomx")]
            Some(vm) => number(&vm.calculate_hash(&input(&self.seed, share)).expect("RandomX hashes any input")),
            #[cfg(not(feature = "randomx"))]
            Some(never) => match *never {},
        }
    }
}

#[cfg(all(test, feature = "randomx"))]
mod tests {
    use super::*;

    /// How many shares have been worked out by RandomX in this test run.
    pub(super) static HASHED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[test]
    fn copies_of_a_share_arriving_at_once_are_worked_out_once() {
        // Its own seed, so no other test judges these shares.
        let seed = Hash32([11; 32]);
        for nonce in 0..5u64 {
            let share = Share { account: Hash32([12; 32]), nonce };
            let before = HASHED.load(std::sync::atomic::Ordering::SeqCst);
            let answers: Vec<u64> = std::thread::scope(|scope| {
                let copies: Vec<_> = (0..6).map(|_| scope.spawn(|| judge(Math::RandomX, &seed, &share))).collect();
                copies.into_iter().map(|copy| copy.join().unwrap()).collect()
            });
            assert!(answers.iter().all(|answer| *answer == answers[0]), "every copy gets the same number");
            assert!(!judging(&seed, &share), "nothing is left claimed");
            // Other tests may hash meanwhile, but not six times this one.
            let hashed = HASHED.load(std::sync::atomic::Ordering::SeqCst) - before;
            assert!(hashed < 6, "share {nonce} worked out {hashed} times");
        }
    }

    #[test]
    fn miners_and_validators_agree_on_every_share() {
        let seed = Hash32([5; 32]);
        let shares: Vec<Share> = (0..4).map(|nonce| Share { account: Hash32([9; 32]), nonce }).collect();
        let light = Prepared { math: Math::RandomX, seed, dataset: None, cache: Some(Shared(light_cache(&seed))), large: false, spare: Default::default(), plain_threads: Default::default() };
        let hasher = light.hasher();
        for share in &shares {
            let judged = judge(Math::RandomX, &seed, share);
            assert_eq!(judged, hasher.number(share), "the miner's number is the validator's");
            assert_eq!(judge(Math::RandomX, &seed, share), judged, "and the same again, remembered");
            assert_ne!(judged, blake3(&seed, share), "RandomX is not BLAKE3");
        }
        // Another seed, another key: other numbers.
        let other = Hash32([6; 32]);
        assert_ne!(judge(Math::RandomX, &other, &shares[0]), judge(Math::RandomX, &seed, &shares[0]));
        let blake = Prepared::for_mining(Math::Blake3, &seed).hasher();
        assert_eq!(blake.number(&shares[0]), blake3(&seed, &shares[0]));
    }

    /// Tries a second on every thread, with large pages and without:
    /// `cargo test -p orien-ledger --release large_pages_speed -- --ignored --nocapture`.
    #[test]
    #[ignore = "takes a minute and 2 GB, for measuring by hand"]
    fn large_pages_speed() {
        let seed = Hash32([7; 32]);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        for try_large in [true, false] {
            let ready = std::sync::Arc::new(Prepared::prepare(Math::RandomX, &seed, try_large));
            let started = std::time::Instant::now();
            let tries: u64 = std::thread::scope(|scope| {
                let workers: Vec<_> = (0..threads as u64)
                    .map(|t| {
                        let ready = ready.clone();
                        scope.spawn(move || {
                            let hasher = ready.hasher();
                            let mut n = 0;
                            while started.elapsed().as_secs() < 15 {
                                hasher.number(&Share { account: Hash32([1; 32]), nonce: t << 40 | n });
                                n += 1;
                            }
                            n
                        })
                    })
                    .collect();
                workers.into_iter().map(|w| w.join().unwrap()).sum()
            });
            let rate = tries as f64 / started.elapsed().as_secs_f64();
            println!("large pages asked {try_large}, got {}: {rate:.0} tries a second on {threads} threads", ready.large_pages());
        }
    }
}
