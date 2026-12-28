# When validators go down

Status: **on from epoch 779** (orien 1.11.4), which begins on 17
December 2026 at about 08:30 UTC. The rules below apply from the epoch
named by `LIVE_RESILIENCE_FROM` in `crates/ledger/src/work.rs`. Test networks name it with
`orien devnet init --resilience-from N`. The code is
`crates/ledger/src/attendance.rs`.

## In plain words

A checkpoint needs statements from validators holding more than two thirds
of the vote. A validator that has gone away still counts in the total. Each
one that goes leaves less room for the next, and once more than a third of
the vote is gone at the same time, no checkpoint can be made at all.

Before these rules, the four launch seats held about 22.6% each. One seat
down left the network running at 77%. A second seat down left 55%, and the
network stopped.

With these rules:

1. **A validator that stops signing leaves the vote.** If its statement is
   missing from 6 checkpoints in a row, it keeps its place in the list but
   its weight drops to 1, which counts for nothing. Once its statement is in
   6 checkpoints in a row again, its weight comes back. So after one seat
   has been down for 6 hours, the other three seats and the outside
   validators are the whole vote, and a second seat going down leaves 71%.
   The network goes on.
2. **No outside validator holds more than 12.5% of the vote** (an eighth),
   or an equal share when fewer than eight validators carry the vote and
   no seat is left to make up the rest. The part above 12.5% is cut, which
   raises everyone else's share in proportion. Pay goes by the same cut
   weight, as with the 20x limit on coins behind a validator. The launch
   seats are not cut while they sit (see "Why not cap the seats" below).
3. **The launch seats stay until others have proven themselves.** As
   before, they also wait until real stake reaches what they weighed at
   launch (3 million). Now they also wait until at least **10 staked
   validators** have each signed at least **22 of every 24** checkpoints
   for **720 checkpoints running** (30 days). Until then no seat weighs
   less than 12.5%, so the four together hold at least half. That is enough
   to stop any checkpoint they do not agree to, and not enough to make one
   alone.

Today's weights do not change at all: nobody is over 12.5%, and the seats
are well above it. Rules 2 and 3 only matter once outside stake grows.

## What counts as signing

A validator has signed a checkpoint when its statement is one of those
the checkpoint was built from (`Checkpoint::merged`). That is already what
decides pay ("No work, no pay" in `docs/delegation.md`). A statement is
missing when:

- the validator made none: it was down, stuck, or on a release that no
  longer agrees with the others, or
- the validator proposing the checkpoint could not reach it at the address
  its stake names, and enough others were there to close without it. Each
  validator checks this for itself. No central server decides it. A
  validator that more than a third of the vote cannot reach is in no
  checkpoint. One validator alone cannot drop another.

Launch seats are never left out because nobody could reach them. A seat
leaves the vote only if it really made no statement.

Everything is worked out from the checkpoints, so every validator gets the
same answer. The record of who signed is kept in the state (`Attendance`,
one more leaf of the state root, after everything that was there before).
A state with no records, which is every state before the switch, has the
root and the snapshot it always had.

## Why not cap the seats

With four seats and two outside validators, a 12.5% cap is impossible to
meet for all six. The fallback, an equal share (1 in 6, about 16.7%),
would cut each seat to 16.7% and spread the rest over the two outside
validators. They would end up with about a third of the vote between
them. If both went down, the network would stop. So the cap applies to
outside validators only while the seats sit, and to everyone once the
seats have left. By then rule 3 guarantees at least 10 steady validators.

## Upgrading

The switch is an epoch number, like `LIVE_DELEGATION_FROM`. Set it about
three hours after the release goes out, so that the launch seats and the
Market server (which reads state snapshots) run the release before it
starts. Before that epoch, the new release behaves exactly as the old one:
same checkpoints, same state roots, same snapshots
(`before_its_epoch_nothing_changes` in `crates/ledger/tests/resilience.rs`).

**A validator that never upgrades** stops agreeing at the first checkpoint
after the switch, because that checkpoint's state root holds the first
attendance record. It refuses that checkpoint ("a decided checkpoint fails
this validator's check") and stops following. An older release cannot even
read the states the others offer it from then on. That validator:

- **cannot stall the network.** The upgraded validators hold well over two
  thirds without it. Validator 6 holds a few percent.
- **cannot split the network.** It would need two thirds of the vote to
  make a checkpoint of its own.
- earns nothing, and after 6 checkpoints it has left the vote.
- catches up by itself once its operator installs the new release:
  validators that fall behind take the state the network agreed on.

Validators update themselves unless their operator turned that off
(`--no-auto-update`).

From orien 1.12.0, once its rules are on, a validator on an older release
no longer waits out those 6 checkpoints: a release that changes the rules
announces its epoch ahead, and validators still behind leave the vote at
the checkpoint before it. See `docs/upgrades.md`.

Proved by `a_validator_on_the_old_rules_cannot_stall_or_split_the_network`
and `seats_that_go_down_leave_the_vote_and_the_network_survives_the_next`
in `crates/net/tests/devnet.rs`. `deploy/rehearse-resilience.sh` runs the
same scenario with the released program from before this change: it builds
that program and the new one, starts six real validators on this machine,
and kills them one by one.

## A validator put back from a backup

A validator signs with one-time keys that it takes in order. Which ones it
has used, and what it has voted for, is written down in its data folder and
nowhere else. Three things bring back an older record, or none: a server
put back from a backup, a data folder copied before its validator had
stopped, and a key file started with an empty folder. A validator that
trusted such a record would use the same keys again and forget its votes,
and reusing a key costs part of the stake, or a launch seat its place.

So from the release after 1.13.4, a validator does not go by its own record
alone:

1. **It asks before it signs.** Each time it starts, it asks the other
   validators what they have seen from it, and signs nothing until it
   knows. That takes a second or two, and ten seconds or more while one of
   them is down.
2. **If its record is complete, it carries on.** A restart, an update or a
   few days away change nothing.
3. **If the others have seen signatures that its record lacks, it signs
   nothing for the rest of that epoch.** In the next epoch it announces a
   brand-new key, and once a checkpoint takes that key it votes again. This
   normally takes less than two hours, and nobody has to do anything. Its
   stake, its commission and the coins behind it stay as they are, and a
   launch seat keeps its seat. It misses the pay of about one checkpoint.
   The others must be able to reach it at its usual address for this, as for
   any checkpoint. A restart in the meantime does not start the wait again.

It goes on asking for as long as it runs.

### When it cannot recover by itself

A new key counts only if it is announced with a key the network still
lists. A backup from before the validator last renewed its key does not
hold that one. The validator then signs nothing at all, however long it
runs, and says so in its log and in `orien validator health`.

The same goes for one that the others cannot reach at the address the
network lists. They leave its announcement out of the checkpoint, and it
says so and tries again every epoch, for about five days. Open its port or
bring it back to that address, and it recovers. After five days it stops
trying, as the keys kept for this must not be used twice, and needs a new
key as well.

A staked validator gets a new key from its operator, without unstaking:

1. Stop the validator, and put its data folder aside: `mv data old-data`.
   The new key must not be started on the old folder: a `current.key` in it
   is used in place of the key file given.
2. Make a new key: `orien keygen new.key`
3. Start the validator with that key. It makes a new, empty data folder:
   `orien node -k new.key -d data --listen 0.0.0.0:7100`
4. From the wallet that staked, stake a little more and name the new key:
   `orien stake --amount 1 --validator-key new.key --address HOST:7100`

A stake order names the validator for all of the account's stake, not only
for the coins it adds. So any amount will do, and the address can stay the
same. At the next checkpoint the new key takes the old one's place, with
the whole stake, the commission and the coins others have behind it.

That also settles it for the old server. From that checkpoint on its key is
not in the list, so nothing it signs counts, whoever starts it again. If it
comes back before, it announces no key of its own once the stake names
another. After the checkpoint, look for the new address in `orien status`.
If it is not there, send the same stake order once more.

A launch seat is named in the genesis file and not by a stake, so it has no
such way back: see "A seat that cannot come back" below.

### What this does not cover

- **An older release.** Only a copy that already runs this release asks
  first. A backup of a whole server holds the program too, so one made
  before the update brings the old program back, and starts it.
- **Too few answers.** The validators that answer must hold, together with
  the one asking, more than two thirds of the vote. Until they do, it signs
  nothing. No checkpoint can be made without them anyway.
- **More than a third of the vote put back at once.** The network then
  stops, as if those validators were gone: see "When the network stops
  anyway" below.
- **Two copies running at the same time.** That is still forbidden, and
  still puts the stake at risk.
- **A machine resumed from a memory snapshot.** Its validator does not
  start, it carries on in the middle of its work. It notices only once it
  hears from the others, and may have signed something by then. Never
  resume a validator from one.

## When the network stops anyway

The network stops when validators holding more than a third of the vote
go down at the same time, before the rules above have taken any of them
out of the vote. Payments pause. Nothing is lost: every payment a wallet
holds a receipt for is in the logs of validators that are still up, and
no checkpoint can be made without more than two thirds, so nothing can
fork. Nobody holds a master key that can make one. What follows is the
plan.

### 1. Bring them back (almost always enough)

The network starts again **by itself** as soon as validators holding more
than two thirds are back. Each validator writes its closing statement and
votes to disk before sending them (`docs/epochs.md`), so a restarted
validator carries on with the close it left.

That holds for a validator started on its own data folder, as it left it.
**One put back from a backup is not back yet.** It signs nothing before the
next epoch, and an epoch cannot end while more than a third of the vote is
silent. So when that much of the vote was put back at once, waiting does not
help. Stop the restored copies, put the original data folders in place of
the restored ones, and start again. The copies have signed nothing if they
ran a release that asks first, so the originals are still complete. This is
why the old disks must be kept until the network runs again. If the
originals are gone, this is case 3.

For each launch seat that is down:

1. Check that the server answers: `ssh root@<seat server>`.
2. `systemctl status orien-validator@N`, then
   `journalctl -u orien-validator@N -n 200` to see why it stopped.
3. `systemctl restart orien-validator@N`. The watchdog
   (`orien-watchdog@N.timer`) already restarts a validator that has not
   answered for ten minutes.
4. Check that it answers from outside: `orien ping vN.orien.network:710N`.
5. Watch `orien status` until the epoch moves.

**Never run two copies of one validator key.** Moving a seat to a new
server means stopping the old copy first. Two copies sign different things
with one key, which gets the key banned for good.

### 2. A seat that cannot come back (lost server, lost disk)

Set up a new server with the newest release and the genesis file, and
point the seat's name (`vN.orien.network`) at it. The seats have been
reached by name since epoch 117, so no release is needed. The validator
catches up from the others. What else to copy depends on what is left:

- **The old disk can still be read.** Make sure the old validator has
  stopped for good, then move its key file **and** its data folder,
  together. The seat carries on where it stopped.
- **Only its keys are left**, in a backup off the server. Start it with an
  empty data folder. It finds out from the others that its keys have been
  used, and gets a new one by itself (see "A validator put back from a
  backup" above). Never do this on an older release: it would use its keys
  again from the first one.

**Which key counts.** A seat makes a new key once half of its key is used.
The new one is in its data folder: `next.key` until a checkpoint takes it,
and `current.key` from then on. The network then lists only that one, and
`validator.key`, the file the seat was first started with, can no longer
sign for it. So put the backed-up `current.key` and `next.key`, if there
are any, into the empty data folder, and start the seat with
`-k validator.key` as always: it uses the one the network lists.

If the key that counts is lost too, the seat is gone for good. The same
goes when only `validator.key` was backed up and the seat has renewed its
key since: `validator.key` alone brings nothing back then. This is not an
emergency: once the network runs again, rule 1 takes it out of the vote
after 6 checkpoints. It is an emergency only when the lost keys, together
with the validators that are still down, hold more than a third of the
vote.

### 3. Restart from the last checkpoint (last resort)

Only when keys holding more than a third of the vote are lost for good,
so the network can never reach two thirds again. Keys that came back from a
backup count as lost here if the original data folders are gone: they can
only be replaced at a checkpoint, and there will be none. There is no
master key to fall back on. The way back is a public release that everyone
can check and every operator chooses to run:

1. **Agree on the last checkpoint.** Every validator that is still up holds
   the last decided checkpoint: the one more than two thirds signed.
   `orien status` shows each validator's epoch; the checkpoint itself, and
   its digest, come from any of them (`Request::Checkpoints`). Operators
   compare them. A decided checkpoint is the same everywhere, because two
   different ones would each need two thirds of the vote.
2. **Agree on the state.** That checkpoint's `state` is the root of every
   balance after it. Any validator's stored state for the next epoch that
   hashes to it is that state.
3. **Gather the stalled epoch's payments.** Collect the certificate logs of
   every validator that is still up for the epoch that never closed. A
   payment that was final (confirmed by more than two thirds) is in at
   least one of them, as long as the survivors held more than a third. A
   wallet holding a receipt can submit it again.
4. **Release a node and wallet that name the restart.** Like the other
   `LIVE_*` constants in `work.rs`, the release names the last checkpoint
   by epoch and digest, and the validators of the next epoch: the
   surviving ones, plus new keys for the lost seats. Validators and wallets
   check the chain up to that checkpoint as they always do, and take the
   new list from the release instead of from a checkpoint signed by the
   old one. The release is signed with the release key, as every release
   is, and the restart point is public, so anyone can check it. This
   release is not written yet. Writing it is the work of the restart
   itself, because its contents depend on which checkpoint was last and
   which keys survived.
5. **Start the survivors and the new seats on that release.** The network
   goes on from the agreed checkpoint. Older wallets stop at it until they
   update.

Keep step 3 in mind before step 4: a payment left out of the restart is
lost to whoever holds its receipt.

### Reduce the odds first

- Seats on different providers and in different places (done).
- `#network-alerts` on Discord reports a stalled epoch.
- Keep each seat's keys backed up off its server, so that a lost server is
  case 2, not case 3. That means `validator.key`, and `next.key` and
  `current.key` from the data folder, copied in that order so that a renewal
  in between is not missed. Copy them again every day: a seat that renews
  its key, or gets a new one after a restore, leaves the older copy
  worthless. They are secret, like the seat itself.
- A copy of the whole data folder is no better than those files. An old one
  is safe to start only on a release that asks first, and never while the
  seat still runs elsewhere.
- Turn off automatic restores at the hosting company, and ask it never to
  put a server back without asking. Delete server backups made before the
  update to that release: they would start the old program.
- Never put two validators back at the same time. Wait until the first one
  votes again before starting on the next.
