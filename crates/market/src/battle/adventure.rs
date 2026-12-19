//! The adventure "Back Through the Checkpoints": which stages are open,
//! the battles kept for replay, and the Rays they pay within a daily cap.
//!
//! Stages open in order. Stage 1 of chapter 1 is open from the start, each
//! next stage once the one before is cleared, and a chapter once the boss
//! of the chapter before it is calmed. Cleared stages can be played again.
//!
//! One battle at a time: starting another ends an unfinished one as lost,
//! as leaving it does. A lost battle just ends; Oriens never get hurt.
//!
//! A battle is kept as its seed, both sides' fighters as they entered, the
//! sky it started under and the player's picks, step by step (one number a
//! step: a move 0 to 3 or a swap 4 to 6). Every request plays it again from
//! those (engine.rs `Battle::replay`), so an app can't fake a win, any
//! battle can be checked, and a later change to anyone's Orien (or to the
//! Strays) never changes a kept battle.
//!
//! Each battle keeps the `rules` it was played under: 1 for the first, card
//! and energy battles, 2 for the turn-based moves and swaps. A battle
//! still playing under rules 1 is ended as lost when it is next looked at,
//! and one of those is never played again from its old picks.
//!
//! Rays, within a game cap of 20 a UTC day of their own, outside the 30 a
//! day of social Rays and the streak (like the lucky wheel's):
//! - The first win of each stage while able to earn: 3 Rays, 20 for a
//!   chapter's boss (141 in all). A win while unable to earn still clears
//!   the stage; its Rays wait for a later win there while able.
//! - The daily goal: 3 wins in a UTC day pay 10 Rays, once a day for an
//!   account and once a day for a connection (told apart as the lucky
//!   wheel does).
//! - What doesn't fit under the cap stays owed and is paid, oldest first,
//!   on later days whenever the player wins or opens the adventure while
//!   able to earn.
//!
//! Able to earn: what the lucky wheel asks (a verified wallet, an account
//! that may earn Rays, 3 hours mined with that wallet in the last 24),
//! every one of your own Oriens in the team fed today, and not a free shop
//! account. Borrowed Oriens earn their owners nothing.
//!
//! Amounts are in hundredths of a Ray, as rays.rs counts them.

use std::collections::HashMap;
use std::f64::consts::PI;

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cards::{self, CLASSES, Card, Class, Stats};
use super::engine::{Battle, Boss, Event, Fighter, Outcome, Setup, fighter_json};
use super::growth;
use super::strays::{self, CHAPTER_NAMES, CHAPTERS, STAGES};
use super::team::{self, Member};
use crate::rays::{Kind, RAY};
use crate::store::{Store, random};

const DAY: u64 = 24 * 3600;
/// First-clear Rays for a stage and for a chapter's boss.
pub const FIRST_CLEAR: i64 = 3 * RAY;
pub const BOSS_CLEAR: i64 = 20 * RAY;
/// Wins in a UTC day that meet the daily goal, and what it pays.
pub const GOAL_WINS: i64 = 3;
pub const GOAL: i64 = 10 * RAY;
/// The most battles pay in a UTC day.
pub const DAILY_CAP: i64 = 20 * RAY;
/// Oriens in a team at most, and borrowed ones among them.
pub const TEAM: usize = 3;
pub const MOST_BORROWED: usize = 2;
/// The battle rules new battles are played under (1: the card battles).
pub const RULES: i64 = 2;
/// Seconds in one Orienverse outing (pets/world/life.rs TURN, world.ts turnSeconds).
const TURN: f64 = 90.0;

// What the player is told, in plain words the apps translate.
pub const NO_STAGE: &str = "There is no such stage.";
pub const STAGE_LOCKED: &str = "Clear the stage before this one first.";
pub const CHAPTER_LOCKED: &str = "Calm the previous chapter's boss to open this one.";
pub const TEAM_SIZE: &str = "Pick one to three Oriens for your team.";
pub const TEAM_TWICE: &str = "Each Orien can be in the team only once.";
pub const TOO_MANY_BORROWED: &str = "You can borrow at most two Oriens.";
pub const BORROW_OWN_FIRST: &str = "Add all of your own Oriens before borrowing.";
pub const BORROW_FULL: &str = "You already have three Oriens, so you can’t borrow any.";
pub const NO_ORIEN: &str = "Adopt an Orien to go on the adventure.";
pub const OWN_NEEDED: &str = "Bring at least one Orien of your own.";
pub const NOT_YOURS: &str = "That Orien isn't yours.";
pub const CANT_BORROW: &str = "You can only borrow Oriens from your crew or your district.";
pub const OVER: &str = "This battle is over.";
pub const STALE_ROUND: &str = "That round was already played. Open the battle again to carry on.";
// Why a win pays no Rays now.
pub const FREE_ACCOUNT: &str = "Free shop accounts don't earn Rays from battles.";
pub const VERIFY_WALLET: &str = "Verify a wallet to earn Rays from battles.";
pub const CANT_EARN: &str = "This account can't earn Rays right now.";
pub const MINE_FIRST: &str = "Mine with your verified wallet for 3 hours in a day to earn Rays from battles.";
pub const FEED_FIRST: &str = "Feed your Oriens today to earn Rays from battles.";
pub const CAPPED: &str = "That's today's 20 Rays from battles. The rest comes on a later day.";

/// Something the player can change, said in words the apps show.
#[derive(Debug)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refusal {}

/// A battle that isn't there, or is someone else's.
#[derive(Debug)]
pub struct Missing;

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("no such battle")
    }
}

impl std::error::Error for Missing {}

fn no(reason: impl Into<String>) -> anyhow::Error {
    Refusal(reason.into()).into()
}

/// One Orien in a team, as asked for and kept: its id, and whether it is borrowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub id: i64,
    #[serde(default)]
    pub borrowed: bool,
}

/// A fighter as kept with its battle.
#[derive(Serialize, Deserialize)]
struct Kept {
    name: String,
    class: String,
    cards: Vec<String>,
    eyes: Option<String>,
    /// Vigor, speed, spirit, focus.
    stats: [i32; 4],
    health_pct: i32,
    damage_pct: i32,
    boss: Option<String>,
    look: Value,
}

fn boss_key(boss: Boss) -> &'static str {
    match boss {
        Boss::Split => "split",
        Boss::Rewind => "rewind",
        Boss::FirstCheckpoint => "first_checkpoint",
    }
}

impl Kept {
    fn of(f: &Fighter) -> Kept {
        Kept {
            name: f.name.clone(),
            class: f.class.key().into(),
            cards: f.cards.iter().map(|c| c.key.to_string()).collect(),
            eyes: f.eyes.map(str::to_string),
            stats: [f.stats.vigor, f.stats.speed, f.stats.spirit, f.stats.focus],
            health_pct: f.health_pct,
            damage_pct: f.damage_pct,
            boss: f.boss.map(|b| boss_key(b).to_string()),
            look: f.look.clone(),
        }
    }

    fn fighter(self) -> Result<Fighter> {
        let class = CLASSES.into_iter().find(|c| c.key() == self.class).with_context(|| format!("no class {}", self.class))?;
        let cards: Vec<&'static Card> =
            self.cards.iter().map(|k| cards::by_key(k).with_context(|| format!("no card {k}"))).collect::<Result<_>>()?;
        let cards: [&'static Card; 4] = cards.try_into().map_err(|_| anyhow!("a fighter has four cards"))?;
        let eyes = match &self.eyes {
            Some(eyes) => Some(cards::trait_of(eyes).with_context(|| format!("no eyes {eyes}"))?.eyes),
            None => None,
        };
        let boss = match self.boss.as_deref() {
            None => None,
            Some("split") => Some(Boss::Split),
            Some("rewind") => Some(Boss::Rewind),
            Some("first_checkpoint") => Some(Boss::FirstCheckpoint),
            Some(other) => bail!("no boss {other}"),
        };
        let [vigor, speed, spirit, focus] = self.stats;
        Ok(Fighter {
            name: self.name,
            class,
            cards,
            eyes,
            stats: Stats { vigor, speed, spirit, focus },
            health_pct: self.health_pct,
            damage_pct: self.damage_pct,
            boss,
            look: self.look,
        })
    }
}

/// The battle a kept seed, sides and sky start.
fn setup_of(seed: u64, sides: &str, boost: Option<&str>, night: bool) -> Result<Setup> {
    let [player, strays]: [Vec<Kept>; 2] = serde_json::from_str(sides)?;
    let side = |kept: Vec<Kept>| kept.into_iter().map(Kept::fighter).collect::<Result<Vec<_>>>();
    let weather = match boost {
        Some(key) => Some(CLASSES.into_iter().find(|c| c.key() == key).with_context(|| format!("no class {key}"))?),
        None => None,
    };
    Ok(Setup { seed, sides: [side(player)?, side(strays)?], weather, night })
}

/// A kept battle.
struct Row {
    id: i64,
    account: i64,
    chapter: u8,
    stage: u8,
    team: Vec<Slot>,
    setup: Setup,
    picks: Vec<Vec<u8>>,
    /// The battle rules it was played under.
    rules: i64,
    /// playing, won or lost.
    status: String,
    result: Option<Value>,
}

impl Row {
    /// Plays it again from its seed and picks. One played under the old
    /// rules is never played again from its picks: it shows as it began.
    fn replay(&self) -> Result<Battle> {
        if self.rules != RULES {
            return Ok(Battle::new(self.setup.clone()));
        }
        let (battle, _) = Battle::replay(self.setup.clone(), &self.picks).with_context(|| format!("battle {} no longer replays", self.id))?;
        Ok(battle)
    }

    /// As the apps get it. A battle left before its end shows as lost.
    fn json(&self, battle: &Battle, log: &[Event]) -> Value {
        let mut state = battle.view();
        if self.status == "lost" && battle.outcome().is_none() {
            state["outcome"] = json!("lost");
        }
        json!({
            "id": self.id,
            "chapter": self.chapter,
            "stage": self.stage,
            "stage_name": strays::stage(self.chapter, self.stage).map(|s| s.name).unwrap_or_default(),
            "state": state,
            "log": log,
            "result": self.result,
        })
    }
}

/// Hundredths of a Ray as the apps show Rays: whole when whole.
fn rays(hundredths: i64) -> Value {
    if hundredths % RAY == 0 { json!(hundredths / RAY) } else { json!(hundredths as f64 / RAY as f64) }
}

/// What winning a stage the first time pays.
fn clear_rays(boss: bool) -> i64 {
    if boss { BOSS_CLEAR } else { FIRST_CLEAR }
}

/// Why stage `n` of `chapter` isn't open yet, given the stages cleared.
fn locked(cleared: &HashMap<(u8, u8), bool>, chapter: u8, n: u8) -> Option<&'static str> {
    if chapter > 1 && !cleared.contains_key(&(chapter - 1, STAGES)) {
        Some(CHAPTER_LOCKED)
    } else if n > 1 && !cleared.contains_key(&(chapter, n - 1)) {
        Some(STAGE_LOCKED)
    } else {
        None
    }
}

/// How light it is in the Orienverse at unix time `at`, from 0 to 1, as the
/// app works it out (world.ts `daylight`, on the scene's clock: unix seconds).
pub fn daylight(at: u64) -> f64 {
    (1.0 + ((at as f64 / TURN - 2.7) * PI / 4.0).cos()) / 2.0
}

/// The class a district's weather favours: clear days Solar, clear nights
/// Astral, rain Tidal, fog Grove, wind and storms Storm, snow Ember.
pub fn boost(weather: &str, night: bool) -> Option<Class> {
    Some(match weather {
        "clear" if night => Class::Astral,
        "clear" => Class::Solar,
        "rain" => Class::Tidal,
        "fog" => Class::Grove,
        "wind" | "storm" => Class::Storm,
        "snow" => Class::Ember,
        _ => return None,
    })
}

/// The sky over a battle.
pub struct Sky {
    pub weather: &'static str,
    pub night: bool,
    pub boost: Option<Class>,
}

impl Sky {
    pub fn json(&self) -> Value {
        json!({ "weather": self.weather, "night": self.night, "boost": self.boost.map(Class::key) })
    }
}

/// The sky over `account`'s home district (district 0 without one) at `at`.
pub fn sky(store: &Store, account: i64, at: u64) -> Result<Sky> {
    let district = team::home_district(store, account)?.unwrap_or(0);
    let weather = crate::pets::world::life::weather_at(district, at);
    let night = daylight(at) < 0.5;
    Ok(Sky { weather, night, boost: boost(weather, night) })
}

impl Store {
    pub(crate) fn create_battle_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "-- Adventure battles, kept to be played again from their seed and picks.
             CREATE TABLE IF NOT EXISTS battles (
                 id INTEGER PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 chapter INTEGER NOT NULL,
                 stage INTEGER NOT NULL,
                 seed INTEGER NOT NULL,
                 -- Who was fielded, front first: [{\"id\":..,\"borrowed\":..}].
                 team TEXT NOT NULL,
                 -- Both sides' fighters as they entered, the player's first.
                 sides TEXT NOT NULL,
                 -- The player's picks: a list of one number (a move 0 to 3, a swap 4 to 6) for each step played.
                 picks TEXT NOT NULL DEFAULT '[]',
                 -- The district's weather and night it started under, and the class favoured.
                 weather TEXT NOT NULL,
                 night INTEGER NOT NULL,
                 boost TEXT,
                 -- playing, won or lost.
                 status TEXT NOT NULL DEFAULT 'playing',
                 started INTEGER NOT NULL,
                 ended INTEGER,
                 -- What its end paid, as the app was told.
                 result TEXT
             );
             CREATE INDEX IF NOT EXISTS battles_by_account ON battles(account, status, ended);
             -- Stages cleared, and when their first-clear Rays were earned.
             CREATE TABLE IF NOT EXISTS battle_progress (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 chapter INTEGER NOT NULL,
                 stage INTEGER NOT NULL,
                 cleared INTEGER NOT NULL,
                 rewarded INTEGER,
                 PRIMARY KEY (account, chapter, stage)
             );
             -- Rays earned in battles: kind 'first' (target: chapter * 100 +
             -- stage) or 'goal' (target: the UTC day). Hundredths of a Ray.
             CREATE TABLE IF NOT EXISTS battle_rewards (
                 id INTEGER PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 kind TEXT NOT NULL,
                 target INTEGER NOT NULL,
                 amount INTEGER NOT NULL,
                 battle INTEGER,
                 at INTEGER NOT NULL,
                 UNIQUE (account, kind, target)
             );
             -- What was paid of them, within the daily cap: each one a Rays
             -- event of kind 'battle' whose target is the payment.
             CREATE TABLE IF NOT EXISTS battle_payouts (
                 id INTEGER PRIMARY KEY,
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 amount INTEGER NOT NULL,
                 day INTEGER NOT NULL,
                 at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS battle_payouts_by_account ON battle_payouts(account, day);
             -- Daily goals paid: once a day for an account and for a connection.
             CREATE TABLE IF NOT EXISTS battle_goals (
                 account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 day INTEGER NOT NULL,
                 connection TEXT,
                 at INTEGER NOT NULL,
                 PRIMARY KEY (account, day)
             );
             CREATE INDEX IF NOT EXISTS battle_goals_by_connection ON battle_goals(connection, day);
             -- Battle XP per named Orien (its own account id, kept across moving between Messages and home).
             CREATE TABLE IF NOT EXISTS pet_battle_xp (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 xp INTEGER NOT NULL DEFAULT 0
             );",
        )?;
        self.create_arena_tables()?;
        // The rules a battle was played under, added with the turn-based
        // battles: the ones kept before are rules 1.
        let has = self.db.prepare("SELECT 1 FROM pragma_table_info('battles') WHERE name = 'rules'")?.exists([])?;
        if !has {
            self.db.execute("ALTER TABLE battles ADD COLUMN rules INTEGER NOT NULL DEFAULT 1", [])?;
        }
        Ok(())
    }

    /// Stages `account` has cleared, and whether their first-clear Rays were earned.
    fn battle_cleared(&self, account: i64) -> Result<HashMap<(u8, u8), bool>> {
        let mut query = self.db.prepare_cached("SELECT chapter, stage, rewarded IS NOT NULL FROM battle_progress WHERE account = ?1")?;
        let rows = query.query_map([account], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Why `account` can't earn battle Rays now, if it can't. `fed` says
    /// for each of its own Oriens in the team whether it ate today (none
    /// for the Carnival Arena's season rewards, arena.rs, which ask the rest).
    pub(super) fn battle_why_not(&self, account: i64, fed: &[bool], at: u64) -> Result<Option<&'static str>> {
        if self.shop_free(account)? {
            return Ok(Some(FREE_ACCOUNT));
        }
        // As for the lucky wheel: the account may earn Rays, with a verified wallet.
        let why = self.rays_why_not(account)?;
        let wallet = match self.earn_wallet(&self.earn_handle(account)?)? {
            Some(wallet) if why.is_none() => wallet,
            Some(_) => return Ok(Some(CANT_EARN)),
            None if self.is_suspended(account)? => return Ok(Some(CANT_EARN)),
            None => return Ok(Some(VERIFY_WALLET)),
        };
        if self.wheel_hours(&wallet, at)? < crate::wheel::HOURS {
            return Ok(Some(MINE_FIRST));
        }
        if fed.contains(&false) {
            return Ok(Some(FEED_FIRST));
        }
        Ok(None)
    }

    /// Whether each of `account`'s own Oriens in `team` ate today. One no
    /// longer there counts as unfed.
    fn battle_fed(&self, account: i64, team: &[Slot], at: u64) -> Result<Vec<bool>> {
        let own = team::own_oriens(self, account, at)?;
        Ok(team.iter().filter(|s| !s.borrowed).map(|s| own.iter().any(|m| m.id == s.id && m.fed)).collect())
    }

    /// Adventure wins on UTC day `day`.
    fn battle_wins(&self, account: i64, day: u64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT COUNT(*) FROM battles WHERE account = ?1 AND status = 'won' AND ended >= ?2 AND ended < ?3",
            params![account, (day * DAY) as i64, ((day + 1) * DAY) as i64],
            |r| r.get(0),
        )?)
    }

    /// Battle Rays earned and not yet paid.
    fn battle_owed(&self, account: i64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT (SELECT COALESCE(SUM(amount), 0) FROM battle_rewards WHERE account = ?1)
                  - (SELECT COALESCE(SUM(amount), 0) FROM battle_payouts WHERE account = ?1)",
            [account],
            |r| r.get(0),
        )?)
    }

    /// Battle Rays paid on UTC day `day`.
    fn battle_paid_on(&self, account: i64, day: u64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM battle_payouts WHERE account = ?1 AND day = ?2",
            params![account, day as i64],
            |r| r.get(0),
        )?)
    }

    /// Whether today's goal was paid to this account, or to anyone on this connection.
    fn battle_goal_taken(&self, account: i64, connection: Option<&str>, day: u64) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM battle_goals WHERE day = ?1 AND (account = ?2 OR (?3 IS NOT NULL AND connection = ?3)))",
            params![day as i64, account, connection],
            |r| r.get(0),
        )?)
    }

    /// Pays what is owed, as much as today's cap leaves room for, as one
    /// Rays event. Only for someone able to earn, inside the caller's
    /// transaction. Gives what it paid.
    fn battle_pay(&self, account: i64, at: u64) -> Result<i64> {
        let day = at / DAY;
        let amount = self.battle_owed(account)?.min(DAILY_CAP - self.battle_paid_on(account, day)?);
        if amount <= 0 {
            return Ok(0);
        }
        self.db.execute(
            "INSERT INTO battle_payouts (account, amount, day, at) VALUES (?1, ?2, ?3, ?4)",
            params![account, amount, day as i64, at as i64],
        )?;
        let payout = self.db.last_insert_rowid();
        if self.rays_grant(Kind::Battle, account, account, payout, amount, at)? != amount {
            self.db.execute("DELETE FROM battle_payouts WHERE id = ?1", [payout])?;
            return Ok(0);
        }
        Ok(amount)
    }

    /// What a battle that ended without a win tells.
    fn battle_lost(&self, account: i64) -> Result<Value> {
        Ok(json!({
            "outcome": "lost",
            "first_clear": false,
            "rays": { "first": 0, "goal": 0, "paid": 0, "owed": rays(self.battle_owed(account)?), "why": null },
            "xp": { "gained": 0, "oriens": [] },
            "next": null,
        }))
    }

    /// Ends `row` with `outcome` and gives what a win earns. Gives the
    /// result the app shows. Inside the caller's transaction.
    fn battle_end(&self, row: &Row, outcome: Outcome, connection: Option<&str>, at: u64) -> Result<Value> {
        let status = if outcome == Outcome::Won { "won" } else { "lost" };
        self.db.execute("UPDATE battles SET status = ?2, ended = ?3 WHERE id = ?1", params![row.id, status, at as i64])?;
        let result = if outcome == Outcome::Won {
            let (account, chapter, n) = (row.account, row.chapter, row.stage);
            let first_clear = self.db.execute(
                "INSERT OR IGNORE INTO battle_progress (account, chapter, stage, cleared) VALUES (?1, ?2, ?3, ?4)",
                params![account, chapter, n, at as i64],
            )? == 1;
            let why = self.battle_why_not(account, &self.battle_fed(account, &row.team, at)?, at)?;
            let (mut first, mut goal, mut paid) = (0, 0, 0);
            if why.is_none() {
                let unrewarded = self.db.execute(
                    "UPDATE battle_progress SET rewarded = ?4 WHERE account = ?1 AND chapter = ?2 AND stage = ?3 AND rewarded IS NULL",
                    params![account, chapter, n, at as i64],
                )? == 1;
                if unrewarded {
                    first = clear_rays(strays::stage(chapter, n).is_some_and(|s| s.boss));
                    self.db.execute(
                        "INSERT INTO battle_rewards (account, kind, target, amount, battle, at) VALUES (?1, 'first', ?2, ?3, ?4, ?5)",
                        params![account, i64::from(chapter) * 100 + i64::from(n), first, row.id, at as i64],
                    )?;
                }
                let day = at / DAY;
                if self.battle_wins(account, day)? >= GOAL_WINS && !self.battle_goal_taken(account, connection, day)? {
                    goal = GOAL;
                    self.db.execute(
                        "INSERT INTO battle_goals (account, day, connection, at) VALUES (?1, ?2, ?3, ?4)",
                        params![account, day as i64, connection, at as i64],
                    )?;
                    self.db.execute(
                        "INSERT INTO battle_rewards (account, kind, target, amount, battle, at) VALUES (?1, 'goal', ?2, ?3, ?4, ?5)",
                        params![account, day as i64, goal, row.id, at as i64],
                    )?;
                }
                paid = self.battle_pay(account, at)?;
            }
            let owed = self.battle_owed(account)?;
            // Able to earn, anything still owed waits for the cap.
            let why = why.or((owed > 0).then_some(CAPPED));
            let next = if n < STAGES {
                Some((chapter, n + 1))
            } else {
                (chapter < CHAPTERS).then_some((chapter + 1, 1))
            };
            let boss = strays::stage(chapter, n).is_some_and(|s| s.boss);
            let gained_xp = growth::win_xp(first_clear, boss);
            let xp_oriens = self.battle_award_xp(account, gained_xp, at)?;
            json!({
                "outcome": "won",
                "first_clear": first_clear,
                "rays": { "first": rays(first), "goal": rays(goal), "paid": rays(paid), "owed": rays(owed), "why": why },
                "xp": { "gained": gained_xp, "oriens": xp_oriens },
                "next": next.map(|(chapter, stage)| json!({ "chapter": chapter, "stage": stage })),
            })
        } else {
            self.battle_lost(row.account)?
        };
        self.db.execute("UPDATE battles SET result = ?2 WHERE id = ?1", params![row.id, result.to_string()])?;
        Ok(result)
    }

    /// Ends `account`'s unfinished battles from the old rules as lost.
    fn battle_retire_old(&self, account: i64, at: u64) -> Result<()> {
        let lost = self.battle_lost(account)?.to_string();
        self.db.execute(
            "UPDATE battles SET status = 'lost', ended = ?2, result = ?3 WHERE account = ?1 AND status = 'playing' AND rules != ?4",
            params![account, at as i64, lost, RULES],
        )?;
        Ok(())
    }

    /// Battle `id`, if it is `account`'s.
    fn battle_row(&self, account: i64, id: i64) -> Result<Row> {
        self.battle_retire_old(account, crate::store::now())?;
        type Found = (i64, u8, u8, i64, String, String, String, Option<String>, bool, String, Option<String>, i64);
        let found: Option<Found> = self
            .db
            .query_row(
                "SELECT account, chapter, stage, seed, team, sides, picks, boost, night, status, result, rules FROM battles WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                    ))
                },
            )
            .optional()?;
        let Some((owner, chapter, stage, seed, team, sides, picks, boost, night, status, result, rules)) = found.filter(|f| f.0 == account) else {
            return Err(Missing.into());
        };
        Ok(Row {
            id,
            account: owner,
            chapter,
            stage,
            team: serde_json::from_str(&team)?,
            setup: setup_of(seed as u64, &sides, boost.as_deref(), night)?,
            picks: serde_json::from_str(&picks)?,
            rules,
            status,
            result: result.map(|r| serde_json::from_str(&r)).transpose()?,
        })
    }

    /// The Oriens `team` asks for, front first, once it is a team `account` may field.
    fn battle_fielded(&self, account: i64, team: &[Slot], at: u64) -> Result<Vec<Member>> {
        if team.is_empty() || team.len() > TEAM {
            return Err(no(TEAM_SIZE));
        }
        if team.iter().enumerate().any(|(i, s)| team[..i].iter().any(|t| t.id == s.id)) {
            return Err(no(TEAM_TWICE));
        }
        if team.iter().filter(|s| s.borrowed).count() > MOST_BORROWED {
            return Err(no(TOO_MANY_BORROWED));
        }
        let own = team::own_oriens(self, account, at)?;
        if own.is_empty() {
            return Err(no(NO_ORIEN));
        }
        if team.iter().all(|s| s.borrowed) {
            return Err(no(OWN_NEEDED));
        }
        // Only borrow to fill slots you don't own yourself: 1 own -> up to 2
        // borrowed, 2 own -> both required + up to 1 borrowed, 3 own -> none.
        let allowed_borrowed = TEAM.saturating_sub(own.len());
        let borrowed_count = team.iter().filter(|s| s.borrowed).count();
        let own_count = team.len() - borrowed_count;
        if borrowed_count > 0 {
            if allowed_borrowed == 0 {
                return Err(no(BORROW_FULL));
            }
            if own_count < own.len() {
                return Err(no(BORROW_OWN_FIRST));
            }
            if borrowed_count > allowed_borrowed {
                return Err(no(TOO_MANY_BORROWED));
            }
        }
        let lenders = if team.iter().any(|s| s.borrowed) { team::lenders(self, account, at)? } else { Vec::new() };
        team.iter()
            .map(|s| {
                let (from, refusal) = if s.borrowed { (&lenders, CANT_BORROW) } else { (&own, NOT_YOURS) };
                from.iter().find(|m| m.id == s.id).cloned().ok_or_else(|| no(refusal))
            })
            .collect()
    }

    /// The team last fielded, as far as it can still be, or else your own
    /// Oriens first and then ones to borrow, three at most.
    fn battle_last_team(&self, account: i64, own: &[Member], lenders: &[Member]) -> Result<Vec<Slot>> {
        let last: Option<String> =
            self.db.query_row("SELECT team FROM battles WHERE account = ?1 ORDER BY id DESC LIMIT 1", [account], |r| r.get(0)).optional()?;
        let there = |s: &Slot| if s.borrowed { lenders } else { own }.iter().any(|m| m.id == s.id);
        let mut team: Vec<Slot> = last
            .and_then(|t| serde_json::from_str::<Vec<Slot>>(&t).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(there)
            .collect();
        let allowed_borrowed = TEAM.saturating_sub(own.len()).min(MOST_BORROWED);
        let borrowed_count = team.iter().filter(|s| s.borrowed).count();
        let own_count = team.len() - borrowed_count;
        if team.iter().all(|s| s.borrowed) || borrowed_count > allowed_borrowed || (borrowed_count > 0 && own_count < own.len()) {
            team = own.iter().take(TEAM).map(|m| Slot { id: m.id, borrowed: false }).collect();
            if !team.is_empty() {
                let room = (TEAM - team.len()).min(allowed_borrowed);
                team.extend(lenders.iter().take(room).map(|m| Slot { id: m.id, borrowed: true }));
            }
        }
        Ok(team)
    }

    /// The adventure as the app opens it. Pays what is owed first, if the
    /// player is able to earn.
    pub(crate) fn battle_adventure(&self, account: i64, at: u64) -> Result<Value> {
        self.battle_retire_old(account, at)?;
        let own = team::own_oriens(self, account, at)?;
        let lenders = if own.len() < TEAM { team::lenders(self, account, at)? } else { Vec::new() };
        let team = self.battle_last_team(account, &own, &lenders)?;
        let why = if own.is_empty() { Some(NO_ORIEN) } else { self.battle_why_not(account, &self.battle_fed(account, &team, at)?, at)? };
        if why.is_none() && self.battle_owed(account)? > 0 {
            let tx = self.db.unchecked_transaction()?;
            self.battle_pay(account, at)?;
            tx.commit()?;
        }
        let cleared = self.battle_cleared(account)?;
        let chapters: Vec<Value> = (1..=CHAPTERS)
            .map(|c| {
                let (name, boss) = CHAPTER_NAMES[usize::from(c - 1)];
                let stages: Vec<Value> = (1..=STAGES)
                    .filter_map(|n| strays::stage(c, n))
                    .map(|s| {
                        let rewarded = cleared.get(&(c, s.n)).copied();
                        json!({
                            "n": s.n,
                            "name": s.name,
                            "boss": s.boss,
                            "open": locked(&cleared, c, s.n).is_none(),
                            "cleared": rewarded.is_some(),
                            "rewarded": rewarded == Some(true),
                            "rays": rays(clear_rays(s.boss)),
                            "strays": s.strays.iter().enumerate().map(|(i, f)| fighter_json(i as u8, f)).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                json!({ "n": c, "name": name, "boss": boss, "open": locked(&cleared, c, 1).is_none(), "stages": stages })
            })
            .collect();
        let day = at / DAY;
        let playing: Option<i64> = self
            .db
            .query_row("SELECT id FROM battles WHERE account = ?1 AND status = 'playing' ORDER BY id DESC LIMIT 1", [account], |r| r.get(0))
            .optional()?;
        let battle = match playing.map(|id| (id, self.battle_read(account, id))) {
            Some((_, Ok(battle))) => Some(battle),
            // One that no longer plays again (the engine changed under it)
            // ends, rather than keep the adventure from opening.
            Some((id, Err(error))) => {
                eprintln!("battle {id}: {error:#}");
                let lost = self.battle_lost(account)?.to_string();
                self.db.execute("UPDATE battles SET status = 'lost', ended = ?2, result = ?3 WHERE id = ?1", params![id, at as i64, lost])?;
                None
            }
            None => None,
        };
        let goal_paid: bool =
            self.db.query_row("SELECT EXISTS(SELECT 1 FROM battle_goals WHERE account = ?1 AND day = ?2)", params![account, day as i64], |r| r.get(0))?;
        Ok(json!({
            "chapters": chapters,
            "oriens": own.iter().map(Member::json).collect::<Vec<_>>(),
            "lenders": lenders.iter().map(Member::json).collect::<Vec<_>>(),
            "team": team,
            "rays": {
                "today": rays(self.battle_paid_on(account, day)?),
                "cap": rays(DAILY_CAP),
                "owed": rays(self.battle_owed(account)?),
                "wins": self.battle_wins(account, day)?,
                "goal": GOAL_WINS,
                "goal_rays": rays(GOAL),
                "goal_paid": goal_paid,
                "earning": why.is_none(),
                "why": why,
            },
            "sky": sky(self, account, at)?.json(),
            "cards": cards::cards_json(),
            "traits": cards::traits_json(),
            "battle": battle,
        }))
    }

    /// Starts stage `n` of `chapter` with `team`, front first, under the
    /// sky of the player's district. An unfinished battle ends as lost.
    pub(crate) fn battle_start(&self, account: i64, chapter: u8, n: u8, team: &[Slot], at: u64) -> Result<Value> {
        let real = (1..=CHAPTERS).contains(&chapter) && (1..=STAGES).contains(&n);
        let stage = real.then(|| strays::stage(chapter, n)).flatten().ok_or_else(|| no(NO_STAGE))?;
        if let Some(reason) = locked(&self.battle_cleared(account)?, chapter, n) {
            return Err(no(reason));
        }
        let fielded = self.battle_fielded(account, team, at)?;
        let sky = sky(self, account, at)?;
        let seed = u64::from_le_bytes(random::<8>()?);
        let player: Vec<Kept> = fielded.iter().map(|m| Kept::of(&m.fighter())).collect();
        let theirs: Vec<Kept> = stage.strays.iter().map(Kept::of).collect();
        let sides = serde_json::to_string(&[player, theirs])?;
        let boost = sky.boost.map(Class::key);
        // Started from what is kept, so every replay starts the same.
        let setup = setup_of(seed, &sides, boost, sky.night)?;
        let team: Vec<Slot> = fielded.iter().map(|m| Slot { id: m.id, borrowed: m.borrowed() }).collect();
        let tx = self.db.unchecked_transaction()?;
        let lost = self.battle_lost(account)?.to_string();
        self.db.execute(
            "UPDATE battles SET status = 'lost', ended = ?2, result = ?3 WHERE account = ?1 AND status = 'playing'",
            params![account, at as i64, lost],
        )?;
        self.db.execute(
            "INSERT INTO battles (account, chapter, stage, seed, team, sides, weather, night, boost, started, rules)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![account, chapter, n, seed as i64, serde_json::to_string(&team)?, sides, sky.weather, sky.night, boost, at as i64, RULES],
        )?;
        let id = self.db.last_insert_rowid();
        tx.commit()?;
        let row = Row {
            id,
            account,
            chapter,
            stage: n,
            team,
            setup: setup.clone(),
            picks: Vec::new(),
            rules: RULES,
            status: "playing".into(),
            result: None,
        };
        Ok(row.json(&Battle::new(setup), &[]))
    }

    /// Plays step `round` of battle `id` with the player's `picks` (one
    /// number). A step number that isn't the battle's next is refused, so a
    /// retried request never plays twice.
    pub(crate) fn battle_round(&self, account: i64, id: i64, round: u32, picks: &[u8], connection: Option<&str>, at: u64) -> Result<Value> {
        let mut row = self.battle_row(account, id)?;
        let mut battle = row.replay()?;
        if row.status != "playing" || battle.outcome().is_some() {
            return Err(no(OVER));
        }
        if round != battle.round_number() {
            return Err(no(STALE_ROUND));
        }
        let log = battle.round(picks).map_err(|e| no(e.to_string()))?;
        row.picks.push(picks.to_vec());
        let tx = self.db.unchecked_transaction()?;
        self.db.execute("UPDATE battles SET picks = ?2 WHERE id = ?1", params![id, serde_json::to_string(&row.picks)?])?;
        if let Some(outcome) = battle.outcome() {
            row.result = Some(self.battle_end(&row, outcome, connection, at)?);
            row.status = if outcome == Outcome::Won { "won" } else { "lost" }.into();
        }
        tx.commit()?;
        Ok(row.json(&battle, &log))
    }

    /// Leaves battle `id`: it ends as lost. One already over stays as it ended.
    pub(crate) fn battle_leave(&self, account: i64, id: i64, at: u64) -> Result<Value> {
        let mut row = self.battle_row(account, id)?;
        let battle = row.replay()?;
        if row.status == "playing" {
            let tx = self.db.unchecked_transaction()?;
            row.result = Some(self.battle_end(&row, Outcome::Lost, None, at)?);
            tx.commit()?;
            row.status = "lost".into();
        }
        Ok(row.json(&battle, &[]))
    }

    /// Battle `id` as it stands.
    pub(crate) fn battle_read(&self, account: i64, id: i64) -> Result<Value> {
        let row = self.battle_row(account, id)?;
        let battle = row.replay()?;
        Ok(row.json(&battle, &[]))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::battle::engine::LAST_ROUND;

    /// 2026-12-15 15:00 UTC.
    pub(in crate::battle) const AT: u64 = 1_797_346_800;

    pub(in crate::battle) fn wallet_of(name: &str) -> String {
        format!("{:0>64}", hex::encode(name))
    }

    /// `account`'s verified wallet mined in the three hours up to `at`.
    pub(in crate::battle) fn mined(store: &Store, account: i64, at: u64) {
        let wallet = store.earn_wallet(&store.earn_handle(account).unwrap()).unwrap().unwrap();
        for hour in 0..3 {
            store
                .db
                .execute(
                    "INSERT OR IGNORE INTO wheel_hours (address, epoch, time) VALUES (?1, ?2, ?3)",
                    params![wallet, (at / 3600 - hour) as i64, (at - hour * 3600) as i64],
                )
                .unwrap();
        }
    }

    /// Someone able to earn at AT: a verified wallet that has been mining,
    /// and an Orien that hatched (and so ate) then.
    pub(in crate::battle) fn player(store: &Store, name: &str) -> i64 {
        let id = store.create_account(name, name).unwrap().id;
        store.verified_wallet_for_tests(id, &wallet_of(name)).unwrap();
        store.note_referral_wallet(id, &wallet_of(name), 1).unwrap();
        mined(store, id, AT);
        store.db.execute("INSERT INTO rays_balances (account, carry, total) VALUES (?1, ?2, ?2)", params![id, 10 * RAY]).unwrap();
        store.pet_rays(id, "adopt", 0, 0, AT).unwrap();
        store.pet_name(id, &format!("{name}_pet"), AT).unwrap();
        id
    }

    /// `members` in one crew.
    pub(in crate::battle) fn crew(store: &Store, members: &[i64]) {
        store.db.execute("INSERT INTO crews (name, slug, emblem, created) VALUES ('Night Owls', 'night-owls', 'moon', 1)", []).unwrap();
        let crew = store.db.last_insert_rowid();
        for (i, member) in members.iter().enumerate() {
            store
                .db
                .execute("INSERT INTO crew_members (account, crew, admin, joined) VALUES (?1, ?2, ?3, ?4)", params![member, crew, i == 0, i as i64])
                .unwrap();
        }
    }

    /// Able to earn again on a later day: mined lately, and its Orien fed.
    fn ready(store: &Store, account: i64, at: u64) {
        mined(store, account, at);
        store.pet_feed(account, 0, at).unwrap();
    }

    /// The id `owner`'s Orien in Messages fights under: its own account
    /// id (the owner's for someone without one, which nothing matches).
    pub(in crate::battle) fn orien(store: &Store, owner: i64) -> i64 {
        store.pet(owner).unwrap().and_then(|p| p.account).unwrap_or(owner)
    }

    fn alone(store: &Store, account: i64) -> Vec<Slot> {
        vec![Slot { id: orien(store, account), borrowed: false }]
    }

    /// What a refusal says, or what else went wrong.
    fn refusal(error: anyhow::Error) -> String {
        match error.downcast_ref::<Refusal>() {
            Some(refusal) => refusal.0.clone(),
            None => format!("not a refusal: {error:#}"),
        }
    }

    /// Ends battle `id` as the engine would, with `outcome`.
    fn end(store: &Store, account: i64, id: i64, outcome: Outcome, connection: Option<&str>, at: u64) -> Value {
        let row = store.battle_row(account, id).unwrap();
        let tx = store.db.unchecked_transaction().unwrap();
        let result = store.battle_end(&row, outcome, connection, at).unwrap();
        tx.commit().unwrap();
        result
    }

    /// Starts stage `n` of `chapter` with `account`'s own Orien and wins it.
    fn win(store: &Store, account: i64, chapter: u8, n: u8, connection: Option<&str>, at: u64) -> Value {
        let started = store.battle_start(account, chapter, n, &alone(store, account), at).unwrap();
        end(store, account, started["id"].as_i64().unwrap(), Outcome::Won, connection, at)
    }

    /// Battle Rays given to `account`, in hundredths.
    fn given(store: &Store, account: i64) -> i64 {
        store
            .db
            .query_row("SELECT COALESCE(SUM(amount), 0) FROM rays_events WHERE account = ?1 AND kind = 'battle'", [account], |r| r.get(0))
            .unwrap()
    }

    /// The player's next pick: the first Orien on the bench when one has to
    /// come in, else the first move with uses left (Scuffle when none is).
    pub(in crate::battle) fn pick(state: &Value) -> Vec<u8> {
        if state["must_swap"] == true {
            let line = state["sides"][0].as_array().unwrap();
            let slot = line.iter().position(|f| f["asleep"] == false).expect("somebody stands");
            return vec![4 + slot as u8];
        }
        let moves = state["moves"].as_array().unwrap();
        vec![moves.iter().position(|m| m["usable"] == true).expect("a usable move") as u8]
    }

    /// Plays the next step with that pick.
    fn play(store: &Store, account: i64, id: i64, state: &Value, at: u64) -> Value {
        let round = state["round"].as_u64().unwrap() as u32;
        store.battle_round(account, id, round, &pick(state), None, at).unwrap()
    }

    #[test]
    fn stages_open_in_order_and_chapters_after_their_boss() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let team = alone(&store, maya);
        let refused = |chapter: u8, n: u8| store.battle_start(maya, chapter, n, &team, AT).map(|_| ()).map_err(refusal);
        assert_eq!(refused(1, 2), Err(STAGE_LOCKED.into()));
        assert_eq!(refused(2, 1), Err(CHAPTER_LOCKED.into()));
        for (chapter, n) in [(0, 1), (4, 1), (1, 0), (1, 11)] {
            assert_eq!(refused(chapter, n), Err(NO_STAGE.into()));
        }
        let adventure = store.battle_adventure(maya, AT).unwrap();
        let chapters = &adventure["chapters"];
        assert_eq!(chapters.as_array().unwrap().len(), 3);
        assert_eq!((&chapters[0]["name"], &chapters[0]["boss"], &chapters[0]["open"]), (&json!("Recent checkpoints"), &json!("The Split"), &json!(true)));
        assert_eq!((&chapters[1]["open"], &chapters[2]["boss"]), (&json!(false), &json!("The First Checkpoint")));
        let stages = chapters[0]["stages"].as_array().unwrap();
        assert_eq!(stages.len(), 10);
        assert_eq!((&stages[0]["open"], &stages[1]["open"], &stages[0]["rays"], &stages[9]["rays"]), (&json!(true), &json!(false), &json!(3), &json!(20)));
        assert_eq!((&stages[0]["boss"], &stages[9]["boss"]), (&json!(false), &json!(true)));
        assert!(!stages[0]["strays"].as_array().unwrap().is_empty());
        for n in 1..=9 {
            win(&store, maya, 1, n, None, AT);
        }
        let adventure = store.battle_adventure(maya, AT).unwrap();
        assert_eq!(adventure["chapters"][0]["stages"][9]["open"], true);
        assert_eq!(refused(2, 1), Err(CHAPTER_LOCKED.into()));
        assert_eq!(win(&store, maya, 1, 10, None, AT)["next"], json!({ "chapter": 2, "stage": 1 }));
        let adventure = store.battle_adventure(maya, AT).unwrap();
        assert_eq!((&adventure["chapters"][1]["open"], &adventure["chapters"][2]["open"]), (&json!(true), &json!(false)));
        assert_eq!(refused(2, 2), Err(STAGE_LOCKED.into()));
        assert_eq!(refused(3, 1), Err(CHAPTER_LOCKED.into()));
        assert!(store.battle_start(maya, 2, 1, &team, AT).is_ok());
        // Cleared stages can be played again.
        assert!(store.battle_start(maya, 1, 4, &team, AT).is_ok());
    }

    #[test]
    fn the_first_win_of_a_stage_pays_3_rays_once_and_a_boss_20() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let result = win(&store, maya, 1, 1, None, AT);
        assert_eq!(
            (
                &result["outcome"],
                &result["first_clear"],
                &result["rays"],
                &result["next"],
                &result["xp"]["gained"],
                result["xp"]["oriens"].as_array().map(|a| a.len()),
            ),
            (
                &json!("won"),
                &json!(true),
                &json!({ "first": 3, "goal": 0, "paid": 3, "owed": 0, "why": null }),
                &json!({ "chapter": 1, "stage": 2 }),
                &json!(100),
                Some(1),
            )
        );
        let again = win(&store, maya, 1, 1, None, AT + 60);
        assert_eq!((&again["first_clear"], &again["rays"]["first"], &again["rays"]["paid"]), (&json!(false), &json!(0), &json!(0)));
        assert_eq!(given(&store, maya), 3 * RAY);
        let stage = store.battle_adventure(maya, AT).unwrap()["chapters"][0]["stages"][0].clone();
        assert_eq!((&stage["cleared"], &stage["rewarded"]), (&json!(true), &json!(true)));
        // Battle Rays come on top of the daily social cap and make no streak.
        let status = store.rays_status(maya, AT, true).unwrap();
        assert_eq!((status["today"].as_f64(), status["streak"][6].as_bool()), (Some(0.0), Some(false)));
        assert_eq!(status["events"][0]["kind"], "battle");
        // A chapter's boss, on another day once the stages before it are cleared.
        for n in 2..=9 {
            store
                .db
                .execute("INSERT INTO battle_progress (account, chapter, stage, cleared, rewarded) VALUES (?1, 1, ?2, 1, 1)", params![maya, n])
                .unwrap();
        }
        ready(&store, maya, AT + DAY);
        let boss = win(&store, maya, 1, 10, None, AT + DAY);
        assert_eq!(boss["rays"], json!({ "first": 20, "goal": 0, "paid": 20, "owed": 0, "why": null }));
        assert_eq!(boss["xp"]["gained"], json!(250));
        assert_eq!(given(&store, maya), 23 * RAY);
    }

    #[test]
    fn winning_gives_xp_to_every_owned_orien_and_evolves_them() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let sam = player(&store, "sam");
        let active_id: i64 = store.db.query_row("SELECT account FROM pets WHERE owner = ?1", [maya], |r| r.get(0)).unwrap();
        let sam_pet: i64 = store.db.query_row("SELECT account FROM pets WHERE owner = ?1", [sam], |r| r.get(0)).unwrap();
        let home_id = store.create_account("maya_home", "maya_home").unwrap().id;
        let today = crate::pets::local_day(AT, 0);
        store
            .db
            .execute(
                "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, moved)
                 VALUES (?1, ?2, 77, '[]', '[]', 1, 8, ?3, 1, 1)",
                params![maya, home_id, today],
            )
            .unwrap();
        // Put maya and sam in the same crew so maya can borrow sam's Orien.
        crew(&store, &[maya, sam]);
        // Bring only maya's active Orien (leaving home_id at home) to verify home Oriens still earn XP.
        let solo_team = [Slot { id: active_id, borrowed: false }];
        // And bring both of maya's own + sam's borrowed Orien (borrowing requires all own Oriens).
        let team = [
            Slot { id: active_id, borrowed: false },
            Slot { id: home_id, borrowed: false },
            Slot { id: sam_pet, borrowed: true },
        ];
        // Pre-seed both of maya's Oriens right below Lv. 10 (1050 XP -> 1080 evolves).
        store.db.execute("INSERT INTO pet_battle_xp (account, xp) VALUES (?1, 1050), (?2, 1050)", params![active_id, home_id]).unwrap();
        let started = store.battle_start(maya, 1, 1, &solo_team, AT).unwrap();
        let id = started["id"].as_i64().unwrap();
        let ended = end(&store, maya, id, Outcome::Won, None, AT);
        let awarded = ended["xp"]["oriens"].as_array().unwrap();
        assert_eq!(awarded.len(), 2, "both active and home Oriens gain XP even when home isn't fielded");
        for entry in awarded {
            assert_eq!((&entry["before_evo"], &entry["after_evo"], &entry["evolved"]), (&json!(0), &json!(1), &json!(true)));
            assert_eq!(entry["after_level"], json!(10));
        }
        assert_eq!(store.pet_battle_xp(active_id).unwrap(), 1150);
        assert_eq!(store.pet_battle_xp(home_id).unwrap(), 1150);
        // Winning with a borrowed Orien gives the lender zero XP.
        let borrowed_start = store.battle_start(maya, 1, 1, &team, AT + 30).unwrap();
        end(&store, maya, borrowed_start["id"].as_i64().unwrap(), Outcome::Won, None, AT + 30);
        assert_eq!(store.pet_battle_xp(sam_pet).unwrap(), 0, "borrowed Orien gains no XP");
        let own = team::own_oriens(&store, maya, AT).unwrap();
        assert_eq!((own[0].evo, own[0].fighter().health_pct, own[0].fighter().damage_pct), (1, 110, 108));
        assert_eq!((own[1].evo, own[1].fighter().health_pct, own[1].fighter().damage_pct), (1, 110, 108));
        // A loss grants no XP.
        let lost_start = store.battle_start(maya, 1, 1, &team, AT + 60).unwrap();
        let lost = end(&store, maya, lost_start["id"].as_i64().unwrap(), Outcome::Lost, None, AT + 60);
        assert_eq!(lost["xp"]["gained"], json!(0));
        assert_eq!(store.pet_battle_xp(active_id).unwrap(), 1190);
    }

    #[test]
    fn the_daily_goal_pays_once_a_day_for_an_account_and_for_a_connection() {
        let store = Store::in_memory().unwrap();
        let (maya, sam) = (player(&store, "maya"), player(&store, "sam"));
        let three = |account: i64, connection: Option<&str>, at: u64| (0..3).map(|i| win(&store, account, 1, 1, connection, at + i)).last().unwrap();
        let third = three(maya, Some("home"), AT);
        assert_eq!((&third["rays"]["goal"], &third["rays"]["paid"]), (&json!(10), &json!(10)));
        assert_eq!(given(&store, maya), 13 * RAY);
        assert_eq!(win(&store, maya, 1, 1, Some("home"), AT + 10)["rays"]["goal"], 0, "once a day");
        let rays = store.battle_adventure(maya, AT + 20).unwrap()["rays"].clone();
        assert_eq!((&rays["wins"], &rays["goal_paid"], &rays["today"]), (&json!(4), &json!(true), &json!(13)));
        // Someone else on the same connection doesn't get it that day, but
        // does from another connection.
        assert_eq!(three(sam, Some("home"), AT)["rays"]["goal"], 0);
        assert_eq!(store.battle_adventure(sam, AT).unwrap()["rays"]["goal_paid"], false);
        assert_eq!(win(&store, sam, 1, 1, Some("cafe"), AT + 30)["rays"]["goal"], 10);
        // The next day it pays again.
        ready(&store, maya, AT + DAY);
        assert_eq!(three(maya, Some("home"), AT + DAY)["rays"]["goal"], 10);
        assert_eq!(given(&store, maya), 23 * RAY);
    }

    #[test]
    fn battles_pay_at_most_20_rays_a_day_and_what_is_owed_comes_later() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let mut last = Value::Null;
        for n in 1..=10 {
            last = win(&store, maya, 1, n, None, AT + u64::from(n));
        }
        // Nine stages at 3, the boss at 20 and the daily goal: 57 earned, 20 paid today.
        assert_eq!(last["rays"], json!({ "first": 20, "goal": 0, "paid": 0, "owed": 37, "why": CAPPED }));
        assert_eq!(given(&store, maya), 20 * RAY);
        let rays = store.battle_adventure(maya, AT + 60).unwrap()["rays"].clone();
        assert_eq!((&rays["today"], &rays["cap"], &rays["owed"], &rays["earning"]), (&json!(20), &json!(20), &json!(37), &json!(true)));
        // Opening the adventure the next day pays 20 more.
        ready(&store, maya, AT + DAY);
        let rays = store.battle_adventure(maya, AT + DAY).unwrap()["rays"].clone();
        assert_eq!((&rays["today"], &rays["owed"]), (&json!(20), &json!(17)));
        assert_eq!(store.battle_adventure(maya, AT + DAY + 60).unwrap()["rays"]["owed"], 17, "once");
        // The day after, nothing while unable to earn; a win once able pays the rest.
        let later = AT + 2 * DAY;
        store.pet_feed(maya, 0, later).unwrap();
        let rays = store.battle_adventure(maya, later).unwrap()["rays"].clone();
        assert_eq!((&rays["today"], &rays["owed"], &rays["why"]), (&json!(0), &json!(17), &json!(MINE_FIRST)));
        mined(&store, maya, later);
        let result = win(&store, maya, 1, 1, None, later);
        assert_eq!(result["rays"], json!({ "first": 0, "goal": 0, "paid": 17, "owed": 0, "why": null }));
        assert_eq!(given(&store, maya), 57 * RAY);
        let paid: Vec<i64> =
            store.db.prepare("SELECT amount FROM battle_payouts ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(paid.iter().sum::<i64>(), 57 * RAY);
    }

    #[test]
    fn a_win_while_unable_to_earn_clears_the_stage_and_its_rays_wait() {
        let store = Store::in_memory().unwrap();
        let (unfed, unverified, unmined, free) =
            (player(&store, "unfed"), player(&store, "walletless"), player(&store, "unmined"), player(&store, "free"));
        store.db.execute("UPDATE pets SET fed_day = fed_day - 1 WHERE owner = ?1", [unfed]).unwrap();
        store.db.execute("DELETE FROM verified_wallets WHERE account = ?1", [unverified]).unwrap();
        store.db.execute("DELETE FROM wheel_hours WHERE address = ?1", [wallet_of("unmined")]).unwrap();
        store.db.execute("INSERT INTO shop_free (account) VALUES (?1)", [free]).unwrap();
        for (account, why) in [(unfed, FEED_FIRST), (unverified, VERIFY_WALLET), (unmined, MINE_FIRST), (free, FREE_ACCOUNT)] {
            let rays = store.battle_adventure(account, AT).unwrap()["rays"].clone();
            assert_eq!((&rays["earning"], &rays["why"]), (&json!(false), &json!(why)));
            let result = win(&store, account, 1, 1, None, AT);
            assert_eq!(result["first_clear"], true);
            assert_eq!(result["rays"], json!({ "first": 0, "goal": 0, "paid": 0, "owed": 0, "why": why }));
            let stages = store.battle_adventure(account, AT).unwrap()["chapters"][0]["stages"].clone();
            assert_eq!((&stages[0]["cleared"], &stages[0]["rewarded"], &stages[1]["open"]), (&json!(true), &json!(false), &json!(true)));
            assert_eq!(given(&store, account), 0);
        }
        // Once able, the next win there pays its first-clear Rays.
        store.db.execute("UPDATE pets SET fed_day = fed_day + 1 WHERE owner = ?1", [unfed]).unwrap();
        let result = win(&store, unfed, 1, 1, None, AT + 60);
        assert_eq!((&result["first_clear"], &result["rays"]["first"], &result["rays"]["paid"]), (&json!(false), &json!(3), &json!(3)));
        store.db.execute("DELETE FROM shop_free WHERE account = ?1", [free]).unwrap();
        assert_eq!(win(&store, free, 1, 1, None, AT + 60)["rays"]["first"], 3);
        // A suspended account is told so, not to verify a wallet.
        store.suspend(unmined, "test").unwrap();
        assert_eq!(store.battle_adventure(unmined, AT).unwrap()["rays"]["why"], CANT_EARN);
    }

    #[test]
    fn a_team_borrows_at_most_two_from_crewmates_and_neighbours() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let ana = player(&store, "ana");
        let bo = player(&store, "bob");
        let cy = player(&store, "cyd");
        let dee = player(&store, "dee");
        let fay = player(&store, "fay");
        // Sam lives in the next district but is in maya's crew.
        store.db.execute("UPDATE sqlite_sequence SET seq = 40 WHERE name = 'orien_homes'", []).unwrap();
        let sam = player(&store, "sam");
        crew(&store, &[maya, sam]);
        // Maya shuts bo out, fay shuts maya out, cy is suspended, eve has no Orien.
        store.block_account(maya, bo, true).unwrap();
        store.block_account(fay, maya, true).unwrap();
        store.suspend(cy, "test").unwrap();
        let eve = store.create_account("eve", "eve").unwrap().id;
        let lenders: Vec<(i64, &str)> = team::lenders(&store, maya, AT).unwrap().iter().map(|m| (m.owner.id, m.via.unwrap())).collect();
        assert_eq!(lenders, [(sam, "crew"), (ana, "district"), (dee, "district")]);
        let own = |owner| Slot { id: orien(&store, owner), borrowed: false };
        let lent = |owner| Slot { id: orien(&store, owner), borrowed: true };
        let refused = |account: i64, team: &[Slot]| store.battle_start(account, 1, 1, team, AT).map(|_| ()).map_err(refusal);
        assert_eq!(refused(maya, &[]), Err(TEAM_SIZE.into()));
        assert_eq!(refused(maya, &[own(maya), lent(sam), lent(ana), lent(dee)]), Err(TEAM_SIZE.into()));
        assert_eq!(refused(maya, &[own(maya), lent(maya)]), Err(TEAM_TWICE.into()));
        assert_eq!(refused(maya, &[lent(sam), lent(ana), lent(dee)]), Err(TOO_MANY_BORROWED.into()));
        assert_eq!(refused(maya, &[lent(sam)]), Err(OWN_NEEDED.into()));
        assert_eq!(refused(maya, &[own(sam)]), Err(NOT_YOURS.into()));
        for stranger in [bo, cy, fay, eve] {
            assert_eq!(refused(maya, &[own(maya), lent(stranger)]), Err(CANT_BORROW.into()));
        }
        assert_eq!(refused(eve, &[own(eve)]), Err(NO_ORIEN.into()));
        // Borrowed Oriens show whose they are; a win pays only the player.
        let started = store.battle_start(maya, 1, 1, &[lent(sam), own(maya), lent(ana)], AT).unwrap();
        let line = &started["state"]["sides"][0];
        assert_eq!(line.as_array().unwrap().len(), 3);
        assert_eq!((&line[0]["look"]["owner"]["name"], &line[1]["look"]["owner"], &line[2]["look"]["owner"]["name"]), (&json!("sam"), &Value::Null, &json!("ana")));
        assert_eq!(line[1]["name"], "maya_pet");
        let result = end(&store, maya, started["id"].as_i64().unwrap(), Outcome::Won, None, AT);
        assert_eq!(result["rays"]["paid"], 3);
        assert_eq!((given(&store, sam), given(&store, ana)), (0, 0));
        // The adventure offers them, and the team last fielded.
        let adventure = store.battle_adventure(maya, AT).unwrap();
        let o = |owner| orien(&store, owner);
        assert_eq!(adventure["team"], json!([{ "id": o(sam), "borrowed": true }, { "id": o(maya), "borrowed": false }, { "id": o(ana), "borrowed": true }]));
        let first = &adventure["lenders"][0];
        assert_eq!((&first["id"], &first["owner"]["name"], &first["via"], &first["name"]), (&json!(o(sam)), &json!("sam"), &json!("crew"), &json!("sam_pet")));
        let mine = &adventure["oriens"][0];
        assert_eq!((&mine["id"], &mine["fed"], &mine["stage"], &mine["look"]["kind"]), (&json!(o(maya)), &json!(true), &json!("Visitor"), &json!("orien")));
        // Without a team kept, your own Oriens come first, then up to two to borrow.
        assert_eq!(store.battle_adventure(ana, AT).unwrap()["team"], json!([{ "id": o(ana), "borrowed": false }, { "id": o(maya), "borrowed": true }, { "id": o(bo), "borrowed": true }]));
        // Add a second Orien to maya's house: now she must bring both before borrowing 1.
        let home2 = store.create_account("maya_home2", "maya_home2").unwrap().id;
        let today = crate::pets::local_day(AT, 0);
        store
            .db
            .execute(
                "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, moved)
                 VALUES (?1, ?2, 88, '[]', '[]', 1, 1, ?3, 1, 1)",
                params![maya, home2, today],
            )
            .unwrap();
        let own2 = Slot { id: home2, borrowed: false };
        assert_eq!(refused(maya, &[own(maya), lent(sam)]), Err(BORROW_OWN_FIRST.into()));
        assert_eq!(refused(maya, &[own(maya), lent(sam), lent(ana)]), Err(BORROW_OWN_FIRST.into()));
        assert!(store.battle_start(maya, 1, 1, &[own(maya), own2], AT).is_ok());
        assert!(store.battle_start(maya, 1, 1, &[own(maya), own2, lent(sam)], AT).is_ok());
        // Add a third Orien: maya can no longer borrow at all, and adventure offers no lenders.
        let home3 = store.create_account("maya_home3", "maya_home3").unwrap().id;
        store
            .db
            .execute(
                "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, moved)
                 VALUES (?1, ?2, 99, '[]', '[]', 1, 1, ?3, 1, 1)",
                params![maya, home3, today],
            )
            .unwrap();
        let own3 = Slot { id: home3, borrowed: false };
        assert_eq!(refused(maya, &[own(maya), own2, lent(sam)]), Err(BORROW_FULL.into()));
        assert!(store.battle_start(maya, 1, 1, &[own(maya), own2, own3], AT).is_ok());
        let adv = store.battle_adventure(maya, AT).unwrap();
        assert!(adv["lenders"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_stale_round_is_refused_and_a_kept_battle_replays_the_same() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let started = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap();
        let id = started["id"].as_i64().unwrap();
        assert_eq!((&started["state"]["round"], &started["log"], &started["result"]), (&json!(1), &json!([]), &Value::Null));
        assert_eq!((&started["chapter"], &started["stage"], &started["stage_name"]), (&json!(1), &json!(1), &json!(strays::stage(1, 1).unwrap().name)));
        let first = play(&store, maya, id, &started["state"], AT);
        assert!(!first["log"].as_array().unwrap().is_empty());
        // A lucky first pick can knock out a glassy Stray or two; the test needs a battle still going.
        if !first["state"]["outcome"].is_null() {
            return;
        }
        assert_eq!(store.battle_round(maya, id, 1, &[], None, AT).map_err(refusal).err().as_deref(), Some(STALE_ROUND));
        let second = play(&store, maya, id, &first["state"], AT);
        if !second["state"]["outcome"].is_null() {
            return;
        }
        // Read back it is the same battle, even once the Orien has changed.
        let read = store.battle_read(maya, id).unwrap();
        assert_eq!((&read["state"], &read["log"]), (&second["state"], &json!([])));
        store.db.execute("UPDATE pets SET seed = seed + 1 WHERE owner = ?1", [maya]).unwrap();
        assert_eq!(store.battle_read(maya, id).unwrap()["state"], second["state"]);
        // The engine plays the kept seed and picks to the same events.
        let row = store.battle_row(maya, id).unwrap();
        let (_, logs) = Battle::replay(row.setup.clone(), &row.picks).unwrap();
        assert_eq!(json!(logs), json!([first["log"], second["log"]]));
        // Leaving ends it as lost, and no round can be played after.
        let left = store.battle_leave(maya, id, AT).unwrap();
        assert_eq!((&left["state"]["outcome"], &left["result"]["outcome"], &left["result"]["next"]), (&json!("lost"), &json!("lost"), &Value::Null));
        let round = left["state"]["round"].as_u64().unwrap() as u32;
        assert_eq!(store.battle_round(maya, id, round, &[], None, AT).map_err(refusal).err().as_deref(), Some(OVER));
        assert_eq!(store.battle_leave(maya, id, AT + 1).unwrap()["result"], left["result"], "left once");
    }

    #[test]
    fn nobody_else_can_see_or_play_your_battle() {
        let store = Store::in_memory().unwrap();
        let (maya, sam) = (player(&store, "maya"), player(&store, "sam"));
        let id = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap()["id"].as_i64().unwrap();
        for answer in [store.battle_read(sam, id), store.battle_round(sam, id, 1, &[], None, AT), store.battle_leave(sam, id, AT)] {
            assert!(answer.unwrap_err().downcast_ref::<Missing>().is_some());
        }
        assert!(store.battle_read(maya, id + 1).unwrap_err().downcast_ref::<Missing>().is_some());
        let read = store.battle_read(maya, id).unwrap();
        assert_eq!((&read["state"]["round"], &read["state"]["outcome"]), (&json!(1), &Value::Null), "untouched");
        assert_eq!(store.battle_adventure(sam, AT).unwrap()["battle"], Value::Null);
    }

    #[test]
    fn starting_another_battle_ends_the_unfinished_one_as_lost() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let first = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap()["id"].as_i64().unwrap();
        assert_eq!(store.battle_adventure(maya, AT).unwrap()["battle"]["id"], first);
        let second = store.battle_start(maya, 1, 1, &alone(&store, maya), AT + 1).unwrap()["id"].as_i64().unwrap();
        let old = store.battle_read(maya, first).unwrap();
        assert_eq!((&old["state"]["outcome"], &old["result"]["outcome"]), (&json!("lost"), &json!("lost")));
        assert_eq!(store.battle_round(maya, first, 1, &[], None, AT).map_err(refusal).err().as_deref(), Some(OVER));
        assert_eq!(store.battle_adventure(maya, AT).unwrap()["battle"]["id"], second);
        // One that can't be played again ends too, and the adventure still opens.
        store.db.execute("UPDATE battles SET picks = '[[250]]' WHERE id = ?1", [second]).unwrap();
        assert_eq!(store.battle_adventure(maya, AT).unwrap()["battle"], Value::Null);
        let status: String = store.db.query_row("SELECT status FROM battles WHERE id = ?1", [second], |r| r.get(0)).unwrap();
        assert_eq!(status, "lost");
    }

    #[test]
    fn battles_kept_under_the_old_rules_end_as_lost_and_are_never_replayed() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let old = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap()["id"].as_i64().unwrap();
        let rules = |id: i64| -> i64 { store.db.query_row("SELECT rules FROM battles WHERE id = ?1", [id], |r| r.get(0)).unwrap() };
        assert_eq!(rules(old), RULES);
        // A database from before: no rules column, and picks of card ids it can't play again.
        store.db.execute("ALTER TABLE battles DROP COLUMN rules", []).unwrap();
        store.db.execute("UPDATE battles SET picks = '[[3, 4, 9]]' WHERE id = ?1", [old]).unwrap();
        store.create_battle_tables().unwrap();
        store.create_battle_tables().unwrap();
        assert_eq!(rules(old), 1, "kept battles are rules 1");
        let adventure = store.battle_adventure(maya, AT).unwrap();
        assert_eq!(adventure["battle"], Value::Null);
        let status: String = store.db.query_row("SELECT status FROM battles WHERE id = ?1", [old], |r| r.get(0)).unwrap();
        assert_eq!(status, "lost");
        let read = store.battle_read(maya, old).unwrap();
        assert_eq!((&read["state"]["outcome"], &read["result"]["outcome"], &read["state"]["round"]), (&json!("lost"), &json!("lost"), &json!(1)));
        assert_eq!(store.battle_round(maya, old, 1, &[0], None, AT).map_err(refusal).err().as_deref(), Some(OVER));
        // One still playing is ended as lost when it is looked at, without opening the adventure.
        let other = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap()["id"].as_i64().unwrap();
        assert_eq!(rules(other), RULES);
        store.db.execute("UPDATE battles SET rules = 1 WHERE id = ?1", [other]).unwrap();
        let read = store.battle_read(maya, other).unwrap();
        assert_eq!(read["result"]["outcome"], "lost");
        assert_eq!(store.battle_leave(maya, other, AT).unwrap()["result"], read["result"]);
        // New ones are played under the new rules.
        let fresh = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap();
        assert_eq!(rules(fresh["id"].as_i64().unwrap()), RULES);
        assert_eq!(store.battle_adventure(maya, AT).unwrap()["battle"]["id"], fresh["id"]);
    }

    #[test]
    fn a_battle_played_to_its_end_keeps_its_result() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let mut answer = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap();
        let id = answer["id"].as_i64().unwrap();
        for _ in 0..LAST_ROUND + 3 {
            if !answer["result"].is_null() {
                break;
            }
            answer = play(&store, maya, id, &answer["state"], AT);
        }
        let outcome = answer["result"]["outcome"].as_str().expect("the battle ends").to_string();
        assert_eq!(answer["state"]["outcome"], outcome);
        assert_eq!(store.battle_cleared(maya).unwrap().contains_key(&(1, 1)), outcome == "won");
        let read = store.battle_read(maya, id).unwrap();
        assert_eq!((&read["result"], &read["state"]), (&answer["result"], &answer["state"]));
        assert_eq!(store.battle_adventure(maya, AT).unwrap()["battle"], Value::Null);
    }

    #[test]
    fn the_sky_favours_a_class_and_night_follows_the_apps_daylight() {
        // world.ts: full daylight when seconds / 90 is 2.7, darkest four outings later.
        assert!((daylight(243) - 1.0).abs() < 1e-9);
        assert!(daylight(243 + 360) < 1e-9);
        assert_eq!(
            [("clear", false), ("clear", true), ("rain", true), ("fog", false), ("wind", false), ("storm", true), ("snow", false)].map(|(w, n)| boost(w, n)),
            [Class::Solar, Class::Astral, Class::Tidal, Class::Grove, Class::Storm, Class::Storm, Class::Ember].map(Some)
        );
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let sky = sky(&store, maya, AT).unwrap();
        assert_eq!((sky.weather, sky.night), (crate::pets::world::life::weather_at(0, AT), daylight(AT) < 0.5));
        assert_eq!(sky.boost, boost(sky.weather, sky.night));
        // A battle keeps the sky it started under.
        let state = store.battle_start(maya, 1, 1, &alone(&store, maya), AT).unwrap()["state"].clone();
        assert_eq!((&state["night"], &state["weather"]), (&json!(sky.night), &json!(sky.boost.map(Class::key))));
        assert!(MINE_FIRST.contains(&format!("{} hours", crate::wheel::HOURS)), "the words name the wheel's hours");
    }

    #[test]
    fn a_kept_fighter_comes_back_the_same() {
        let store = Store::in_memory().unwrap();
        let maya = player(&store, "maya");
        let mut fighters: Vec<Fighter> = team::own_oriens(&store, maya, AT).unwrap().iter().map(Member::fighter).collect();
        fighters.extend(strays::stage(1, 10).unwrap().strays);
        assert!(fighters.iter().any(|f| f.boss.is_some()));
        for fighter in fighters {
            let kept: Kept = serde_json::from_value(serde_json::to_value(Kept::of(&fighter)).unwrap()).unwrap();
            assert_eq!(format!("{:?}", kept.fighter().unwrap()), format!("{fighter:?}"));
        }
    }
}
