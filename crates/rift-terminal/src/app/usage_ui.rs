//! Memory and processor use of the panes (`rift_core::usage`): read on a
//! thread of its own while a surface shows it (a tab under the pointer, *Tabs
//! by memory*), and at no other time.

use std::collections::HashMap;

use super::*;
use crate::views::palette::{Item, PaletteMode, Section};
use crate::views::tab_memory::Numbers;
use rift_core::usage::{self, Usage};
use rift_remote::protocol::Elsewhere;

/// The processor's share needs two looks: the second one comes this soon.
const SECOND_LOOK: Duration = Duration::from_millis(500);
/// Numbers older than this are no longer shown: the surface was closed.
const STALE: Duration = Duration::from_secs(6);

/// What was read last, by pane: two windows can each show their own.
#[derive(Default)]
pub(super) struct UsageState {
    panes: HashMap<PaneId, Look>,
    /// A thread reads now.
    busy: bool,
}

struct Look {
    /// None: the pane is elsewhere, or its shell gave no answer.
    usage: Option<Usage>,
    at: Instant,
}

impl Look {
    /// When to look again.
    fn next(&self) -> Instant {
        let first = self.usage.as_ref().is_some_and(|u| u.cpu.is_none());
        self.at + if first { SECOND_LOOK } else { usage::EVERY }
    }
}

/// Why pane `p` has no numbers of its own.
pub(super) fn elsewhere(p: &PaneState) -> Option<Elsewhere> {
    let ssh = || {
        let job = p.session.foreground_job_name();
        job.is_some_and(|j| crate::typing::is_remote(&j))
    };
    if p.in_wsl() {
        Some(Elsewhere::Wsl)
    } else {
        (p.session.remote_cwd().is_some() || ssh()).then_some(Elsewhere::Remote)
    }
}

fn label(e: Elsewhere) -> &'static str {
    match e {
        Elsewhere::Remote => "Remote",
        Elsewhere::Wsl => "WSL",
    }
}

impl App {
    /// What pane `id` uses, as read a moment ago.
    pub(super) fn usage_of(&self, id: PaneId) -> Option<&Usage> {
        self.usage_look(id)?.usage.as_ref()
    }

    /// No answer came yet for pane `id` since the surface opened.
    pub(super) fn usage_waits(&self, id: PaneId) -> bool {
        self.usage_look(id).is_none()
    }

    fn usage_look(&self, id: PaneId) -> Option<&Look> {
        (self.usage.panes.get(&id)).filter(|look| look.at.elapsed() < STALE)
    }

    /// The panes whose numbers this window shows, or is about to: those of
    /// the tab under the pointer (before its card is due, so the card opens
    /// with them), or every window's.
    fn usage_wanted(&self) -> Vec<&PaneState> {
        let w = &self.win;
        if w.palette.open {
            return match w.palette.mode {
                PaletteMode::TabMemory => self.all_panes().collect(),
                _ => Vec::new(),
            };
        }
        let Some((rect, _)) = w.tip_hover.filter(|_| !w.tip_suppressed) else {
            return Vec::new();
        };
        w.hits
            .iter()
            .find_map(|h| match h.target {
                ClickTarget::TabSelect(i) if h.rect == rect => w.tabs.get(i),
                _ => None,
            })
            .map(|t| t.panes.iter().collect())
            .unwrap_or_default()
    }

    /// Read again when it is time; the next time, while a surface is open.
    pub(super) fn tick_usage(&mut self, now: Instant) -> Option<Instant> {
        if self.usage.busy {
            return None;
        }
        let wanted = self.usage_wanted();
        // a pane not looked at yet (another tab under the pointer): at once
        let next = (wanted.iter())
            .map(|p| self.usage_look(p.session.id).map_or(now, Look::next))
            .min()?;
        if now < next {
            return Some(next);
        }
        let mut read: HashMap<PaneId, Option<Usage>> = HashMap::new();
        let mut shells = Vec::new();
        for p in wanted {
            read.insert(p.session.id, None);
            if p.exited.is_none() && elsewhere(p).is_none() {
                shells.push((p.session.id, p.session.shell_ref()));
            }
        }
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new()
            .name("usage".into())
            .spawn(move || {
                let refs: Vec<_> = shells.iter().map(|(_, shell)| *shell).collect();
                let pids = rift_pty::session::shell_pids(&refs);
                let known: Vec<u32> = pids.iter().flatten().copied().collect();
                let mut found = usage::read(&known);
                for ((id, _), pid) in shells.iter().zip(pids) {
                    read.insert(*id, pid.and_then(|pid| found.remove(&pid)));
                }
                let _ = proxy.send_event(UserEvent::UsageRead(read));
            });
        match spawned {
            Ok(_) => {
                self.usage.busy = true;
                None
            }
            Err(e) => {
                log::warn!("usage thread: {e}");
                Some(now + usage::EVERY)
            }
        }
    }

    /// Every open pane's shell, for the gateway to measure.
    pub(super) fn pane_shells(&self) -> Vec<crate::control::PaneShell> {
        self.all_panes()
            .filter(|p| p.exited.is_none())
            .map(|p| crate::control::PaneShell {
                pane: p.session.id,
                shell: p.session.shell_ref(),
                elsewhere: elsewhere(p),
            })
            .collect()
    }

    /// The numbers came: the surfaces that show them repaint.
    pub(super) fn on_usage(&mut self, read: HashMap<PaneId, Option<Usage>>) {
        let at = Instant::now();
        self.usage.busy = false;
        self.usage.panes.retain(|_, look| look.at.elapsed() < STALE);
        (self.usage.panes).extend(read.into_iter().map(|(id, usage)| (id, Look { usage, at })));
        self.each_window(|app| {
            if app.usage_wanted().is_empty() {
                return;
            }
            if app.win.palette.open {
                app.refresh_palette();
            }
            if let Some(w) = &app.win.window {
                w.request_redraw();
            }
        });
    }

    /// *Tabs by memory*: every tab of every window, the heaviest first. The
    /// order is settled by the first numbers and then stays, so no row moves
    /// under the pointer; the numbers follow.
    pub(super) fn tab_memory_items(&mut self) -> Vec<Item> {
        struct Row {
            item: Item,
            pane: PaneId,
            order: (bool, std::cmp::Reverse<u64>),
            numbers: Numbers,
            usage: Option<Usage>,
        }
        let here = self.window_index();
        let titles = self.tab_titles();
        let mut rows = Vec::new();
        let mut first = 0;
        let mut settled = true;
        for (wi, w) in self.windows_in_order().into_iter().enumerate() {
            for (ti, t) in w.tabs.iter().enumerate() {
                let title = if wi == here {
                    titles.get(ti).cloned().unwrap_or_else(|| t.display_title())
                } else if w.dropdown.is_some() {
                    format!("{} — hotkey window", t.display_title())
                } else {
                    format!("{} — window {}", t.display_title(), wi + 1)
                };
                let usage = Usage::sum(t.panes.iter().filter_map(|p| self.usage_of(p.session.id)));
                let elsewhere = t.panes.iter().map(elsewhere).collect::<Option<Vec<_>>>();
                let waits = elsewhere.is_none()
                    && (t.panes.iter())
                        .any(|p| p.exited.is_none() && self.usage_waits(p.session.id));
                settled &= !waits;
                let numbers = match (&usage, &elsewhere) {
                    (_, Some(kinds)) => Numbers {
                        memory: kinds.first().map_or("", |k| label(*k)).into(),
                        measured: false,
                        ..Default::default()
                    },
                    (Some(u), None) => Numbers {
                        memory: usage::memory_text(u.memory),
                        cpu: usage::cpu_text(u.cpu),
                        measured: true,
                    },
                    (None, None) => Numbers {
                        memory: if waits { "…" } else { "" }.into(),
                        ..Default::default()
                    },
                };
                // what weighs: the heaviest program, or the one that reaches
                // the other computer
                let program = match (&usage, &elsewhere) {
                    (_, Some(_)) => t.active().and_then(|p| p.session.foreground_job_name()),
                    (Some(u), None) => u.top.as_ref().map(|top| top.name.clone()),
                    (None, None) => None,
                };
                let pane = t.active_pane;
                rows.push(Row {
                    item: Item {
                        title: rift_core::secrets::mask_owned(title),
                        id: program.unwrap_or_default(),
                        shortcut: Vec::new(),
                        section: Section::Tabs,
                        action: if wi == here {
                            PaletteAction::FocusTab(ti)
                        } else {
                            PaletteAction::FocusWindow(std::process::id(), first + ti, pane)
                        },
                        mono_title: false,
                    },
                    pane,
                    order: (
                        elsewhere.is_some(),
                        // (in MB, as shown: idle shells stay in the order of the tabs)
                        std::cmp::Reverse(usage.as_ref().map_or(0, |u| usage::shown_mb(u.memory))),
                    ),
                    numbers,
                    usage,
                });
            }
            first += w.tabs.len();
        }
        let p = &mut self.win.palette;
        if p.memory_order.is_empty() {
            rows.sort_by_key(|r| r.order);
            if settled {
                p.memory_order = rows.iter().map(|r| r.pane).collect();
            }
        } else {
            let place = |pane| p.memory_order.iter().position(|o| *o == pane);
            rows.sort_by_key(|r| place(r.pane).unwrap_or(usize::MAX));
        }
        let sum = Usage::sum(rows.iter().filter_map(|r| r.usage.as_ref()));
        let tabs = crate::views::palette::counted(rows.len(), "tab");
        p.memory_total = match sum {
            Some(u) => format!("{} in {tabs}", usage::memory_text(u.memory)),
            None => tabs,
        };
        p.memory = (rows.iter())
            .map(|r| (r.item.action.clone(), r.numbers.clone()))
            .collect();
        rows.into_iter().map(|r| r.item).collect()
    }
}
