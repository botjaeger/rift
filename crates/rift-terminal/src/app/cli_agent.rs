//! Rift's coding-agent plugins (`crate::cli_agent`): their exact state for
//! the tab marks, their alerts, and the one-time install hint.

use super::*;
use crate::agent_status::{AgentRun, AgentState};
use crate::cli_agent::{Event as Said, Message};

impl App {
    /// A plugin message from `pane`: working is the tab's spinner only;
    /// a request, a finished or failed turn raise an alert (nothing while
    /// the pane is on screen, a card while Rift is in front, a banner
    /// otherwise; always the inbox). A turn you asked to hear about
    /// (`/rift-notify`) goes to the phone too.
    pub(super) fn on_cli_agent(&mut self, pane: PaneId, m: Message) {
        use rift_core::notifications::Event;
        let Some(p) = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane_mut(pane))
        else {
            return;
        };
        // the agent quit: its run, and any request it left open, are over
        if m.event == Said::SessionEnd {
            p.agent_run = None;
            for a in self.attention.iter_mut() {
                if a.pane == pane && a.kind == AttentionKind::Request {
                    a.inputs = u64::MAX;
                }
            }
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        // a session that starts sits at its prompt (its title tells the
        // rest); a minute idle at the prompt asks nothing
        let state = match m.event {
            Said::SessionStart => None,
            Said::PromptSubmit | Said::ToolComplete => Some(AgentState::Working),
            Said::PermissionRequest | Said::NeedsInput => Some(AgentState::Waiting),
            Said::Stop => Some(AgentState::Done),
            Said::StopFailure => Some(AgentState::Error),
            Said::IdlePrompt | Said::SessionEnd => {
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
                return;
            }
        };
        let block = p
            .session
            .blocks
            .lock()
            .unwrap()
            .last()
            .filter(|b| matches!(b.state, BlockState::Running { .. }))
            .map(|b| b.id);
        // a run of another agent, or of an earlier command, is not this one
        if p.agent_run
            .is_none_or(|r| r.agent != m.agent || (block.is_some() && r.block != block))
        {
            p.agent_run = Some(AgentRun::new(m.agent, block));
        }
        if let Some(r) = p.agent_run.as_mut() {
            r.plugin = true;
            r.reported = state;
        }
        // the agent moved on: a request it raised is answered, even with
        // nothing typed in the pane (answered elsewhere, or timed out)
        if state != Some(AgentState::Waiting) {
            for a in self.attention.iter_mut() {
                if a.pane == pane && a.kind == AttentionKind::Request {
                    a.inputs = u64::MAX;
                }
            }
        }
        let cfg = &self.config.notifications;
        let detail = m.alert_text();
        let (kind, event) = match m.event {
            Said::SessionStart
            | Said::PromptSubmit
            | Said::ToolComplete
            | Said::IdlePrompt
            | Said::SessionEnd => {
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
                return;
            }
            Said::PermissionRequest | Said::NeedsInput => (
                AttentionKind::Request,
                cfg.needs_attention.then_some(Event::Attention),
            ),
            Said::Stop => (
                AttentionKind::Finished,
                cfg.agent_task_completed.then_some(Event::Finished),
            ),
            Said::StopFailure => (
                AttentionKind::Failed,
                cfg.needs_attention.then_some(Event::Failed),
            ),
        };
        if m.notify && matches!(m.event, Said::Stop | Said::StopFailure) {
            crate::cli_agent::queue_phone_alert(crate::cli_agent::PhoneAlert {
                pane,
                agent: m.agent.name().to_string(),
                failed: m.event == Said::StopFailure,
                text: rift_core::secrets::mask_owned(detail.clone()),
            });
        }
        let mut a = Attention::new(pane, kind, m.agent.name().to_string(), detail);
        a.agent = Some(m.agent);
        self.raise(a, event);
        if kind == AttentionKind::Request {
            self.composer_agent_waiting(pane);
        }
    }

    /// The install hint, when due ([`Self::cli_agent_hint`]); when it is
    /// next due, so an agent sitting quietly at its prompt still gets it.
    pub(super) fn tick_cli_agent_hint(&mut self, now: Instant) -> Option<Instant> {
        if !self.win.focused || !crate::cli_agent::hint_due() {
            return None;
        }
        let tab = self.win.tabs.get(self.win.active)?;
        let due = tab
            .panes
            .iter()
            .filter_map(|p| p.agent_run)
            .filter(|r| !r.plugin && r.block.is_some() && crate::cli_agent::hint(r.agent).is_some())
            .map(|r| r.since + crate::cli_agent::HINT_AFTER)
            .min()?;
        if due > now {
            return Some(due);
        }
        self.cli_agent_hint();
        None
    }

    /// Claude Code or Codex has run [`crate::cli_agent::HINT_AFTER`] in a
    /// pane on screen without a word from Rift's plugin: once ever, a toast
    /// in that pane with the install commands (Copy).
    pub(super) fn cli_agent_hint(&mut self) {
        if !self.win.focused || !crate::cli_agent::hint_due() {
            return;
        }
        let Some(tab) = self.win.tabs.get(self.win.active) else {
            return;
        };
        let found = tab.panes.iter().find_map(|p| {
            let r = p.agent_run?;
            let running = p.session.blocks.lock().unwrap().last().is_some_and(|b| {
                Some(b.id) == r.block && matches!(b.state, BlockState::Running { .. })
            });
            (running && !r.plugin && r.since.elapsed() >= crate::cli_agent::HINT_AFTER)
                .then_some((p.session.id, r.agent))
        });
        let Some((pane, agent)) = found else {
            return;
        };
        let Some((text, commands)) = crate::cli_agent::hint(agent) else {
            return;
        };
        if !self.pane_in_view(pane) {
            return;
        }
        crate::cli_agent::hint_shown();
        self.toast_as(
            crate::views::confirm::ToastKind::Info,
            text,
            Some(pane),
            Some(ToastAction::CopyCommands),
        );
        if let Some(t) = self.win.toasts.first_mut() {
            t.draft = Some(commands);
        }
    }
}
