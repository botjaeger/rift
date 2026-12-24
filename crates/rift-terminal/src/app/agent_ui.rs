//! What the phones' views of agents (`agent_views`) need of the windows:
//! which agent runs in which pane, and who looks at it.

use super::*;
use crate::agent_views::{Hooks, Run, views};

/// Panes are looked at this often at most, however fast they print.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// While a phone has a view they are looked at without an event too: an
/// agent that ended without a mark, a shell that says nothing.
const LOOK_WATCHED: Duration = Duration::from_millis(500);

pub(super) fn install(proxy: EventLoopProxy<UserEvent>) {
    let color = proxy.clone();
    crate::agent_views::install(Hooks {
        changed: Box::new(move || {
            let _ = proxy.send_event(UserEvent::AgentViews);
        }),
        color: Box::new(move |view, index, reply| {
            let _ = color.send_event(UserEvent::ViewColorRequest(view, index, reply));
        }),
    });
}

impl App {
    /// Tell the views what runs in the panes they know, and the panes who
    /// looks at them; when to look again.
    pub(super) fn tick_views(&mut self, now: Instant) -> Option<Instant> {
        let views = views()?;
        if let Some(at) = self.views_next.filter(|at| now < *at) {
            return Some(at);
        }
        let (panes, watched) = views.watched();
        let mut gone = panes.clone();
        if !panes.is_empty() {
            for p in self.all_panes().filter(|p| panes.contains(&p.session.id)) {
                gone.remove(&p.session.id);
                views.set_run(p.session.id, self.agent_run(p));
            }
        }
        gone.into_iter().for_each(|id| views.closed(id));
        let mut viewers = views.viewers();
        self.each_window(|app| {
            let mut changed = false;
            for p in app.win.tabs.iter_mut().flat_map(|t| &mut t.panes) {
                let own = viewers.remove(&p.session.id).unwrap_or_default();
                if p.owner.set_viewers(own) {
                    p.settle_owner();
                    changed = true;
                }
            }
            if changed && let Some(w) = &app.win.window {
                w.request_redraw();
            }
        });
        self.views_next = Some(now + LOOK_EVERY);
        // the next event looks again; nothing is due by itself
        watched.then_some(now + LOOK_WATCHED)
    }

    /// The command that runs in `p`, for its view.
    fn agent_run(&self, p: &PaneState) -> Option<Run> {
        use rift_core::notifications::Agent;
        if p.exited.is_some() {
            return None;
        }
        let block = p.session.blocks.lock().unwrap().running();
        if block.is_none() && !p.session.has_foreground_job() {
            return None;
        }
        let agent = Self::pane_agent(p);
        let mut env = (self.resolve_launch(&p.launch)).map_or_else(|_| Vec::new(), |l| l.env);
        env.extend(p.command_path().map(|path| ("PATH".to_string(), path)));
        // only OpenCode's session is found by them; they change often
        let named = agent == Some(Agent::OpenCode);
        Some(Run {
            agent,
            block,
            remote: p.session.remote_cwd().is_some(),
            shell: p.session.shell_ref(),
            env,
            cwd: p.session.local_cwd().filter(|_| named),
            title: if named {
                p.title.clone()
            } else {
                String::new()
            },
        })
    }

    pub(super) fn answer_view_color(&self, view: u64, index: usize, reply: rift_pty::ColorReply) {
        let theme = &self.theme;
        views().and_then(|v| {
            v.with_program(view, |session| {
                if let Some(c) = terminal::palette_color(theme, session, index) {
                    session.write_report((reply.0)(rgb8(c)).as_bytes());
                }
            })
        });
    }
}

/// `c` as a program's colour query is answered.
pub(super) fn rgb8(c: rift_core::Color) -> rift_pty::alacritty_terminal::vte::ansi::Rgb {
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    rift_pty::alacritty_terminal::vte::ansi::Rgb {
        r: to8(c.r),
        g: to8(c.g),
        b: to8(c.b),
    }
}
