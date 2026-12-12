# Staking behind validators

Built so far: the ledger rules (`crates/ledger/src/delegation.rs`, and the
parts of `state.rs` and `close.rs` that use them), the network side
(`crates/net`), and `orien delegate`, `orien undelegate`, `orien commission`,
`orien validators` and `orien staked`. Still to come: validator health checks
and signed profiles on the Market server, and the Staking screens in Orien
Wallet.

**Not open on the live network.** `LIVE_DELEGATION_FROM` in
`crates/ledger/src/work.rs` is "never" until an epoch is chosen and
announced. Until that epoch a validator on this release and one on the
release before it agree on every byte of every checkpoint (see "Rolling it
out").

## In plain words

Until now only someone who runs a validator could stake, and it took 10,000
ORN. Now anyone can lock coins **behind a validator someone else runs**:

- The coins stay yours. They are locked, not sent: the person who runs the
  validator can never spend them.
- They add to that validator's weight in the vote, so the network is held
  up by more coins and more people.
- They earn. Each hourly checkpoint shares out the hour's fees, plus 7% of
  the coins that hour released, among everything staked, in proportion. Of
  what your coins earn, the validator's operator keeps a commission and the
  rest is yours, paid straight to your balance.
- To get them back you ask, and wait a week (168 checkpoints). They earn
  for the hour you ask in, and not after.
- If the validator cheats by signing two different things with one key,
  part of everything staked behind it is burned: the operator's own stake
  and yours, at the same rate. The rest comes back after the usual week.

## The orders

Three new kinds of order, each paying the smallest fee:

| Order | Names | Does |
| --- | --- | --- |
| `Delegate` | the operator's account, an amount | Locks the amount behind that operator's validator. |
| `Undelegate` | the operator's account, an amount | Starts releasing it. The next checkpoint is the last to pay it; after that it neither counts nor earns, and it returns when the wait is over. |
| `Commission { rate }` | nothing | Sets the share the sender's own validator keeps, in millionths. |

A validator is named by **the account of the person who runs it**, the
account whose stake order backs it. Its key tree can be replaced and its
address can move without anyone behind it doing a thing.

Validators refuse a `Delegate` that names an account with no validator of
its own or a banned one, the sender's own account (that is what a stake
order is for), or a ninth validator for one account (`MAX_BACKED`). An
account may have at most 64 amounts on their way back at once
(`MAX_WAITING`), counting each validator and each epoch apart.

## Weight

A validator's weight in the vote is its operator's own stake plus what
others have behind it, the latter counted only up to **20 times the
operator's own stake** (`WEIGHT_CAP`). Coins past that are still locked and
still at risk, but add no weight and so earn less each: the wallet should
steer people away from a full validator.

The operator's own stake alone must reach the minimum (10,000 ORN). Coins
behind a validator that is not among the validators of an epoch count for
nothing and earn nothing in it. So do coins behind an account whose stake
backs a launch seat, for as long as the seats sit.

## Earnings

At each checkpoint, once delegation is open:

1. 7% of the coins the checkpoint releases (`STAKERS_SHARE`) are set beside
   the epoch's fees. The other 93% go to work as before. When no staked
   validator is there to earn them, all of it goes to work.
2. That pot is shared among the epoch's staked validators in proportion to
   weight, as the weights stood when the epoch began. Launch seats take no
   share.
3. Of a validator's share, the part its own stake earned goes to the
   operator. Of the part delegated weight earned, the operator keeps its
   commission and the rest goes to those behind it, in proportion to their
   coins as the epoch began.

Every division rounds down and what is left stays in the pot for the next
checkpoint. In a wallet's history a delegator's earnings are `Fees` entries
naming the operator, and returned coins are `Unstaked` entries naming the
operator, so wallets from before this release still read their history.

**Commission** is from 0 to 50% (`MAX_COMMISSION`). An operator that has
never set one takes the most, so the first one it sets is always a cut. A
cut, or the same rate again, counts from the checkpoint that closes the
epoch it was ordered in. A raise takes effect 168 epochs after the order
(`RAISE_EPOCHS`), is visible to everyone meanwhile, and is replaced by any
later order.

## Penalties

A validator proven to have signed twice with one key is banned for good, as
before. What is burned changed. Before delegation opens, a staked validator
loses its whole stake. Once it is open:

> share burned = 3 × the share of the vote convicted at the same
> checkpoint, at least 10%, at most 100%

So one validator with a twentieth of the vote loses 15%; a tenth, 30%; a
third or more, everything. Several validators convicted at one checkpoint
count together, launch seats included, which is what makes an attack by many
cost each of them more than a slip by one.

The same rate is taken from the operator's stake and from every delegation
behind it, including coins already on their way back from that validator.
One rate for both means an operator gains nothing by holding its stake in
other accounts and "delegating" to itself. What is left of the stake and of
each delegation is released at once and returns after the usual wait.

Being offline is not penalised: a validator that is away earns nothing
while it is out of the list, and that is all.

## Where it is kept

What an account has behind other validators, and the commission its own
validator takes, is a **record beside the account**, not inside it
(`Delegations`). An account, its proof, a checkpoint and a history entry
all read exactly as before, so a wallet that is never updated still follows
its coins and its payments. It does not see coins staked behind validators:
they leave its balance when delegated and come back when returned.

Each record is one more leaf of the state root, after everything that was
there before. A state with no records has the root, and the snapshot, it
always had.

Wallets ask validators for:

- `Delegations(account)`: the account's record as the last checkpoint left
  it, with a Merkle path to that checkpoint's state root
  (`Client::proven_delegations`). A record can be left out but not made up.
- `Operators`: every staked validator with its own stake, what is behind
  it, how many accounts that is from, its commission and any raise on its
  way, and the epoch delegation opens (`Client::operators`). Nothing proves
  this list; the client takes the answer most of the vote gives and says
  whether two thirds agreed. What matters before staking can be checked:
  the operator's account and commission by proof, and its weight from the
  checkpoints.

## Rolling it out

This is a change to what validators agree on, so all of them must run the
release before it opens.

1. **Release with the epoch unset.** Nothing changes: delegation orders are
   refused, and checkpoints, state roots and snapshots are byte for byte
   what the release before produces (`crates/ledger/tests/unchanged.rs`
   replays a history against values recorded from that release). Validators
   can update one at a time, and can go back.
2. **Choose the epoch and announce it**, at least a week ahead. Set
   `LIVE_DELEGATION_FROM` and release again. Every validator must be on that
   release before the epoch begins: one that is not will stop agreeing with
   the rest at the first checkpoint that pays stakers. The Market server
   reads state snapshots and must be on it too.
3. **At the epoch** validators take the new orders, weights count
   delegations from the next checkpoint, 7% of each release goes to stake,
   and the new penalty applies.

Two things keep the mix of old and new validators before the epoch safe.
A delegation order is refused before anything else is looked at, so it can
never become evidence of a double-signed order that old validators would
have to read. And a closing statement that carries one is not accepted
before the epoch.

On a network of your own, set `"delegation_from"` in the genesis file
(`orien devnet init --delegation-from 0`). A genesis file without it
describes the network it always did.
