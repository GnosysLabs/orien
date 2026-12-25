//! Local diagnostics only. Never change the limits or the rules based on this host.
use orien_net::node::{ConnectionStats, Limits, Node};
use std::io::IsTerminal;
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);

/// Open files besides one for each connection: logs, and the connections
/// this validator opens to the others.
const OTHER_FILES: usize = 256;
/// Threads, however many connections are open: a few for each of the other
/// validators, and some for each processor.
const THREADS: usize = 512;

pub(crate) fn warn(title: &str, details: &str) {
    let color = std::io::stderr().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").as_deref() != Ok("dumb");
    let (start, end) = if color {
        ("\x1b[1;97;41m", "\x1b[0m")
    } else {
        ("", "")
    };
    eprintln!("{start} !!! WARNING — {title} !!! {end}\n{details}");
}

pub fn check(limits: Limits) {
    println!(
        "connection limits: {} total, {} per address",
        limits.total, limits.per_address
    );
    resources(limits).warn();
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Resources {
    pub lines: Vec<String>,
    pub warnings: Vec<(String, String)>,
}

impl Resources {
    fn warn(&self) {
        for (title, details) in &self.warnings {
            warn(title, details);
        }
    }
}

pub(crate) fn resources(limits: Limits) -> Resources {
    let mut status = Resources::default();
    if limits.total == 0 || limits.per_address == 0 {
        status.warnings.push((
            "ALL NEW WALLET CONNECTIONS WILL BE REFUSED".into(),
            "Check --max-connections and --max-per-address. Both must be greater than zero.".into(),
        ));
    }
    #[cfg(target_os = "linux")]
    linux(limits, &mut status);
    #[cfg(not(target_os = "linux"))]
    status
        .lines
        .push("Server limits     Unknown (Linux checks only)".into());
    status
}

#[cfg(target_os = "linux")]
fn linux(limits: Limits, status: &mut Resources) {
    use std::{fs, path::Path};
    let proc = fs::read_to_string("/proc/self/limits").unwrap_or_default();
    check_process_limits(&proc, limits.total, status);
    status.lines.push(format!(
        "Open files        {} in use",
        fs::read_dir("/proc/self/fd")
            .map(|fds| fds.count().saturating_sub(1).to_string())
            .unwrap_or_else(|_| "Unknown".into())
    ));
    // An ancestor can impose a tighter cap than the service itself.
    let cgroups = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let Some(group) = cgroups.lines().find_map(|row| row.strip_prefix("0::/")) else {
        status
            .lines
            .push("Task group        Unknown (cgroup v2 unavailable)".into());
        return;
    };
    let root = Path::new("/sys/fs/cgroup");
    let dir = root.join(group);
    let mut tightest: Option<(usize, usize)> = None;
    let mut group_usage = None;
    for path in dir.ancestors().take_while(|p| p.starts_with(root)) {
        let value = |name| {
            fs::read_to_string(path.join(name))
                .ok()?
                .trim()
                .parse::<usize>()
                .ok()
        };
        if let Some(used) = value("pids.current") {
            group_usage.get_or_insert(used);
            if let Some(limit) = value("pids.max") {
                if tightest
                    .is_none_or(|(cap, n)| limit.saturating_sub(used) < cap.saturating_sub(n))
                {
                    tightest = Some((limit, used));
                }
                if let Some(message) = task_shortage(limit, used) {
                    status.warnings.push((
                        "RUNNING TASK LIMIT TOO LOW".into(),
                        format!("{message}\nCheck TasksMax for {}.", path.display()),
                    ));
                }
            }
        }
    }
    status.lines.push(match (tightest, group_usage) {
        (Some((cap, used)), _) => format!(
            "Task group        {used} of {cap} used, {} free (about {} free needed)",
            cap.saturating_sub(used),
            THREADS / 2
        ),
        (None, Some(used)) => {
            format!("Task group        {used} running, no finite group limit detected")
        }
        _ => "Task group        Unknown (no readable task counters)".into(),
    });
}

#[cfg(any(target_os = "linux", test))]
fn check_process_limits(proc: &str, total: usize, status: &mut Resources) {
    let soft = |name: &str| {
        proc.lines()
            .find_map(|row| row.strip_prefix(name))
            .and_then(|s| s.split_whitespace().next())
            .filter(|v| *v == "unlimited" || v.parse::<usize>().is_ok())
            .unwrap_or("Unknown")
    };
    let mut emit =
        |title: &str, message: &str| status.warnings.push((title.into(), message.into()));
    let files = total.saturating_add(OTHER_FILES);
    status.lines.push(format!(
        "Open file limit   {} (about {files} needed)",
        soft("Max open files")
    ));
    if let Some(limit) = soft("Max open files")
        .parse::<usize>()
        .ok()
        .filter(|n| *n < files)
    {
        emit(
            "OPEN FILE LIMIT TOO LOW",
            &format!(
                "Wallets may be turned away. The validator can open {limit} files.\n\
             For {total} connections, plan for about {files} open files.\n\
             Check LimitNOFILE in the validator service."
            ),
        );
    }
    status.lines.push(format!(
        "User task limit   {} (about {THREADS} needed)",
        soft("Max processes")
    ));
    if let Some(limit) = soft("Max processes")
        .parse::<usize>()
        .ok()
        .filter(|n| *n < THREADS)
    {
        emit(
            "USER LIMIT ON RUNNING TASKS TOO LOW",
            &format!(
                "The validator may stop. The per-user limit is {limit} tasks.\n\
             Plan for about {THREADS} tasks for this validator alone.\n\
             Check LimitNPROC and other services using the same account."
            ),
        );
    }
}

#[cfg(any(target_os = "linux", test))]
fn task_shortage(limit: usize, used: usize) -> Option<String> {
    // pids.current already includes the threads this validator runs now.
    let need = THREADS / 2;
    let free = limit.saturating_sub(used);
    (free < need).then(|| {
        format!(
            "The validator may stop. This group uses {used} of {limit} tasks.\n\
         Only {free} task slots are free. Plan for about {need} free slots\n\
         (a total limit of about {}).",
            used.saturating_add(need)
        )
    })
}

// Sample outside the accept loop. A flood must not turn each incoming
// connection into terminal I/O, or hold the admission lock during printing.
#[derive(Default)]
struct Alerts {
    previous: ConnectionStats,
    last_warning: Option<Instant>,
}

impl Alerts {
    fn check(
        &mut self,
        now: Instant,
        s: ConnectionStats,
        limits: Limits,
    ) -> Option<(&'static str, String)> {
        if self
            .last_warning
            .is_some_and(|t| now.duration_since(t) < MINUTE)
        {
            return None;
        }
        let old = std::mem::replace(&mut self.previous, s);
        let issue = problems(old, s, limits)?;
        self.last_warning = Some(now);
        Some(issue)
    }
}

pub(crate) fn problems(
    old: ConnectionStats,
    s: ConnectionStats,
    limits: Limits,
) -> Option<(&'static str, String)> {
    let total = s.total_limit.saturating_sub(old.total_limit);
    let address = s.address_limit.saturating_sub(old.address_limit);
    let probes = s
        .wallet_probe_refused
        .saturating_sub(old.wallet_probe_refused);
    let accepts = s.accept_errors.saturating_sub(old.accept_errors);
    let mut lines = Vec::new();
    if total > 0 {
        lines.push(format!("{total} refused at the total limit of {}. Check server capacity and --max-connections.", limits.total));
    }
    if address > 0 {
        lines.push(format!("{address} refused at the per-IP limit of {}. Check for shared addresses or excessive traffic before changing --max-per-address.", limits.per_address));
    }
    if probes > 0 {
        lines.push(format!(
                "Wallet checks refused at capacity ({probes}). Check --max-connections and --max-per-address."
            ));
    }
    if accepts > 0 {
        lines.push(format!("CHECK OPEN FILE LIMITS. Socket errors while accepting connections ({accepts}).\nCheck open files and LimitNOFILE."));
    }
    // Idle timeouts are normal. A high open count alone is not a refusal.
    if lines.is_empty() {
        return None;
    }
    let title = if total > 0 || address > 0 || probes > 0 {
        "VALIDATOR REFUSED CONNECTIONS"
    } else {
        "VALIDATOR CONNECTION ERRORS"
    };
    Some((title, lines.join("\n")))
}

pub fn monitor(node: &Node, limits: Limits, data: &std::path::Path, live: bool) -> ! {
    let mut publisher = crate::health::Publisher::new(data, live);
    let mut alerts = Alerts::default();
    let mut last_report = Instant::now();
    let mut last_check = last_report;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let s = node.connection_stats();
        let now = Instant::now();
        if now.duration_since(last_report) >= MINUTE {
            report(node, limits, s);
            last_report = now;
        }
        if now.duration_since(last_check) >= MINUTE * 5 {
            resources(limits).warn();
            last_check = now;
        }
        if let Some((title, reasons)) = alerts.check(now, s, limits) {
            warn(
                title,
                &format!(
                    "[{}] Wallets and miners may be unable to connect.\n{reasons}",
                    node.name
                ),
            );
        }
        if let Some(output) = publisher.as_mut() {
            output.sample(node, now, s, limits);
        }
    }
}

fn report(node: &Node, limits: Limits, s: ConnectionStats) {
    println!(
        "[{}] connections {}/{} peak={} since startup: total_limit={} per_ip_limit={} wallet_probe_refused={} history_refused={} catch_up_refused={} accept_errors={} timeouts={}",
        node.name,
        s.open,
        limits.total,
        s.peak,
        s.total_limit,
        s.address_limit,
        s.wallet_probe_refused,
        s.history_refused,
        s.catch_up_refused,
        s.accept_errors,
        s.timeouts
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_warnings_name_the_setting_current_limit_and_needed_capacity() {
        let proc = "Max open files   1024  65536  files\nMax processes    300  8192  processes";
        let mut status = Resources::default();
        check_process_limits(proc, 20_000, &mut status);
        assert_eq!(status.warnings.len(), 2);
        for item in ["OPEN FILE", "1024", "20256", "LimitNOFILE"] {
            assert!(format!("{:?}", status.warnings[0]).contains(item));
        }
        for item in ["RUNNING TASKS", "300", "512", "LimitNPROC"] {
            assert!(format!("{:?}", status.warnings[1]).contains(item));
        }
        let mut ok = Resources::default();
        check_process_limits(
            "Max open files 20256 65536\nMax processes unlimited unlimited",
            20_000,
            &mut ok,
        );
        assert!(ok.warnings.is_empty());
        // The same whatever the number of connections: they take no threads.
        assert!(task_shortage(400, 116).is_none());
        let shortage = task_shortage(150, 116).unwrap();
        for item in ["116 of 150", "34 task slots", "256 free", "372"] {
            assert!(shortage.contains(item));
        }
    }

    #[test]
    fn warn_on_first_refusal_then_group_new_events_without_replaying_old_ones() {
        let limits = Limits::default();
        let mut alerts = Alerts::default();
        let mut stats = ConnectionStats {
            open: limits.total,
            timeouts: 4,
            ..Default::default()
        };
        let start = Instant::now();
        assert!(alerts.check(start, stats, limits).is_none());
        stats.total_limit = 1;
        let (title, reason) = alerts.check(start, stats, limits).unwrap();
        assert!(title.contains("REFUSED"));
        assert!(reason.contains("--max-connections"));
        stats.total_limit += 7;
        stats.address_limit = 2;
        stats.wallet_probe_refused = 3;
        assert!(
            alerts
                .check(start + Duration::from_secs(59), stats, limits)
                .is_none()
        );
        let (_, reason) = alerts.check(start + MINUTE, stats, limits).unwrap();
        assert!(reason.contains("7 refused at the total limit"));
        assert!(reason.contains("2 refused at the per-IP limit"));
        assert!(reason.contains("Wallet checks refused at capacity (3)"));
        assert!(alerts.check(start + MINUTE * 2, stats, limits).is_none());
    }

    #[test]
    fn server_errors_give_specific_advice_without_claiming_a_refusal() {
        let stats = ConnectionStats {
            accept_errors: 1,
            ..Default::default()
        };
        let (title, reason) = Alerts::default()
            .check(Instant::now(), stats, Limits::default())
            .unwrap();
        assert!(!title.contains("REFUSED"));
        assert!(reason.contains("LimitNOFILE"));
    }
}
