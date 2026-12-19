//! Orien nesting: stored genes, hidden traits, Starborn mutations, own-Orien
//! nesting, and twin-egg nesting requests with other people.
//!
//! Rules (from Orien battle game plan):
//! - Both parents must be Local level (7+ fed days) and fed today.
//! - Each parent rests 3 days between nests and can nest 5 times in its life.
//! - Cost per parent by nest number: [30, 45, 70, 100, 150] Rays.
//! - No nesting within a family (not with parents, children, or siblings).
//! - Eggs hatch in 24 hours into a free spot in one of your houses.
//! - Two-owner nests make twin eggs: each owner pays only their own half.
//!   Limits: 2 two-owner nests per Orien per week, up to 10 requests sent/day,
//!   24 h request expiry, privacy setting (anyone / following / nobody).

use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{App, Failure, refused};
use crate::battle::parts;
use crate::pets::{DAY, HOUSE, Store, local_day, now, owner_of, zone};
use crate::rays::RAY;
use crate::store::random;

/// Cost in whole Rays for a parent's 1st through 5th nest.
pub const NEST_COSTS: [i64; 5] = [30, 45, 70, 100, 150];
/// Maximum nests in an Orien's lifetime.
pub const MAX_NESTS: i64 = 5;
/// Minimum fed days (Local level) required to nest.
pub const MIN_FED_DAYS: i64 = 7;
/// Cooldown after nesting (3 days).
pub const REST_SECONDS: i64 = 3 * DAY as i64;
/// Time for a nested egg to hatch (24 hours).
pub const HATCH_SECONDS: i64 = DAY as i64;
/// Two-owner nests allowed per Orien per week.
pub const WEEKLY_PUBLIC_NESTS: i64 = 2;
/// Outgoing nest requests allowed per account per day.
pub const DAILY_REQUESTS: i64 = 10;
/// Request expiration (24 hours).
pub const REQUEST_EXPIRES: i64 = DAY as i64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartGenes {
    pub shown: String,
    pub hidden1: String,
    pub hidden2: String,
    #[serde(default)]
    pub starborn: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Genes {
    pub coat: usize,
    pub shape: PartGenes,
    pub eyes: PartGenes,
    pub mouth: PartGenes,
    pub ears: PartGenes,
    pub mark: PartGenes,
    pub tail: PartGenes,
    #[serde(default)]
    pub parent_a: Option<i64>,
    #[serde(default)]
    pub parent_b: Option<i64>,
}

fn pick_hidden(r: &mut u64, pool: &[&'static str], shown: &str) -> (&'static str, &'static str) {
    let mut next = || {
        *r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*r >> 33) as usize
    };
    let mut others: Vec<&str> = pool.iter().copied().filter(|p| *p != shown).collect();
    if others.len() < 2 {
        others.push(shown);
        others.push(shown);
    }
    let i1 = next() % others.len();
    let h1 = others.remove(i1);
    let i2 = next() % others.len();
    let h2 = others[i2];
    // Safe leak-free lookup back to &'static str from the pool.
    let static_of = |s: &str| pool.iter().copied().find(|p| *p == s).unwrap_or(pool[0]);
    (static_of(h1), static_of(h2))
}

/// Deterministic genes for an existing Orien from its seed: `shown` always
/// matches `parts::looks(seed)` exactly so no existing Orien changes look.
pub fn genes_from_seed(seed: i64) -> Genes {
    let p = parts::looks(seed);
    let mut r = (seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(0xBF58_476D_1CE4_E5B9);
    let mk = |r: &mut u64, pool: &[&'static str], shown: &'static str| {
        let (h1, h2) = pick_hidden(r, pool, shown);
        PartGenes { shown: shown.into(), hidden1: h1.into(), hidden2: h2.into(), starborn: false }
    };
    Genes {
        coat: p.coat,
        shape: mk(&mut r, &parts::SHAPES, p.shape),
        eyes: mk(&mut r, &parts::EYES, p.eyes),
        mouth: mk(&mut r, &parts::MOUTHS, p.mouth),
        ears: mk(&mut r, &parts::EARS, p.ears),
        mark: mk(&mut r, &parts::MARKS, p.mark),
        tail: mk(&mut r, &parts::TAILS, p.tail),
        parent_a: None,
        parent_b: None,
    }
}

fn roll_part(rng: &mut impl FnMut() -> u64, pa: &PartGenes, pb: &PartGenes, pool: &[&'static str]) -> PartGenes {
    let src = if rng() % 2 == 0 { pa } else { pb };
    let roll = rng() % 100;
    let shown = if roll < 75 {
        src.shown.clone()
    } else if roll < 94 {
        src.hidden1.clone()
    } else {
        src.hidden2.clone()
    };
    let starborn = rng() % 100 == 0;
    let mut seed_like = rng();
    let (h1, h2) = pick_hidden(&mut seed_like, pool, &shown);
    PartGenes { shown, hidden1: h1.into(), hidden2: h2.into(), starborn }
}

/// Inherits a child's genes from parents `a` and `b` (50/50 parent per part,
/// 75% shown / 19% hidden1 / 6% hidden2, 1% Starborn mutation per part).
pub fn inherit(a: &Genes, parent_a: i64, b: &Genes, parent_b: i64) -> Result<Genes> {
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&random::<8>()?);
    let mut state = u64::from_le_bytes(buf);
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        state >> 16
    };
    let coat = if next() % 2 == 0 { a.coat } else { b.coat };
    Ok(Genes {
        coat,
        shape: roll_part(&mut next, &a.shape, &b.shape, &parts::SHAPES),
        eyes: roll_part(&mut next, &a.eyes, &b.eyes, &parts::EYES),
        mouth: roll_part(&mut next, &a.mouth, &b.mouth, &parts::MOUTHS),
        ears: roll_part(&mut next, &a.ears, &b.ears, &parts::EARS),
        mark: roll_part(&mut next, &a.mark, &b.mark, &parts::MARKS),
        tail: roll_part(&mut next, &a.tail, &b.tail, &parts::TAILS),
        parent_a: Some(parent_a),
        parent_b: Some(parent_b),
    })
}

/// Cost in whole Rays for an Orien that has already nested `nests_done` times.
pub fn nest_cost(nests_done: i64) -> Option<i64> {
    NEST_COSTS.get(nests_done as usize).copied()
}

/// What keeps an Orien from nesting right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    /// Not yet Local level.
    Young,
    /// Not fed today.
    Hungry,
    /// Has nested all the times it may.
    Spent,
    /// Still resting after its last nest.
    Resting,
}

impl Block {
    /// What someone is told when they try to nest it anyway.
    fn refusal(self) -> &'static str {
        match self {
            Block::Young => "Both parents must be Local level (7 fed days) to nest.",
            Block::Hungry => "Both parents must be fed today to nest.",
            Block::Spent => "This Orien has completed all 5 nests for life.",
            Block::Resting => "This Orien is resting after nesting (3 days).",
        }
    }

    /// The same, as one short line beside the Orien before anyone tries.
    fn why(self, fed_days: i64) -> String {
        match self {
            Block::Young => format!("Needs {MIN_FED_DAYS} fed days ({fed_days} so far)"),
            Block::Hungry => "Feed it today first".into(),
            Block::Spent => format!("Has nested {MAX_NESTS} times, the most allowed"),
            Block::Resting => "Resting until it has had 3 days off".into(),
        }
    }
}

/// Where one Orien stands for nesting, as kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub fed_days: i64,
    pub fed_today: bool,
    pub nests_done: i64,
    /// When it last nested, 0 for never.
    pub last_nest: i64,
}

impl Standing {
    /// The first thing in its way at `at`, or None when it may nest. Both
    /// the nest itself and the page that lists who is ready ask here.
    pub fn block(&self, at: u64) -> Option<Block> {
        if self.fed_days < MIN_FED_DAYS {
            Some(Block::Young)
        } else if !self.fed_today {
            Some(Block::Hungry)
        } else if self.nests_done >= MAX_NESTS {
            Some(Block::Spent)
        } else if self.rest_until(at) != 0 {
            Some(Block::Resting)
        } else {
            None
        }
    }

    /// When it may nest again, 0 when it isn't resting at `at`.
    pub fn rest_until(&self, at: u64) -> i64 {
        let until = self.last_nest + REST_SECONDS;
        if self.last_nest != 0 && (at as i64) < until { until } else { 0 }
    }
}

fn family(a: i64, ga: &Genes, b: i64, gb: &Genes) -> bool {
    if a == b {
        return true;
    }
    // Parent / child check.
    if ga.parent_a == Some(b) || ga.parent_b == Some(b) || gb.parent_a == Some(a) || gb.parent_b == Some(a) {
        return true;
    }
    // Sibling check (share a known parent).
    let pa = [ga.parent_a, ga.parent_b];
    let pb = [gb.parent_a, gb.parent_b];
    pa.iter().flatten().any(|p| pb.iter().flatten().any(|q| p == q))
}

impl Store {
    pub(crate) fn create_nesting_tables(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS pet_genes (
                 account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 genes TEXT NOT NULL,
                 parent_a INTEGER,
                 parent_b INTEGER,
                 nests_done INTEGER NOT NULL DEFAULT 0,
                 last_nest INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS pet_eggs (
                 id INTEGER PRIMARY KEY,
                 owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 seed INTEGER NOT NULL,
                 genes TEXT NOT NULL,
                 parent_a INTEGER NOT NULL,
                 parent_b INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 hatch_at INTEGER NOT NULL,
                 hatched INTEGER
             );
             CREATE INDEX IF NOT EXISTS pet_eggs_by_owner ON pet_eggs(owner, hatched);
             CREATE TABLE IF NOT EXISTS nest_requests (
                 id INTEGER PRIMARY KEY,
                 from_owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 from_orien INTEGER NOT NULL,
                 to_owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                 to_orien INTEGER NOT NULL,
                 -- pending, accepted, declined, expired
                 status TEXT NOT NULL DEFAULT 'pending',
                 created INTEGER NOT NULL,
                 expires INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS nest_requests_by_to ON nest_requests(to_owner, status);
             CREATE TABLE IF NOT EXISTS nest_privacy (
                 owner INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
                 -- anyone, following, nobody
                 setting TEXT NOT NULL DEFAULT 'anyone'
             );",
        )?;
        Ok(())
    }

    pub fn nest_setting(&self, owner: i64) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT setting FROM nest_privacy WHERE owner = ?1", [owner], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| "anyone".into()))
    }

    pub fn set_nest_setting(&self, owner: i64, setting: &str) -> Result<()> {
        ensure!(matches!(setting, "anyone" | "following" | "nobody"), "Invalid nesting privacy setting.");
        self.db.execute(
            "INSERT INTO nest_privacy (owner, setting) VALUES (?1, ?2)
             ON CONFLICT(owner) DO UPDATE SET setting = ?2",
            params![owner, setting],
        )?;
        Ok(())
    }

    /// Reads (or lazily initializes from seed) an Orien's stored genes.
    pub fn orien_genes(&self, account: i64, seed: i64) -> Result<Genes> {
        let found: Option<String> = self
            .db
            .query_row("SELECT genes FROM pet_genes WHERE account = ?1", [account], |r| r.get(0))
            .optional()?;
        if let Some(raw) = found {
            return Ok(serde_json::from_str(&raw)?);
        }
        let g = genes_from_seed(seed);
        self.db.execute(
            "INSERT OR IGNORE INTO pet_genes (account, genes) VALUES (?1, ?2)",
            params![account, serde_json::to_string(&g)?],
        )?;
        Ok(g)
    }

    fn orien_nest_stats(&self, account: i64) -> Result<(i64, i64)> {
        Ok(self
            .db
            .query_row("SELECT nests_done, last_nest FROM pet_genes WHERE account = ?1", [account], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .unwrap_or((0, 0)))
    }

    fn pending_eggs(&self, owner: i64) -> Result<i64> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM pet_eggs WHERE owner = ?1 AND hatched IS NULL", [owner], |r| r.get(0))?)
    }

    fn free_spot(&self, owner: i64) -> Result<bool> {
        Ok(self.nest_free_spots(owner)? > 0)
    }

    /// Where each of `owner`'s Oriens stands for nesting, in the order they
    /// are listed everywhere. One without an account of its own can't nest
    /// and is left out.
    fn nest_standings(&self, owner: i64, at: u64) -> Result<Vec<(crate::pets::OrienRef, i64, Standing)>> {
        let Some(pet) = self.pet(owner)? else { return Ok(Vec::new()) };
        let today = local_day(at, pet.tz);
        let mut out = Vec::new();
        for orien in self.oriens(owner)? {
            let Some(id) = orien.account else { continue };
            let fed_day: i64 = if orien.active {
                pet.fed_day
            } else {
                self.db.query_row("SELECT fed_day FROM pet_home WHERE account = ?1", [id], |r| r.get(0))?
            };
            let (nests_done, last_nest) = self.orien_nest_stats(id)?;
            let standing = Standing { fed_days: orien.fed_days, fed_today: fed_day == today, nests_done, last_nest };
            out.push((orien, id, standing));
        }
        Ok(out)
    }

    /// Each of `owner`'s Oriens as the nesting page lists it: whether it
    /// can nest now, what its next nest costs, and what is in its way.
    pub fn nest_parents(&self, owner: i64, at: u64) -> Result<Vec<Value>> {
        Ok(self
            .nest_standings(owner, at)?
            .into_iter()
            .map(|(orien, id, standing)| {
                let block = standing.block(at);
                json!({
                    "id": id,
                    "name": orien.name,
                    "nests_done": standing.nests_done,
                    "nests_left": (MAX_NESTS - standing.nests_done).max(0),
                    "cost": nest_cost(standing.nests_done),
                    "rest_until": standing.rest_until(at),
                    "fed_days": standing.fed_days,
                    "fed_today": standing.fed_today,
                    "ready": block.is_none(),
                    "why": block.map(|block| block.why(standing.fed_days)),
                })
            })
            .collect())
    }

    /// Spots left for a new egg: house room less the Oriens living there
    /// and the eggs still waiting to hatch.
    pub fn nest_free_spots(&self, owner: i64) -> Result<i64> {
        let used = self.oriens(owner)?.len() as i64 + self.pending_eggs(owner)?;
        Ok((self.house_capacity(owner)? - used).max(0))
    }

    fn check_parent(&self, owner: i64, orien_id: i64, at: u64) -> Result<(i64, Genes, i64, i64)> {
        ensure!(self.oriens(owner)?.iter().any(|o| o.account == Some(orien_id)), "That Orien isn't yours.");
        ensure!(self.pet(owner)?.is_some(), "Adopt an Orien first.");
        let (orien, _, standing) = self
            .nest_standings(owner, at)?
            .into_iter()
            .find(|(_, id, _)| *id == orien_id)
            .context("That Orien isn't yours.")?;
        if let Some(block) = standing.block(at) {
            bail!("{}", block.refusal());
        }
        let genes = self.orien_genes(orien_id, orien.seed)?;
        let cost = nest_cost(standing.nests_done).context("This Orien has completed all 5 nests for life.")?;
        Ok((orien_id, genes, standing.nests_done, cost))
    }

    fn charge_rays(&self, owner: i64, rays_cost: i64, kind: &str, at: u64) -> Result<()> {
        if self.shop_free(owner)? {
            return Ok(());
        }
        if let Some(reason) = self.rays_why_not(owner)? {
            bail!("{reason}");
        }
        let cost = rays_cost * RAY;
        let taken = self.db.execute(
            "UPDATE rays_balances SET carry = carry - ?2 WHERE account = ?1 AND carry >= ?2",
            params![owner, cost],
        )?;
        ensure!(taken == 1, "Not enough ready Rays. You need {rays_cost} Rays to nest.");
        self.db.execute(
            "INSERT INTO pet_rays (account, kind, meals, rays, at) VALUES (?1, ?2, 0, ?3, ?4)",
            params![owner, kind, cost, at as i64],
        )?;
        Ok(())
    }

    fn create_egg(&self, owner: i64, parent_a: i64, ga: &Genes, parent_b: i64, gb: &Genes, at: u64) -> Result<i64> {
        let child = inherit(ga, parent_a, gb, parent_b)?;
        let seed = u32::from_le_bytes(random::<4>()?) as i64;
        self.db.execute(
            "INSERT INTO pet_eggs (owner, seed, genes, parent_a, parent_b, created, hatch_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![owner, seed, serde_json::to_string(&child)?, parent_a, parent_b, at as i64, at as i64 + HATCH_SECONDS],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Nest two of `owner`'s own Oriens to create one egg that hatches in 24 h.
    pub fn nest_own(&self, owner: i64, a: i64, b: i64, at: u64) -> Result<i64> {
        ensure!(a != b, "Pick two different Oriens to nest.");
        ensure!(self.free_spot(owner)?, "No free house spot. Buy an extra house to nest.");
        let (_, ga, nests_a, cost_a) = self.check_parent(owner, a, at)?;
        let (_, gb, nests_b, cost_b) = self.check_parent(owner, b, at)?;
        ensure!(!family(a, &ga, b, &gb), "Oriens in the same family cannot nest together.");
        let tx = self.db.unchecked_transaction()?;
        self.charge_rays(owner, cost_a + cost_b, "nest", at)?;
        self.db.execute("UPDATE pet_genes SET nests_done = ?2, last_nest = ?3 WHERE account = ?1", params![a, nests_a + 1, at as i64])?;
        self.db.execute("UPDATE pet_genes SET nests_done = ?2, last_nest = ?3 WHERE account = ?1", params![b, nests_b + 1, at as i64])?;
        let egg_id = self.create_egg(owner, a, &ga, b, &gb, at)?;
        tx.commit()?;
        Ok(egg_id)
    }

    /// List `owner`'s unhatched eggs.
    pub fn nest_eggs(&self, owner: i64, at: u64) -> Result<Vec<Value>> {
        let mut q = self.db.prepare_cached(
            "SELECT e.id, e.seed, e.genes, e.parent_a, e.parent_b, e.created, e.hatch_at, pa.name, pb.name
             FROM pet_eggs e
             LEFT JOIN accounts pa ON pa.id = e.parent_a
             LEFT JOIN accounts pb ON pb.id = e.parent_b
             WHERE e.owner = ?1 AND e.hatched IS NULL ORDER BY e.id",
        )?;
        let rows = q.query_map([owner], |r| {
            let hatch_at: i64 = r.get(6)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "seed": r.get::<_, i64>(1)?,
                "parent_a": r.get::<_, i64>(3)?,
                "parent_b": r.get::<_, i64>(4)?,
                "parent_a_name": r.get::<_, Option<String>>(7)?,
                "parent_b_name": r.get::<_, Option<String>>(8)?,
                "created": r.get::<_, i64>(5)?,
                "hatch_at": hatch_at,
                "ready": at as i64 >= hatch_at,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Hatches a ready nested egg into a free house spot.
    pub fn hatch_egg(&self, owner: i64, egg_id: i64, at: u64) -> Result<i64> {
        let row: Option<(i64, String, i64)> = self
            .db
            .query_row(
                "SELECT seed, genes, hatch_at FROM pet_eggs WHERE id = ?1 AND owner = ?2 AND hatched IS NULL",
                params![egg_id, owner],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (seed, genes_raw, hatch_at) = row.context("No such egg waiting to hatch.")?;
        ensure!(at as i64 >= hatch_at, "This egg isn't ready to hatch yet.");
        ensure!((self.oriens(owner)?.len() as i64) < self.house_capacity(owner)?, "No free house spot.");
        let genes: Genes = serde_json::from_str(&genes_raw)?;
        let pet_account_name = format!("orien_{seed}_{egg_id}");
        let tx = self.db.unchecked_transaction()?;
        let account = self.create_account(&pet_account_name, &pet_account_name)?.id;
        let tz = self.pet(owner)?.map(|p| p.tz).unwrap_or(0);
        let day = local_day(at, zone(tz));
        self.db.execute(
            "INSERT INTO pet_home (owner, account, seed, traits, likes, hatched, fed_days, fed_day, fed_at, moved)
             VALUES (?1, ?2, ?3, '[\"warm\",\"curious\"]', '[\"stargazing\",\"tea\"]', ?4, 1, ?5, ?4, ?4)",
            params![owner, account, seed, at as i64, day],
        )?;
        self.db.execute(
            "INSERT INTO pet_genes (account, genes, parent_a, parent_b) VALUES (?1, ?2, ?3, ?4)",
            params![account, genes_raw, genes.parent_a, genes.parent_b],
        )?;
        self.db.execute("UPDATE pet_eggs SET hatched = ?2 WHERE id = ?1", params![egg_id, at as i64])?;
        tx.commit()?;
        Ok(account)
    }

    /// Sends a twin-egg nest request to another player's Orien.
    pub fn nest_request(&self, from_owner: i64, from_orien: i64, to_owner: i64, to_orien: i64, at: u64) -> Result<i64> {
        ensure!(from_owner != to_owner, "Use own nesting for two of your own Oriens.");
        ensure!(self.free_spot(from_owner)?, "No free house spot. Buy an extra house to nest.");
        let setting = self.nest_setting(to_owner)?;
        ensure!(setting != "nobody", "That player isn't accepting nest requests.");
        let sent_today: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM nest_requests WHERE from_owner = ?1 AND created >= ?2",
            params![from_owner, at as i64 - DAY as i64],
            |r| r.get(0),
        )?;
        ensure!(sent_today < DAILY_REQUESTS, "You've sent the maximum of 10 nest requests today.");
        let (_, ga, _, _) = self.check_parent(from_owner, from_orien, at)?;
        let (_, gb, _, _) = self.check_parent(to_owner, to_orien, at)?;
        ensure!(!family(from_orien, &ga, to_orien, &gb), "Oriens in the same family cannot nest together.");
        self.db.execute(
            "INSERT INTO nest_requests (from_owner, from_orien, to_owner, to_orien, created, expires)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![from_owner, from_orien, to_owner, to_orien, at as i64, at as i64 + REQUEST_EXPIRES],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Accepts a twin-egg request: each owner pays their own step and gets an egg.
    pub fn nest_accept(&self, to_owner: i64, req_id: i64, at: u64) -> Result<(i64, i64)> {
        let row: Option<(i64, i64, i64, i64, String)> = self
            .db
            .query_row(
                "SELECT from_owner, from_orien, to_orien, expires, status FROM nest_requests WHERE id = ?1 AND to_owner = ?2",
                params![req_id, to_owner],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let (from_owner, from_orien, to_orien, expires, status) = row.context("No such nest request.")?;
        ensure!(status == "pending", "This nest request is no longer pending.");
        ensure!(at as i64 <= expires, "This nest request has expired.");
        ensure!(self.free_spot(from_owner)?, "The sender has no free house spot.");
        ensure!(self.free_spot(to_owner)?, "You have no free house spot.");
        let (_, ga, nests_a, cost_a) = self.check_parent(from_owner, from_orien, at)?;
        let (_, gb, nests_b, cost_b) = self.check_parent(to_owner, to_orien, at)?;
        ensure!(!family(from_orien, &ga, to_orien, &gb), "Oriens in the same family cannot nest together.");
        let tx = self.db.unchecked_transaction()?;
        self.charge_rays(from_owner, cost_a, "nest", at)?;
        self.charge_rays(to_owner, cost_b, "nest", at)?;
        self.db.execute("UPDATE pet_genes SET nests_done = ?2, last_nest = ?3 WHERE account = ?1", params![from_orien, nests_a + 1, at as i64])?;
        self.db.execute("UPDATE pet_genes SET nests_done = ?2, last_nest = ?3 WHERE account = ?1", params![to_orien, nests_b + 1, at as i64])?;
        let egg_a = self.create_egg(from_owner, from_orien, &ga, to_orien, &gb, at)?;
        let egg_b = self.create_egg(to_owner, to_orien, &gb, from_orien, &ga, at)?;
        self.db.execute("UPDATE nest_requests SET status = 'accepted' WHERE id = ?1", [req_id])?;
        tx.commit()?;
        Ok((egg_a, egg_b))
    }

    pub fn nest_decline(&self, to_owner: i64, req_id: i64) -> Result<()> {
        let changed = self.db.execute(
            "UPDATE nest_requests SET status = 'declined' WHERE id = ?1 AND to_owner = ?2 AND status = 'pending'",
            params![req_id, to_owner],
        )?;
        ensure!(changed == 1, "No pending nest request found.");
        Ok(())
    }

    pub fn nest_requests_view(&self, owner: i64, at: u64) -> Result<Value> {
        // Owners and Oriens are both accounts, so each has its name there.
        let mut q = self.db.prepare_cached(
            "SELECT r.id, r.from_owner, r.from_orien, r.to_owner, r.to_orien, r.status, r.created, r.expires,
                    fo.name, fp.name, tw.name, tp.name
             FROM nest_requests r
             LEFT JOIN accounts fo ON fo.id = r.from_owner
             LEFT JOIN accounts fp ON fp.id = r.from_orien
             LEFT JOIN accounts tw ON tw.id = r.to_owner
             LEFT JOIN accounts tp ON tp.id = r.to_orien
             WHERE (r.to_owner = ?1 OR r.from_owner = ?1) AND r.status = 'pending' AND r.expires > ?2
             ORDER BY r.id DESC LIMIT 30",
        )?;
        let rows = q.query_map(params![owner, at as i64], |r| {
            let from_owner: i64 = r.get(1)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "direction": if from_owner == owner { "sent" } else { "received" },
                "from_owner": from_owner,
                "from_orien": r.get::<_, i64>(2)?,
                "to_owner": r.get::<_, i64>(3)?,
                "to_orien": r.get::<_, i64>(4)?,
                "from_name": r.get::<_, Option<String>>(8)?,
                "from_orien_name": r.get::<_, Option<String>>(9)?,
                "to_name": r.get::<_, Option<String>>(10)?,
                "to_orien_name": r.get::<_, Option<String>>(11)?,
                "status": r.get::<_, String>(5)?,
                "created": r.get::<_, i64>(6)?,
                "expires": r.get::<_, i64>(7)?,
            }))
        })?;
        Ok(json!(rows.collect::<rusqlite::Result<Vec<_>>>()?))
    }
}

#[derive(Deserialize)]
struct OwnNest { a: i64, b: i64 }
#[derive(Deserialize)]
struct ReqNest { from_orien: i64, to_owner: i64, to_orien: i64 }
#[derive(Deserialize)]
struct SettingBody { setting: String }

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/pets/nest", get(info).post(own))
        .route("/api/market/pets/nest/request", post(request))
        .route("/api/market/pets/nest/requests/{id}/accept", post(accept))
        .route("/api/market/pets/nest/requests/{id}/decline", post(decline))
        .route("/api/market/pets/nest/setting", post(setting))
        .route("/api/market/pets/eggs/{id}/hatch", post(hatch))
}

async fn info(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let store = app.store();
    let t = now();
    // Nesting is free for the accounts the shop is free for.
    let free = store.shop_free(owner)?;
    Ok(axum::Json(json!({
        "eggs": store.nest_eggs(owner, t)?,
        "requests": store.nest_requests_view(owner, t)?,
        "setting": store.nest_setting(owner)?,
        "houses": {
            "count": store.house_count(owner)?,
            "max": crate::pets::house::MAX_HOUSES,
            "size": store.house_capacity(owner)?,
            "used": store.oriens(owner)?.len(),
            "price": store.house_price(owner)?,
        },
        "costs": NEST_COSTS,
        "per_house": HOUSE,
        // Each of the owner's Oriens: whether it can nest now, and its next nest's cost.
        "parents": store.nest_parents(owner, t)?,
        "free_spots": store.nest_free_spots(owner)?,
        // Whole Rays ready to spend, and anything that stops them being spent at all.
        "rays": store.shop_balance(owner)? / RAY,
        "free": free,
        "pay_blocked": if free { None } else { store.rays_why_not(owner)? },
        "max_nests": MAX_NESTS,
        "min_fed_days": MIN_FED_DAYS,
        "rest_seconds": REST_SECONDS,
        "hatch_seconds": HATCH_SECONDS,
    })).into_response())
}

use axum::response::IntoResponse;

async fn own(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<OwnNest>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let egg = app.store().nest_own(owner, body.a, body.b, now()).map_err(refused)?;
    Ok(Json(json!({ "egg": egg })).into_response())
}

async fn request(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<ReqNest>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let id = app.store().nest_request(owner, body.from_orien, body.to_owner, body.to_orien, now()).map_err(refused)?;
    Ok(Json(json!({ "id": id })).into_response())
}

async fn accept(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let (egg_a, egg_b) = app.store().nest_accept(owner, id, now()).map_err(refused)?;
    Ok(Json(json!({ "egg_a": egg_a, "egg_b": egg_b })).into_response())
}

async fn decline(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    app.store().nest_decline(owner, id).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn setting(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<SettingBody>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    app.store().set_nest_setting(owner, &body.setting).map_err(refused)?;
    Ok(Json(json!({ "setting": body.setting })).into_response())
}

async fn hatch(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Response, Failure> {
    let owner = owner_of(&app, &headers)?;
    let account = app.store().hatch_egg(owner, id, now()).map_err(refused)?;
    Ok(Json(json!({ "account": account })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genes_match_existing_looks_exactly() {
        for seed in [1i64, 2, 17, 30, 31, 42, 131] {
            let p = parts::looks(seed);
            let g = genes_from_seed(seed);
            assert_eq!(g.coat, p.coat);
            assert_eq!(g.shape.shown, p.shape);
            assert_eq!(g.eyes.shown, p.eyes);
            assert_eq!(g.mouth.shown, p.mouth);
            assert_eq!(g.ears.shown, p.ears);
            assert_eq!(g.mark.shown, p.mark);
            assert_eq!(g.tail.shown, p.tail);
        }
    }

    #[test]
    fn an_orien_is_blocked_by_the_first_rule_in_its_way() {
        let at = 1_000_000u64;
        let ready = Standing { fed_days: MIN_FED_DAYS, fed_today: true, nests_done: 0, last_nest: 0 };
        assert_eq!(ready.block(at), None);
        assert_eq!(ready.rest_until(at), 0);
        // In the order a nest refuses them.
        let young = Standing { fed_days: 3, fed_today: false, nests_done: MAX_NESTS, ..ready };
        assert_eq!(young.block(at), Some(Block::Young));
        assert_eq!(Block::Young.why(3), "Needs 7 fed days (3 so far)");
        assert_eq!(Standing { fed_today: false, nests_done: MAX_NESTS, ..ready }.block(at), Some(Block::Hungry));
        let spent = Standing { nests_done: MAX_NESTS, last_nest: at as i64 - 10, ..ready };
        assert_eq!(spent.block(at), Some(Block::Spent));
        assert_eq!(nest_cost(spent.nests_done), None);
        // Three days of rest, to the second.
        let rested = Standing { nests_done: 1, last_nest: at as i64 - REST_SECONDS, ..ready };
        assert_eq!((rested.block(at), rested.rest_until(at)), (None, 0));
        let resting = Standing { nests_done: 1, last_nest: at as i64 - REST_SECONDS + 1, ..ready };
        assert_eq!(resting.block(at), Some(Block::Resting));
        assert_eq!(resting.rest_until(at), at as i64 + 1);
        assert_eq!(nest_cost(resting.nests_done), Some(45));
        // Each has its own words, for the refusal and for the page.
        for block in [Block::Young, Block::Hungry, Block::Spent, Block::Resting] {
            assert!(!block.refusal().is_empty() && !block.why(0).is_empty());
        }
    }

    #[test]
    fn nest_costs_and_family_checks() {
        assert_eq!(nest_cost(0), Some(30));
        assert_eq!(nest_cost(1), Some(45));
        assert_eq!(nest_cost(2), Some(70));
        assert_eq!(nest_cost(3), Some(100));
        assert_eq!(nest_cost(4), Some(150));
        assert_eq!(nest_cost(5), None);
        let ga = genes_from_seed(1);
        let mut gb = genes_from_seed(2);
        assert!(!family(1, &ga, 2, &gb));
        gb.parent_a = Some(1);
        assert!(family(1, &ga, 2, &gb));
    }
}
