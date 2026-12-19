//! Battle XP, levels and evolutions for Oriens.
//!
//! Winning adventure battles awards XP to every named Orien the player owns
//! (the one in Messages and every one living at home — never borrowed
//! Oriens). Feeding days (`pets::stage`) stay separate: they handle ranks,
//! chatting, Ray eligibility and glow, never combat power.
//!
//! Three forms line up with the adventure's three chapters:
//! - Form 0 (Base):    Lv. 1–9,  100% HP, 100% damage.
//! - Form 1 (Evolved): Lv. 10–19, 110% HP, 108% damage.
//! - Form 2 (Final):   Lv. 20–30, 120% HP, 116% damage.
//!
//! Each level needs 120 XP. Clearing Chapter 1 (9 stages at 100 XP + The
//! Split at 250 XP = 1,150 XP) reaches Lv. 10 (1,080 XP) right at the
//! boss; clearing Chapter 2 (2,300 XP total) reaches Lv. 20 (2,280 XP).
//! Repeat wins pay 40 XP so anyone can train further.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use super::team;
use crate::store::Store;

/// XP required per level.
pub const XP_PER_LEVEL: i64 = 120;
/// Highest battle level an Orien can reach.
pub const MAX_LEVEL: u32 = 30;
/// Battle levels where Form 1 (Evolved) and Form 2 (Final) unlock.
pub const EVO_TWO_LEVEL: u32 = 10;
pub const EVO_THREE_LEVEL: u32 = 20;
/// XP earned by every owned Orien on an adventure win.
pub const FIRST_CLEAR_XP: i64 = 100;
pub const BOSS_CLEAR_XP: i64 = 250;
pub const REPEAT_WIN_XP: i64 = 40;
/// Maximum XP kept per Orien (Lv. 30).
pub const MAX_XP: i64 = (MAX_LEVEL as i64 - 1) * XP_PER_LEVEL;

/// Battle level (1..=30) for `xp`.
pub fn level(xp: i64) -> u32 {
    let clamped = xp.clamp(0, MAX_XP);
    (clamped / XP_PER_LEVEL) as u32 + 1
}

/// Evolution form (0 = Base, 1 = Evolved, 2 = Final) for a battle `level`.
pub fn evo_of(level: u32) -> u8 {
    if level >= EVO_THREE_LEVEL {
        2
    } else if level >= EVO_TWO_LEVEL {
        1
    } else {
        0
    }
}

/// Evolution form (0, 1 or 2) directly from `xp`.
pub fn evo(xp: i64) -> u8 {
    evo_of(level(xp))
}

/// (health_pct, damage_pct) for an evolution form.
pub fn bonuses(evo: u8) -> (i32, i32) {
    match evo {
        0 => (100, 100),
        1 => (110, 108),
        _ => (120, 116),
    }
}

/// XP earned for a win.
pub fn win_xp(first_clear: bool, boss: bool) -> i64 {
    if !first_clear {
        REPEAT_WIN_XP
    } else if boss {
        BOSS_CLEAR_XP
    } else {
        FIRST_CLEAR_XP
    }
}

/// Progress within the current level: (xp_into_level, xp_for_next_or_none).
pub fn progress(xp: i64) -> (i64, Option<i64>) {
    let lvl = level(xp);
    if lvl >= MAX_LEVEL {
        (0, None)
    } else {
        let base = (lvl as i64 - 1) * XP_PER_LEVEL;
        (xp.clamp(0, MAX_XP) - base, Some(XP_PER_LEVEL))
    }
}

/// JSON fields added to Orien views (`evo`, `battle_level`, `battle_xp`, `level_xp`, `next_xp`).
pub fn view_json(xp: i64) -> (u8, u32, i64, i64, Option<i64>) {
    let lvl = level(xp);
    let form = evo_of(lvl);
    let (level_xp, next_xp) = progress(xp);
    (form, lvl, xp.clamp(0, MAX_XP), level_xp, next_xp)
}

impl Store {
    /// Total battle XP for the Orien with account id `account`.
    pub(crate) fn pet_battle_xp(&self, account: i64) -> Result<i64> {
        Ok(self
            .db
            .query_row("SELECT xp FROM pet_battle_xp WHERE account = ?1", [account], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }

    /// Current evolution form (0, 1 or 2) for the Orien with account id `account`.
    pub(crate) fn pet_evo(&self, account: i64) -> Result<u8> {
        Ok(evo(self.pet_battle_xp(account)?))
    }

    /// Adds `amount` XP to every named Orien `owner` owns (both the one in
    /// Messages and all Oriens at home). Returns per-Orien summary objects
    /// for the battle result screen. Inside the caller's transaction.
    pub(crate) fn battle_award_xp(&self, owner: i64, amount: i64, at: u64) -> Result<Vec<Value>> {
        let oriens = team::own_oriens(self, owner, at)?;
        let mut out = Vec::with_capacity(oriens.len());
        for orien in oriens {
            let before_xp = orien.battle_xp;
            let after_xp = (before_xp + amount).clamp(0, MAX_XP);
            let gained = after_xp - before_xp;
            let before_level = level(before_xp);
            let after_level = level(after_xp);
            let before_evo = evo_of(before_level);
            let after_evo = evo_of(after_level);
            if gained > 0 {
                self.db.execute(
                    "INSERT INTO pet_battle_xp (account, xp) VALUES (?1, ?2)
                     ON CONFLICT(account) DO UPDATE SET xp = ?2",
                    params![orien.id, after_xp],
                )?;
            }
            let (level_xp, next_xp) = progress(after_xp);
            out.push(json!({
                "id": orien.id,
                "name": orien.name,
                "seed": orien.seed,
                "stage": orien.stage,
                "outfit": orien.outfit,
                "gained": gained,
                "xp": after_xp,
                "level_xp": level_xp,
                "next_xp": next_xp,
                "before_level": before_level,
                "after_level": after_level,
                "before_evo": before_evo,
                "after_evo": after_evo,
                "evolved": after_evo > before_evo,
                "leveled_up": after_level > before_level,
            }));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_lines_up_with_chapters() {
        assert_eq!((level(0), evo(0), bonuses(0)), (1, 0, (100, 100)));
        // 9 regular clears in Ch. 1 (900 XP) is Lv. 8; beating The Split (+250 = 1150) hits Lv. 10 (Form 1).
        let ch1_regular = 9 * FIRST_CLEAR_XP;
        assert_eq!((level(ch1_regular), evo(ch1_regular)), (8, 0));
        let ch1_done = ch1_regular + BOSS_CLEAR_XP;
        assert_eq!((level(ch1_done), evo(ch1_done)), (10, 1));
        assert_eq!(bonuses(1), (110, 108));
        // Ch. 2 done (2300 XP) hits Lv. 20 (Form 2).
        let ch2_done = ch1_done + 9 * FIRST_CLEAR_XP + BOSS_CLEAR_XP;
        assert_eq!((level(ch2_done), evo(ch2_done)), (20, 2));
        assert_eq!(bonuses(2), (120, 116));
        // Max level caps cleanly.
        assert_eq!((level(MAX_XP + 9999), progress(MAX_XP + 9999)), (MAX_LEVEL, (0, None)));
    }

    #[test]
    fn win_xp_rewards_first_clears_and_bosses() {
        assert_eq!(win_xp(true, false), 100);
        assert_eq!(win_xp(true, true), 250);
        assert_eq!(win_xp(false, false), 40);
        assert_eq!(win_xp(false, true), 40);
    }
}
