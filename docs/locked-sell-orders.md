# Sell orders that lock their ORN

Status: being built. The network rules are in `crates/ledger` (`Kind::Sell`,
`Part`, `Return`, `Withdraw` and `Sale` in `state.rs`), closed on the live
network until `LIVE_SALES_FROM` in `work.rs` names an epoch.

## In plain words

Placing a sell order on the Exchange takes the ORN out of the seller's
balance and locks them on the Orien network, until they are sold or come
back. They can't be sent, staked or listed twice, and a buyer can never take
an offer whose ORN are gone. The trade then finishes without the seller's
wallet: it can be closed.

1. **The seller lists.** Their wallet locks the ORN in a *sale* on the
   network, and hands the Market the sale's 64 secrets.
2. **A buyer takes any part.** The Market hands that part of the sale to the
   buyer, behind one of the secrets: a locked payment only that buyer can be
   paid. The buyer's wallet checks it on the network, and only then locks SOL
   for the seller behind the same secret.
3. **The Market takes the SOL for the seller**, once Solana says they are
   final. That shows the secret, and pays the seller's own Solana address:
   the program can pay nobody else.
4. **The buyer gets the ORN** with the secret everyone can now see.

If the buyer never pays, their part goes back into the sale by itself.

## The network's rules

- `Sell { root, until }`, from the seller: takes `amount` from the balance
  into a `Sale` named by the seller and the order's number. `to` is the
  sale's **agent**, the one account that may hand out parts of it. `until` is
  2 to 2,160 epochs away (90 days). `root` commits to 64 secret hashes, in
  the tree orien-book uses (`crates/swap/src/book.rs`).
- `Part { seller, seq, index, hash, proof, until }`, from the agent: `amount`
  of the sale becomes a locked payment to the buyer `to`, named by the agent
  and this order's number. Each of the 64 hashes is good for one part. It may
  not outlast the sale. The buyer proves and claims it exactly as any other
  locked payment. Unclaimed at its deadline, it goes back to the sale.
- `Return { seq }`, from the agent, `to` the seller: gives `amount` back at
  once.
- `Withdraw { seq }`, from the seller, naming no amount: ends the sale without
  the agent. No new parts; what is left goes back at the checkpoint that
  closes the epoch, within the hour.
- When `until` comes, what is left goes back at that checkpoint.
- Fees: `Sell` and `Return` pay the minimum. `Part` pays what a payment does
  (0.1%, at most 1 ORN). Both a part's fee and a return's come out of the
  sale, so an agent needs no coins of its own. The seller locks enough on top
  of what they list to cover it (`reserve`, below).
- The first `Withdraw` of a sale that is still there is free: a seller who
  listed every coin has none left to pay with. Any other pays the minimum.
- A part that lapses has still paid its fee, and its secret stays used. So a
  buyer who never pays costs the sale up to 0.1% of what they took, and one of
  its 64 parts: what can be sold next is what the network says is `left`.

### Why this is safe without everyone agreeing on an order

Payments never wait for validators to agree which came first. Two accounts
acting on one sale could break that, so within an epoch coins leave a sale
only in its agent's orders, which go in order like any account's. Everything
anyone else can do (withdrawing, claiming, letting a part lapse) changes what
is left only at a checkpoint, where every validator holds the same orders.

### Never leave an account stuck

An order that is refused for good after it was signed leaves its account
unable to make another (docs/locked-payments.md, "A lock that reached Orien
too late"). So:

- `Withdraw` is always taken, even when the sale is already gone, and needs
  no coins while it isn't.
- A `Sell` that reaches the network after its own `until` is taken too, and
  goes back at the next checkpoint.
- Each sale has an agent account of its own, made fresh by the Market. If one
  ever sticks, that sale alone is affected and its seller can withdraw it.

## Who can do what

| Who | Can | Can't |
|---|---|---|
| Buyer | leave a part unpaid: it goes back to the sale by itself in about 4 hours (6 from a wallet up to 2.6.0) | get ORN without paying |
| Seller | cancel at any time; a part being bought finishes or lapses first | spend listed ORN |
| Market, working | hand out parts, give coins back | |
| Market, down | nothing new sells; sellers can still withdraw within the hour | keep anyone's ORN |
| Someone with a copy of the Market's database | read who sells what | hand anything out: the secrets are sealed with a key that isn't in it |
| Market, hacked | hand listed ORN to itself, since it holds the secrets | touch ORN that aren't listed, or a buyer's SOL |

The last row is the price of trades that finish while the seller is away, and
the same trust SOL in buy orders already takes. The person chose it on
2026-12-23. The network's rules don't fix it: a sale whose secrets stay in
the seller's wallet can be handed out by the Market but released only by the
seller.

## What each program does

### Network client (`crates/net`)

- `Request::Sales(AccountId)` and `Response::Sales { epoch, from, sales }`:
  that account's sales now, each `(seq, Sale, in_progress)`, and the first
  epoch the network takes sales in.
- `Client::sales(&AccountId)` gives what validators holding more than two
  thirds of the vote agree on.

### Market (`crates/market`, mostly `src/locked.rs`)

Requests, under `/api/market`, signed in:

- `POST /swaps` with `swap_version` 6, `root` and `secrets` (64, hex): checks
  they match, makes a fresh agent account, and keeps the offer as `locking`,
  off the board. Answers `{ offer, agent }`.
- `POST /swaps/{id}/locked { seq }`: checks the sale on the network (agent,
  root, at least the listed ORN and `reserve` left, a day or more to run) and
  puts the offer on the board. Answers `{ offer }`. The Market also looks for
  the sale by itself, so an app that closed in between changes nothing. With
  no sale after 30 minutes the offer goes; one that comes later, or doesn't
  fit what was listed, is given back.
- `GET /swaps/sale?agent=` (nobody signed in): `{ offer }`, the number the
  offer that sells from that sale has now, or null. A wallet that lost the
  answer to its post finds out here whether its sale is known. It is null only
  when the Market has no such sale or it is over, never while a buyer holds
  all of it.
- `POST /swaps/{id}/price { lamports, orn? }`: a new price for what is left,
  answered with `{ offer }`, **which has a new number**. The ORN stay locked.
  `orn` is how much the price is for; it is refused when that isn't what is
  left. Without it, it is refused for 15 seconds after someone took a part.
  Asked again for the old number, it is refused in words. An order can have
  1,000 prices.
- `POST /swaps/{id}/close`: off the board at once, and what is left goes back
  with a `Return`. Answers `{ offer }`. Refused while someone is buying all of
  it. An older number works too: it closes the order as it is now.
- `POST /swaps/{id}/take` has `most`, for any sell offer, locked or not: the
  most the buyer agreed to pay for the ORN this take asks for, in lamports.
  When they cost more, even by one lamport, nothing is taken and the answer is
  "The price just changed. Look at it again before you buy."
  When fewer ORN are left than it asks for, nothing is taken either: a wallet
  that says `most` would give them back.
- `GET /swaps` says `locked_sells`: whether a sell order must lock its ORN.
  Each offer says `locked`. In `GET /swaps/mine` the seller's own also have
  `agent`, `sale_seq` and `coming_back`: ORN of buyers who never paid, that
  the network gives back within hours.

A locked offer's states: `locking` (waiting for the sale), `open`, `held`
(taken; with no taker, waiting for the ORN of a buyer who never paid),
`swapping`, `done`, `returning` (coming back) and `closed`.

A locked offer counts as online always. Taking a part works as before for the
buyer's wallet: the Market posts the offer code the seller's wallet used to
post, and runs the seller's half of `SolSwap` for each part.

- **Wallets up to 2.6.0 as buyers.** They can prove a part only from the next
  checkpoint's state, not from its certificate, so they wait for up to an hour
  (half of one on average) before they pay, and then go on by themselves. A
  part is held for them until its buyer could no longer start safely: the
  beginning of the epoch two before its deadline. Newer wallets start at once.
  Such a wallet has to be open after that checkpoint, so its part's deadline is
  6 epochs away rather than 4: it has three hours for it. It is told apart by
  its take, which doesn't say `most`.
- **Orders of an agent** are signed and written down in one step before they
  are sent, one at a time for each sale, and sent again until they are final:
  a crash never makes two orders of one number. Before the first one after a
  start, the Market asks the network for the agent's next number: is that
  further than its own records, an older copy of the database was put back, and
  the sale stops with nothing signed. Its seller withdraws what is left.
- **A number has one price, ever.** A take from a wallet up to 2.6.0 says
  only which offer and how many ORN, so a new price closes the offer and puts
  a new one of the same sale up. The old one's `replaced_by` is the number the
  order has now: in `GET /swaps/mine`, where the seller's replaced numbers
  come last with state `closed` until the sale is over, and in
  `GET /swaps/history/orders`, where an old number answers for the whole
  order. Numbers are never given again, also after an account is deleted.
- **A buyer who never pays**: the board shows their ORN again only once the
  network has them back in the sale, at the price then. It never offers more
  than the sale has left less the fees still to pay. It counts against a buyer
  when their SOL surely never came, whether they answered or not, as for any
  sell order: two in a week and they wait. It doesn't when Solana couldn't be
  read. One account holds two unpaid parts of an order at most.
- **A buyer who paid gets the ORN.** The Market claims them a few minutes
  after it took the SOL for the seller, unless the buyer's wallet did. If the
  SOL are gone and the secret shows on Solana, so the seller's own wallet took
  them, it claims the ORN for the buyer at once.
- **Trades first.** Every 2 seconds, each sale with something under way (a
  part just taken, SOL waited for or being taken, ORN owed to a buyer, an
  order not final yet) is gone over in a thread of its own, 64 at once, parts
  just taken first and then whichever waited longest. All other sales share 8
  threads, which ask the network once for all sales of a wallet: about once a
  minute, and ever less often for one whose ORN don't come. The network's
  clock is read once a round, for all.
- **Limits.** A sale has one thread at most, however often it is asked for. An
  account can have the network asked 2 things at once and 30 a minute by
  posting and by `/locked`; past that the answer is 503, try again. After 20
  orders within an hour whose ORN never came, it can't post another yet.
- **A sale ends** when it is sold out, cancelled, withdrawn by its seller on
  the network, has had 64 parts, or has under 6 epochs to run. What is left is
  given back, and its secrets and its agent's key are erased.
- **One program runs the sales**, the one that holds `locked-sells.lock` in
  the data directory. A second one waits.
- With a file `locked-sells` in its data directory (looked at live, no
  restart), and once the network takes sales, new offers that lock nothing are
  refused with a message to update the wallet. Those already up stay for 7
  days and work as before; their sellers are told at the start. Then what is
  left is taken down, and only sellers who still had one are told again.
  Trades under way finish. Buy orders are not touched. The start is kept in
  the database: neither a restart nor taking the file away for a while starts
  the week again. Without the file, both kinds can be placed.
- **ORN listed twice.** Once a locked order opens, its seller's older orders
  from that wallet that lock nothing are compared with what the wallet has
  left: the newest that fit stay up, the others are taken down. If that can't
  be read, all stay and it is tried again.

It needs the Solana fee key it already has for buy orders
(`--solana-relayer-key`), and the sale key (`--sale-key`, by default the file
`sale-key` beside it: 64 hex characters, made by the first deploy). Each sale's
secrets and its agent's seed are sealed with it (XChaCha20-Poly1305, bound to
the agent's address). It must never be changed or lost, nor kept with copies of
the database. Without either, no locked offer can be placed. Without the sale
key, or with another than before, the sales already up wait too, the operator
is alerted, and nothing is wiped; sellers can still withdraw on the network.

### Wallet (`apps/wallet/frontend`)

- Selling signs a `Sell` for the listed ORN plus `reserve`, and shows locked
  ORN apart from the free balance.
- The sale is saved, with the number of the order that will make it, before it
  is signed, and signed at that number or not at all: whatever stops in
  between, the next step finds it on the network, or signed in the wallet's
  file and finishes that order, or neither, and then nothing is ever locked.
- Its 64 secrets come from the wallet's order keys and a random salt kept in
  `exchange-offer-keys.jsonl`, so a number used twice never brings back a
  secret everyone knows.
- Cancelling asks the Market. If the ORN are not back in a minute, the wallet
  withdraws the sale itself, also with the Market away.
- A sale found on the network that no offer here or on the Market's list sells
  from is withdrawn only once the Market itself says that it has none.
- Buying: every take sends `most`, the SOL that were shown for exactly those
  ORN, saved with the swap before the Market is asked. The answer is checked
  again when it comes, before the wallet pays, and before SOL are locked: more
  SOL, a higher price for each ORN or other ORN than agreed is never paid. The
  take is then released and the person told that the price changed. This
  doesn't rest on the Market knowing `most`. 10 lamports are allowed for
  rounding.
- A sell order is one order for its seller, whatever its price. The wallet
  keeps the numbers its sale had (`orders` in the offers file), found by the
  sale's `agent`. The row, its history and its notifications go by the first
  number (`offer-N`), and `offer` on it is the one the Market has now.
  Cancelling and repricing work by any number it had.
- A sale is only withdrawn for want of an offer when nothing on the Market's
  list with its `agent` still sells, whichever part it came from.
- Commands: `exchange_sellable` (free, locked, and the most one more order can
  list), `exchange_reprice_offer` (`orn` is what was seen as left, and is
  required). Offers and orders say `locked`, and
  `stage` is `locking`, `open` or `returning` while its ORN are.
- Orders from before sell orders locked their ORN work as they did, and show
  whether their seller is online. Their ORN count as free. Once a newer order
  has locked them, the old one says that it is off the Exchange for that; one
  the Market closed is shown as cancelled for a day.
- Connect your AI: a sell says it locks ORN, a new price keeps them locked,
  and free and locked ORN are told apart. An order's id changes with its
  price: the answer has the new one, and an old id is answered with it. When
  the Market can't be read, a new price changes nothing.

### `reserve`

What a sale locks on top of the ORN listed, to pay its parts' fees:
`listed × rate + 65 × min`, with the network's fee rule: 0.1% and 0.000065
ORN. What isn't used comes back with the rest. `Fees::reserve` in
`crates/ledger/src/genesis.rs`.
