# Staking behind validators

Built so far: the ledger rules (`crates/ledger/src/delegation.rs`, and the
parts of `state.rs` and `close.rs` that use them), the network side
(`crates/net`), `orien delegate`, `orien undelegate`, `orien commission`,
`orien validators` and `orien staked`, the Market server's list of
validators with their health checks and their names
(`crates/market/src/validators.rs`, `validator_pages.rs`), and the Staking
screens in Orien Wallet (`apps/wallet/src/staking.rs` and the Staking part
of `apps/wallet/ui/index.html`).

**Opens on the live network with epoch 664** (2026-12-12, about 13:25 UTC; an epoch begins when the one before it closes):
`LIVE_DELEGATION_FROM` in `crates/ledger/src/work.rs`, named by release
1.11.0. Until that epoch a validator on this release and one on the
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
  the coins that hour released (25% from the epoch announced with release
  1.12.0), among everything staked, in proportion. Of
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
still at risk, but add no weight and so earn less each. The same goes for
coins past an eighth of the vote, which is the most a staked validator
weighs (see `resilience.md`). The network takes both; Orien Wallet does not
send them.

How much more a validator has **room** for is the smaller of the two:
what is left under 20 times its operator's own stake, and what can still
join before its weight is cut to an eighth (`attendance::room`). As stake
arrives the launch seats make room for it, so while they do, the whole vote
stays about the same size and so does the eighth.

The operator's own stake alone must reach the minimum (10,000 ORN). Coins
behind a validator that is not among the validators of an epoch count for
nothing and earn nothing in it. So do coins behind an account whose stake
backs a launch seat, for as long as the seats sit.

## Earnings

At each checkpoint, once delegation is open:

1. 7% of the coins the checkpoint releases (`STAKERS_SHARE`) are set beside
   the epoch's fees. The other 93% go to work as before. From
   `LIVE_STAKERS_25_FROM` (on a network of your own, `"stakers_25_from"` in
   the genesis file) it is 25% (`RAISED_STAKERS_SHARE`), and the other 75%
   go to work. When no staked validator is there to earn them, all of it
   goes to work.
2. That pot is shared among the epoch's staked validators in proportion to
   weight, as the weights stood when the epoch began. Launch seats take no
   share.
   Only those that were there earn: see "No work, no pay" below.
3. Of a validator's share, the part its own stake earned goes to the
   operator. Of the part delegated weight earned, the operator keeps its
   commission and the rest goes to those behind it, in proportion to their
   coins as the epoch began.

Every division rounds down and what is left stays in the pot for the next
checkpoint. In a wallet's history a delegator's earnings are `Fees` entries
naming the operator, and returned coins are `Unstaked` entries naming the
operator, so wallets from before this release still read their history.

### No work, no pay

Two rules decide which staked validators an epoch pays. Both hold only once
delegation is open, and neither burns anything.

**It signed.** A validator earns for an epoch only if its statement is
among those the checkpoint was built from (`Checkpoint::merged`, checked in
`close::earners`). One that made no statement, or made it too late to be
merged, earns nothing for that epoch, and neither do the coins behind it.
Its share goes to the validators that were there. This is part of what
every validator must agree on.

**It can be reached.** The address in a validator's stake is the one
wallets and miners are given, so a validator that cannot be reached there
is no use to them, however well it votes. Two things tell the others.

*It answers what a wallet asks.* Every half minute each validator checks
each other one the way a wallet does (`check_like_a_wallet` in
`crates/net/src/node.rs`): a fresh connection to its staked address,
asking what a wallet asks first. It notes since when a staked validator has
not answered that. After `reach_patience` (15 minutes) of no answers it
counts that validator as out of reach, until it answers again. Until
release 1.11.4 the answers validators give each other while keeping up
counted instead, and those prove nothing of the kind: a validator lets the
others in past the limits that keep a flood out, so one whose limits turned
every wallet away still answered them. Now a connection from a validator's
address that a wallet would have been turned away from is served only if it
opens with something validators ask each other (`between_validators`); one
that opens with a wallet's question is closed as a wallet's would be.

*Miners can reach it.* A validator whose firewall lets in only the other
validators' addresses still answers every check they make. Miners find it
out. From 1.11.4 it writes up to three of the validators it could not
reach into the top bits of each share's nonce (`crates/net/src/reach.rs`).
Up to 1.13.2 a miner handed every share to every validator, and those were
the ones that did not take its last share. From 1.13.3 it hands its shares
to three validators, which pass them on to the others, and checks every
validator about every two minutes instead, asking what a wallet asks first
over a connection of its own (`crates/net/src/few.rs`). A slot holding a place
no list has (40 and up: a list holds at most 33) names nobody, and from
1.11.8 a miner fills its spare slots with such places, and orders the
slots, at random: below a report there are only 30 bits to count through,
and with one top per report the machines mining for one account searched
the same nonces and found the same shares. The work is done over
the nonce, so a report counts for exactly as much work as the share it
rides on and cannot be changed or moved to another share without redoing
the work. Every validator holds nearly all of the hour's shares, so each
tallies nearly the same reports. A staked validator is out of reach for
the close, once at least 500 shares (`least_reports`) and a quarter of the
hour's shares carry reports, when at least a quarter of the miners say they
could not reach it and the reports naming it are at least a quarter of all,
or when more than half of the reports name it. A miner is an account whose
shares carry at least 10 reports this hour (`MINER_REPORTS`), and it says
what most of its own reports say. Shares mined by the validator's own
account are left out of the count for it.

Counting miners matters because a validator can be half open: one that lets
in only a few connections and hangs up on the rest is reached by the miners
that hold a connection open and by nobody new. In epoch 785 one did that:
37 of 76 miners could not reach it, with 39% of the reports, while healthy
validators were named by about 1%. Weighted by work alone, one big miner
that mostly got through outweighed the rest. Accounts are free to make, so
the miners saying a validator cannot be reached must also carry a quarter of
the reports: fake accounts cut nobody, and cutting a reachable validator
takes a quarter of the reporting hashrate. The Staking list in Orien Wallet
reads the same reports from a validator's shares, says how many miners
could not reach it, and greys it out.

Then, in `crates/net/src/closer.rs`:

- When it **proposes** a checkpoint, it leaves out the statements of the
  validators it counts as out of reach, as long as the rest still hold more
  than two thirds of the stake. With the first rule, that validator earns
  nothing for the epoch.
- When it **votes**, in the first four rounds of a close (`REACH_ROUNDS`),
  it gives no vote to a newly proposed checkpoint that merges such a
  statement where it could have been left out. It is asked the way the
  checkpoint's time is: only of a checkpoint proposed for the first time,
  since validators may see it differently.

So a validator that more than a third of the vote cannot reach is in no
checkpoint and earns nothing, not even in an epoch it proposes itself. One
that fewer cannot reach earns in the epochs whose proposer reaches it.
Launch seats are never left out on these grounds (they earn nothing), and
the close always comes first: nobody is left out if that would leave too
few statements, and after four rounds the votes no longer ask. A payment
only the left-out validator had recorded is carried to the next epoch, as
for any validator absent from a close.

**A statement at hand goes in.** Whether a validator earns must not hang on
whether the one whose turn it was to propose had finished fetching its
log. So, in the first four rounds of a close:

- A proposer holding the statement of a validator it can reach waits for
  that statement's log to come in rather than build the checkpoint without
  it. Should the log never come, the round runs out and the next proposer
  tries.
- A voter gives no vote to a newly proposed checkpoint that leaves out the
  statement of a validator it holds and can reach. More than a third of
  the vote refusing sends the close to the next round and the next
  proposer, who by then has the log.

(Before orien 1.11.1, a proposer waited a moment past quorum and then went
ahead with what it had: in epoch 676 that left out the only staked
validator's statement, and the hour's staking share went to miners.)

Nothing about this is written into statements or checkpoints: their layout
is unchanged, and what a checkpoint was built from already says who was
left out. The Market server's own reachability check still only decides
what Orien Wallet offers; it has no say in who is paid, since no single
server should.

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

Being offline or out of reach is not penalised: such a validator earns
nothing for those epochs (see "No work, no pay"). Once the rules in
`docs/resilience.md` are switched on, a validator whose statement is
missing from six checkpoints in a row also leaves the vote, keeping its
place and its coins, until its statement is in six in a row again.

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

An operator adds to its own stake with the same `Stake` order that made it,
which carries the validator's proof that it backs the stake. The proof names
the account and the address, not the amount, so one proof serves any number
of orders. But no validator keeps an epoch's orders, and a validator that
replaces its key tree needs a new proof. So the wallet asks the operator's
own validator, at the address the stake names, from release 1.13.2 on
(`Client::stake_again`):

- `StakeProof(account)`: the validator and its proof, for the one account
  its stake is from. Anyone may ask. While the validator replaces its key
  tree it says to wait: an order that named the old tree after the change
  would take the validator off the list.
- `UpdatesItself`: whether it installs new releases by itself, so that the
  wallet can say whether an old one needs its owner.

How much of what the operator adds makes room for others is reckoned by
`attendance::own_room`: up to 20 times each coin, until its weight is near
an eighth of the vote, where its own coins take the place of others'.

## Which validators a wallet offers

The network takes a stake behind any validator. Orien Wallet is stricter:
it offers a validator only when it passes every check below, and shows the
rest greyed out with the reason, so an operator can see what to fix. The
Market server runs the checks and serves the result at
`GET /api/market/validators`, looked up afresh at most once a minute.

| Check | Passes when |
| --- | --- |
| `reachable` | The address its stake names answers a wallet's request from the Market server, for this network. |
| `agreeing` | It holds at least 11 in 12 of the latest checkpoints it was a validator for (22 of 24), and has been one for at least 3. |
| `current` | It runs the newest release any listed validator runs, or that release has been out for less than a day. A validator from before the `Release` request fails. |
| `chosen` | It is one of this epoch's validators, which takes 10,000 ORN of its operator's own. |
| `room` | More coins behind it would still earn in full: they are under 20 times its operator's own stake, and it is under an eighth of the vote. |
| `named` | Its operator has verified the validator's wallet with an Orien Network account. It then goes by the page they wrote for it, or by their profile. |
| `priced` | Its operator has set its commission at least once. Until then it counts as the most allowed, which the app shows as "Not set" and never as a rate. |
| `steady` | No commission raise is on its way. |

Each check comes with a sentence in plain words, such as "Wallets can't
reach this validator at 203.0.113.5:7101. Open that port to the internet,
or check the firewall."

**What it goes by.** A validator can have a page of its own: a name (3 to
32 letters, numbers and spaces, and no two validators with the same one),
up to 300 characters about it, an official website and a picture. Its
operator writes it in
Orien Wallet, on the Your validator tab, and it shows in the list in place
of their own profile. A validator with no page goes by its operator's Orien
Network profile. Either way the list names the operator's profile beside
it, so there is always an account standing behind a validator.

The operator proves the validator is theirs the way any wallet is proven in
Orien Wallet: by verifying the wallet whose stake backs it, which takes a
small payment only that wallet can sign. Only that account can write the
page, and the page shows only while the wallet stays verified on it. Nobody
can put a name on someone else's validator. The name, the words, the
website's address and the picture are screened like every profile's before
they are saved, a name that could pass for Orien's own is refused, and a
moderator can take a page down.

The website is a plain https address of a named site, at most 100
characters: no `http://`, no bare numbers, no port and no sign-in name in
front, which are how a link is made to look like somewhere it is not, and
not orien.network, which no validator speaks for. The list shows the site's
name; the whole address shows on hover and opens in the browser.

| Request | Does |
| --- | --- |
| `GET /api/market/me/validators/{address}` | The page kept for the validator this wallet backs, and whether the signed-in account may write it. |
| `PUT /api/market/me/validators/{address}` | Sets its `name`, `bio` and `website` (empty for none). |
| `POST /api/market/me/validators/{address}/picture` | Sets its picture, sent as the body. `DELETE` takes it away. |

## In Orien Wallet

Home has a **Staking** button once the network takes these orders, and a
line under the balance for what is staked, which the balance leaves out:
coins behind other validators and the wallet's own validator stake, with
what is on its way back from either. In a
small window on a computer, Articles moves to the top row, left of
Contacts, so the row of round buttons has room for Staking.
The wallet learns that staking is open from the validators' own answer
(`Operators`), and failing that from the genesis file it was built with.

- **Your staking**: what is behind each validator, what it earned (summed
  from the wallet's own history), and what is on its way back and when.
- **Validators**: the Market server's list. A validator that fails a check
  is greyed out with the reason and has no Stake button. A description
  longer than two lines opens in place with "Show more". If the list can't
  be loaded, nothing new can be staked from the app; unstaking still works,
  since it needs only the network.
- **Your validator**, for a wallet whose stake backs one: its figures, its
  commission ("Not set" until the first order), the editor for its name,
  words, website and picture, which saves by itself when a box is left or
  the typing stops, and each check with what the server found.

A copy that shows these screens before the network takes the orders (a
test copy) says "Staking hasn't opened yet." on every order sheet and
keeps its button off.

Every order is asked of the network before it is signed
(`staking::check`, which calls `Client::before_delegating`): an order the
validators refuse would use up the account's one-time key and hold the
wallet up. Where the answer is a caution and not a refusal (the validator
is not among this epoch's validators), the app shows it and the button,
pressed again, goes ahead. More than a validator has room for is the
exception: the network would take it, but the app refuses it and names the
most that fits, and at a full validator the Stake button is off. Unstaking
always works.

The app asks for at least 10 ORN a stake. That floor is the app's own, to
keep people from staking amounts whose earnings round to nothing; the
network has none.

In the wallet's activity, a stake, an unstake and a commission order are
named as such (the app notes which it sent), earnings from behind a
validator read "Staking reward", and returned coins "Unstaked". A wallet
from before this release shows the same history as payments, fees and
unstaked coins, and does not show what is staked. The changelog asks
people to update the app on all their devices; the app itself says
nothing about it.

The explorer's supply figures and address pages count coins behind
validators as staked, and coins released from behind them as on their way
back.

## Rolling it out

This is a change to what validators agree on, so all of them must run the
release before it opens.

1. **Release with the epoch unset.** Nothing changes: delegation orders are
   refused, and checkpoints, state roots and snapshots are byte for byte
   what the release before produces (`crates/ledger/tests/unchanged.rs`
   replays a history against values recorded from that release). Validators
   can update one at a time, and can go back.
2. **Choose the epoch**, set `LIVE_DELEGATION_FROM` and release again.
   The live network's is 664, in release 1.11.0, published about three
   hours ahead: the launch seats update themselves within about an hour. Every validator must be on that
   release before the epoch begins: one that is not will stop agreeing with
   the rest at the first checkpoint that pays stakers. The Market server
   reads state snapshots and must be on it too.
3. **At the epoch** validators take the new orders, weights count
   delegations from the next checkpoint, 7% of each release goes to stake
   (25% from `LIVE_STAKERS_25_FROM`, a later rule change in release 1.12.0),
   and the new penalty applies.

Two things keep the mix of old and new validators before the epoch safe.
A delegation order is refused before anything else is looked at, so it can
never become evidence of a double-signed order that old validators would
have to read. And a closing statement that carries one is not accepted
before the epoch.

On a network of your own, set `"delegation_from"` in the genesis file
(`orien devnet init --delegation-from 0`). A genesis file without it
describes the network it always did.
