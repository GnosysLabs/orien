//! The founder's dashboard: how the network and the marketplace are doing,
//! and the reports people sent, with what can be done about them.
//!
//! Served on a listener of its own (127.0.0.1:7201 on the server), which
//! `tailscale serve` puts on the tailnet only. Tailscale adds the visitor's
//! login as the Tailscale-User-Login header; a request without it did not
//! come through Tailscale and is refused. The public site never forwards
//! to this listener.

mod collections;

use crate::api::{App, Failure, router};
use crate::store::{Store, now};
use anyhow::Result;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

/// Who may use the dashboard: anyone on the tailnet, or only these
/// Tailscale logins when any are named.
#[derive(Clone, Default)]
pub struct Admins(pub Vec<String>);

impl Admins {
    fn check(&self, headers: &HeaderMap) -> Result<String, Failure> {
        // A debug build, tried on this computer, opens without Tailscale.
        #[cfg(debug_assertions)]
        if headers.get("tailscale-user-login").is_none() {
            return Ok("this computer (a debug build)".into());
        }
        let login = headers
            .get("tailscale-user-login")
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|login| !login.is_empty())
            .ok_or_else(|| Failure::Forbidden("the dashboard opens only through Tailscale".into()))?;
        if !self.0.is_empty() && !self.0.iter().any(|allowed| allowed.eq_ignore_ascii_case(login)) {
            return Err(Failure::Forbidden(format!("{login} may not use the dashboard")));
        }
        Ok(login.to_string())
    }
}

#[derive(Clone)]
struct Admin {
    app: Arc<App>,
    admins: Admins,
}

/// The dashboard's routes, beside the marketplace's own (for pictures),
/// and the website's files from `site` for the dashboard's page.
pub fn admin_router(app: Arc<App>, admins: Admins, site: Option<&std::path::Path>) -> Router {
    let state = Admin { app: app.clone(), admins };
    let routes = Router::new()
        .route("/api/admin/overview", get(overview))
        .route("/api/admin/tokenomics", get(tokenomics))
        .route("/api/admin/traffic", get(traffic))
        .route("/api/admin/reports", get(reports))
        .route("/api/admin/reports/{id}/handled", post(handled))
        .route("/api/admin/reports/{id}/pause", post(pause_posting))
        .route("/api/admin/reports/{id}/clear", post(clear_posting))
        .route("/api/admin/listings/{id}/remove", post(remove_listing))
        .route("/api/admin/accounts", get(find_accounts))
        .route("/api/admin/accounts/{id}", get(account))
        .route("/api/admin/accounts/{id}/suspend", post(suspend))
        .route("/api/admin/accounts/{id}/unsuspend", post(unsuspend))
        .route("/api/admin/accounts/{id}/picture/remove", post(remove_picture))
        .route("/api/admin/accounts/{id}/banner/remove", post(remove_banner))
        .route("/api/admin/validators/{address}/page/remove", post(remove_validator_page))
        .route("/api/admin/posts/{id}/remove", post(remove_post))
        .route("/api/admin/videos/{id}/{decision}", post(decide_video))
        .route("/api/admin/video-comments/{id}/remove", post(remove_video_comment))
        .route("/api/admin/room/{id}/remove", post(remove_room_message))
        .route("/api/admin/room", get(room))
        .route("/api/admin/room/bans/{account}/lift", post(room_lift))
        .route("/api/admin/themes", get(themes))
        .route("/api/admin/referrals", get(referrals).post(start_referrals))
        .route("/api/admin/earn", get(earn))
        .route("/api/admin/wheel", get(wheel))
        .route("/api/admin/rays", get(rays))
        .route("/api/admin/trades-goal", get(trades_goal).post(set_trades_goal))
        .route("/api/admin/crews", get(crews))
        .route("/api/admin/referrals/{id}/{recipient}/confirm", post(confirm_referral_payment))
        .route("/api/admin/themes/{id}/remove", post(remove_theme))
        .route("/api/admin/app-reports", get(app_reports))
        .route("/api/admin/app-reports/{id}/done", post(app_report_done))
        .route("/api/admin/app-reports/{id}/delete", post(delete_app_report))
        .route("/api/admin/app-reports/shots/{name}", get(app_report_shot))
        .route("/api/admin/articles", get(articles).post(post_article))
        .route("/api/admin/articles/import", post(import_article))
        .route("/api/admin/articles/preview", post(preview_article))
        .route(
            "/api/admin/articles/picture",
            post(article_picture).layer(axum::extract::DefaultBodyLimit::max(crate::images::MAX_UPLOAD * 2)),
        )
        .route("/api/admin/articles/{id}", post(edit_article))
        .route("/api/admin/articles/{id}/remove", post(remove_article))
        .route("/api/admin/apps", get(mini_apps))
        .route("/api/admin/apps/{id}/pull", post(pull_app))
        .route("/api/admin/apps/{id}/category", post(set_app_category))
        .route("/api/admin/apps/{id}/scores/{board}/{handle}/remove", post(remove_app_score))
        .route("/api/admin/app-submissions", get(app_submissions))
        .route("/api/admin/app-submissions/{id}/approve", post(approve_app))
        .route("/api/admin/app-submissions/{id}/to-sign", get(submission_to_sign))
        .route("/api/admin/apps/{id}/to-sign", get(app_to_sign))
        .route("/api/admin/apps/{id}/sign", post(sign_app))
        .route("/api/admin/exchanges/to-sign", get(exchanges_to_sign))
        .route("/api/admin/exchanges/sign", post(sign_exchanges))
        .route("/api/admin/app-submissions/{id}/reject", post(reject_app))
        .route("/api/admin/app-submissions/{id}/report", post(save_app_report))
        .route("/api/admin/developers", get(developers))
        .route("/api/admin/developers/{account}/{decision}", post(decide_developer))
        .route("/api/admin/app-submissions/{id}/{file}", get(app_submission_file))
        .route("/api/admin/mini-app-reports/{id}/done", post(mini_app_report_done))
        .route("/api/admin/sites", get(sites))
        .route("/api/admin/sites/{id}/off", post(site_off))
        .route("/api/admin/sites/{id}/on", post(site_on))
        .merge(collections::routes())
        .with_state(state)
        .merge(router(app));
    let routes = match site {
        Some(site) => routes.fallback_service(tower_http::services::ServeDir::new(site)),
        None => routes,
    };
    routes.layer(axum::middleware::from_fn(own_pages_only))
}

/// Whether a request comes from the dashboard's own pages, as the browser
/// says, or from a program that isn't a browser (Orien Approvals), which
/// says neither.
fn from_own_page(headers: &HeaderMap, host: Option<&str>) -> bool {
    let named = |name: &str| headers.get(name).map(|value| value.to_str().unwrap_or(""));
    if let Some(origin) = named("origin") {
        let site = origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://"));
        return site.zip(host).is_some_and(|(site, host)| site.eq_ignore_ascii_case(host));
    }
    named("sec-fetch-site").is_none_or(|from| from == "same-origin")
}

/// Tailscale adds the visitor's login to any request their browser makes,
/// whichever site asked for it: so another site's page can't change
/// anything here, or show the dashboard inside itself.
async fn own_pages_only(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use axum::http::{HeaderValue, Method, header};
    let host = request.headers().get(header::HOST).and_then(|value| value.to_str().ok()).or(request.uri().authority().map(|a| a.as_str()));
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    let mut response = if reads || from_own_page(request.headers(), host) {
        next.run(request).await
    } else {
        Failure::Forbidden("the dashboard takes changes only from its own pages".into()).into_response()
    };
    let headers = response.headers_mut();
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.append(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("frame-ancestors 'none'"));
    response
}

type Answer = Result<Response, Failure>;

fn refused(error: anyhow::Error) -> Failure {
    Failure::Refused(error.to_string())
}

/// A count for each of the last `days` days, oldest first, as "2026-11-15".
#[derive(Serialize)]
pub struct Day {
    pub date: String,
    pub signups: i64,
    pub listings: i64,
    pub messages: i64,
    pub swaps: i64,
}

#[derive(Serialize)]
pub struct AdminAccount {
    pub id: i64,
    pub name: String,
    pub email: Option<String>,
    pub picture: Option<String>,
    pub banner: Option<String>,
    pub wallet: Option<String>,
    pub created: u64,
    pub suspended: Option<String>,
    pub listings: i64,
    pub swaps_done: i64,
}

#[derive(Serialize)]
pub struct AdminListing {
    pub id: i64,
    pub title: String,
    pub seller: i64,
    pub seller_name: String,
    pub price: i64,
    pub unit: String,
    pub created: u64,
    pub open: bool,
    pub removed: bool,
}

#[derive(Serialize)]
pub struct MarketStats {
    pub accounts: i64,
    pub accounts_day: i64,
    pub accounts_week: i64,
    pub with_wallet: i64,
    pub suspended: i64,
    pub listings_open: i64,
    pub listings_week: i64,
    pub listings_removed: i64,
    pub conversations: i64,
    pub messages_day: i64,
    pub messages_week: i64,
    pub offers_open: i64,
    pub swaps_under_way: i64,
    pub swaps_done: i64,
    pub swaps_done_week: i64,
    pub reports_open: i64,
    pub daily: Vec<Day>,
    pub recent_accounts: Vec<AdminAccount>,
    pub recent_listings: Vec<AdminListing>,
}

const DAY: u64 = 24 * 3600;

/// "2026-11-15" for a day number since 1970.
pub(crate) fn date(day: u64) -> String {
    // Howard Hinnant's days-to-civil.
    let z = day as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

impl Store {
    fn count(&self, sql: &str, since: u64) -> Result<i64> {
        Ok(self.db.query_row(sql, [since as i64], |row| row.get(0))?)
    }

    fn per_day(&self, sql: &str, from: u64) -> Result<std::collections::HashMap<u64, i64>> {
        let mut statement = self.db.prepare(sql)?;
        let rows = statement.query_map([from as i64], |row| Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn market_stats(&self) -> Result<MarketStats> {
        let now = now();
        let (day, week) = (now.saturating_sub(DAY), now.saturating_sub(7 * DAY));
        let days = 14;
        let first = now / DAY + 1 - days;
        let signups = self.per_day("SELECT created / 86400, COUNT(*) FROM accounts WHERE created >= ?1 GROUP BY 1", first * DAY)?;
        let listings = self.per_day("SELECT created / 86400, COUNT(*) FROM listings WHERE created >= ?1 GROUP BY 1", first * DAY)?;
        let messages = self.per_day("SELECT created / 86400, COUNT(*) FROM messages WHERE created >= ?1 GROUP BY 1", first * DAY)?;
        let swaps = self.per_day(
            "SELECT updated / 86400, COUNT(*) FROM swap_offers WHERE state = 'done' AND updated >= ?1 GROUP BY 1",
            first * DAY,
        )?;
        let daily = (first..first + days)
            .map(|d| Day {
                date: date(d),
                signups: signups.get(&d).copied().unwrap_or(0),
                listings: listings.get(&d).copied().unwrap_or(0),
                messages: messages.get(&d).copied().unwrap_or(0),
                swaps: swaps.get(&d).copied().unwrap_or(0),
            })
            .collect();
        Ok(MarketStats {
            accounts: self.count("SELECT COUNT(*) FROM accounts WHERE ?1 >= 0", 0)?,
            accounts_day: self.count("SELECT COUNT(*) FROM accounts WHERE created >= ?1", day)?,
            accounts_week: self.count("SELECT COUNT(*) FROM accounts WHERE created >= ?1", week)?,
            with_wallet: self.count("SELECT COUNT(*) FROM accounts WHERE payout IS NOT NULL AND ?1 >= 0", 0)?,
            suspended: self.count("SELECT COUNT(*) FROM suspended WHERE ?1 >= 0", 0)?,
            listings_open: self.count("SELECT COUNT(*) FROM listings WHERE open = 1 AND ?1 >= 0", 0)?,
            listings_week: self.count("SELECT COUNT(*) FROM listings WHERE created >= ?1", week)?,
            listings_removed: self.count("SELECT COUNT(*) FROM removed_listings WHERE ?1 >= 0", 0)?,
            conversations: self.count("SELECT COUNT(*) FROM conversations WHERE ?1 >= 0", 0)?,
            messages_day: self.count("SELECT COUNT(*) FROM messages WHERE created >= ?1", day)?,
            messages_week: self.count("SELECT COUNT(*) FROM messages WHERE created >= ?1", week)?,
            offers_open: self.count("SELECT COUNT(*) FROM swap_offers WHERE state = 'open' AND ?1 >= 0", 0)?,
            swaps_under_way: self.count("SELECT COUNT(*) FROM swap_offers WHERE state IN ('held', 'swapping') AND ?1 >= 0", 0)?,
            swaps_done: self.count("SELECT COUNT(*) FROM swap_offers WHERE state = 'done' AND ?1 >= 0", 0)?,
            swaps_done_week: self.count("SELECT COUNT(*) FROM swap_offers WHERE state = 'done' AND updated >= ?1", week)?,
            reports_open: self.count("SELECT COUNT(*) FROM reports WHERE handled = 0 AND ?1 >= 0", 0)?,
            daily,
            recent_accounts: self.admin_accounts("1 = 1", "", 15)?,
            recent_listings: self.admin_listings(10)?,
        })
    }

    /// Accounts matching `filter` (SQL on `a`, with ?1 bound to `term`),
    /// newest first.
    fn admin_accounts(&self, filter: &str, term: &str, limit: i64) -> Result<Vec<AdminAccount>> {
        let sql = format!(
            "SELECT a.id, a.name, a.email, a.picture, a.payout, a.created, s.reason,
                    (SELECT COUNT(*) FROM listings WHERE seller = a.id),
                    (SELECT COUNT(*) FROM swap_offers WHERE (seller = a.id OR taker = a.id) AND state = 'done'),
                    a.banner
             FROM accounts a LEFT JOIN suspended s ON s.account = a.id
             WHERE ({filter}) AND ?1 = ?1 ORDER BY a.id DESC LIMIT {limit}"
        );
        let mut statement = self.db.prepare(&sql)?;
        let rows = statement.query_map([term], |row| {
            Ok(AdminAccount {
                id: row.get(0)?,
                name: row.get(1)?,
                email: row.get(2)?,
                picture: row.get(3)?,
                wallet: row.get(4)?,
                created: row.get(5)?,
                suspended: row.get(6)?,
                listings: row.get(7)?,
                swaps_done: row.get(8)?,
                banner: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn admin_listings(&self, limit: i64) -> Result<Vec<AdminListing>> {
        let mut statement = self.db.prepare(
            "SELECT l.id, l.title, l.seller, a.name, l.price, l.unit, l.created, l.open,
                    EXISTS (SELECT 1 FROM removed_listings WHERE listing = l.id)
             FROM listings l JOIN accounts a ON a.id = l.seller ORDER BY l.id DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], |row| {
            Ok(AdminListing {
                id: row.get(0)?,
                title: row.get(1)?,
                seller: row.get(2)?,
                seller_name: row.get(3)?,
                price: row.get(4)?,
                unit: row.get(5)?,
                created: row.get(6)?,
                open: row.get(7)?,
                removed: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Accounts by id, email, name or wallet, as typed.
    pub fn find_accounts(&self, typed: &str) -> Result<Vec<AdminAccount>> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Ok(Vec::new());
        }
        if let Ok(id) = typed.parse::<i64>() {
            return self.admin_accounts("a.id = CAST(?1 AS INTEGER)", &id.to_string(), 1);
        }
        let like = format!("%{}%", typed.to_lowercase().replace(['%', '_'], ""));
        self.admin_accounts("lower(a.email) LIKE ?1 OR lower(a.name) LIKE ?1 OR lower(a.payout) LIKE ?1", &like, 25)
    }

    pub fn admin_account(&self, id: i64) -> Result<Option<AdminAccount>> {
        Ok(self.admin_accounts("a.id = CAST(?1 AS INTEGER)", &id.to_string(), 1)?.into_iter().next())
    }

    /// The accounts that named `address` as their wallet, as "Maya, Sam".
    pub fn wallet_owner(&self, address: &str) -> Result<Option<String>> {
        let mut statement = self.db.prepare("SELECT name FROM accounts WHERE payout = ?1 ORDER BY id")?;
        let names: Vec<String> = statement.query_map([address], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok((!names.is_empty()).then(|| names.join(", ")))
    }

    /// Who a report is about: a listing's seller, the account itself, or a
    /// message's sender.
    pub fn report_owner(&self, kind: &str, target: i64) -> Result<Option<i64>> {
        let sql = match kind {
            "listing" => "SELECT seller FROM listings WHERE id = ?1",
            "account" => "SELECT id FROM accounts WHERE id = ?1",
            "message" => "SELECT sender FROM messages WHERE id = ?1",
            "post" => "SELECT author FROM posts WHERE id = ?1",
            "room" => "SELECT author FROM room_messages WHERE id = ?1",
            "theme" => "SELECT author FROM themes WHERE id = ?1",
            "video" => "SELECT owner FROM tube_video WHERE id = ?1",
            "video comment" => "SELECT author FROM tube_comment WHERE id = ?1",
            _ => return Ok(None),
        };
        Ok(self.db.query_row(sql, params![target], |row| row.get(0)).optional()?)
    }
}

/// Free and total bytes on the server's disk, and whether each service runs.
fn server() -> serde_json::Value {
    let disk = std::process::Command::new("df")
        .args(["-B1", "--output=size,avail", "/"])
        .output()
        .ok()
        .and_then(|out| {
            let text = String::from_utf8(out.stdout).ok()?;
            let numbers: Vec<u64> = text.lines().nth(1)?.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            Some(json!({ "total": numbers.first()?, "free": numbers.get(1)? }))
        });
    // Only what runs on this server: validators 2 to 4 have servers of their
    // own, and are asked over the network instead.
    let services: Vec<serde_json::Value> = ["orien-validator@1", "orien-market", "orien-discord", "nginx"]
        .iter()
        .map(|name| {
            let state = std::process::Command::new("systemctl")
                .args(["is-active", name])
                .output()
                .ok()
                .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
                .filter(|state| !state.is_empty())
                .unwrap_or_else(|| "unknown".into());
            json!({ "name": name, "state": state })
        })
        .collect();
    json!({ "disk": disk, "services": services })
}

async fn overview(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    let login = admin.admins.check(&headers)?;
    let market = admin.app.store().market_stats()?;
    let payments = admin.app.payments();
    let app = admin.app.clone();
    let (network, server, validators) = tokio::task::spawn_blocking(move || {
        // Each validator asked directly, wherever it runs, as the explorer does.
        let validators = app.explorer().overview(payments.as_ref()).ok().map(|o| {
            o.validators
                .iter()
                .map(|v| json!({ "seat": v.seat, "name": format!("Validator {}", v.seat + 1), "up": v.up, "epoch": v.epoch }))
                .collect::<Vec<_>>()
        });
        (payments.status(), server(), validators)
    })
    .await
    .map_err(|e| Failure::Broken(e.into()))?;
    let network = match network {
        Ok(network) => json!(network),
        Err(error) => json!({ "error": format!("{error:#}") }),
    };
    let mailer = admin.app.mailer();
    let email = mailer.resend_usage().map(|usage| json!({
        "daily": usage.daily,
        "monthly": usage.monthly,
        "at": usage.at,
        "daily_limit": crate::mail::DAILY_LIMIT,
        "monthly_limit": crate::mail::MONTHLY_LIMIT,
        "refused": usage.refused,
    }));
    Ok(Json(json!({ "login": login, "generated": now(), "network": network, "market": market, "server": server, "validators": validators,
        "email": email, "cloudflare_email": mailer.cloudflare_usage() }))
        .into_response())
}

/// The website's visitors and downloads over the last 30 days.
#[derive(Deserialize)]
struct TrafficRange {
    /// How many days, today last: 1 to 120, 30 if not said.
    days: Option<u64>,
}

/// The website's traffic for the last `days` days, with how many wallets
/// were paid for mining for the first time each day (the explorer's
/// records, which start at checkpoint 12).
async fn traffic(State(admin): State<Admin>, headers: HeaderMap, Query(range): Query<TrafficRange>) -> Answer {
    admin.admins.check(&headers)?;
    let days = range.days.unwrap_or(30).clamp(1, 120);
    let stats = admin.app.traffic().stats(days);
    let app = admin.app.clone();
    let mined = tokio::task::spawn_blocking(move || app.explorer().mined(app.payments().as_ref()))
        .await
        .map_err(|e| Failure::Broken(e.into()))?;
    let mut new_miners: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    let mut since = None;
    if let Some(mined) = mined {
        let mut first: std::collections::HashMap<&str, u64> = std::collections::HashMap::new();
        for (epoch, paid) in &mined.by_epoch {
            for (address, _) in paid {
                first.entry(address.as_str()).or_insert(*epoch);
            }
        }
        // A wallet first seen at the records' very first checkpoint may have
        // mined before it: not counted as new.
        for epoch in first.values().filter(|epoch| **epoch > mined.since) {
            if let Some(at) = mined.times.get(epoch) {
                *new_miners.entry(date(at / 86_400)).or_default() += 1;
            }
        }
        since = mined.times.get(&mined.since).map(|at| date(at / 86_400));
    }
    let mut answer = serde_json::to_value(&stats).map_err(|e| Failure::Broken(e.into()))?;
    answer["new_miners"] = json!(new_miners);
    answer["miners_since"] = json!(since);
    answer["wallets_now"] = json!(admin.app.traffic().wallets_now());
    Ok(Json(answer).into_response())
}

async fn tokenomics(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let payments = admin.app.payments();
    let found = tokio::task::spawn_blocking(move || payments.tokenomics()).await.map_err(|e| Failure::Broken(e.into()))?;
    match found {
        Ok(tokenomics) => {
            // Wallets the marketplace knows, by the accounts that linked them.
            let mut names: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
            let store = admin.app.store();
            for holder in &tokenomics.top {
                if let Some(name) = store.wallet_owner(&holder.address)? {
                    names.insert(holder.address.clone(), json!(name));
                }
            }
            names.insert(admin.app.own_address().to_string(), json!("The marketplace's own wallet"));
            Ok(Json(json!({ "tokenomics": tokenomics, "names": names })).into_response())
        }
        Err(error) => Err(Failure::Unavailable(format!("{error:#}"))),
    }
}

async fn reports(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let store = admin.app.store();
    let reports: Vec<serde_json::Value> = store
        .open_reports()?
        .into_iter()
        .map(|report| {
            let owner = store.report_owner(&report.kind, report.target).ok().flatten();
            let owner = owner.and_then(|id| store.admin_account(id).ok().flatten());
            let removed = match report.kind.as_str() {
                "listing" => store.is_removed(report.target).unwrap_or(false),
                "post" => store.post_removed(report.target).unwrap_or(false),
                "room" => store.room_removed(report.target).unwrap_or(false),
                "theme" => store.theme_removed(report.target).unwrap_or(false),
                _ => false,
            };
            json!({ "report": report, "owner": owner, "removed": removed })
        })
        .collect();
    Ok(Json(json!({ "reports": reports })).into_response())
}

#[derive(Deserialize)]
struct Reason {
    #[serde(default)]
    reason: String,
}

async fn pause_posting(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().review_spam(id, true, crate::store::now()).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn clear_posting(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().review_spam(id, false, crate::store::now()).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn handled(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().mark_handled(id).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn remove_listing(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>, Json(body): Json<Reason>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let reason = if body.reason.trim().is_empty() { format!("taken down by {login}") } else { body.reason };
    admin.app.store().remove_listing(id, &reason).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    q: String,
}

async fn find_accounts(State(admin): State<Admin>, headers: HeaderMap, Query(search): Query<Search>) -> Answer {
    admin.admins.check(&headers)?;
    let accounts = admin.app.store().find_accounts(&search.q)?;
    Ok(Json(json!({ "accounts": accounts })).into_response())
}

async fn account(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    let store = admin.app.store();
    let account = store.admin_account(id)?.ok_or_else(|| Failure::Refused(format!("there is no account {id}")))?;
    let listings = store.listings_of(id)?;
    Ok(Json(json!({ "account": account, "listings": listings })).into_response())
}

async fn suspend(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>, Json(body): Json<Reason>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let reason = if body.reason.trim().is_empty() { format!("suspended by {login}") } else { body.reason };
    admin.app.store().suspend(id, &reason).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn unsuspend(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().unsuspend(id).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// The theme store's themes, newest first, with their pictures' addresses.
async fn themes(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let themes = admin.app.store().admin_themes()?;
    Ok(Json(json!({ "themes": themes })).into_response())
}

async fn earn(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    Ok(Json(crate::earn::dashboard(&admin.app).await?).into_response())
}

async fn rays(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    Ok(Json(crate::rays::dashboard(&admin.app).await?).into_response())
}

async fn trades_goal(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    Ok(Json(admin.app.store().trades_goal_board(now())?).into_response())
}

async fn set_trades_goal(State(admin): State<Admin>, headers: HeaderMap, Json(settings): Json<crate::trades_goal::Settings>) -> Answer {
    let login = admin.admins.check(&headers)?;
    admin.app.store().set_trades_goal(&settings, &login, now()).map_err(refused)?;
    println!("{login} set the trades goal: {settings:?}");
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn crews(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    Ok(Json(admin.app.store().crews_board(crate::store::now())?).into_response())
}

async fn wheel(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    Ok(Json(crate::wheel::dashboard(&admin.app).await?).into_response())
}

async fn referrals(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let required = crate::referrals::funding_required(admin.app.payments().as_ref());
    let store = admin.app.store();
    Ok(Json(json!({
        "campaign": store.referral_campaign()?,
        "payouts": store.referral_payouts()?,
        "required_funding": required,
        "reward": crate::referrals::REWARD,
    })).into_response())
}

#[derive(Deserialize)]
struct ReferralWallet {
    address: String,
}

async fn start_referrals(State(admin): State<Admin>, headers: HeaderMap, Json(body): Json<ReferralWallet>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let address = crate::referrals::address_id(&body.address).map_err(refused)?;
    let required = crate::referrals::funding_required(admin.app.payments().as_ref());
    let balance = crate::api::network(&admin.app, move |p| p.spendable(&address)).await?;
    if balance < required {
        let required = crate::store::orn(required);
        return Err(Failure::Refused(format!("the campaign wallet needs {required} ORN to cover rewards and fees")));
    }
    admin.app.store().start_referrals(&body.address).map_err(refused)?;
    println!("{login} opened the referral campaign");
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn confirm_referral_payment(State(admin): State<Admin>, headers: HeaderMap, Path((id, recipient)): Path<(i64, String)>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let (payout, campaign) = {
        let store = admin.app.store();
        let campaign = store.referral_campaign()?.ok_or(Failure::NotFound)?;
        let payout = store.referral_payouts()?.into_iter().find(|p| p.id == id && p.recipient == recipient).ok_or(Failure::NotFound)?;
        (payout, campaign)
    };
    if payout.sequence.is_none() {
        let from = crate::referrals::address_id(&campaign.wallet)?;
        let to = crate::referrals::address_id(&payout.address)?;
        let sequences = crate::api::network(&admin.app, move |p| crate::referrals::paid_sequences(p, from, to, payout.epoch)).await?;
        admin.app.store().record_referral_payment(id, &recipient, &sequences).map_err(refused)?;
        println!("{login} confirmed referral {id} payment to its {recipient}");
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

/// Takes a theme down for everyone, and its pictures with it.
async fn remove_theme(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let (picture, thumb) = admin.app.store().remove_theme(id, None).map_err(refused)?;
    admin.app.images.remove(&picture);
    admin.app.images.remove(&thumb);
    println!("{login} took down theme {id}");
    Ok(Json(json!({ "ok": true })).into_response())
}

// ---- Mini apps (see apps.rs and app_submissions.rs) ----

async fn mini_apps(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let store = admin.app.store();
    Ok(Json(json!({ "apps": store.apps_all()?, "reports": store.mini_app_reports()? })).into_response())
}

async fn pull_app(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<String>) -> Answer {
    let login = admin.admins.check(&headers)?;
    admin.app.store().app_pull(&id).map_err(refused)?;
    println!("{login} pulled the app {id}");
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(serde::Deserialize)]
struct CategoryAsk {
    category: String,
}

async fn set_app_category(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<String>, Json(ask): Json<CategoryAsk>) -> Answer {
    let login = admin.admins.check(&headers)?;
    admin.app.store().app_set_category(&id, ask.category.trim()).map_err(refused)?;
    println!("{login} set the app {id}'s category to {:?}", ask.category);
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn remove_app_score(State(admin): State<Admin>, headers: HeaderMap, Path((id, board, handle)): Path<(String, String, String)>) -> Answer {
    let login = admin.admins.check(&headers)?;
    admin.app.store().remove_score(&id, &board, &handle).map_err(refused)?;
    println!("{login} took {handle}'s score off the app {id}'s board {board}");
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn app_submissions(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let store = admin.app.store();
    let subs: Vec<serde_json::Value> = store
        .submissions_recent()?
        .into_iter()
        .map(|s| {
            let who = store.account(s.account).ok().flatten();
            let mut shown = serde_json::to_value(&s).unwrap_or_default();
            shown["developer"] = json!({ "id": s.account, "name": who.as_ref().map(|a| a.name.clone()) });
            shown
        })
        .collect();
    Ok(Json(json!({ "submissions": subs })).into_response())
}

/// The founder's wallet's approval of a version: a sign-in proof made on the
/// dashboard (see `app_signing`).
#[derive(Deserialize)]
struct Signed {
    proof: String,
}

/// What a submission's approval signs: its app, version and package hash.
async fn submission_to_sign(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    let store = admin.app.store();
    let sub = store.submission(id)?.ok_or_else(|| refused(anyhow::anyhow!("no such submission")))?;
    let zipped = crate::app_submissions::file(&admin.app, id, "package.zip").ok_or_else(|| refused(anyhow::anyhow!("no package")))?;
    let hash = blake3::hash(&zipped).to_hex().to_string();
    Ok(Json(json!({ "app": sub.app, "version": sub.version, "hash": hash, "message": crate::app_signing::message(&sub.app, &sub.version, &hash) })).into_response())
}

/// What signing an app already in Discover covers: its offered version.
async fn app_to_sign(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<String>) -> Answer {
    admin.admins.check(&headers)?;
    let (version, hash) = admin.app.store().app_to_sign(&id).map_err(refused)?;
    Ok(Json(json!({ "app": id, "version": version, "hash": hash, "message": crate::app_signing::message(&id, &version, &hash) })).into_response())
}

#[derive(Deserialize)]
struct SignApp {
    version: String,
    proof: String,
}

async fn sign_app(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<SignApp>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let wallet = admin.app.store().app_sign(&id, &body.version, &body.proof, crate::store::now()).map_err(refused)?;
    println!("{login} signed {id} {} with the wallet {wallet}", body.version);
    Ok(Json(json!({ "ok": true })).into_response())
}

/// The exchange list waiting for the founder's signature, if one does.
async fn exchanges_to_sign(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let draft = admin.app.store().exchanges_to_sign()?;
    let Some(list) = draft else { return Ok(Json(json!({ "waiting": false })).into_response()) };
    let count = serde_json::from_str::<serde_json::Value>(&list).ok().and_then(|v| v["exchanges"].as_array().map(Vec::len)).unwrap_or(0);
    let hash = blake3::hash(list.as_bytes()).to_hex().to_string();
    Ok(Json(json!({ "waiting": true, "list": list, "count": count, "version": hash, "message": crate::exchanges::message(&list) })).into_response())
}

async fn sign_exchanges(State(admin): State<Admin>, headers: HeaderMap, Json(body): Json<SignApp>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let draft = admin.app.store().exchanges_to_sign()?;
    if let Some(list) = draft {
        let list2 = list.clone();
        tokio::task::spawn_blocking(move || crate::exchanges::check_logos(&list2)).await.map_err(|e| Failure::Broken(e.into()))?.map_err(refused)?;
    }
    let wallet = admin.app.store().exchanges_sign(&body.version, &body.proof, crate::store::now()).map_err(refused)?;
    println!("{login} signed the exchange list with the wallet {wallet}");
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn approve_app(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>, Json(signed): Json<Signed>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let app = admin.app.clone();
    let manifest = tokio::task::spawn_blocking(move || crate::app_submissions::approve(&app, id, &signed.proof))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    println!("{login} approved {} {} (submission {id})", manifest.id, manifest.version);
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct RejectApp {
    /// Why, for the developer. The dashboard's buttons send it as `reason`.
    #[serde(alias = "reason")]
    note: String,
}

async fn reject_app(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>, Json(body): Json<RejectApp>) -> Answer {
    let login = admin.admins.check(&headers)?;
    crate::app_submissions::reject(&admin.app, id, &body.note).map_err(refused)?;
    println!("{login} rejected submission {id}");
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn developers(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let store = admin.app.store();
    let list: Vec<serde_json::Value> = store
        .developers()?
        .iter()
        .map(|d| d.for_founder(store.account(d.account).ok().flatten().map(|a| a.name)))
        .collect();
    Ok(Json(json!({ "developers": list })).into_response())
}

async fn decide_developer(State(admin): State<Admin>, headers: HeaderMap, Path((account, decision)): Path<(i64, String)>, Json(body): Json<RejectApp>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let status = match decision.as_str() {
        "approve" => "approved",
        "decline" => "declined",
        "revoke" => "revoked",
        _ => return Err(refused(anyhow::anyhow!("not a decision"))),
    };
    admin.app.store().decide_developer(account, status, &body.note).map_err(refused)?;
    println!("{login} {status} developer account {account}");
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct AppReport {
    report: String,
}

async fn save_app_report(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>, Json(body): Json<AppReport>) -> Answer {
    let login = admin.admins.check(&headers)?;
    crate::app_submissions::save_report(&admin.app, id, &body.report).map_err(refused)?;
    println!("{login} saved the review report for submission {id}");
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn app_submission_file(State(admin): State<Admin>, headers: HeaderMap, Path((id, file)): Path<(i64, String)>) -> Answer {
    admin.admins.check(&headers)?;
    let bytes = crate::app_submissions::file(&admin.app, id, &file).ok_or_else(|| refused(anyhow::anyhow!("no such file")))?;
    let name = format!("attachment; filename=\"submission-{id}-{file}\"");
    Ok(([(axum::http::header::CONTENT_TYPE, "application/zip".to_string()), (axum::http::header::CONTENT_DISPOSITION, name)], bytes).into_response())
}

async fn mini_app_report_done(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().mini_app_report_done(id)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

// ---- Articles (see articles.rs) ----

/// Every posted article, whole, for the dashboard's list and editor.
async fn articles(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let origin = admin.app.origin().to_string();
    let list: Vec<_> = admin.app.store().articles()?.iter().map(|a| crate::articles::whole(&origin, a)).collect();
    Ok(Json(json!({ "articles": list })).into_response())
}

#[derive(Deserialize)]
struct ImportLink {
    url: String,
}

/// Reads an X article into a draft, its pictures saved here. Nothing is
/// posted: the dashboard shows the draft to check first.
async fn import_article(State(admin): State<Admin>, headers: HeaderMap, Json(link): Json<ImportLink>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let app = admin.app.clone();
    let (draft, problems) = tokio::task::spawn_blocking(move || crate::articles::import(&link.url, app.images()))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(|e| Failure::Refused(format!("{e:#}")))?;
    println!("{login} imported an article from {}", draft.x_url.as_deref().unwrap_or("X"));
    Ok(Json(json!({ "draft": draft, "problems": problems })).into_response())
}

#[derive(Deserialize)]
struct PreviewBody {
    body: String,
}

/// The words as the pages will show them.
async fn preview_article(State(admin): State<Admin>, headers: HeaderMap, Json(text): Json<PreviewBody>) -> Answer {
    admin.admins.check(&headers)?;
    Ok(Json(json!({ "html": crate::articles::html(&text.body, admin.app.origin()) })).into_response())
}

#[derive(Deserialize)]
struct PictureUpload {
    /// The picture, in base64 (a data: address is fine too).
    data: String,
}

/// A picture for an article, added in the editor: saved as our own JPEG.
async fn article_picture(State(admin): State<Admin>, headers: HeaderMap, Json(upload): Json<PictureUpload>) -> Answer {
    admin.admins.check(&headers)?;
    use base64::Engine;
    let data = upload.data.rsplit_once(',').map_or(upload.data.as_str(), |(_, d)| d);
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| Failure::Refused("that isn't a picture".into()))?;
    let (jpeg, _, _) = tokio::task::spawn_blocking(move || crate::images::post_picture(&bytes))
        .await
        .map_err(|e| Failure::Broken(e.into()))?
        .map_err(refused)?;
    let name = admin.app.images().save(&jpeg)?;
    Ok(Json(json!({ "name": name, "url": format!("/api/market/images/{name}") })).into_response())
}

/// Posts an article to the website and the app.
async fn post_article(State(admin): State<Admin>, headers: HeaderMap, Json(draft): Json<crate::articles::Draft>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let draft = draft.checked().map_err(Failure::Refused)?;
    let article = admin.app.store().post_article(&draft, now())?;
    println!("{login} posted article {} ({})", article.id, article.slug);
    Ok(Json(crate::articles::whole(admin.app.origin(), &article)).into_response())
}

/// Saves changes to a posted article; its address and date stay.
async fn edit_article(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>, Json(draft): Json<crate::articles::Draft>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let draft = draft.checked().map_err(Failure::Refused)?;
    let unused = admin.app.store().edit_article(id, &draft, now()).map_err(refused)?;
    for picture in unused {
        admin.app.images().remove(&picture);
    }
    let article = admin.app.store().article_by_id(id)?.ok_or(Failure::NotFound)?;
    println!("{login} edited article {id}");
    Ok(Json(crate::articles::whole(admin.app.origin(), &article)).into_response())
}

/// Takes an article down from the website and the app, its pictures with it.
async fn remove_article(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let pictures = admin.app.store().remove_article(id).map_err(refused)?;
    for picture in pictures {
        admin.app.images().remove(&picture);
    }
    println!("{login} removed article {id}");
    Ok(Json(json!({ "ok": true })).into_response())
}

/// Problem reports from Orien Wallet: those waiting, then the last done.
async fn app_reports(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let reports = admin.app.store().app_reports()?;
    Ok(Json(json!({ "reports": reports })).into_response())
}

/// A screenshot sent with a problem report: for the dashboard only.
async fn app_report_shot(State(admin): State<Admin>, headers: HeaderMap, Path(name): Path<String>) -> Answer {
    admin.admins.check(&headers)?;
    let bytes = admin.app.report_shots.read(&name).ok_or(Failure::NotFound)?;
    Ok(([(axum::http::header::CONTENT_TYPE, "image/jpeg"), (axum::http::header::CACHE_CONTROL, "private, max-age=86400")], bytes).into_response())
}

async fn app_report_done(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    admin.app.store().app_report_done(id, now).map_err(refused)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// Deletes a problem report for good, its screenshots with it.
async fn delete_app_report(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    let shots = admin.app.store().delete_app_report(id).map_err(refused)?;
    for shot in shots {
        admin.app.report_shots.remove(&shot);
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

/// A profile picture that slipped past the checker: gone, and the robot
/// face shows instead. The account is otherwise untouched.
async fn remove_picture(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let login = admin.admins.check(&headers)?;
    if let Some(old) = admin.app.store().clear_picture(id).map_err(refused)? {
        admin.app.images.remove(&old);
    }
    println!("{login} removed account {id}'s picture");
    Ok(Json(json!({ "ok": true })).into_response())
}

/// A validator's own name, words or picture that slipped past the checker:
/// gone, and it shows its operator's profile again.
async fn remove_validator_page(State(admin): State<Admin>, headers: HeaderMap, Path(address): Path<String>) -> Answer {
    let login = admin.admins.check(&headers)?;
    let address = address.trim().to_ascii_lowercase();
    if let Some(old) = admin.app.store().clear_validator_page(&address).map_err(refused)? {
        admin.app.images.remove(&old);
    }
    admin.app.validators().forget();
    println!("{login} removed the page of validator {address}");
    Ok(Json(json!({ "ok": true })).into_response())
}

/// A banner that slipped past the checker: gone, as if never set.
async fn remove_banner(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    let login = admin.admins.check(&headers)?;
    if let Some(old) = admin.app.store().set_banner(id, None).map_err(refused)? {
        admin.app.images.remove(&old);
    }
    println!("{login} removed account {id}'s banner");
    Ok(Json(json!({ "ok": true })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_read_as_calendar_days() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(20_407), "2025-11-15");
        assert_eq!(date(20_772), "2026-11-15");
    }

    #[test]
    fn counts_what_the_marketplace_holds() {
        let store = Store::in_memory().unwrap();
        let maya = store.create_account("Maya", "maya").unwrap();
        store.verified_wallet_for_tests(maya.id, &"a".repeat(64)).unwrap();
        let stats = store.market_stats().unwrap();
        assert_eq!((stats.accounts, stats.accounts_day, stats.with_wallet), (1, 1, 1));
        assert_eq!(stats.daily.len(), 14);
        assert_eq!(stats.daily.last().unwrap().signups, 1);
        assert_eq!(store.find_accounts("may").unwrap().len(), 1);
        assert_eq!(store.find_accounts(&maya.id.to_string()).unwrap()[0].name, "Maya");
        assert!(store.find_accounts("nobody").unwrap().is_empty());
    }
}

/// Every website registered for Sign in with Orien.
async fn sites(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    Ok(Json(json!({ "sites": admin.app.store().admin_sites()? })).into_response())
}

async fn site_off(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().set_site_off(id, true)?.then_some(()).ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn site_on(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().set_site_off(id, false)?.then_some(()).ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// Takes a community post down.
async fn remove_post(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().remove_post(id)?.then_some(()).ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn decide_video(State(admin): State<Admin>, headers: HeaderMap, Path((id, decision)): Path<(i64, String)>, Json(body): Json<Reason>) -> Answer {
    admin.admins.check(&headers)?;
    let decision = crate::orientube::Decision::named(&decision).ok_or(Failure::NotFound)?;
    admin.app.store().decide_video(None, id, decision, &body.reason).map_err(refused)?.then_some(()).ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn remove_video_comment(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().remove_video_comment(None, id)?.then_some(()).ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn remove_room_message(State(admin): State<Admin>, headers: HeaderMap, Path(id): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().room_remove(None, id)?.then_some(()).ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// The group chat: who is banned and what moderators did lately.
async fn room(State(admin): State<Admin>, headers: HeaderMap) -> Answer {
    admin.admins.check(&headers)?;
    let store = admin.app.store();
    Ok(Json(json!({ "bans": store.room_bans()?, "log": store.room_log(30)? })).into_response())
}

async fn room_lift(State(admin): State<Admin>, headers: HeaderMap, Path(account): Path<i64>) -> Answer {
    admin.admins.check(&headers)?;
    admin.app.store().room_unban(None, account)?.then_some(()).ok_or(Failure::NotFound)?;
    Ok(Json(json!({ "ok": true })).into_response())
}

#[cfg(test)]
mod own_page_tests {
    use super::*;

    #[test]
    fn only_the_dashboards_own_pages_and_programs_change_things() {
        let host = "vps.example.ts.net:8448";
        let from = |pairs: &[(&'static str, &str)]| {
            let headers: HeaderMap = pairs.iter().map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap())).collect();
            from_own_page(&headers, Some(host))
        };
        assert!(from(&[("origin", "https://vps.example.ts.net:8448"), ("sec-fetch-site", "same-origin")]));
        assert!(from(&[("sec-fetch-site", "same-origin")]));
        assert!(from(&[]), "Orien Approvals");
        for origin in ["https://evil.example", "https://vps.example.ts.net", "https://vps.example.ts.net:8448.evil.example", "null", ""] {
            assert!(!from(&[("origin", origin)]), "{origin}");
        }
        for site in ["cross-site", "same-site", "none"] {
            assert!(!from(&[("sec-fetch-site", site)]), "{site}");
        }
    }
}
