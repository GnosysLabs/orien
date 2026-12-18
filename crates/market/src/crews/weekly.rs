//! One evaluation feeds both the progress view and settlement. Stake shown
//! during the week is provisional. Mining can unlock a goal immediately.
use super::*;
use std::collections::HashSet;

struct GoalState {
    goal: Goal,
    done: usize,
    target: usize,
    ready: bool,
    details: Value,
}

struct Week {
    members: usize,
    confirmed: HashMap<i64, u64>, // account -> joined
    retained: Vec<i64>,
    goals: Vec<GoalState>,
    largest_share: Option<f64>,
    by_validator: Vec<(String, u64)>,
    growth: bool,
}

fn eighty_percent(n: usize) -> usize {
    (4 * n).div_ceil(5)
}

impl Store {
    // Require consecutive hourly observations. Missing history must never
    // turn two isolated reads three days apart into a qualifying deposit.
    pub(super) fn invite_stake_hours(&self, account: i64, joined: u64, at: u64) -> Result<u64> {
        let mut since = None;
        let mut last = 0;
        let mut duration = 0;
        for (time, amount) in self.crew_stake_reads(account, joined, at.min(joined + RECRUIT_DAYS * DAY) + 1)? {
            if amount < STAKE_COUNTS || time > last + HOUR * 2 {
                since = None;
                duration = 0;
            }
            if amount >= STAKE_COUNTS {
                duration = time - *since.get_or_insert(time);
                if duration >= 72 * HOUR {
                    return Ok(72);
                }
            }
            last = time;
        }
        Ok(duration / HOUR)
    }

    fn coverage(&self, crew: i64, start: u64, at: u64) -> Result<(usize, bool, Value)> {
        let mut available = [0u32; 7];
        let mut covered = [0u32; 7];
        let mut query = self.db.prepare(
            "SELECT e.time, EXISTS(SELECT 1 FROM crew_hours h JOIN crew_members m ON m.account=h.account
             WHERE m.crew=?1 AND h.epoch=e.epoch AND h.time>=m.joined)
             FROM crew_epochs e WHERE e.time>=?2 AND e.time<?3",
        )?;
        for row in query.query_map(params![crew, start, (start + WEEK).min(at + 1)], |r| Ok((r.get::<_, u64>(0)?, r.get::<_, bool>(1)?)))? {
            let (time, mined) = row?;
            let hour = ((time - start) / HOUR) as usize;
            let bit = 1 << (hour % 24);
            available[hour / 24] |= bit;
            if mined {
                covered[hour / 24] |= bit;
            }
        }
        let today = ((at - start) / DAY).min(6) as usize;
        let complete = (0..=today).find(|&d| {
            let hours = covered[d].count_ones();
            hours == 24 || (at >= start + (d as u64 + 1) * DAY && hours >= 20 && covered[d] == available[d])
        });
        let day = complete.unwrap_or(today);
        let from = start + day as u64 * DAY;
        let slots: Vec<_> = (0..24)
            .map(|i| {
                if covered[day] & (1 << i) != 0 {
                    "covered"
                } else if from + i * HOUR > at {
                    "future"
                } else if available[day] & (1 << i) == 0 {
                    "unrecorded"
                } else {
                    "missed"
                }
            })
            .collect();
        Ok((covered[day].count_ones() as usize, complete.is_some(), json!({"slots":slots,"day":from,"best":covered.iter().map(|c| c.count_ones()).max()})))
    }

    fn evaluate_week(&self, crew: i64, week: i64, at: u64) -> Result<Week> {
        let start = crew_week_start(week);
        let end = start + WEEK;
        let closed = at >= end;
        let held = self.crew_held(crew, week, at)?;
        let mut total_hours = 0;
        let mut members = 0;
        let mut holders = 0;
        let mut active = HashSet::new();
        let mut confirmed = HashMap::new();
        let mut query = self.db.prepare(
            "SELECT m.account, m.joined, (SELECT COUNT(*) FROM crew_hours h WHERE h.account=m.account
             AND h.time>=MAX(?2,m.joined) AND h.time<?3) FROM crew_members m WHERE m.crew=?1 AND m.joined<?3",
        )?;
        for row in query.query_map(params![crew, start, end.min(at + 1)], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u64>(1)?, r.get::<_, i64>(2)?)))? {
            let (account, joined, hours) = row?;
            members += 1;
            total_hours += hours as usize;
            let staking = held.get(&account).is_some_and(|v| v.values().sum::<u64>() >= STAKE_COUNTS);
            holders += usize::from(staking);
            if hours >= ACTIVE_HOURS || staking {
                active.insert(account);
                if hours >= ACTIVE_HOURS || closed {
                    confirmed.insert(account, joined);
                }
            }
        }
        let enough = members >= GOAL_MEMBERS;
        let previous: Vec<i64> =
            self.db.prepare("SELECT account FROM crew_active WHERE crew=?1 AND week=?2")?.query_map(params![crew, week - 1], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let prior_invites: Vec<i64> = self
            .db
            .prepare("SELECT account FROM crew_recruits WHERE crew=?1 AND week=?2 AND status='counted'")?
            .query_map(params![crew, week - 1], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let newcomers: usize = self.db.query_row("SELECT COUNT(*) FROM crew_recruits WHERE crew=?1 AND week=?2 AND status='counted'", params![crew, week], |r| r.get(0))?;
        let returning = previous.iter().filter(|a| active.contains(*a)).count();
        let returned = previous.iter().filter(|a| confirmed.contains_key(*a)).count();
        let retained: Vec<_> = prior_invites.iter().copied().filter(|a| confirmed.contains_key(a)).collect();
        let return_target = eighty_percent(previous.len()).max(GOAL_MEMBERS);
        let participation = eighty_percent(members);
        let (covered, complete, coverage) = self.coverage(crew, start, at)?;

        let mut stakes = HashMap::new();
        for (validator, amount) in held.into_values().flatten() {
            *stakes.entry(validator).or_insert(0u64) += amount;
        }
        let mut by_validator: Vec<_> = stakes.into_iter().collect();
        by_validator.sort_unstable_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.cmp(b)));
        let amounts: Vec<_> = by_validator.iter().map(|(_, amount)| *amount).collect();
        let total: u64 = amounts.iter().sum();
        let largest = amounts.first().copied().unwrap_or(0);
        let largest_share = (total > 0).then(|| largest as f64 / total as f64);
        let split: Vec<_> = amounts.iter().map(|n| (*n as f64 * 1000.0 / total as f64).round() / 10.0).collect();
        let backed = amounts.iter().filter(|n| **n >= STAKE_COUNTS).count();
        // The first network snapshot fixes both conditions through Sunday.
        let open: usize = self
            .db
            .query_row("SELECT validators FROM crew_stake_epochs WHERE time>=?1 AND time<?2 ORDER BY time,epoch LIMIT 1", params![start, end.min(at + 1)], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        let wanted = open.clamp(2, SPREAD_VALIDATORS);
        let balanced = total > 0 && if wanted == 2 { largest as u128 * 3 <= total as u128 * 2 } else { largest <= total / 2 };
        let stake_target = STAKE_PER_MEMBER * members as u64;
        let mut hold = json!({"holders":holders});
        let monthly: bool = self.db.query_row("SELECT CAST(strftime('%d',?1,'unixepoch') AS INTEGER)<=7", [start], |r| r.get(0))?;
        let mut growth = false;
        if monthly && enough {
            let added = self.crew_stake_added(crew, week, at)?;
            let target = MORE_PER_MEMBER * members as u64;
            growth = closed && added >= target;
            hold["milestone"] = json!({"done":added/ORN,"target":target/ORN,"deadline":end-MORE_KEPT});
        }
        let mut goals = Vec::new();
        let mut add = |goal, done, target, ready, details| goals.push(GoalState { goal, done, target, ready, details });
        add(Goal::Recruit, newcomers, 1, newcomers >= 1, json!({}));
        add(Goal::Together, total_hours, 25 * members, enough && total_hours >= 25 * members, json!({}));
        add(Goal::Clock, covered, 24, enough && complete, coverage);
        add(
            Goal::Participation,
            active.len(),
            participation,
            enough && confirmed.len() >= participation,
            json!({"confirmed":confirmed.len(),"perfect":enough && confirmed.len()==members}),
        );
        add(Goal::StakeHold, (total / ORN) as usize, (stake_target / ORN) as usize, closed && holders >= GOAL_MEMBERS && total >= stake_target, hold);
        add(Goal::StakeSpread, backed, wanted, closed && enough && open >= 2 && balanced && backed >= wanted, json!({"open":open,"split":split,"balanced":balanced}));
        add(Goal::Returning, returning, return_target, enough && returned >= return_target, json!({"previous":previous.len(),"confirmed":returned}));
        add(Goal::WelcomeThree, newcomers, 3, newcomers >= 3, json!({}));
        add(
            Goal::WelcomeBack,
            prior_invites.iter().filter(|a| active.contains(*a)).count(),
            3,
            enough && retained.len() >= 3,
            json!({"previous":prior_invites.len(),"confirmed":retained.len()}),
        );
        Ok(Week { members, confirmed, retained, goals, largest_share, by_validator, growth })
    }

    pub(super) fn settle_week(&self, crew: i64, week: i64, at: u64) -> Result<()> {
        let end = crew_week_start(week) + WEEK;
        if at >= end && self.db.query_row("SELECT EXISTS(SELECT 1 FROM crew_week_stats WHERE crew=?1 AND week=?2)", params![crew, week], |r| r.get::<_, bool>(0))? {
            return Ok(());
        }
        let state = self.evaluate_week(crew, week, at)?;
        if state.members == 0 {
            return Ok(());
        }
        for item in &state.goals {
            if item.ready {
                self.crew_goal_met(crew, week, item.goal, at)?;
            }
        }
        let mut raised = false;
        for account in &state.retained {
            raised |= self.db.execute("INSERT OR IGNORE INTO crew_retained(account,crew,week) VALUES (?1,?2,?3)", params![account, crew, week])? > 0;
        }
        if raised {
            self.crew_level_up(crew)?;
        }
        let mut query = self.db.prepare("SELECT goal,met FROM crew_goals WHERE crew=?1 AND week=?2 ORDER BY goal")?;
        for row in query.query_map(params![crew, week], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u64>(1)?)))? {
            let (id, when) = row?;
            let Some(goal) = Goal::from(id) else { continue };
            for (&account, &joined) in &state.confirmed {
                if joined <= when {
                    self.crew_rays(account, Kind::CrewGoal, week * 10 + id, crew, week, goal.rays(), at)?;
                }
            }
        }
        if at >= end {
            self.close_week(crew, week, &state)?;
        }
        Ok(())
    }

    // Member view only. Keep the legacy split in weekly order, even if
    // the most recent deposits have changed which validator is largest.
    fn validator_stakes(&self, crew: i64, held: &[(String, u64)], target: usize) -> Result<Vec<Value>> {
        use crate::store::orn;
        let mut query = self.db.prepare(
            "WITH latest AS (SELECT MAX(epoch) AS epoch FROM crew_stake_epochs)
             SELECT validator, SUM(amount), MAX(available) FROM (
                 SELECT s.validator, s.amount, 0 AS available FROM crew_stakes s
                 JOIN crew_members m ON m.account=s.account JOIN latest USING(epoch) WHERE m.crew=?1
                 UNION ALL SELECT validator, 0, 1 FROM crew_stake_options JOIN latest USING(epoch)
             ) GROUP BY validator",
        )?;
        let current: HashMap<String, (u64, bool)> = query.query_map([crew], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?;
        let mut rows = held.to_vec();
        let mut new: Vec<_> = current.keys().filter(|v| !held.iter().any(|(key, _)| key == *v)).cloned().collect();
        new.sort_unstable();
        rows.extend(new.into_iter().map(|v| (v, 0)));
        let addresses: Vec<_> = rows.iter().map(|(key, _)| key.clone()).collect();
        let names = crate::validators::names(self, &addresses);
        let total: u64 = current.values().map(|(amount, _)| amount).sum();
        let pair = target == 2 && current.len() == 2 && current.values().all(|(_, available)| *available);
        let mut out = Vec::new();
        for (address, amount) in rows {
            let (now, available) = current.get(&address).copied().unwrap_or_default();
            let mut row = json!({"address":address, "name":names.get(&address), "held":orn(amount), "current":orn(now)});
            // With two validators the smaller needs at least half of the
            // larger. Use current base units, never the rounded weekly split.
            if pair && available {
                let other = total - now;
                if other >= STAKE_COUNTS && now < other.div_ceil(2) {
                    row["extra_orn"] = json!((other.div_ceil(2).max(STAKE_COUNTS) - now).div_ceil(ORN));
                }
            }
            out.push(row);
        }
        Ok(out)
    }

    pub(super) fn weekly_goals(&self, crew: i64, at: u64, viewer: Option<i64>) -> Result<Vec<Value>> {
        let week = crew_week(at);
        let state = self.evaluate_week(crew, week, at)?;
        let mut goals: Vec<Value> = Vec::new();
        for g in state.goals {
            let id = g.goal as i64;
            let met: Option<u64> = self.db.query_row("SELECT met FROM crew_goals WHERE crew=?1 AND week=?2 AND goal=?3", params![crew, week, id], |r| r.get(0)).optional()?;
            let mut view = g.details;
            view["goal"] = json!(g.goal.name());
            view["title"] = json!(g.goal.title());
            view["done"] = json!(g.done);
            view["target"] = json!(g.target);
            view["rays"] = json!(g.goal.rays() / RAY);
            view["met"] = json!(met);
            if let Some(account) = viewer {
                if matches!(g.goal, Goal::StakeSpread) {
                    view["validator_stakes"] = json!(self.validator_stakes(crew, &state.by_validator, g.target)?);
                }
                let (pending, earned): (i64, i64) = self.db.query_row(
                    "SELECT COALESCE(SUM(amount) FILTER(WHERE status='pending'),0),COALESCE(SUM(amount) FILTER(WHERE status='settled'),0)
                     FROM rays_events WHERE kind='crew_goal' AND account=?1 AND target=?2",
                    params![account, week * 10 + id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                view["pending"] = json!(pending / RAY);
                view["earned"] = json!(earned / RAY);
            }
            match g.goal {
                Goal::WelcomeThree => goals[0]["bonus"] = view,
                Goal::WelcomeBack => goals[6]["bonus"] = view,
                _ => goals.push(view),
            }
        }
        Ok(goals)
    }

    fn close_week(&self, crew: i64, week: i64, state: &Week) -> Result<()> {
        for account in state.confirmed.keys() {
            self.db.execute("INSERT INTO crew_active(crew,week,account) VALUES (?1,?2,?3)", params![crew, week, account])?;
        }
        let start = crew_week_start(week);
        // Hourly network miner counts are a proxy (distinct paid wallets).
        // Compare a crew's coverage during the quietest quarter of UTC hours.
        let (quiet, covered): (usize, usize) = self.db.query_row(
            "WITH hours AS (
                SELECT e.time/3600 AS hour, AVG(n.miners) AS miners
                FROM crew_epochs e JOIN crew_network n USING(epoch) WHERE e.time>=?2 AND e.time<?3 GROUP BY hour
             ), quiet AS (SELECT hour FROM hours ORDER BY miners, hour LIMIT (SELECT (COUNT(*)+3)/4 FROM hours))
             SELECT COUNT(*), COUNT(DISTINCT c.hour) FROM quiet q LEFT JOIN (
                SELECT DISTINCT h.time/3600 AS hour FROM crew_hours h JOIN crew_members m ON h.account=m.account
                WHERE m.crew=?1 AND h.time>=?2 AND h.time<?3 AND h.time>=m.joined
             ) c ON q.hour=c.hour",
            params![crew, start, start + WEEK],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        self.db.execute(
            "INSERT INTO crew_week_stats(crew,week,members,active,newcomers,quiet_hours,covered,largest_share,growth)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![crew, week, state.members, state.confirmed.len(), state.goals[0].done, quiet, covered, state.largest_share, state.growth],
        )?;
        self.db.execute(
            "UPDATE crew_week_stats SET retained_four=(
                SELECT COUNT(*) FROM crew_recruits r JOIN crew_active a ON a.account=r.account AND a.crew=r.crew
                WHERE r.crew=?1 AND r.week=?2-4 AND r.status='counted' AND a.week=?2
             ) WHERE crew=?1 AND week=?2-4",
            params![crew, week],
        )?;
        if let Some(group) = self.db.query_row("SELECT grp FROM crews WHERE id=?1", [crew], |r| r.get::<_, Option<i64>>(0))? {
            if state.members >= GOAL_MEMBERS && state.confirmed.len() == state.members {
                self.crew_group_say(group, "🏅 Perfect participation! Every member mined or staked this week.")?;
            }
            if state.growth {
                self.crew_group_say(group, "🌱 Monthly milestone! The crew kept its extra stake through the end of the week.")?;
            }
        }
        Ok(())
    }

    pub(super) fn participation_board(&self, board: &[Value], at: u64) -> Result<Vec<Value>> {
        let mut ranked = Vec::new();
        let week = crew_week(at);
        let start = crew_week_start(week);
        let mut miners = self.db.prepare(
            "SELECT m.account FROM crew_members m JOIN crew_hours h ON m.account=h.account
             WHERE m.crew=?1 AND h.time>=MAX(?2,m.joined) AND h.time<=?3 GROUP BY m.account HAVING COUNT(*)>=?4",
        )?;
        for row in board {
            let members = row["members"].as_u64().unwrap_or(0);
            if members < GOAL_MEMBERS as u64 {
                continue;
            }
            let id = row["id"].as_i64().unwrap();
            let mut active: HashSet<i64> = miners.query_map(params![id, start, at, ACTIVE_HOURS], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for (account, held) in self.crew_held(id, week, at)? {
                if held.values().sum::<u64>() >= STAKE_COUNTS {
                    active.insert(account);
                }
            }
            if !active.is_empty() {
                let mut item = row.clone();
                item["active"] = json!(active.len());
                ranked.push((active.len() as u64, members, item));
            }
        }
        ranked.sort_by(|(a, b, _), (c, d, _)| (c * b).cmp(&(a * d)));
        let mut previous = None;
        let mut rank = 0;
        let mut result = Vec::new();
        for (a, b, mut item) in ranked.into_iter().take(BOARD) {
            if previous.is_none_or(|(c, d): (u64, u64)| a * d != c * b) {
                rank = result.len() + 1;
            }
            item["rank"] = json!(rank);
            result.push(item);
            previous = Some((a, b));
        }
        Ok(result)
    }
}

// Admin-only. A missing denominator is unknown, not zero. Use the size at
// qualification for retention, including disbanded crews once four weeks pass.
impl Store {
    pub(super) fn crew_health(&self, week: i64) -> Result<Vec<Value>> {
        let mut query = self.db.prepare(
            "SELECT week, members>10, COUNT(*), ROUND(100.0*SUM(active)/SUM(members),1),
             ROUND(100.0*SUM(covered)/NULLIF(SUM(quiet_hours),0),1), ROUND(100*AVG(largest_share),1),
             CASE WHEN week+4<?1 THEN ROUND(100.0*SUM(COALESCE(retained_four,0))/NULLIF(SUM(newcomers),0),1) END
             FROM crew_week_stats WHERE week>=?1-8 AND week<?1 GROUP BY week, members>10 ORDER BY week DESC, members>10",
        )?;
        let rows = query.query_map([week], |r| {
            Ok(json!({
                "start":crew_week_start(r.get(0)?),"large":r.get::<_,bool>(1)?,"crews":r.get::<_,usize>(2)?,
                "participation":r.get::<_,Option<f64>>(3)?,"coverage":r.get::<_,Option<f64>>(4)?,
                "concentration":r.get::<_,Option<f64>>(5)?,"retention":r.get::<_,Option<f64>>(6)?
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
