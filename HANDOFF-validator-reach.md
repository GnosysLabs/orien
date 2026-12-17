# Handoff: cut out validators that miners can't reach

Paused 2026-12-17 15:45 UTC (7:45 AM PT) at the person's request. Nothing merged, released or deployed.

- Repo: GnosysLabs/orien
- Branch: `claude/project-thread-3mzn8c` (pushed, no PR opened). Base: main `4807bd7`.
- Commits: `34d5d2b` adds a throwaway check program, `61f9afa` removes it and holds all the real changes. Review with `git diff origin/main...origin/claude/project-thread-3mzn8c`.

## The problem

Validator "6" (6th in the list, place 5 counting from 0) = `91.86.200.27:7101`, account `f89f7ce9…`, stake 73.6k ORN. It is still on 1.11.3 (won't say its release). From the person's Mac it answered 0 of 5 wallet-style requests; every other validator answered 5 of 5 and runs 1.11.4.

It accepts the TCP connection and then hangs up. That is what an orien node does when its connection limit is full (`Admission` in `crates/net/src/node.rs`): either the operator set a low `--max-connections`, or their server never raised the open-files limit (our `deploy/orien-validator@.service` sets `LimitNOFILE=65536`). Miners that already hold an open connection keep getting through; everyone new is cut off. Validator IPs (seats, and the Market server on seat 1's IP) are always let in, so the validators' own checks and the Market probe see it as fine.

Node 1.11.4 (PR 201) has miners write up to 3 unreachable validators into each share's nonce (`crates/net/src/reach.rs`). A validator was cut only if **more than half of the reporting work** named it. Validator 6 escaped.

## Live numbers (epoch 785, read 15:19 UTC from the Mac, all 42,648 shares from v1)

- Shares carrying a report: 24,528 (57.5%).
- Reports naming each validator: seats 0-4 about 0.1% each, place 6 0.6%, place 7 1.0%, **place 5 (validator 6): 9,568 = 39.0%**.
- By miner (accounts with at least 10 reports, judged by what most of their reports say): **37 of 76 can't reach it (49%)**. Counting every account with any report: 46 of 86.
- Why work-weighting hid it: the biggest miner `e2444fad` (about 27% of all shares) mostly gets through (2,443 of 6,679 reports fail), and 21 miners never fail. One big miner outweighed the many small ones that fail.
- Correction to earlier figures: "61 of 85 accounts / 72%" counted accounts with *at least one* failure. The honest majority count is about half.

## Agreed rule (implemented on the branch)

`Tally::out_of_reach` in `crates/net/src/reach.rs`. Still needs at least 500 reports (`least_reports`) and reports on at least a quarter of the hour's shares, as before. Then a validator is out of reach if **either**:

1. **at least a quarter of the miners** can't reach it **and** the reports naming it are **at least a quarter of all reports**, or
2. more than half of all reports name it (the old rule, kept so a bad operator can't escape by making fake "reachable" accounts).

- A "miner" = an account whose shares carry at least `MINER_REPORTS` = 10 reports this hour, judged by what most of its own reports say (`Tally::miners`).
- The validator's own account's shares are excluded (unchanged).
- Why both quarters: accounts are free to make, so fake accounts alone must never cut anyone. Cutting a reachable validator takes a quarter of the mining. Healthy validators sit around 1%; validator 6 is at 49% of miners and 39% of mining, so it gets cut.
- Consequence of "out of reach" (unchanged): its statement is left out of the checkpoint, so no pay for the hour, and it counts as a miss toward the 6-miss rule (PR 200) that takes it out of the vote.
- This is each validator's local judgment, not a consensus rule. Seats run it as soon as they autoupdate to 1.11.5. Non-seat validators still on 1.11.4 use the old rule; the closer already copes with validators disagreeing on who is reachable (`closer::tests::validators_that_differ_on_who_can_be_reached_still_close`).

## Tally bug (fixed on the branch)

The Market's Staking list (`miners_report` in `crates/market/src/wallets.rs`) read shares incrementally with `Request::Shares { after: last_share }`. Validators keep shares in a `BTreeSet` sorted by (account, nonce), not by arrival, so new shares land anywhere and reading on from the last one missed most of them. The count went stale.

Fix: re-read every share from the start on each call (the directory calls it at most once a minute; about 3 pages of 20,000), and keep the last full read if no validator answers. The node's own tally was never affected (it adds each share as it arrives).

## Validator card (done on the branch)

- `crates/market/src/validators.rs`: the "reachable" check now fails with: "37 of 76 miners (39% of the mining) could not reach this validator at 91.86.200.27:7101 this hour. Open that port to everyone, and allow enough connections for all of them." `MinersSay` gained `miners` and `miners_against`.
- Wallet 2.0 (`apps/wallet/frontend`): new label in `src/labels.ts`, pattern in `src/features/staking/copy.ts`, translations in all 14 `src/locales/*.json`. The owner sees it under Health checks on their validator page; the card in the list shows "Wallets can't reach it." and greys the validator out. Wallets on older releases still get the English sentence from the Market.

## Other files touched

- `docs/delegation.md`: rule description.
- `web/src/app/developers/validators/page.tsx`: "too few connections for everyone" + advice to use the service file and not lower `--max-connections`.
- `web/src/content/changelog.ts`: new 1.11.5 entry with `unreleased: true` (the release must clear it).
- `Cargo.toml` / `Cargo.lock`: version 1.11.5.

## Tests run (all passed)

- `cargo test --release -p orien-net --lib`: 47 passed. New tests in `reach.rs`: `half_the_miners_failing_it_cut_it` (epoch 785's real shape), `most_miners_failing_it_cut_it_though_their_work_is_less`, `fake_accounts_cut_nobody`.
- `cargo test --release -p orien-market validators`: passed (the full Market suite was still running at pause; `rays::settling_drops…` can fail depending on the week, unrelated).
- Wallet frontend: `pnpm install && pnpm test`: 143 passed, including localization (every label in all 14 languages).
- Not run: the devnet suite. If you run it: `cargo test --release -p orien-net --test devnet -- --test-threads=2` (at 4 threads two unrelated tests time out). `a_validator_most_miners_cannot_reach_earns_nothing` covers the reach path.

## How to re-check live

The throwaway program is in commit `34d5d2b` (`crates/net/examples/reach_check.rs`). A built copy is at `~/Library/Caches/orien-reachcheck` on the Mac:

`cargo run --release -p orien-net --example reach_check -- web/public/network/genesis.json`

It prints each validator's wallet-style answer count and release, then decodes every share of the hour per validator and per account. Read-only.

## What's left

1. Review the branch, open a PR, merge (squash). The project's standing rule lets the thread merge its own PR once checks pass.
2. **Needs the person's explicit go:** node release 1.11.5 (`deploy/release.sh` on the Mac; clear `unreleased: true` on the 1.11.5 changelog entry; seats autoupdate within the hour at a calm checkpoint).
3. **Needs the person's explicit go:** Market deploy (`deploy/market.sh`) so the Staking card shows the warning and the count stops going stale. It must build on what's live now; see `wallet-2-releases.md` notes in project memory.
4. **Needs the person's explicit go:** site publish (`deploy/site.sh`) for the validators page and changelog.
5. The translated card text ships with the next wallet release.
6. Not checked yet: whether validator 6 left the vote after the 15:30 UTC (7:30 AM PT) checkpoint via the 6-miss rule (it sent no statements from epoch 780, so 780-785 = 6 misses). Rerun the check program after 15:35 UTC: a benched validator stays listed with weight 1.
