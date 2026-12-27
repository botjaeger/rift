//! Memory and processor use of the programs a shell started, for the tab
//! card, *Tabs by memory* and the phone. Nothing runs by itself: a surface
//! that shows the numbers asks ([`read`]) while it is open.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::sys::{self, ProcessLink, ProcessUse};

/// How often an open surface asks again.
pub const EVERY: Duration = Duration::from_secs(2);
/// Two looks closer than this say nothing about the processor: the second
/// one gets the first one's answer.
const CLOSEST: Duration = Duration::from_millis(400);
/// A look older than this is no start for "now".
const STALE: Duration = Duration::from_secs(10);

/// What one shell and everything started in it use.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    /// Bytes ([`ProcessUse::memory`]).
    pub memory: u64,
    /// Percent of one core (above 100 with more than one busy); `None` until
    /// there were two looks.
    pub cpu: Option<u32>,
    /// The process with the most memory, unless that is the shell itself.
    pub top: Option<Top>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Top {
    pub name: String,
    pub memory: u64,
}

impl Usage {
    /// The heaviest process when it is most of the whole.
    pub fn mostly(&self) -> Option<&Top> {
        self.top
            .as_ref()
            .filter(|t| !t.name.is_empty() && t.memory > self.memory / 2)
    }

    /// `parts` as one: a tab's panes. The processor is known when any
    /// part's is.
    pub fn sum<'a>(parts: impl IntoIterator<Item = &'a Usage>) -> Option<Usage> {
        parts.into_iter().fold(None, |sum: Option<Usage>, u| {
            let sum = sum.unwrap_or_default();
            let heavier = |t: &Top| sum.top.as_ref().is_none_or(|s| t.memory > s.memory);
            Some(Usage {
                memory: sum.memory.saturating_add(u.memory),
                cpu: match (sum.cpu, u.cpu) {
                    (Some(a), Some(b)) => Some(a.saturating_add(b)),
                    (a, b) => a.or(b),
                },
                top: u.top.clone().filter(heavier).or(sum.top),
            })
        })
    }
}

/// Memory in whole MB, rounded as [`memory_text`] shows it: what a list sorts
/// by, so that no `3 MB` stands under a `2 MB`.
pub fn shown_mb(bytes: u64) -> u64 {
    if bytes == 0 {
        return 0;
    }
    (bytes.saturating_add(1 << 19) >> 20).max(1)
}

/// `9 MB`, `640 MB`, `2.1 GB`: units of 1024, as Activity Monitor counts.
pub fn memory_text(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    // (1000 MB on reads as GB: four digits do not fit the column)
    if mb >= 999.5 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{} MB", shown_mb(bytes))
    }
}

/// `140%`; `…` while it is not known yet.
pub fn cpu_text(cpu: Option<u32>) -> String {
    cpu.map_or_else(|| "…".into(), |c| format!("{c}%"))
}

/// The processes that belong to each of `shells`: what each started, and
/// what still runs in its session after its parent ended. A shell inside
/// another one's tree keeps its own, so none counts twice.
fn members(links: &[ProcessLink], shells: &[u32]) -> HashMap<u32, Vec<u32>> {
    let parent: HashMap<u32, u32> = links.iter().map(|l| (l.pid, l.parent)).collect();
    let session: HashMap<u32, u32> = links.iter().map(|l| (l.pid, l.session)).collect();
    let shells: HashSet<u32> = shells.iter().copied().collect();
    let mut out: HashMap<u32, Vec<u32>> = HashMap::new();
    for l in links {
        let mut at = l.pid;
        let mut found = None;
        // (bounded: the list is no snapshot, a reused number can close a ring)
        for _ in 0..64 {
            if shells.contains(&at) {
                found = Some(at);
                break;
            }
            // an ancestor left behind by its parent still names its session
            if let Some(s) = session.get(&at).filter(|s| shells.contains(s)) {
                found = Some(*s);
                break;
            }
            match parent.get(&at) {
                Some(p) if *p > 1 && *p != at => at = *p,
                _ => break,
            }
        }
        if let Some(shell) = found {
            out.entry(shell).or_default().push(l.pid);
        }
    }
    out
}

/// The last look at one shell.
struct Look {
    at: Instant,
    /// Processor time and start by pid.
    cpu: HashMap<u32, (Duration, u64)>,
    usage: Usage,
}

/// Turns looks into use: the processor's share needs the look before.
#[derive(Default)]
struct Sampler {
    looks: HashMap<u32, Look>,
}

impl Sampler {
    fn look(
        &mut self,
        now: Instant,
        shell: u32,
        uses: &[(u32, ProcessUse)],
        name: impl Fn(u32) -> String,
    ) -> Usage {
        let last = self
            .looks
            .get(&shell)
            .filter(|l| now.duration_since(l.at) < STALE);
        let cpu = last.map(|l| {
            let took: Duration = uses
                .iter()
                .map(|(pid, u)| match l.cpu.get(pid) {
                    Some((before, started)) if *started == u.started => {
                        u.cpu.saturating_sub(*before)
                    }
                    // it started since: all its time is of this span
                    _ => u.cpu,
                })
                .sum();
            let span = now.duration_since(l.at).as_secs_f64().max(0.001);
            // a process that only joined (its session's look failed before)
            // cannot have taken more than every core
            let cores = std::thread::available_parallelism().map_or(1, usize::from);
            (took.as_secs_f64() / span * 100.0)
                .round()
                .min(cores as f64 * 100.0) as u32
        });
        let top = uses
            .iter()
            .max_by_key(|(_, u)| u.memory)
            .filter(|(pid, _)| *pid != shell)
            .map(|(pid, u)| Top {
                name: name(*pid),
                memory: u.memory,
            });
        let usage = Usage {
            memory: uses.iter().map(|(_, u)| u.memory).sum(),
            cpu,
            top,
        };
        let cpu = (uses.iter())
            .map(|(pid, u)| (*pid, (u.cpu, u.started)))
            .collect();
        let usage_kept = usage.clone();
        self.looks.insert(
            shell,
            Look {
                at: now,
                cpu,
                usage: usage_kept,
            },
        );
        usage
    }

    /// The answer of a look just made, by another surface.
    fn fresh(&self, now: Instant, shell: u32) -> Option<Usage> {
        self.looks
            .get(&shell)
            .filter(|l| now.duration_since(l.at) < CLOSEST)
            .map(|l| l.usage.clone())
    }
}

/// What each of `shells` (process ids) and what they started use now; a shell
/// that ended is left out. Reads the process list, so never on a thread that
/// must not wait.
pub fn read(shells: &[u32]) -> HashMap<u32, Usage> {
    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);
    let mut sampler = SAMPLER.lock().unwrap_or_else(|e| e.into_inner());
    let sampler = sampler.get_or_insert_with(Sampler::default);
    let now = Instant::now();
    sampler
        .looks
        .retain(|_, l| now.duration_since(l.at) < STALE);
    let mut out = HashMap::new();
    let mut due = Vec::new();
    for &shell in shells {
        match sampler.fresh(now, shell) {
            Some(u) => _ = out.insert(shell, u),
            None => due.push(shell),
        }
    }
    if due.is_empty() {
        return out;
    }
    // every shell asked for, not only the due ones: one inside another's
    // tree keeps its own
    let mut members = members(&sys::process_links(), shells);
    for shell in due {
        let pids = members.remove(&shell).unwrap_or_default();
        let root = pids
            .contains(&shell)
            .then(|| sys::process_use(shell))
            .flatten();
        let uses: Vec<(u32, ProcessUse)> = pids
            .into_iter()
            .filter_map(|pid| Some((pid, sys::process_use(pid)?)))
            // Windows keeps the number of a parent that ended: a process
            // older than the shell is not the shell's
            .filter(|(_, u)| !cfg!(windows) || root.is_none_or(|r| u.started >= r.started))
            .collect();
        if !uses.is_empty() {
            out.insert(shell, sampler.look(now, shell, &uses, sys::process_name));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn link(pid: u32, parent: u32, session: u32) -> ProcessLink {
        ProcessLink {
            pid,
            parent,
            session,
        }
    }

    fn uses(memory: u64, cpu_ms: u64, started: u64) -> ProcessUse {
        ProcessUse {
            memory: memory * MB,
            cpu: Duration::from_millis(cpu_ms),
            started,
        }
    }

    #[test]
    fn a_process_counts_for_the_nearest_shell_only() {
        let links = [
            link(1, 0, 1),
            link(10, 1, 10),
            link(11, 10, 10),
            link(12, 11, 10),
            // its parent ended: only the session says whose it is
            link(13, 1, 10),
            // its child, in a session of its own
            link(14, 13, 14),
            // a shell started inside the first one
            link(20, 12, 20),
            link(21, 20, 20),
            // nobody's
            link(30, 1, 30),
        ];
        let mut m = members(&links, &[10, 20]);
        m.values_mut().for_each(|v| v.sort());
        assert_eq!(m[&10], [10, 11, 12, 13, 14]);
        assert_eq!(m[&20], [20, 21]);
        assert_eq!(m.len(), 2);
        // a ring in a list that is no snapshot ends
        assert!(members(&[link(5, 6, 0), link(6, 5, 0)], &[10]).is_empty());
    }

    #[test]
    fn the_processor_needs_two_looks() {
        let mut s = Sampler::default();
        let t = Instant::now();
        let name = |pid: u32| format!("p{pid}");
        let first = s.look(
            t,
            10,
            &[(10, uses(9, 50, 1)), (11, uses(600, 5000, 2))],
            name,
        );
        assert_eq!((first.memory, first.cpu), (609 * MB, None));
        assert_eq!(first.top.as_ref().unwrap().name, "p11");
        // 1.4 s of processor in one second; 12 started since, and 11's number
        // went to a new process
        let later = t + Duration::from_secs(1);
        let next = [
            (10, uses(9, 50, 1)),
            (11, uses(600, 400, 7)),
            (12, uses(1, 1000, 8)),
        ];
        assert_eq!(s.look(later, 10, &next, name).cpu, Some(140));
        // asked again at once: the same answer
        assert_eq!(s.fresh(later + CLOSEST / 2, 10).unwrap().cpu, Some(140));
        assert_eq!(s.fresh(later + CLOSEST, 10), None);
        // long after, the share since then is not the share now
        assert_eq!(s.look(later + STALE, 10, &next, name).cpu, None);
    }

    #[test]
    fn one_process_is_named_when_it_is_most_of_the_pane() {
        let mut s = Sampler::default();
        let mut look = |uses: &[(u32, ProcessUse)]| {
            s.looks.clear();
            s.look(Instant::now(), 10, uses, |_| "node".into())
        };
        let heavy = look(&[(10, uses(9, 0, 1)), (11, uses(1800, 0, 1))]);
        assert_eq!(heavy.mostly().unwrap().memory, 1800 * MB);
        // two equal ones: neither
        assert_eq!(
            look(&[
                (10, uses(9, 0, 1)),
                (11, uses(500, 0, 1)),
                (12, uses(500, 0, 1))
            ])
            .mostly(),
            None
        );
        // the shell itself at its prompt
        assert_eq!(look(&[(10, uses(9, 0, 1))]).top, None);
    }

    #[test]
    fn a_tab_is_the_sum_of_its_panes() {
        let pane = |memory: u64, cpu, name: &str, top: u64| Usage {
            memory: memory * MB,
            cpu,
            top: Some(Top {
                name: name.into(),
                memory: top * MB,
            }),
        };
        let a = pane(2150, Some(140), "node", 1800);
        let b = pane(640, None, "cargo", 600);
        let sum = Usage::sum([&a, &b]).unwrap();
        assert_eq!((sum.memory, sum.cpu), (2790 * MB, Some(140)));
        assert_eq!(sum.top.unwrap().name, "node");
        assert_eq!(Usage::sum([]), None);
    }

    #[test]
    fn numbers_fit_their_columns() {
        for (bytes, text) in [
            (0, "0 MB"),
            (1, "1 MB"),
            (9 * MB, "9 MB"),
            (999 * MB, "999 MB"),
            (999 * MB + MB / 2, "1.0 GB"),
            (2150 * MB, "2.1 GB"),
            (128 * 1024 * MB, "128.0 GB"),
        ] {
            assert_eq!(memory_text(bytes), text);
        }
        assert_eq!(cpu_text(Some(140)), "140%");
        assert_eq!(cpu_text(None), "…");
    }

    /// The real system: a busy child of this process, and what it holds. Any
    /// processor use counts: on a loaded machine the child gets 1% of a core.
    #[test]
    fn a_busy_child_shows_its_memory_and_processor() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "usage::tests::busy_helper", "--ignored"])
            .env("RIFT_USAGE_TEST", "1")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let end = Instant::now() + Duration::from_secs(20);
        let mut seen = None;
        while Instant::now() < end {
            std::thread::sleep(CLOSEST + Duration::from_millis(50));
            seen = read(&[pid]).remove(&pid);
            if (seen.as_ref()).is_some_and(|u| u.memory > 60 * MB && u.cpu > Some(0)) {
                break;
            }
        }
        child.kill().unwrap();
        child.wait().unwrap();
        let u = seen.expect("the child was not found");
        assert!(u.memory > 60 * MB && u.memory < 400 * MB, "{u:?}");
        assert!(u.cpu > Some(0), "{u:?}");
        std::thread::sleep(CLOSEST);
        assert_eq!(read(&[pid]).get(&pid), None, "it ended");
    }

    /// Not a test by itself: holds 64 MB and keeps a core busy.
    #[test]
    #[ignore]
    fn busy_helper() {
        if std::env::var_os("RIFT_USAGE_TEST").is_none() {
            return;
        }
        let end = Instant::now() + Duration::from_secs(30);
        let mut held = vec![1u8; 64 * MB as usize];
        let mut n = 0u64;
        while Instant::now() < end {
            n = n.wrapping_mul(31).wrapping_add(1);
            held[(n % (64 * MB)) as usize] = n as u8;
        }
        std::hint::black_box(&held);
    }
}
