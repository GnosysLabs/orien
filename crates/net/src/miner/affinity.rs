//! Placement for RandomX workers only. Topology is read at worker startup,
//! so a restricted process never assumes CPU IDs are consecutive.
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Layout {
    pub order: Vec<usize>,
    pub physical: usize,
    pub cache_threads: usize,
}

#[derive(Default)]
struct Cache {
    bytes: usize,
    // Physical core ID -> allowed hardware threads on that core.
    cores: BTreeMap<usize, Vec<usize>>,
}

fn layout(caches: BTreeMap<usize, Cache>) -> Layout {
    let mut plan = Layout::default();
    let mut slots = Vec::new();
    for (group, cache) in caches {
        plan.physical += cache.cores.len();
        let logical = cache.cores.values().map(Vec::len).sum::<usize>();
        plan.cache_threads += logical.min(cache.bytes / (2 << 20));
        for (core, siblings) in cache.cores.values().enumerate() {
            for (sibling, &cpu) in siblings.iter().enumerate() {
                // Visit every L3 group in turn, then the next physical core
                // in each, and use SMT siblings only after all cores.
                slots.push((sibling, core, group, cpu));
            }
        }
    }
    slots.sort_unstable();
    plan.order = slots.into_iter().map(|(_, _, _, cpu)| cpu).collect();
    plan
}

pub(super) fn detect() -> Layout {
    platform::caches().map(layout).unwrap_or_default()
}

pub(super) fn placement(threads: usize) -> Vec<usize> {
    if std::env::var_os("ORIEN_MINING_AFFINITY").as_deref() == Some("0".as_ref()) {
        return Vec::new();
    }
    let plan = detect();
    // For partial loads leave room for the OS to choose fast, idle cores.
    // Avoid hard-pinning hybrid CPUs with unequal numbers of siblings.
    let n = plan.order.len();
    if threads < plan.physical || threads > n || (n != plan.physical && n != 2 * plan.physical) {
        return Vec::new();
    }
    plan.order
}

pub(super) use platform::pin;

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::fs;

    pub(super) fn caches() -> Option<BTreeMap<usize, Cache>> {
        // SAFETY: the kernel writes a cpu_set_t of the supplied size.
        let mut allowed = unsafe { std::mem::zeroed::<libc::cpu_set_t>() };
        if unsafe { libc::sched_getaffinity(0, size_of_val(&allowed), &mut allowed) } != 0 {
            return None;
        }
        let mut caches = BTreeMap::<usize, Cache>::new();
        for cpu in 0..libc::CPU_SETSIZE as usize {
            // SAFETY: the index is within the initialized mask.
            if !unsafe { libc::CPU_ISSET(cpu, &allowed) } {
                continue;
            }
            let base = format!("/sys/devices/system/cpu/cpu{cpu}");
            let first = |file: &str| -> Option<usize> {
                let list = fs::read_to_string(format!("{base}/{file}")).ok()?;
                list.trim().split([',', '-']).next()?.parse().ok()
            };
            let core = first("topology/thread_siblings_list")?;
            let group = first("cache/index3/shared_cpu_list").unwrap_or(0);
            let cache = caches.entry(group).or_default();
            if cache.cores.is_empty() {
                cache.bytes = fs::read_to_string(format!("{base}/cache/index3/size"))
                    .ok()
                    .and_then(|s| s.trim().strip_suffix('K')?.parse::<usize>().ok())
                    .unwrap_or(0)
                    * 1024;
            }
            cache.cores.entry(core).or_default().push(cpu);
        }
        Some(caches)
    }

    pub(crate) fn pin(cpu: usize) {
        if cpu >= libc::CPU_SETSIZE as usize {
            return;
        }
        // SAFETY: IDs came from the calling thread's allowed mask above.
        // PID zero targets this worker only. Failure leaves OS scheduling in place.
        unsafe {
            let mut mask = std::mem::zeroed::<libc::cpu_set_t>();
            libc::CPU_SET(cpu, &mut mask);
            libc::sched_setaffinity(0, size_of_val(&mask), &mask);
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformation, RelationCache, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION as Info,
    };
    use windows_sys::Win32::System::Threading::{
        GetActiveProcessorGroupCount, GetCurrentProcess, GetCurrentThread, GetProcessAffinityMask, SetThreadAffinityMask,
    };

    pub(super) fn caches() -> Option<BTreeMap<usize, Cache>> {
        let (mut allowed, mut system, mut bytes) = (0, 0, 0);
        // SAFETY: only single-group masks fit in a usize. Size the aligned
        // array in bytes and abandon the snapshot if it changed or failed.
        let info = unsafe {
            if GetActiveProcessorGroupCount() != 1
                || GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system) == 0
            {
                return None;
            }
            GetLogicalProcessorInformation(std::ptr::null_mut(), &mut bytes);
            if bytes == 0 || bytes as usize % size_of::<Info>() != 0 {
                return None;
            }
            let mut data = vec![Info::default(); bytes as usize / size_of::<Info>()];
            if GetLogicalProcessorInformation(data.as_mut_ptr(), &mut bytes) == 0 {
                return None;
            }
            data.truncate(bytes as usize / size_of::<Info>());
            data
        };
        let mut caches = BTreeMap::<usize, Cache>::new();
        let mut groups = Vec::new();
        for entry in info.iter().filter(|v| v.Relationship == RelationCache) {
            // SAFETY: the relationship tag selects this union member.
            let desc = unsafe { entry.Anonymous.Cache };
            if desc.Level == 3 {
                groups.push((entry.ProcessorMask, desc.Size as usize));
            }
        }
        for entry in info.into_iter().filter(|v| v.Relationship == RelationProcessorCore) {
            let mut mask = entry.ProcessorMask & allowed;
            let (group, bytes) = groups.iter().copied().find(|(cpus, _)| cpus & mask != 0).unwrap_or_default();
            while mask != 0 {
                let cpu = mask.trailing_zeros() as usize;
                let cache = caches.entry(group).or_default();
                cache.bytes = bytes;
                cache.cores.entry(entry.ProcessorMask).or_default().push(cpu);
                mask &= mask - 1;
            }
        }
        Some(caches)
    }

    pub(crate) fn pin(cpu: usize) {
        // SAFETY: only the current worker is affected. An unavailable CPU
        // leaves the existing mask unchanged.
        unsafe {
            SetThreadAffinityMask(GetCurrentThread(), 1usize << cpu);
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::*;
    pub(super) fn caches() -> Option<BTreeMap<usize, Cache>> {
        None
    }
    pub(crate) fn pin(_: usize) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_across_caches_then_cores_then_siblings() {
        let cache = |a, b| Cache {
            bytes: 6 << 20,
            cores: BTreeMap::from([(a, vec![a, a + 1]), (b, vec![b, b + 1])]),
        };
        let plan = layout(BTreeMap::from([(0, cache(2, 6)), (1, cache(10, 12))]));
        assert_eq!(plan.order, [2, 10, 6, 12, 3, 11, 7, 13]);
        assert_eq!((plan.physical, plan.cache_threads), (4, 6));
    }
}
