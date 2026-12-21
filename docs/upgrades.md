# When validators don't upgrade

Status: **not on yet.** It comes with orien 1.12.0. The rules below apply
from the epoch named by `LIVE_VERSIONS_FROM` in `crates/ledger/src/work.rs`,
which stays at "never" until that release goes out (see "Upgrading"). Test
networks name it in their genesis file. The code is
`crates/ledger/src/versions.rs`.

## In plain words

A release that changes the rules switches them on at an epoch it names. A
validator still on an older release works out a different checkpoint from
then on, and stops agreeing with the rest. Before these rules it kept its
weight until its statement had been missing from 6 checkpoints in a row
(`docs/resilience.md`). For those 6 hours it counted in the total without
helping to reach two thirds. If the validators that had not upgraded
held more than a third of the vote, no checkpoint could be made at all,
and the network stopped until they upgraded.

Validators that don't upgrade should not decide when the network moves on.
So now they leave the vote before the switch, not after:

1. **Every statement names the release its validator runs.** The state
   keeps the latest release each validator named.
2. **A release that changes the rules says so ahead of time.** It carries
   a notice, signed with the Orien release key (the key that already signs
   every release): "from epoch N, validators need release X or later". Its
   validators put the notice in their statements, and the first checkpoint
   built from one of them notes it in the state. Validators on older
   releases note it too. They know nothing of what the new release
   changes, only that it is coming.
3. **At the checkpoint before epoch N, every validator still on an older
   release leaves the vote.** It keeps its place in the list, but its
   weight drops to 1, as for a validator that stopped signing. That
   checkpoint is one the old and the new releases still agree on, so from
   epoch N only upgraded validators carry the vote, and the new rules start
   without a stall.
4. **It comes back by itself.** Once a checkpoint is built from a statement
   of its own that names release X or later, its weight is back from the
   next epoch. If it has also missed 6 checkpoints in a row, it waits for 6
   signed in a row, as before.

**One limit.** If the validators still on an older release hold more than
two thirds of the vote between them, nobody leaves and the upgrade is
called off. They are the network then, and they carry on under the old
rules. Either way nothing stalls: with at most two thirds behind, they
leave and the rest carry on; with more, they carry on themselves.

## Warnings in the log

A node running an older release than an upgrade the network has noted
says so loudly in its log, in a block of `!!` lines: the release it runs,
the release needed, the epoch it is needed from and roughly how soon, what
happens if it is not updated (a validator drops out of the vote with
weight 1 and earns nothing, and so does anyone staking behind it), and to
run `orien update`. It repeats every ten minutes, every minute in the last
hour, and once at every checkpoint. Once the upgrade has begun it says the
validator is out of the vote until it updates. Automatic updates
(`--no-auto-update` turns them off) normally mean nobody sees this; it is
for operators who update by hand. The code is `warn_if_behind` in
`crates/net/src/node.rs`, from `Versions::lag`.

## Why the limit

A notice is only as safe as the release key. Without the limit, someone
with a stolen release key and one validator could sign a notice for a
release nobody runs and name it in that validator's statement. Every other
validator would be behind, would leave the vote, and the one validator
would hold all of it. With the limit, everyone else holds more than two
thirds (unless that validator already held a third alone), so the upgrade
is called off and nobody leaves.

## The details

- What counts is the release named in a validator's latest statement that
  a checkpoint was built from. A validator new to the list that has named
  no release yet is not counted as behind. A validator that leaves the
  list loses its entry.
- A notice counts only when it carries the release key's signature, names
  an epoch still to come, and asks for a newer release than the network
  already needs. Each notice is signed for one network, so a notice for a
  test network means nothing on the live one. A statement carries at most
  four notices.
- The upgrade that begins with epoch N begins at the checkpoint that
  closes epoch N - 1. A notice that no checkpoint has noted by then does
  nothing.
- The two thirds is counted with the weights validators voted with in
  that last epoch before N.
- Everything is decided from the statements a checkpoint was built from,
  so every validator works out the same answer. The record (`Versions`) is
  one more leaf of the state root, after everything that was there before.
  A state without one has the root and the snapshot it always had.

## Shipping a rule change

For whoever ships the next release that changes the rules:

1. **Pick the epoch N** the new rules start at. That is the release's own
   `LIVE_*_FROM` constant in `crates/ledger/src/work.rs`.
2. **Sign the notice** on the Mac that holds the release key:

   ```
   orien release notice --key <release key file> --from N --version X
   ```

   X is the version you are shipping. This uses one of the release key's
   1,024 one-time keys, as signing a release does, and prints the
   signature as hex. Moving the epoch later means signing a new notice.
3. **Add it to the release:** `(N, "X", "<hex>")` in `LIVE_NOTICES` in
   `crates/ledger/src/work.rs`.
4. **Ship well before epoch N**, hours at least. The notice counts only
   once a checkpoint is built from a statement that carries it, and every
   validator that updates in the meantime is one fewer that leaves the
   vote.

If the upgrade is called off (more than two thirds still behind at the
checkpoint before N), the validators on the new release are the ones that
stop agreeing from epoch N. Ship again with a later epoch and a new notice.

On a test network, the genesis file names the epoch these rules start at
(`"versions_from"`) and the key that signs its notices (`"release_key"`).
A genesis file without them describes the network it always did.

Proved by `validators_behind_an_upgrade_leave_the_vote_before_it_and_the_rest_carry_on`
in `crates/net/tests/devnet.rs`: four seats at 25% each, two of them on
the older release. Without these rules the two behind would hold half the
vote at the switch and the network would stop. With them they leave at the
checkpoint before, the other two carry on with payments, and one of the
two gets its weight back once it installs the new release. The rules
themselves are tested in `crates/ledger/tests/versions.rs`.

## Upgrading

This rule is itself a change to what validators agree on. The switch is an
epoch number, `LIVE_VERSIONS_FROM`, like `LIVE_RESILIENCE_FROM`. Before
that epoch, the new release behaves exactly as the old one: statements name
no release, and checkpoints, state roots and snapshots are byte for byte the
same.

Release 1.12.0 also raises stakers' share of each hour's new coins from 7%
to 25% (`LIVE_STAKERS_25_FROM`, see `docs/delegation.md`). Set both
constants to the same epoch. That raise cannot come with a notice: notices
move validators out of the vote by the release they last named, and
validators from before 1.12.0 name none. It switches like 1.11.4 did, and
the paragraph below holds for it too.

**When.** The launch seats hold about 80% of the vote, so the switch is
safe once all four run the release, and the Market server (which reads
state snapshots) is deployed with it. Left to themselves the seats look
for a release every 60 to 70 minutes and restart on it in their turn after
the next checkpoint: up to about 2 hours 15 minutes after it is published.
To switch sooner, restart the four seats on the release by hand right after
publishing, one at a time, each once the one before is back in the vote,
and pick the first epoch that begins at least 30 minutes after publishing.
Check that all four answer with the new release before that epoch begins.
If one is still behind, three seats hold less than two thirds: the network
waits (it does not split) until the fourth restarts on the release, so
restart it.

**A validator that never upgrades to 1.12.0** stops agreeing at the
checkpoint that closes that epoch, as at the 1.11.4 switch. It cannot read
statements that name a release, so it drops them, and that checkpoint's
state root holds the first record of releases. The launch seats update
themselves and hold about 90% of the vote, so the rest carry on without
it, and it leaves the vote after 6 checkpoints. This is the last switch
that works that way. From then on, validators on older releases leave the
vote before a rule change, not after.

Proved by `a_validator_from_before_named_releases_cannot_stall_or_split_the_network`
in `crates/net/tests/devnet.rs`.

Validators update themselves unless their operator turned that off
(`--no-auto-update`). The Market server must be deployed with this release
before the switch.
