//! Local diagnostics only. Never change the limits or the rules based on this host.
use orien_net::node::{Limits, Node};

pub fn check(limits: Limits) {
    println!(
        "connection limits: {} total, {} per address",
        limits.total, limits.per_address
    );
    if limits.total == 0 || limits.per_address == 0 {
        eprintln!("WARNING: these connection limits refuse every new wallet");
    }
    #[cfg(target_os = "linux")]
    linux(limits);
}

#[cfg(target_os = "linux")]
fn linux(limits: Limits) {
    use std::{fs, path::Path};
    let proc = fs::read_to_string("/proc/self/limits").unwrap_or_default();
    for (name, need) in [
        (
            "Max open files",
            limits.total.saturating_mul(2).saturating_add(256),
        ),
        ("Max processes", limits.total.saturating_add(64)),
    ] {
        let soft = proc
            .lines()
            .find_map(|row| row.strip_prefix(name))
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<usize>().ok());
        if let Some(limit) = soft.filter(|n| *n < need) {
            eprintln!(
                "WARNING: {name} is {limit}. Allow about {need} for this connection limit. Check LimitNOFILE and LimitNPROC in the service."
            );
        }
    }
    // An ancestor can impose a tighter cap than the service itself.
    let cgroups = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let Some(group) = cgroups.lines().find_map(|row| row.strip_prefix("0::/")) else {
        return;
    };
    let root = Path::new("/sys/fs/cgroup");
    let dir = root.join(group);
    for path in dir.ancestors().take_while(|p| p.starts_with(root)) {
        let value = |name| {
            fs::read_to_string(path.join(name))
                .ok()?
                .trim()
                .parse::<usize>()
                .ok()
        };
        if let (Some(limit), Some(used)) = (value("pids.max"), value("pids.current")) {
            let room = limit.saturating_sub(used);
            if room < limits.total.saturating_add(64) {
                eprintln!(
                    "WARNING: {} has room for {room} more tasks. Check TasksMax. Each connection uses a thread.",
                    path.display()
                );
            }
        }
    }
}

pub fn report(node: &Node, limits: Limits) {
    let s = node.connection_stats();
    println!(
        "[{}] connections {}/{} peak={} since startup: total_limit={} per_ip_limit={} wallet_probe_refused={} accept_errors={} clone_errors={} thread_errors={} timeouts={}",
        node.name,
        s.open,
        limits.total,
        s.peak,
        s.total_limit,
        s.address_limit,
        s.wallet_probe_refused,
        s.accept_errors,
        s.clone_errors,
        s.thread_errors,
        s.timeouts
    );
}
