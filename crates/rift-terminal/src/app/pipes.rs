//! A block's output piped into a command, and new worktrees.

use super::*;

/// Write block output for "Send block output to a command" to a private
/// (0600) file under the data dir; files older than a day are swept first.
fn write_pipe_file(text: &str) -> Option<std::path::PathBuf> {
    use std::io::Write as _;
    let dir = rift_core::shell_integration::data_dir()?.join("pipe");
    std::fs::create_dir_all(&dir).ok()?;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > Duration::from_secs(86_400));
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let path = dir.join(format!("output-{}-{nanos}.txt", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&path).ok()?;
    f.write_all(text.as_bytes()).ok()?;
    Some(path)
}

/// `YYYY-MM-DD HH:MM` (UTC) for `secs` since the epoch (no date crate).
pub(super) fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

impl App {
    /// Show the block output → command modal for the selected block (or
    /// the newest finished one).
    pub(super) fn open_pipe(&mut self) {
        let Some(id) = self.active_pane_id() else {
            return;
        };
        if !self.pipe_target_ready(id) {
            return;
        }
        let Some(pane) = self.win.tabs.get(self.win.active).and_then(|t| t.active()) else {
            return;
        };
        let block = pane.selected_block.or_else(|| {
            pane.session
                .blocks
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|b| b.output_range().is_some())
                .map(|b| b.id)
        });
        let Some(block) = block else {
            self.toast("No block output to send".into());
            return;
        };
        let output = terminal::block_output_text(&pane.session, block).unwrap_or_default();
        self.win.pipe_target = Some((pane.session.id, block, output));
        self.open_palette(crate::views::palette::PaletteMode::PipeOutput);
    }

    /// "New worktree tab…": ask for the branch in the palette's text input,
    /// prefilled with the first free `wt-<n>`. A remote pane has no local
    /// repository to add to.
    pub(super) fn open_new_worktree(&mut self) {
        let cwd = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .and_then(|p| p.session.local_cwd());
        let Some(cwd) = cwd.map(std::path::PathBuf::from) else {
            self.toast_error("New worktree tab: this pane has no local directory".into());
            return;
        };
        let main = rift_core::git::main_checkout(&cwd);
        let suggestion = rift_core::git::suggest_worktree_branch(&cwd).unwrap_or_default();
        self.win.worktree_from = Some((cwd, main));
        self.open_palette(crate::views::palette::PaletteMode::NewWorktree);
        // selected: the first key typed replaces it
        self.win.palette.query_selected = !suggestion.is_empty();
        self.win.palette.query = suggestion;
        self.refresh_palette();
    }

    /// Add the typed branch's worktree off the UI thread (git checks the
    /// files out); `UserEvent::WorktreeAdded` opens its tab or toasts git's
    /// message.
    pub(super) fn create_worktree(&mut self) {
        let branch = self.win.palette.query.trim().to_string();
        let Some((cwd, _)) = self.win.worktree_from.take() else {
            return;
        };
        let proxy = self.proxy.clone();
        let asker = self.win_id();
        let launch = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .filter(|p| p.in_wsl())
            .map(|p| p.launch.clone());
        let spawned = std::thread::Builder::new()
            .name("worktree-add".into())
            .spawn(move || {
                let result = rift_core::git::add_worktree(&cwd, &branch);
                let _ = proxy.send_event(UserEvent::WorktreeAdded(asker, launch, result));
            });
        if let Err(e) = spawned {
            self.toast_error(format!("New worktree tab: {e}"));
        }
    }

    /// Run the pipe modal's command with the block output as its stdin.
    pub(super) fn run_pipe(&mut self) {
        let command = self.win.palette.query.trim().to_string();
        let Some((pane, _, output)) = self.win.pipe_target.take() else {
            return;
        };
        if command.is_empty() {
            return;
        }
        // The pane may have closed, started a program or become read-only
        // while the command prompt was open. Refuse before writing output.
        if !self.pipe_target_ready(pane) {
            return;
        }
        let Some(file) = write_pipe_file(&output) else {
            self.toast_error("Could not write the output to a temporary file".into());
            return;
        };
        // the pane's own shell reads the line (fish has its own syntax)
        let program = self
            .win
            .tabs
            .iter()
            .find_map(|t| t.pane(pane))
            .map(|p| (self.pane_program(p), p.shell_path(&file)));
        let (program, file) = program.unwrap_or_else(|| {
            let global = rift_core::shell_integration::resolve_shell(self.config.shell.as_deref());
            (global, file)
        });
        match palette::pipe_command(&command, &file.to_string_lossy(), &program) {
            Some(line) => self.submit_to(pane, &line),
            None => self.toast_error("The shell cannot read the output's temporary file".into()),
        }
    }

    /// Pipe input lives on this computer, so only a local writable prompt
    /// can consume it; never type its shell wrapper into a running program.
    fn pipe_target_ready(&mut self, pane: PaneId) -> bool {
        let Some(p) = self.win.tabs.iter().find_map(|t| t.pane(pane)) else {
            self.toast_error("The pane closed: nothing ran".into());
            return false;
        };
        if !Self::editor_visible(p) {
            self.toast("Wait for the shell prompt before sending block output".into());
            return false;
        }
        if p.session.remote_cwd().is_some() {
            self.toast("Sending block output requires a local shell prompt".into());
            return false;
        }
        !self.refuse_read_only(pane)
    }
}
