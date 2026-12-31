# Orien Passport · Stamp catalogue

The Live wallet shows existing profile badges and private registers for Life on Orien, Orienverse, Makers & Network and Encounters & Discoveries. Stamps grant no ORN, Rays or account privileges.

## The first experience

Someone opens their passport and finds the stamps their history supports. They tap Hatch Day and see which Orien hatched and when, if that information is still available. A visitor sees one spread with the member ID and public profile achievements. Personal exchanges, notes, designs, dates and registers stay private.

Keep nine impressions per full page. Let the book fill in the order things happened. The groups below organize the artwork and rollout. They do not require nine empty outlines on every page. In the owner's view, a separate **Find a stamp** sheet can suggest three things to try. Friends never see missing stamps or progress counters.

For **The Reply**, the hint could read “Join a conversation on someone else’s post. Come back when they reply.” The finished stamp shows two swallows facing one another. Its private detail can link back to the thread while the post remains available.

## New stamps in Live

Market marks existing awards as seen once when installing notifications. Dated private grants and current profile badges can then appear in the signed-in member’s inbox. Undated historical grants remain quiet. The lightweight request count also returns the unread design keys, without personal notes, exchange artwork or partners.

The Live wallet checks the inbox every 30 seconds while visible and on return. A brief banner groups new awards. The notification bell lists each unseen stamp and the owner’s cover shows a gold ribbon with a count. Opening the bell or dismissing the banner leaves the awards unread.

Choosing an award takes the owner to its impression and earning details. The press lands after the page turn. Reduced motion displays the ink immediately. Leaving before the impression finishes keeps it unread. Viewing an earned stamp clears that notice across devices on the next sync. Replay on an earned stamp is local and never grants a second award.

## How to read the catalogue

- **History** means retained records can potentially establish the condition. Check actual coverage before rollout. Record a date only when the qualifying event itself is known.
- **Partial** means some accounts can qualify from surviving evidence. A last help time or feed counter cannot establish a first date.
- **New** means start counting when the relevant server event is recorded. Never infer an exchange from messages or infer attendance from account age.
- Each numbered design is earned once per account unless an edition is specified. An earlier milestone counts toward later ones. Do not multiply grants across wallets, pets, devices or reinstalls.

## 01–09 · Existing profile stamps

Keep the nine designs in Live. The first spread follows the badges returned by the profile. Holder stays public. It shows the 10,000 ORN threshold without displaying the member’s balance. The historical retention rules below are proposals for the permanent system.

| Stamp | What qualifies | Treatment |
|---|---|---|
| 01 First Light | Linked a wallet before 14 December 2026 UTC, using the existing early-member rule | Historical, closed |
| 02 Bug Hunter | A reported issue was marked resolved | Historical |
| 03 Mining | A linked wallet earned mining rewards in 168 consecutive qualifying epochs | Historical |
| 04 Linked Wallet | The profile has a verified wallet link | Current |
| 05 Referrer | A referral met Orien’s existing qualification rule | Historical |
| 06 Collector | Owns an Orien Collectable | Current |
| 07 Team | Has the team designation | Current |
| 08 Validator | Has the validator designation | Current |
| 09 Holder | The existing 10,000 ORN badge is active | Current, public |

Current stamps stay on a separate profile page. Losing a role removes the current claim. Historical stamps survive changes of role, wallet and rank. A manually granted badge should follow the same review and correction process as its source.

## 10–18 · Life on Orien

**Available in Live.** The owner’s first spread after the ID page shows the register on the left and earned stamps on the right. Tap a register entry for its earning rule. Visitors see only the profile spread.

[Market](../crates/market/src/passport/life.rs) stores one award per account and design. The signed-in passport response includes a `life` map. An absent key means no award, a number is the earned time in Unix seconds, and a null value confirms an award with an unknown original date. Previously recorded village contributions fall into that last category. The wallet displays dates in UTC.

The Community watcher checks qualifying posts, replies and published videos each minute and records mining awards after checkpoint or wallet changes. New hatches, votes on another member’s poll and contributions record awards with the underlying action. Crew goal eligibility counts before the weekly Rays cap. For older goals only recorded goal grants prove credit.

| Stamp | Earn it by | Illustration | Evidence |
|---|---|---|---|
| 10 First Words | Publish an original top-level Community post that stays visible for 24 hours. A repost or reply does not count. | Teal fountain pen over a folded letter | History |
| 11 The Reply | Reply to another member’s original post and receive a direct reply from that author. Both replies must survive 24 hours. | Two vermilion swallows on a wire | History |
| 12 Through the Lens | Publish an original Community photo post that stays visible for 24 hours. Uploaded drafts and reposts do not count. | Indigo bellows camera beside a mountain print | History |
| 13 Hatch Day | Hatch an Orien. Use the earliest supported hatch across the active pet and pets at home. | Ochre egg breaking beneath a tiny sunrise | History |
| 14 Helping Hand | Make one accepted contribution to an Orienverse village project. | Green watering can beside the village fountain | Partial |
| 15 Have Your Say | Vote before another member’s Community poll closes. The journal records the time and omits the choice. | Violet speaking horn and ballot | History |
| 16 First Spark | Receive a positive mining reward at a settled checkpoint on or after wallet verification. Market must be able to match the wallet to one eligible account. | Copper lantern illuminating a crystal seam | History |
| 17 All Together | Receive credit for a weekly Crew goal as a participant. Joining the Crew alone does not count. | Navy rowboat with three oars crossing a wave | Partial |
| 18 Take One | Publish an OrienTube video that is ready and visible to members for 24 hours. | Burgundy projector casting a beam of stars | History |

A single original photo post can earn both First Words and Through the Lens. Celebrate them together. One thoughtful exchange is enough for The Reply. Repeated posting gives no extra credit.

### Art direction for the next proof

Use the same illustrated ink style as the first nine. Set the inscription on the top edge and the confirmed date below in the existing passport date format. If only the achievement is known, use the lower caption below. Keep the long name and full earning rule in the enlarged view.

| Design | Upper inscription | Lower caption | Shape |
|---|---|---|---|
| 10 | FIRST WORDS | COMMUNITY | Round |
| 11 | THE REPLY | DIALOGUE | Oval |
| 12 | SNAPSHOT | PHOTOGRAPH | Scalloped rectangle |
| 13 | HATCH DAY | ORIENVERSE | Oval |
| 14 | HELPING HAND | VILLAGE | Round |
| 15 | HAVE YOUR SAY | COMMUNITY | Ticket |
| 16 | FIRST SPARK | MINING | Hexagon |
| 17 | ALL TOGETHER | CREW | Oval |
| 18 | TAKE ONE | ORIENTUBE | Cinema ticket |

Show three rows on the proof sheet. On the personal page, use the actual award order. Keep the central picture recognizable at roughly 100 pixels, use a single ink per design and allow only outer borders to touch. Enlarge the same artwork when tapped.

## 19–27 · Orienverse

| Stamp | Earn it by | Illustration | Evidence |
|---|---|---|---|
| 19 Local | Feed the same Orien on 7 different pet days. | Cottage with one lit window | History |
| 20 Regular | Reach 30 fed days with one Orien. | A flowering tree beside the cottage | History |
| 21 Legend | Reach 100 fed days with one Orien. | The same cottage under an aurora | History |
| 22 Family Tree | Hatch an egg produced by nesting. Starting a nest is not enough. | Two branches forming a nest | History |
| 23 Village Builder | Contribute successfully to three distinct types of village project. Each project type counts once across districts. | Fountain, observatory and lighthouse on a skyline | New |
| 24 The Split | Clear chapter 1, stage 10 of Back Through the Checkpoints. | A lightning bolt dividing a peak | History |
| 25 The Rewind | Clear chapter 2, stage 10. | An hourglass with sand flowing upward | History |
| 26 The First Checkpoint | Clear chapter 3, stage 10. | A restored sun rising through an arch | History |
| 27 Under the Big Top | Finish a settled Carnival Arena season with at least 10 wins and losses combined. Defences alone do not count. | Striped pavilion with crossed pennants | History |

Fed days need not be consecutive. Use the existing pet counter. Check every resident separately. Three pets with ten fed days each do not qualify for Regular. The three cottage designs form one landscape when viewed together in the catalogue.

## 28–36 · Makers & Network

**Available in Live on pages 07–08.** Market checks poll closures, original posting days and settled Crew weeks in the Community watcher. Crew progress counts personal qualifications before the weekly Rays cap. Older weeks rely on surviving goal grants and a settlement record. Bonus tiers count toward their parent goal. For a saved Collectable, a successful ownership check can confirm The Curator even when the original date is unavailable. Future selections record the time immediately.

| Stamp | Earn it by | Illustration | Evidence |
|---|---|---|---|
| 28 Listening Post | Run a Community poll that closes with votes from five distinct other members. Count participation only. Market skips suspended authors during settlement. | Five ballots falling into a brass box | History |
| 29 Storyteller | Publish original Community posts on five distinct UTC days. Each must remain visible for 24 hours. Replies and reposts are excluded. | Quill, inkwell and scroll | History |
| 30 The Curator | Feature an owned Collectable on your profile. A saved selection must still be valid when checked. | Framed miniature under a gallery lamp | Partial |
| 31 Round the Clock | Earn positive mining rewards in 24 distinct settled epochs. Gaps are fine. | A 24-hour dial divided into sun and moon | History |
| 32 Deep Vein | Earn positive mining rewards on 30 different UTC dates. Multiple rigs on one day still count once. | Cutaway of a mine with three tunnels | History |
| 33 Four Seasons | Earn positive mining rewards in each of four consecutive calendar quarters, using UTC. | A wheel of blossom, sun, leaf and snowflake | History |
| 34 Old Hands | Qualify for a Crew goal in four different settled Crew weeks. Changing crews does not reset progress. | Four knots in a climbing rope | Partial |
| 35 Full House | Personally qualify for three distinct goals in one Crew during one settled week. | A pennant with three embroidered stars | Partial |
| 36 A Year Here | Return to Orien on or after the first anniversary of your account creation. | An engraved tree ring with a small sun | New |

For mining history, count only epochs with evidence of a verified ownership link at the relevant time. Count each epoch once across eligible wallets. Avoid implying that a payment timestamp is the start of a mining session. For A Year Here, use the original account date in UTC and the last day of February in a non-leap anniversary year.

## 37–45 · Encounters & Discoveries

**Available in Live.** [Market](../crates/market/src/passport/discoveries.rs) counts completed exchanges for both participants. No mini app is required. The owner’s register shows progress toward each threshold. Countries are optional labels on personal stamps.

| Stamp | Earn it by | Illustration | Evidence |
|---|---|---|---|
| 37 Signature | Save your own personal stamp. A previously saved design counts without a date on first sync. Using the default design in an exchange does not qualify. Choose Save stamp to sync the design privately across devices. | Wooden stamp and fresh impression | Partial |
| 38 First Exchange | Complete a two-way personal stamp exchange with another member. | Two envelopes crossing in flight | History |
| 39 Kind Words | Receive a personal note with a stamp in a completed exchange. | Pen and heart-sealed letter | History |
| 40 Small Circle | Exchange stamps with five different people. | Five friends around a star | History |
| 41 Across the Water | Receive stamps representing five different countries from five different people. | A compass floating in a bottle | History |
| 42 Full Album | Exchange stamps with 25 different people. | Open album with a ribbon | History |
| 43 Around the World | Receive stamps representing 25 different countries from 25 different people. | A globe wrapped in a flight path | History |
| 44 Old Friends | Complete another exchange with the same person at least 365 days after the first. | Two postmarks joined by an olive branch | History |
| 45 Night Shift | Find and tap the seal above a completed Orienverse observatory during village night. | Telescope and constellation | New |

Night Shift stays out of the public catalogue. The owner sees a hint until discovery. Market checks the current village day, district, observatory and night on the server.

## Two collections that keep growing

### Cover and personal design

The signed-in passport returns the saved design, cover colour and revision. Save stamp stores the design on Market. A local design made before sync stays on its original device until the owner explicitly saves it. If another device has changed the passport, refresh the settings and ask the owner to retry before replacing anything. Changes to a design leave completed and pending exchanges intact.

The profile returns only the selected binding colour. It never exposes the private stamp, motto or country. Visitors have no catalogue, index or sample partner pages.

### Countries and personal stamps

Each member can design a personal seal and optionally choose a country to represent. Someone can exchange a personal seal without a country. Describe these as countries represented by people met on Orien. Do not imply travel, citizenship or verified residence.

1. A member requests an exchange from a profile or chat. Show both impressions before acceptance. Let each person include a brief private dedication.
2. Acceptance creates both impressions together, with one shared exchange ID and time. Decline, cancellation and expiry after seven days create none. Respect blocks and opt-outs. Allow one pending request per pair and a 30-day pause after a decline.
3. Keep personal seals in the exchange history with their optional country. There are no standalone country stamps. Store the choice as it was at exchange time. A later profile edit cannot rewrite the book.
4. Keep names, links, notes and country choices private by default. Never inspect message content, IP addresses, phone locale or GPS.
5. Count one distinct person for each distinct country toward a milestone. If one account changes its country, it cannot supply extra qualifying countries. Do not pay for exchanges or rank members by invitations sent.

### Events and history

Use a unique edition for each event. Publish the qualifying action, opening and closing times in UTC before it starts. A person receives each edition once. Historical editions stay closed after the window.

| Edition | Qualifying action | Artwork |
|---|---|---|
| Passport Launch | Open your own passport within the first seven full days of the public launch. Exclude Live test sessions. | An open booklet with an embossed gold sun |
| Orien Anniversary | Check in during the 48-hour anniversary event each November. Print the year on the design. | A birthday cake with a different skyline each year |
| Premiere Ticket | Check in during a designated OrienTube screening using an event-specific action. | A perforated cinema ticket illustrated for that film |
| Found Together | Help finish an announced community project while its event window is open. All recorded contributors qualify. | An incomplete mosaic that fills in when the project finishes |

## Evidence and implementation notes

These are source checks, not an audit of live accounts. Before awarding any stamps, run a read-only count for each rule against the available records and sample its edge cases. Report unknown dates separately. Keep the original nine badge mappings intact during the trial.

- [Current badge rules](../crates/market/src/badges.rs) and [the nine illustrations](../apps/wallet/frontend/src/features/passport/achievements.ts) define the starting point. Badge names alone do not establish award dates. Do not convert a recalculation time into an achievement date.
- [Community](../crates/market/src/community.rs) stores authors, reply targets, photos, removal state, polls and votes. Require human-authored posts and exclude reposts, suspended accounts and removed content. When a 24-hour condition is met, use its completion time.
- [Pets](../crates/market/src/pets.rs), [residents](../crates/market/src/pets/house.rs) and [nesting](../crates/market/src/pets/nesting.rs) support hatch and care rules. A cumulative fed-day count proves a threshold, not the day it was crossed. [Village help](../crates/market/src/pets/world/projects.rs) keeps the latest help time. Record project type for future contributions.
- [Adventure](../crates/market/src/battle/adventure.rs) stores stage clears. Use [chapter definitions](../crates/market/src/battle/strays.rs) and [settled Arena results](../crates/market/src/battle/arena.rs). Never require spending Rays for a stamp beyond the normal activity.
- [Mining history](../crates/market/src/explorer.rs) provides reward epochs. [Crew settlement](../crates/market/src/crews/weekly.rs) and [recorded grants](../crates/market/src/crews.rs) distinguish participation from membership. A goal grant proves participation, but a weekly cap can suppress a grant. Record eligibility before caps. Missing evidence is unknown.
- Retired On the Board and Opening Night records stay in the database. They no longer accrue or count toward either current collection. Have Your Say and Storyteller use their own evidence and dates.
- For new grants, save the account, stable design ID, edition, evidence reference, optional earned time and separate recorded time. Enforce uniqueness for account, design and edition. The server decides eligibility. Desktop, iPhone and Android read the same grants. Owners control visibility and can hide any stamp.
- Backfill quietly with one summary and no flood of messages. New grants can show one small notice that opens the relevant page. Keep the art in the app and private content out of notifications. Correct fraudulent or mistaken grants without rewriting unrelated history.

## Suggested build order

1. Draw 10–18 and review all nine together in Live at normal size and zoomed. Keep examples separate from earned stamps.
2. Validate the rule evidence and privacy defaults. Implement a private award history and test repeat login, account switching, missing evidence and duplicate events.
3. Add Orienverse stamps and pilot mutual personal exchanges. Keep country choices optional.
4. Add creator and network milestones and special events as their evidence becomes available.
