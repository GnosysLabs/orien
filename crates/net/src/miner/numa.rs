//! Linux socket-aware mining. Only use CPUs in our original affinity mask.
//! The calling thread's affinity never changes: the cache, dataset and
//! scratchpads are allocated by short-lived setup threads or mining workers.
use super::{Hash32, MiningMemory, Prepared};
use std::collections::BTreeMap;
use std::{fs, mem, thread};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    pub set: usize,
    pub cpu: usize,
}

struct Layout {
    // One CPU per physical core for first-touch dataset construction.
    builders: Vec<Vec<usize>>,
    workers: Vec<Placement>,
}

// Spread small jobs over sockets or nodes, using physical cores before SMT siblings.
// Package IDs needn't start at zero and our cpuset may exclude some siblings.
fn layout(cpus: &[(usize, usize, usize)]) -> Option<Layout> {
    let mut packages = BTreeMap::<usize, BTreeMap<usize, Vec<usize>>>::new();
    for &(cpu, package, core) in cpus {
        packages.entry(package).or_default().entry(core).or_default().push(cpu);
    }
    // Even a single package may have multiple NUMA nodes. First-touch
    // initialization can still spread pages across the allowed cores.
    if !(1..=8).contains(&packages.len()) {
        return None;
    }
    let mut builders = Vec::new();
    let mut order = Vec::with_capacity(cpus.len());
    for (set, cores) in packages.values().enumerate() {
        builders.push(cores.values().map(|siblings| siblings[0]).collect());
        for (core, siblings) in cores.values().enumerate() {
            for (smt, &cpu) in siblings.iter().enumerate() {
                order.push((smt, core, set, cpu));
            }
        }
    }
    order.sort_unstable();
    let workers = order
        .into_iter()
        .map(|(_, _, set, cpu)| Placement { set, cpu })
        .collect();
    Some(Layout { builders, workers })
}

fn detect(per_node: bool) -> Option<Layout> {
    // SAFETY: initialized buffer, with the exact size passed to the kernel.
    let mut mask: libc::cpu_set_t = unsafe { mem::zeroed() };
    if unsafe { libc::sched_getaffinity(0, mem::size_of_val(&mask), &mut mask) } != 0 {
        return None;
    }
    let mut cpus = Vec::new();
    for cpu in 0..libc::CPU_SETSIZE as usize {
        if !unsafe { libc::CPU_ISSET(cpu, &mask) } {
            continue;
        }
        let read = |key| {
            fs::read_to_string(format!("/sys/devices/system/cpu/cpu{cpu}/topology/{key}"))
                .ok()?
                .trim()
                .parse::<usize>()
                .ok()
        };
        let group = if per_node {
            // Linux exposes each allowed CPU's node through a node<N> link.
            // Use the actual node IDs, including non-contiguous subsets.
            fs::read_dir(format!("/sys/devices/system/cpu/cpu{cpu}"))
                .ok()?
                .find_map(|entry| {
                    entry
                        .ok()?
                        .file_name()
                        .to_str()?
                        .strip_prefix("node")?
                        .parse::<usize>()
                        .ok()
                })?
        } else {
            read("physical_package_id")?
        };
        cpus.push((cpu, group, read("core_id")?));
    }
    layout(&cpus)
}

pub(super) fn pin(cpu: usize) -> bool {
    // SAFETY: all CPU numbers originate in detect(), within cpu_set_t.
    unsafe {
        let mut mask: libc::cpu_set_t = mem::zeroed();
        libc::CPU_SET(cpu, &mut mask);
        libc::sched_setaffinity(0, mem::size_of_val(&mask), &mask) == 0
    }
}

fn has_memory(sets: usize) -> Option<bool> {
    // Budget 3 GiB per dataset (2080 MiB + cache + scratchpads), plus 1 GiB slack.
    let info = fs::read_to_string("/proc/meminfo").ok()?;
    let mut free = info
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?
        * 1024;
    let limit = fs::read_to_string("/sys/fs/cgroup/memory.max").ok()?;
    if limit.trim() != "max" {
        let used = fs::read_to_string("/sys/fs/cgroup/memory.current").ok()?;
        free = free.min(
            limit
                .trim()
                .parse::<u64>()
                .ok()?
                .saturating_sub(used.trim().parse().ok()?),
        );
    }
    Some(free >= (sets as u64 * 3 + 1) << 30)
}

pub(super) fn prepare(seed: &Hash32, threads: usize) -> Option<MiningMemory> {
    let mode = std::env::var("ORIEN_NUMA").ok()?;
    if !matches!(mode.as_str(), "socket" | "shared" | "node") {
        return None;
    }
    let result = try_prepare(seed, threads, &mode);
    if result.is_none() {
        eprintln!("RandomX: NUMA setup unavailable, using the default miner");
    }
    result
}

fn try_prepare(seed: &Hash32, threads: usize, mode: &str) -> Option<MiningMemory> {
    let mut plan = detect(mode == "node")?;
    if threads < plan.builders.len() || threads > plan.workers.len() {
        return None;
    }
    if mode == "shared" {
        plan.builders = vec![plan.builders.into_iter().flatten().collect()];
        for w in &mut plan.workers {
            w.set = 0;
        }
    }
    let count = plan.builders.len();
    if !has_memory(count)? {
        return None;
    }
    let per_set = (threads / count).min(32);
    let sets = thread::scope(|s| {
        let jobs: Vec<_> = plan
            .builders
            .iter()
            .map(|cpus| {
                thread::Builder::new().spawn_scoped(s, move || {
                    if !pin(cpus[0]) {
                        return None;
                    }
                    let n = per_set.min(cpus.len());
                    let dataset = Prepared::for_socket(seed, n, &|i| {
                        // Sample CPUs across the group, even when using fewer
                        // setup threads than physical cores.
                        pin(cpus[i * cpus.len() / n]);
                    });
                    (!dataset.light()).then_some(dataset)
                })
            })
            .collect::<Result<_, _>>()
            .ok()?;
        jobs.into_iter().map(|j| j.join().unwrap()).collect::<Option<Vec<_>>>()
    })?;
    eprintln!(
        "RandomX: {count} dataset(s), physical cores first, {} logical CPUs allowed",
        plan.workers.len()
    );
    Some(MiningMemory {
        sets,
        workers: plan.workers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "allocates a full RandomX dataset; run on a Linux mining machine"]
    fn parallel_dataset_agrees_with_validator() {
        use orien_ledger::{
            close::Share,
            work::{Math, judge},
        };
        let seed = Hash32([71; 32]);
        // Non-power-of-two count deliberately leaves an uneven final slice.
        let set = Prepared::for_socket(&seed, 13, &|_| {});
        assert!(!set.light());
        let miner = set.hasher();
        for nonce in [0, 1, 42, 191, u64::MAX] {
            let share = Share {
                account: Hash32([3; 32]),
                nonce,
            };
            assert_eq!(miner.number(&share), judge(Math::RandomX, &seed, &share));
        }
    }

    #[test]
    fn respects_partial_affinity_and_spreads_before_smt() {
        let cpus = [(1, 2, 9), (5, 7, 9), (6, 7, 10), (8, 2, 9), (9, 7, 9)];
        let plan = layout(&cpus).unwrap();
        assert_eq!(plan.builders, [vec![1], vec![5, 6]]);
        let sequence: Vec<_> = plan.workers.iter().map(|p| (p.set, p.cpu)).collect();
        assert_eq!(sequence, [(0, 1), (1, 5), (1, 6), (0, 8), (1, 9)]);
        let single = layout(&cpus[1..3]).unwrap();
        assert_eq!(single.builders, [vec![5, 6]]);
        assert!(single.workers.iter().all(|w| w.set == 0));
        assert!(layout(&[]).is_none());
    }
}
