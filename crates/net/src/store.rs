//! A validator's files. These must survive a crash:
//!
//! - which orders it voted for, or it could vote for a conflicting one;
//! - which one-time keys it has used, or it could reuse one;
//! - the certificates it applied, from which balances are rebuilt;
//! - what it said while closing an epoch, or it could say something else.

use orien_ledger::{AccountId, Certificate, STAKE_PROOF_LEAF, SignedOrder};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::wire::MAX_FRAME;

/// Writes `bytes` to `path` by way of a temporary file, so a crash leaves
/// either the old contents or the new, never a mixture.
pub fn write_replacing(path: &Path, bytes: &[u8], durable: bool) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(bytes)?;
    if durable {
        file.sync_all()?;
    }
    drop(file);
    fs::rename(&temporary, path)?;
    if durable {
        // The rename lives in the directory, which needs its own sync to
        // survive a power cut.
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        sync_dir(parent)?;
    }
    Ok(())
}

/// Forces a directory's entries (new files, renames) to disk.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Where a validator keeps each epoch's data.
///
/// An epoch has its own folder, holding the state the epoch started from
/// and the certificates applied during it. Moving to the next epoch writes
/// the new folder first and then replaces one small file that names the
/// current epoch, so a crash leaves the validator wholly in the old epoch or
/// wholly in the new one. A restart reads only the current epoch's folder,
/// and so can never replay a payment that a checkpoint left out.
/// How many epochs' state snapshots a validator keeps, its current one
/// included.
pub const KEPT_STATES: u64 = 3;

pub struct Epochs {
    dir: PathBuf,
    current: u64,
    durable: bool,
}

impl Epochs {
    pub fn open(dir: &Path, durable: bool) -> io::Result<Epochs> {
        let current = match fs::read_to_string(dir.join("epoch")) {
            Ok(text) => text
                .trim()
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "corrupt epoch number"))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            Err(error) => return Err(error),
        };
        let epochs = Epochs { dir: dir.to_owned(), current, durable };
        fs::create_dir_all(epochs.folder(current))?;
        fs::create_dir_all(dir.join("checkpoints"))?;
        // A crash right after a switch can have left old files behind.
        epochs.prune()?;
        if durable {
            epochs.sync()?;
        }
        Ok(epochs)
    }

    pub fn current(&self) -> u64 {
        self.current
    }

    pub fn folder(&self, epoch: u64) -> PathBuf {
        Epochs::folder_in(&self.dir, epoch)
    }

    /// The folder of `epoch` under the data directory `dir`.
    pub fn folder_in(dir: &Path, epoch: u64) -> PathBuf {
        dir.join("epochs").join(epoch.to_string())
    }

    /// Where the current epoch's closing messages are recorded.
    pub fn journal(&self) -> PathBuf {
        self.folder(self.current).join("close.log")
    }

    /// Records the checkpoint that closed `epoch`, with its proof.
    pub fn save_checkpoint(&self, epoch: u64, bytes: &[u8]) -> io::Result<()> {
        write_replacing(&self.dir.join("checkpoints").join(epoch.to_string()), bytes, self.durable)
    }

    /// The checkpoint that closed `epoch`, if this validator has it.
    pub fn checkpoint(&self, epoch: u64) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.dir.join("checkpoints").join(epoch.to_string())) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Part of the state `epoch` started from: up to `max` bytes from
    /// `offset`, and the size of the whole.
    pub fn state_chunk(&self, epoch: u64, offset: u64, max: usize) -> io::Result<Option<(Vec<u8>, u64)>> {
        if epoch > self.current {
            return Ok(None);
        }
        let mut file = match File::open(self.folder(epoch).join("state")) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let total = file.metadata()?.len();
        let length = (total.saturating_sub(offset)).min(max as u64) as usize;
        let mut bytes = vec![0u8; length];
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut bytes)?;
        Ok(Some((bytes, total)))
    }

    /// The current epoch's certificate log.
    pub fn log(&self) -> PathBuf {
        self.folder(self.current).join("certs.log")
    }

    /// The current epoch's work shares, each with what checking it found,
    /// so that a restart neither forgets them nor checks them again.
    pub fn shares(&self) -> PathBuf {
        self.folder(self.current).join("shares.log")
    }

    /// The state the current epoch started from. Epoch 0 has none: it
    /// starts from the genesis file.
    pub fn snapshot(&self) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.folder(self.current).join("state")) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound && self.current == 0 => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Starts the next epoch from `snapshot`, with an empty certificate log.
    pub fn advance(&mut self, snapshot: &[u8]) -> io::Result<()> {
        self.advance_to(self.current + 1, snapshot)
    }

    /// Moves to epoch `next`, later than the current one, starting from
    /// `snapshot`. One step, however many epochs it skips: the epoch number
    /// is written last, so a crash leaves the old epoch in place.
    pub fn advance_to(&mut self, next: u64, snapshot: &[u8]) -> io::Result<()> {
        assert!(next > self.current, "epochs only move forward");
        let folder = self.folder(next);
        // A crash during an earlier attempt can have left this folder behind.
        match fs::remove_dir_all(&folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        fs::create_dir_all(&folder)?;
        write_replacing(&folder.join("state"), snapshot, self.durable)?;
        if self.durable {
            sync_dir(&self.dir.join("epochs"))?;
        }
        // The one step that commits the change.
        write_replacing(&self.dir.join("epoch"), next.to_string().as_bytes(), self.durable)?;
        self.current = next;
        self.prune()
    }

    /// Deletes what earlier epochs no longer need: their payment logs,
    /// closing journals and sync cursors. Once a validator has moved on,
    /// nothing reads them again: other validators only ever ask about the
    /// current epoch, and a restart replays only the current epoch's files.
    /// The state snapshots of the last `KEPT_STATES` epochs stay, for
    /// validators a step or two behind; one further behind catches up by
    /// the checkpoints and the latest state instead.
    fn prune(&self) -> io::Result<()> {
        let entries = match fs::read_dir(self.dir.join("epochs")) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let folder = entry?.path();
            let Some(epoch) = folder.file_name().and_then(|name| name.to_str()?.parse::<u64>().ok()) else {
                continue;
            };
            if epoch >= self.current {
                continue;
            }
            if epoch + KEPT_STATES <= self.current {
                fs::remove_dir_all(&folder)?;
                continue;
            }
            for file in fs::read_dir(&folder)? {
                let path = file?.path();
                if path.file_name().is_some_and(|name| name != "state") {
                    fs::remove_file(&path)?;
                }
            }
        }
        Ok(())
    }

    /// Forces the folders themselves to disk, so that files created in them
    /// survive a power cut.
    pub fn sync(&self) -> io::Result<()> {
        sync_dir(&self.folder(self.current))?;
        sync_dir(&self.dir.join("epochs"))?;
        sync_dir(&self.dir)
    }
}

/// Append-only log of applied certificates, in the order they were applied.
pub struct CertLog {
    file: File,
    /// Offset and length of each certificate's bytes.
    entries: Vec<(u64, u32)>,
    by_payment: HashMap<(AccountId, u64), u32>,
    end: u64,
}

impl CertLog {
    /// Opens the log, calling `replay` for every certificate in it.
    pub fn open(path: &Path, mut replay: impl FnMut(&Certificate)) -> io::Result<CertLog> {
        let file = OpenOptions::new().read(true).append(true).create(true).open(path)?;
        let mut entries = Vec::new();
        let mut by_payment = HashMap::new();
        let mut end = 0u64;
        let mut reader = BufReader::new(&file);
        loop {
            let mut length = [0u8; 4];
            if reader.read_exact(&mut length).is_err() {
                break;
            }
            let length = u32::from_le_bytes(length);
            if length as usize > MAX_FRAME {
                break;
            }
            let mut bytes = vec![0u8; length as usize];
            if reader.read_exact(&mut bytes).is_err() {
                break;
            }
            let Ok(certificate) = borsh::from_slice::<Certificate>(&bytes) else { break };
            by_payment.insert((certificate.order.from, certificate.order.seq), entries.len() as u32);
            entries.push((end + 4, length));
            end += 4 + length as u64;
            replay(&certificate);
        }
        drop(reader);
        // A crash mid-write can leave a partial record at the end. Drop it.
        if file.metadata()?.len() != end {
            file.set_len(end)?;
        }
        Ok(CertLog { file, entries, by_payment, end })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn append(&mut self, certificate: &Certificate) -> io::Result<()> {
        let bytes = borsh::to_vec(certificate)?;
        let mut record = Vec::with_capacity(4 + bytes.len());
        record.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        record.extend_from_slice(&bytes);
        self.file.write_all(&record)?;
        let key = (certificate.order.from, certificate.order.seq);
        self.by_payment.insert(key, self.entries.len() as u32);
        self.entries.push((self.end + 4, bytes.len() as u32));
        self.end += record.len() as u64;
        Ok(())
    }

    pub fn get(&mut self, index: usize) -> io::Result<Option<Certificate>> {
        let Some(&(offset, length)) = self.entries.get(index) else { return Ok(None) };
        let mut bytes = vec![0u8; length as usize];
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(&mut bytes)?;
        borsh::from_slice(&bytes).map(Some)
    }

    pub fn find(&mut self, account: &AccountId, seq: u64) -> io::Result<Option<Certificate>> {
        match self.by_payment.get(&(*account, seq)) {
            Some(&index) => self.get(index as usize),
            None => Ok(None),
        }
    }

    pub fn sync(&self) -> io::Result<()> {
        self.file.sync_data()
    }
}

/// An append-only file of records, read back in order when it is opened.
/// A validator writes here what it hears and says while closing an epoch,
/// so that after a restart it is exactly where it was.
pub struct Journal {
    file: File,
    durable: bool,
}

impl Journal {
    /// Opens the journal and returns the records already in it.
    pub fn open(path: &Path, durable: bool) -> io::Result<(Journal, Vec<Vec<u8>>)> {
        let mut records = Vec::new();
        let mut end = 0usize;
        match fs::read(path) {
            Ok(bytes) => {
                while let Some((length, after)) = bytes[end..].split_first_chunk::<4>() {
                    let length = u32::from_le_bytes(*length) as usize;
                    if length > MAX_FRAME || length > after.len() {
                        break;
                    }
                    records.push(after[..length].to_vec());
                    end += 4 + length;
                }
                // A crash mid-write can leave a partial record at the end.
                if end != bytes.len() {
                    write_replacing(path, &bytes[..end], durable)?;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let file = OpenOptions::new().append(true).create(true).open(path)?;
        Ok((Journal { file, durable }, records))
    }

    pub fn append(&mut self, record: &[u8]) -> io::Result<()> {
        let mut bytes = Vec::with_capacity(4 + record.len());
        bytes.extend_from_slice(&(record.len() as u32).to_le_bytes());
        bytes.extend_from_slice(record);
        self.file.write_all(&bytes)
    }

    /// Returns once everything appended so far is on disk.
    pub fn sync(&self) -> io::Result<()> {
        if self.durable { self.file.sync_data() } else { Ok(()) }
    }
}

/// The orders this validator has voted for, signatures included.
///
/// A record is the vote's promise: once it is on disk, the validator will
/// never vote for a different order under the same payment number. The
/// whole signed order is kept, not just its digest, so that any copy of the
/// owner's wallet can fetch it and finish the payment.
pub struct OrderLog {
    file: File,
}

/// No signed order comes near this size. A longer record is damage.
const MAX_ORDER: usize = 1 << 16;

impl OrderLog {
    /// Opens the log, calling `live` for every order in it. An order for
    /// which it returns false is dropped from the file: its payment number
    /// is final, so nothing will ever ask about it again. The log therefore
    /// holds only what the next restart still needs.
    pub fn open(
        path: &Path,
        durable: bool,
        mut live: impl FnMut(&SignedOrder) -> bool,
    ) -> io::Result<OrderLog> {
        let mut kept = Vec::new();
        let mut rewrite = false;
        match fs::read(path) {
            Ok(bytes) => {
                let mut rest = &bytes[..];
                while !rest.is_empty() {
                    // Each record is a length and then that many bytes. A
                    // crash mid-write can leave a partial one at the end.
                    let record = rest.split_first_chunk::<4>().and_then(|(length, after)| {
                        let length = u32::from_le_bytes(*length) as usize;
                        (length <= MAX_ORDER && length <= after.len()).then(|| after.split_at(length))
                    });
                    let Some((record, after)) = record else {
                        rewrite = true;
                        break;
                    };
                    let Ok(order) = borsh::from_slice::<SignedOrder>(record) else {
                        rewrite = true;
                        break;
                    };
                    if live(&order) {
                        kept.extend_from_slice(&rest[..4 + record.len()]);
                    } else {
                        rewrite = true;
                    }
                    rest = after;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        if rewrite {
            write_replacing(path, &kept, durable)?;
        }
        let file = OpenOptions::new().append(true).create(true).open(path)?;
        Ok(OrderLog { file })
    }

    /// Records orders. With `durable`, returns only once they are on disk.
    pub fn append(&mut self, orders: &[&SignedOrder], durable: bool) -> io::Result<()> {
        if orders.is_empty() {
            return Ok(());
        }
        let mut bytes = Vec::new();
        for order in orders {
            let record = borsh::to_vec(order)?;
            bytes.extend_from_slice(&(record.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&record);
        }
        self.file.write_all(&bytes)?;
        if durable {
            self.file.sync_data()?;
        }
        Ok(())
    }
}

/// Hands out one-time key numbers, never the same one twice.
///
/// Numbers are reserved on disk in blocks before any of them is used. After
/// a crash the validator resumes from the end of the reserved block, wasting
/// a few keys instead of risking a repeat.
///
/// The last keys of a tree are never handed out here: they are kept for the
/// one signature with which a validator whose records are old names a new key
/// tree (see `kept_for_recovery`).
pub struct LeafCounter {
    path: PathBuf,
    next: u32,
    reserved: u32,
    capacity: u32,
    /// The first number that is not handed out.
    limit: u32,
    durable: bool,
}

/// How many keys at the end of a tree with this many are kept for recovery:
/// an eighth of them. A tree too small to spare any keeps none.
pub fn kept_for_recovery(capacity: u32) -> u32 {
    if capacity >= 256 { capacity / 8 } else { 0 }
}

/// How many of the kept keys each epoch has.
fn kept_for_each_epoch(capacity: u32) -> u32 {
    1 << (kept_for_recovery(capacity).max(1).ilog2() / 2)
}

/// For how many epochs in a row a validator has recovery keys, before a
/// number could come round again: 128 with a height 16 tree.
pub fn recovery_epochs(capacity: u32) -> u64 {
    (kept_for_recovery(capacity) / kept_for_each_epoch(capacity)) as u64
}

/// The key a validator that lost count signs its one recovering statement of
/// `epoch` with, out of those kept for it.
///
/// The kept keys are shared out over `recovery_epochs`, so the number follows
/// from the epoch and needs no counter, which is the very thing such a
/// validator has lost. A recovery takes one epoch when all goes well.
/// `chance` picks among the epoch's own keys: should two copies ever recover
/// in the same epoch, they are unlikely to pick the same one.
pub fn recovery_leaf(capacity: u32, epoch: u64, chance: u32) -> Option<u32> {
    let (kept, each) = (kept_for_recovery(capacity), kept_for_each_epoch(capacity));
    let turn = epoch.checked_rem(recovery_epochs(capacity))? as u32;
    Some(capacity - kept + turn * each + chance % each)
}

impl LeafCounter {
    /// How many numbers are reserved on disk at a time. A restart skips to
    /// the end of the reserved block, so a small tree reserves fewer.
    fn block(&self) -> u32 {
        (self.capacity / 64).clamp(1, 64)
    }

    pub fn open(path: PathBuf, capacity: u32, durable: bool) -> io::Result<LeafCounter> {
        let reserved = match fs::read(&path) {
            Ok(bytes) => {
                let bytes: [u8; 4] = bytes
                    .try_into()
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "corrupt key counter"))?;
                u32::from_le_bytes(bytes)
            }
            // A new key tree starts after the key kept for stake proofs.
            Err(error) if error.kind() == io::ErrorKind::NotFound => STAKE_PROOF_LEAF + 1,
            Err(error) => return Err(error),
        };
        // A counter already past the limit was kept by a release that had
        // none. It carries on to the end, and those keys are not free.
        let limit = capacity - kept_for_recovery(capacity);
        let limit = if reserved > limit { capacity } else { limit };
        Ok(LeafCounter { path, next: reserved, reserved, capacity, limit, durable })
    }

    /// Every number handed out so far is below this one, on disk too.
    pub fn reserved(&self) -> u32 {
        self.reserved
    }

    /// The first of the keys kept for recovery, if this counter never went
    /// into them.
    pub fn first_kept(&self) -> Option<u32> {
        (self.limit < self.capacity).then_some(self.limit)
    }

    /// The next unused key number, or `None` when the key tree is used up.
    pub fn take(&mut self) -> io::Result<Option<u32>> {
        self.take_leaving(0)
    }

    /// The next unused key number, unless taking it would leave fewer than
    /// `reserve` keys. Ordinary work stops short of the end of the tree so
    /// that the keys a validator needs to close an epoch are always there.
    pub fn take_leaving(&mut self, reserve: u32) -> io::Result<Option<u32>> {
        if self.next.saturating_add(reserve) >= self.limit {
            return Ok(None);
        }
        if self.next >= self.reserved {
            let reserved = self.next.saturating_add(self.block()).min(self.limit);
            write_replacing(&self.path, &reserved.to_le_bytes(), self.durable)?;
            self.reserved = reserved;
        }
        let leaf = self.next;
        self.next += 1;
        Ok(Some(leaf))
    }

    pub fn used(&self) -> u32 {
        self.next.min(self.capacity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orien_crypto::keytree::KeyTree;
    use orien_crypto::{Hash32, ots};
    use orien_ledger::{Kind, Order, Signature};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orien-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn key_numbers_never_repeat_across_restarts() {
        let dir = scratch("leaf");
        let path = dir.join("leaf");
        let mut seen = std::collections::HashSet::new();
        for _ in 0..5 {
            let mut counter = LeafCounter::open(path.clone(), 1000, false).unwrap();
            for _ in 0..10 {
                assert!(seen.insert(counter.take().unwrap().unwrap()));
            }
            // Dropped without any shutdown step, as in a crash.
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_reserve_of_keys_is_held_back() {
        let dir = scratch("leaf-reserve");
        let mut counter = LeafCounter::open(dir.join("leaf"), 5, false).unwrap();
        // Key 0 is kept for stake proofs.
        assert_eq!(counter.take_leaving(2).unwrap(), Some(1));
        assert_eq!(counter.take_leaving(2).unwrap(), Some(2));
        assert_eq!(counter.take_leaving(2).unwrap(), None, "the last two are held back");
        assert_eq!(counter.used(), 3);
        // Work that the reserve exists for can still draw on it.
        assert_eq!(counter.take().unwrap(), Some(3));
        assert_eq!(counter.take().unwrap(), Some(4));
        assert_eq!(counter.take().unwrap(), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_epoch_change_survives_a_restart() {
        let dir = scratch("epochs");
        let mut epochs = Epochs::open(&dir, false).unwrap();
        assert_eq!(epochs.current(), 0);
        assert_eq!(epochs.snapshot().unwrap(), None, "epoch 0 starts from the genesis file");
        let first_log = epochs.log();
        fs::write(&first_log, b"certificates of epoch 0").unwrap();

        epochs.advance(b"state after epoch 0").unwrap();
        for epochs in [epochs, Epochs::open(&dir, false).unwrap()] {
            assert_eq!(epochs.current(), 1);
            assert_eq!(epochs.snapshot().unwrap().as_deref(), Some(&b"state after epoch 0"[..]));
            assert_ne!(epochs.log(), first_log);
            assert!(!epochs.log().exists(), "the new epoch starts with no certificates");
        }
        // The old epoch's log is gone: nothing reads it once the switch is
        // made.
        assert!(!first_log.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_half_made_epoch_is_ignored() {
        let dir = scratch("epochs-half");
        Epochs::open(&dir, false).unwrap();
        // A crash after the next folder was written but before the switch.
        fs::create_dir_all(dir.join("epochs/1")).unwrap();
        fs::write(dir.join("epochs/1/state"), b"never committed").unwrap();
        fs::write(dir.join("epochs/1/certs.log"), b"stray").unwrap();

        let mut epochs = Epochs::open(&dir, false).unwrap();
        assert_eq!(epochs.current(), 0);
        assert_eq!(epochs.snapshot().unwrap(), None);
        // Doing it again properly replaces what was left behind.
        epochs.advance(b"committed").unwrap();
        assert_eq!(epochs.snapshot().unwrap().as_deref(), Some(&b"committed"[..]));
        assert!(!epochs.log().exists());
        // An epoch past the first cannot start without its snapshot.
        fs::remove_file(dir.join("epochs/1/state")).unwrap();
        assert!(Epochs::open(&dir, false).unwrap().snapshot().is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_journal_reads_back_what_was_written_and_drops_a_torn_tail() {
        let dir = scratch("journal");
        let path = dir.join("close.log");
        let (mut journal, records) = Journal::open(&path, false).unwrap();
        assert!(records.is_empty());
        journal.append(b"first").unwrap();
        journal.append(b"").unwrap();
        journal.append(b"third record").unwrap();
        journal.sync().unwrap();
        drop(journal);
        // A crash partway through a fourth record.
        OpenOptions::new().append(true).open(&path).unwrap().write_all(&[40, 0, 0, 0, 1, 2, 3]).unwrap();

        let (mut journal, records) = Journal::open(&path, false).unwrap();
        assert_eq!(records, vec![b"first".to_vec(), Vec::new(), b"third record".to_vec()]);
        // Writing carries on cleanly after the torn record was cut off.
        journal.append(b"fourth").unwrap();
        let (_, records) = Journal::open(&path, false).unwrap();
        assert_eq!(records.len(), 4);
        assert_eq!(records[3], b"fourth");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn key_numbers_stop_at_capacity() {
        let dir = scratch("leaf-cap");
        let mut counter = LeafCounter::open(dir.join("leaf"), 3, false).unwrap();
        assert_eq!(counter.take().unwrap(), Some(1));
        assert_eq!(counter.take().unwrap(), Some(2));
        assert_eq!(counter.take().unwrap(), None);
        let mut reopened = LeafCounter::open(dir.join("leaf"), 3, false).unwrap();
        assert_eq!(reopened.take().unwrap(), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_keys_kept_for_recovery_are_never_handed_out() {
        let dir = scratch("leaf-kept");
        let mut counter = LeafCounter::open(dir.join("leaf"), 512, false).unwrap();
        assert_eq!(counter.first_kept(), Some(448));
        let mut last = 0;
        while let Some(leaf) = counter.take().unwrap() {
            last = leaf;
        }
        assert_eq!((last, counter.reserved()), (447, 448));
        assert_eq!(LeafCounter::open(dir.join("leaf"), 512, false).unwrap().take().unwrap(), None);
        // A counter that an older release took further goes on to the end,
        // and says that none are kept.
        fs::write(dir.join("old"), 449u32.to_le_bytes()).unwrap();
        let mut old = LeafCounter::open(dir.join("old"), 512, false).unwrap();
        assert_eq!((old.take().unwrap(), old.first_kept()), (Some(449), None));
        // A tree too small to spare any keeps none.
        assert_eq!(LeafCounter::open(dir.join("small"), 16, false).unwrap().first_kept(), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn each_epoch_has_recovery_keys_of_its_own() {
        assert_eq!(recovery_leaf(128, 7, 0), None);
        for (capacity, epochs) in [(256, 8), (512, 8), (1 << 16, 128), (1 << 20, 512)] {
            assert_eq!(recovery_epochs(capacity), epochs);
            let first = capacity - kept_for_recovery(capacity);
            let mut seen = std::collections::HashMap::new();
            for epoch in 1_000..1_000 + epochs {
                for chance in 0..2_000 {
                    let leaf = recovery_leaf(capacity, epoch, chance).unwrap();
                    assert!((first..capacity).contains(&leaf));
                    assert_eq!(*seen.entry(leaf).or_insert(epoch), epoch, "key {leaf} belongs to two epochs");
                }
            }
        }
    }

    /// An order signed with an ordinary key when `n` is odd, and with a
    /// spare key when it is even, so that records differ in length.
    fn signed_order(n: u8) -> SignedOrder {
        let order = Order {
            kind: Kind::Payment,
            from: Hash32([n; 32]),
            seq: n as u64,
            to: Hash32([n + 1; 32]),
            amount: 5,
            max_fee: 0,
            next_key: Hash32([n + 2; 32]),
            spare: Hash32([n + 3; 32]),
        };
        let signature = match n % 2 {
            1 => Signature::Key(ots::SecretKey::from_seed([n; 32]).sign(b"any message")),
            _ => Signature::Spare(KeyTree::generate([n; 32], 4).sign_with_leaf(3, b"any message")),
        };
        SignedOrder { signature, order }
    }

    fn record(order: &SignedOrder) -> u64 {
        4 + borsh::to_vec(order).unwrap().len() as u64
    }

    fn replay(path: &Path, mut live: impl FnMut(&SignedOrder) -> bool) -> (OrderLog, Vec<SignedOrder>) {
        let mut seen = Vec::new();
        let log = OrderLog::open(path, false, |order| {
            seen.push(order.clone());
            live(order)
        })
        .unwrap();
        (log, seen)
    }

    #[test]
    fn order_log_survives_a_torn_write() {
        let dir = scratch("orders");
        let path = dir.join("orders.log");
        let (a, b) = (signed_order(1), signed_order(4));
        assert_ne!(record(&a), record(&b), "records are not all one length");
        let (mut log, seen) = replay(&path, |_| true);
        assert!(seen.is_empty());
        log.append(&[&a, &b], false).unwrap();
        // Simulate a crash partway through a third record.
        OpenOptions::new().append(true).open(&path).unwrap().write_all(&[9u8; 20]).unwrap();

        let (mut log, seen) = replay(&path, |_| true);
        assert_eq!(seen, vec![a.clone(), b.clone()]);
        assert_eq!(fs::metadata(&path).unwrap().len(), record(&a) + record(&b));
        // Appending still works after the tail was cut off.
        let c = signed_order(5);
        log.append(&[&c], false).unwrap();
        assert_eq!(replay(&path, |_| true).1, vec![a, b, c]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn order_log_drops_orders_that_are_final() {
        let dir = scratch("orders-final");
        let path = dir.join("orders.log");
        let (a, b, c) = (signed_order(1), signed_order(4), signed_order(5));
        replay(&path, |_| true).0.append(&[&a, &b, &c], false).unwrap();

        // On the next start, payments 1 and 5 turn out to be final.
        let (mut log, seen) = replay(&path, |order| order.order.seq == 4);
        assert_eq!(seen.len(), 3);
        assert_eq!(fs::metadata(&path).unwrap().len(), record(&b));
        let d = signed_order(7);
        log.append(&[&d], false).unwrap();
        assert_eq!(replay(&path, |_| true).1, vec![b, d]);
        let _ = fs::remove_dir_all(dir);
    }
}
