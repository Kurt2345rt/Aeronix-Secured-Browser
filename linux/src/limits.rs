//! What the browser uses, and the processor limit. Linux can cap a group of programs: the browser
//! asks systemd to put itself, and so every page it starts, into a group of its own.

use std::collections::HashMap;
use std::process::{Command, Stdio};

const TAB_MB: i64 = 200;
const BROWSER_MB: i64 = 500;
const TABS_PER_THREAD: i64 = 4;
/// Linux counts processor time in hundredths of a second.
const TICKS_PER_SECOND: f64 = 100.0;

pub fn threads() -> i64 {
    std::thread::available_parallelism().map(|n| n.get() as i64).unwrap_or(1)
}

/// How many tabs each limiter can carry: (by memory, by processor). `None` where that limiter is
/// off, or the processor is allowed all of itself. The same sums as the Windows browser.
pub fn tab_shares(ram_mb: Option<i64>, cpu_percent: Option<i64>, threads: i64) -> (Option<i64>, Option<i64>) {
    let keep = |n: i64| n.clamp(3, 50);
    let by_ram = ram_mb.map(|mb| keep((mb - BROWSER_MB) / TAB_MB));
    let by_cpu = cpu_percent.filter(|p| *p < 100).map(|p| keep((threads * p * TABS_PER_THREAD + 99) / 100));
    (by_ram, by_cpu)
}

/// (parent, processor ticks used) from the text of /proc/<pid>/stat.
fn read_stat(text: &str) -> Option<(u32, u64)> {
    // The program's name is in brackets and may hold spaces, so count from after it.
    let fields: Vec<&str> = text.rsplit_once(')')?.1.split_whitespace().collect();
    let parent = fields.get(1)?.parse().ok()?;
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    Some((parent, ticks))
}

fn memory_of(pid: u32) -> u64 {
    // Shared memory is split between its users here, so adding processes up does not count it twice.
    let rollup = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok();
    let shared = rollup.and_then(|t| t.lines().find_map(|l| l.strip_prefix("Pss:")?.split_whitespace().next()?.parse::<u64>().ok()));
    if let Some(kb) = shared {
        return kb * 1024;
    }
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).unwrap_or_default();
    statm.split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) * 4096
}

/// Memory in bytes and processor ticks of the browser and everything it started.
pub fn usage() -> (u64, u64) {
    let mut all = HashMap::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if let Some(found) = std::fs::read_to_string(entry.path().join("stat")).ok().and_then(|t| read_stat(&t)) {
            all.insert(pid, found);
        }
    }
    let mut ours = vec![std::process::id()];
    let mut next = 0;
    while next < ours.len() {
        let parent = ours[next];
        ours.extend(all.iter().filter(|(_, (p, _))| *p == parent).map(|(pid, _)| *pid));
        next += 1;
    }
    ours.iter().fold((0, 0), |(memory, ticks), pid| (memory + memory_of(*pid), ticks + all.get(pid).map_or(0, |p| p.1)))
}

/// Percent of the whole processor, from the ticks used over `seconds`.
pub fn percent(ticks: u64, seconds: f64) -> f64 {
    (ticks as f64 / TICKS_PER_SECOND / seconds.max(0.2) / threads() as f64 * 100.0).min(100.0)
}

pub fn total_memory() -> u64 {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    text.lines().find_map(|l| l.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) * 1024
}

fn run(program: &str, arguments: &[&str]) -> bool {
    Command::new(program).args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// The processor limit on the browser's group.
#[derive(Default)]
pub struct Cap {
    group: Option<String>,
    pub now: Option<u32>,
}

impl Cap {
    /// Must run before the first page starts, so every page is born inside the group.
    pub fn new() -> Cap {
        let name = format!("aeronix-browser-{}.scope", std::process::id());
        let pid = std::process::id().to_string();
        let made = run(
            "busctl",
            &[
                "--user", "call", "org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager",
                "StartTransientUnit", "ssa(sv)a(sa(sv))", &name, "fail", "2", "PIDs", "au", "1", &pid, "CPUAccounting", "b", "true", "0",
            ],
        );
        // systemd answers before it has moved us.
        let moved = made
            && (0..50).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                Cap::own_group().is_some_and(|g| g.ends_with(&name))
            });
        let usable = moved && Cap::own_group().is_some_and(|g| Cap::delegated(&g));
        Cap { group: usable.then_some(name), now: None }
    }

    fn own_group() -> Option<String> {
        let text = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        text.lines().find_map(|l| l.strip_prefix("0::")).map(str::to_string)
    }

    /// Whether your account is allowed to limit the processor.
    fn delegated(group: &str) -> bool {
        let Some(manager) = group.find(".service/") else { return false };
        let path = format!("/sys/fs/cgroup{}.service/cgroup.controllers", &group[..manager]);
        std::fs::read_to_string(path).is_ok_and(|t| t.split_whitespace().any(|c| c == "cpu"))
    }

    pub fn available(&self) -> bool {
        self.group.is_some()
    }

    /// Limits the browser to `percent` of the whole processor, or lifts the limit.
    pub fn set(&mut self, percent: Option<u32>) {
        let Some(group) = &self.group else { return };
        if percent == self.now {
            return;
        }
        // systemd counts one processor thread as 100%.
        let quota = match percent {
            Some(p) => format!("CPUQuota={}%", i64::from(p) * threads()),
            None => "CPUQuota=".to_string(),
        };
        if run("systemctl", &["--user", "set-property", "--runtime", group, &quota]) {
            self.now = percent;
        }
    }

    /// What the system says the limit is now (for the self-test).
    pub fn in_force(&self) -> String {
        let path = Cap::own_group().map(|g| format!("/sys/fs/cgroup{g}/cpu.max"));
        path.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default().trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_limits_match_the_windows_browser() {
        assert_eq!(tab_shares(Some(4096), Some(50), 8), (Some(17), Some(16)));
        assert_eq!(tab_shares(None, Some(100), 8), (None, None));
    }

    #[test]
    fn reads_a_process_with_spaces_in_its_name() {
        assert_eq!(read_stat("7 (Web Content) S 3 7 7 0 -1 0 0 0 0 0 25 5 0 0 20 0"), Some((3, 30)));
    }
}
