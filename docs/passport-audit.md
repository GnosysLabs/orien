# Passport release checks

Run `pnpm test:passport:audit` in `apps/wallet/frontend` with the desktop build prerequisites. Install the matching browser engines once with `pnpm exec playwright install webkit chromium`. Add `--deployment` to exercise the signed-out GET requests on the deployed Market. The default suite uses disposable accounts and temporary databases.

The [runner](../apps/wallet/frontend/tests/passport/audit.mjs) combines the [wallet catalogue checks](../apps/wallet/frontend/tests/passport.test.ts), Market rules, native Live request serialization and a [two-person browser exchange](../apps/wallet/frontend/tests/passport/run.mjs). The browser exercise substitutes a local transport for the native session. A successful run does not establish that a packaged wallet can open an authenticated production session.

## Release decisions

- **Holder** currently appears in the public profile badge list. Making it private by default would require changing the existing badge policy on Market. Hiding the stamp in the wallet alone would leave the public badge visible.
- **First Spark** uses the same verified checkpoint evidence as the longer mining milestones on this branch. Older grants are preserved. A current wallet link alone cannot reconstruct earlier ownership.
- **Signature** allows a legacy wallet to report a saved local seal without uploading it. That historical report is client-attested. An ordinary exchange with the default artwork grants no Signature.
- **Existing members** may have unseen awards that arrived after the first Market migration. Rehearse an upgrade with existing receipts before the public rollout. Do not clear genuine unread awards during a restart.

## Rule coverage

The numbers match the [stamp catalogue](passport-stamps.md). Market tests cover the earning conditions in groups. Each key has a separate wallet mapping check. The [profile fixture](../crates/market/src/passport/profile_tests.rs) supplies a validator seat and checkpoint data to the real badge refresh. The [Market passport modules](../crates/market/src/passport) contain the remaining rule tests, supplemented by Crew, referral and village tests.

### Profile achievements

Market’s badge refresh reads wallet proofs, reports, referrals, Collectables, validator seats and mining checkpoints. The first nine stamps mirror current badges. The historical retention and default privacy ideas in the catalogue remain proposals.

| # | Stamp | Key | What the audit checks |
|---|---|---|---|
| 1 | First Light | `early` | Only a currently linked wallet proven before 14 Dec 2026 UTC qualifies automatically. A proof at midnight is too late. |
| 2 | Bug Hunter | `bughunter` | A resolved issue counts for its reporter. An open issue earns nothing. |
| 3 | Mining Streak | `streak` | 168 consecutive mining epochs on one linked address. A missing epoch, a zero reward or a fee breaks the run. |
| 4 | Linked Wallet | `verified` | One proven wallet is enough. An unproven wallet and a manual Verified grant are rejected. |
| 5 | Referrer | `referrer` | A qualified referral requires ten distinct mining checkpoints under the referral rules. A claim alone is insufficient. |
| 6 | Collector | `collector` | Owning a Collectable qualifies, including a founder’s piece. Losing the last piece removes the automatic badge. |
| 7 | Orien Team | `team` | A manual designation survives automatic recalculation. Revoking it removes it. |
| 8 | Validator | `validator` | A verified address that matches the account behind a validator seat earns the badge. Manual designations also work. |
| 9 | Holder | `holder` | Combined spendable balance across verified addresses must reach 10,000 ORN. One base unit below fails. This badge is public. |

### Life on Orien

Database triggers, Community settlement and simulated rewards check the nine grants. Prior contributions without a reliable day stay undated.

| # | Stamp | Key | What the audit checks |
|---|---|---|---|
| 10 | First Words | `words` | Original top-level Community post still visible at 24 hours. Reposts, replies and removed posts are excluded. |
| 11 | The Reply | `reply` | Another author answers a direct reply to their original post. Both replies must remain visible for 24 hours. |
| 12 | Through the Lens | `snapshot` | Original photo post with the author’s attached picture survives 24 hours. |
| 13 | Hatch Day | `hatch` | Earliest supported hatch across the active Orien and those at home. Reopening keeps the original date. |
| 14 | Helping Hand | `help` | A successful contribution counts. Full projects roll back. Legacy helper records without a reliable first date stay undated. |
| 15 | Have Your Say | `voice` | Vote on someone else’s poll before closing. Self-votes and votes at the deadline fail even after a backfill. |
| 16 | First Spark | `spark` | First positive, settled mining epoch with a timestamp on or after an unambiguous wallet proof. The branch preserves prior grants. |
| 17 | All Together | `together` | Personal weekly Crew goal credit qualifies even at the weekly Rays cap. An invitation alone does not. |
| 18 | Take One | `film` | An OrienTube video stays ready and visible for 24 hours. A hold restarts the timer when the video returns. |

### Orienverse

Tests use separate residents, nesting records, project contributions, chapter clears and Arena settlement. Simulated time advances the long milestones.

| # | Stamp | Key | What the audit checks |
|---|---|---|---|
| 19 | Local | `local` | Seven different feeding days for one Orien. Extra meals on one day do not count. Missed days are allowed. |
| 20 | Regular | `regular` | 30 feeding days for a single Orien, including a resident at home. Days from separate Oriens do not combine. |
| 21 | Legend | `legend` | 100 feeding days for a single Orien. The first recorded crossing survives reopening. |
| 22 | Family Tree | `family` | An egg from nesting must actually hatch. Starting the nest is insufficient. |
| 23 | Village Builder | `builder` | Accepted contributions to three project types. The same type in another district counts once. |
| 24 | The Split | `split` | Chapter 1, stage 10 cleared. Stage 9 is too early. |
| 25 | The Rewind | `rewind` | Chapter 2, stage 10 cleared. The chapter has its own key and clear time. |
| 26 | The First Checkpoint | `checkpoint` | Chapter 3, stage 10 cleared. Backfill preserves the original clear time. |
| 27 | Under the Big Top | `carnival` | At least ten wins plus losses in one settled Carnival season. Nine battles or an unsettled season fail. |

### Makers & Network

Tests use UTC date boundaries, the same account across multiple wallets, a leap-day anniversary, settled Crew weeks and ownership changes.

| # | Stamp | Key | What the audit checks |
|---|---|---|---|
| 28 | Listening Post | `poll` | Poll closes with five distinct other voters. Four plus the author fails. The branch skips suspended authors. |
| 29 | Storyteller | `story` | Original posts on five different UTC days. Each must survive 24 hours. Several posts on one day count once. |
| 30 | The Curator | `curator` | Feature a Collectable you own. The wrong owner is rejected. Taking the feature down later keeps the achievement. |
| 31 | Round the Clock | `clock` | 24 distinct settled mining epochs after verification. Multiple wallets in the same epoch earn one credit. |
| 32 | Deep Vein | `vein` | 30 separate UTC reward dates. Additional rewards that day do not advance the count. |
| 33 | Four Seasons | `seasons` | Earn mining rewards in four consecutive UTC calendar quarters. A skipped quarter resets the run. |
| 34 | Old Hands | `knots` | Personally qualify in four settled Crew weeks. Changing crews does not double count a week. |
| 35 | Full House | `pennant` | Three distinct goals in one crew and settled week. Bonus tiers and goals across crews cannot inflate the count. |
| 36 | A Year Here | `anniversary` | Return on or after the first UTC anniversary. A 29 February signup qualifies on 28 February the next year. A background sweep alone fails. |

### Encounters & Discoveries

The browser exchange uses two isolated members. Market tests add 25 partners, a repeat exchange after 365 days, blocked or expired requests and a time-controlled observatory visit.

| # | Stamp | Key | What the audit checks |
|---|---|---|---|
| 37 | Signature | `signature` | Save a seal or report a legacy local save. Sending or accepting with the default design no longer consumes the first-save award on the branch. |
| 38 | First Exchange | `exchange` | Both members earn credit on acceptance. Pending, rejected, cancelled and expired offers do not qualify. |
| 39 | Kind Words | `dedication` | Receive a nonblank note in a completed exchange. The author does not earn it for writing the note. |
| 40 | Small Circle | `circle` | Complete exchanges with five different people. Repeat partners count once. |
| 41 | Across the Water | `bottle` | Five distinct countries represented by five distinct partners. Blank or invalid countries do not count. |
| 42 | Full Album | `album` | 25 different partners. The pending 25th request does not qualify. |
| 43 | Around the World | `globe` | 25 distinct country and partner matches. Repeated countries cannot add credit. |
| 44 | Old Friends | `friends` | Another accepted exchange with the same person at least 365 days after the first acceptance. A pending repeat earns nothing. |
| 45 | Night Shift | `telescope` | Claim the seal at a finished observatory at night with the correct visit ticket. Wrong visits, day and stale tickets fail. Repeat claims preserve the date. |

## Read-only counts

The optional [counts query](passport-counts.sql) reports one row per design, unknown dates for private awards, future dates, potential First Spark discrepancies and unread totals. Run it separately with `sqlite3 -readonly -header /path/to/market.db < docs/passport-counts.sql` on a trusted snapshot or an authorized host. It returns no names, wallet addresses, exchange records or message text. Keep the results outside the repository.
