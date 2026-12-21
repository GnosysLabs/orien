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

If its key file is safe (backed up off the server), set up a new server,
copy the key and the genesis file, and point the seat's name
(`vN.orien.network`) at the new server. The seats have been reached by
name since epoch 117, so no release is needed. The validator catches up
from the others.

If the key is lost too, the seat is gone for good, but this is not an
emergency: once the network runs again, rule 1 takes it out of the vote
after 6 checkpoints. It is an emergency only when the lost keys, together
with the validators that are still down, hold more than a third of the
vote.

### 3. Restart from the last checkpoint (last resort)

Only when keys holding more than a third of the vote are lost for good,
so the network can never reach two thirds again. There is no master key
to fall back on. The way back is a public release that everyone can check
and every operator chooses to run:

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
- Keep each seat's key backed up off its server, so that a lost server is
  case 2, not case 3.
