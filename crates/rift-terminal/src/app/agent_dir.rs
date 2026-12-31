//! The folder a coding agent works in. An agent can move to another one
//! while it runs (Claude Code enters a git worktree); the shell under it
//! stays where it was, so the folder is read from the agent's process.

use super::*;
use rift_pty::ShellRef;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};

/// A pane whose agent is asked about.
pub(super) struct Ask {
    pane: PaneId,
    /// The command the agent runs in (`state::agent_block`).
    block: u64,
    shell: ShellRef,
    /// The shell's own folder.
    cwd: Option<String>,
    /// The answer the pane has now.
    known: Option<String>,
}

/// Reads the folders on a thread of its own: a durable shell's process id
/// is a question to the session service.
pub(super) struct AgentDirWorker(Sender<Ask>);

impl AgentDirWorker {
    pub(super) fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let (tx, rx) = channel::<Ask>();
        let spawned = std::thread::Builder::new()
            .name("agent-dir".into())
            .spawn(move || {
                while let Ok(ask) = rx.recv() {
                    let dir = agent_dir(ask.shell, ask.cwd.as_deref());
                    // only news wakes the app: this runs every few seconds
                    if dir != ask.known {
                        let _ = proxy.send_event(UserEvent::AgentDir(ask.pane, ask.block, dir));
                    }
                }
            });
        if let Err(e) = spawned {
            log::warn!("agent folder thread: {e}");
        }
        AgentDirWorker(tx)
    }

    pub(super) fn request(&self, ask: Ask) {
        let _ = self.0.send(ask);
    }
}

/// What to ask about `p`: nothing without an agent, nor where its folder is
/// not one of this machine's (ssh, WSL).
pub(super) fn ask(p: &PaneState) -> Option<Ask> {
    if p.exited.is_some() || p.in_wsl() || p.session.remote_cwd().is_some() {
        return None;
    }
    let block = crate::state::agent_block(&p.session)?;
    Some(Ask {
        pane: p.session.id,
        block,
        shell: p.session.shell_ref(),
        cwd: p.session.local_cwd(),
        known: (p.agent_dir.as_ref())
            .filter(|(b, _)| *b == block)
            .map(|(_, dir)| dir.clone()),
    })
}

/// The folder of the program in the foreground of `shell`, when it is
/// another one than the shell's `cwd`.
fn agent_dir(shell: ShellRef, cwd: Option<&str>) -> Option<String> {
    let dir = rift_core::sys::process_dir(rift_pty::session::foreground_pid(shell.pid()?)?)?;
    elsewhere(&dir, cwd)
}

/// `dir` when it exists and is not `cwd` by another name: the system tells
/// a process's folder without the links the shell came through.
fn elsewhere(dir: &Path, cwd: Option<&str>) -> Option<String> {
    let real = dir.canonicalize().ok().filter(|d| d.is_dir())?;
    let same = cwd.is_some_and(|c| Path::new(c).canonicalize().is_ok_and(|c| c == real));
    (!same).then(|| dir.to_str().map(str::to_string)).flatten()
}

impl App {
    /// The agent in `pane` moved, or came back to the shell's folder: what
    /// reads the pane's repository follows.
    pub(super) fn on_agent_dir(&mut self, pane: PaneId, block: u64, dir: Option<String>) {
        let Some((_, tab)) = self.find_tab_of_pane(pane) else {
            return;
        };
        let Some(p) = tab.pane_mut(pane) else {
            return;
        };
        p.agent_dir = dir.map(|d| (block, d));
        self.request_git();
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_existing_folder_counts() {
        let root = std::env::temp_dir().join(format!("rift-agent-dir-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let text = |p: &Path| p.to_str().unwrap().to_string();
        assert_eq!(elsewhere(&b, Some(&text(&a))), Some(text(&b)));
        assert_eq!(elsewhere(&a, Some(&text(&a))), None);
        // the shell's folder is not known, or gone
        assert_eq!(elsewhere(&b, None), Some(text(&b)));
        assert_eq!(
            elsewhere(&b, Some(&text(&root.join("gone")))),
            Some(text(&b))
        );
        // a worktree removed under the agent
        assert_eq!(elsewhere(&root.join("gone"), Some(&text(&a))), None);
        #[cfg(unix)]
        {
            let link = root.join("link");
            std::os::unix::fs::symlink(&a, &link).unwrap();
            assert_eq!(elsewhere(&a, Some(&text(&link))), None);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
