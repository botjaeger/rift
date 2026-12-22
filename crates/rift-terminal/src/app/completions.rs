//! Completions and the ghost suggestion: the worker, its answers, accepting one.

use super::*;
use rift_core::shell_quote::syntax_scope;

/// What the completion thread completes: one editor state and the
/// histories and directory it is completed against.
#[derive(Clone)]
pub(super) struct CompletionRequest {
    generation: u64,
    pub(super) pane: PaneId,
    buffer: String,
    cursor: usize,
    /// The pane's own history (shared with its editor, not copied).
    history: Arc<Vec<String>>,
    shell_history: Arc<Vec<String>>,
    /// Rift's own command history, ranked against `cwd` (a pane without a
    /// local directory, e.g. on another machine, gets none of it).
    command_history: Arc<Vec<rift_core::command_history::Entry>>,
    /// The pane's previous command: what usually follows it ranks first.
    last_command: Option<command_history::LastCommand>,
    /// Lines the ghost text's ✕ ignored: never a history row.
    ignored: Arc<rift_core::ignored_suggestions::Ignored>,
    cwd: Option<String>,
    /// The pane shell's `$PATH` as its hooks last reported it (`rift-use`
    /// changes it); `None`: the probed shell's.
    path: Option<String>,
    /// A WSL shell's paths on this machine.
    wsl: Option<rift_core::wsl::View>,
    /// How the pane's shell reads the line.
    kind: rift_core::shell_env::ShellKind,
    /// The user's shell program, when its own completions are asked too
    /// (`shell_completions`, a local pane).
    shell: Option<String>,
    /// A pane on another machine, when its completions are asked there
    /// (`shell_completions`).
    remote: Option<RemoteCompletion>,
}

/// Where a remote pane completes: its directory there, and the `ssh`
/// command it runs (`None`: none found, so nothing is asked remotely).
#[derive(Clone)]
struct RemoteCompletion {
    cwd: String,
    target: Option<rift_core::remote_complete::Target>,
}

/// The menu row a remote pane shows when it cannot complete remotely.
const REMOTE_HINT: &str = "Remote completions need an SSH profile";

/// The slower half of a request, run on its own thread so Rift's own
/// candidates for newer requests never wait on it: the user's shell, or the
/// remote machine of an ssh pane.
struct SlowCompletion {
    req: CompletionRequest,
    /// Rift's own candidates, to merge into.
    gathered: rift_core::completion::Gathered,
    end: usize,
    source: SlowSource,
}

enum SlowSource {
    /// The shell program and what it is asked.
    Shell(String, rift_core::shell_complete::Query),
    /// The pane's ssh destination and its directory there.
    Remote(rift_core::remote_complete::Target, String),
}

impl CompletionRequest {
    pub(super) fn finish(
        &self,
        g: rift_core::completion::Gathered,
    ) -> Vec<rift_core::completion::Completion> {
        let _syntax = syntax_scope(self.kind);
        let _wsl = rift_core::wsl::scope(self.wsl.clone());
        let ranked = command_history::ranked(
            &self.command_history,
            self.last_command.as_ref(),
            &self.buffer,
            self.cwd.as_deref(),
        );
        // history lines naming a path that is not there are left out, and
        // those the ✕ ignored
        g.finish_checked_except(
            &self.buffer,
            &ranked,
            &self.history,
            &self.shell_history,
            self.cwd.as_deref(),
            &|line| self.ignored.contains(line),
        )
    }

    /// Rift's own candidates: the whole answer, or the first part while the
    /// user's shell or the remote machine is asked.
    fn run(&self) -> Answer {
        let _syntax = syntax_scope(self.kind);
        let _wsl = rift_core::wsl::scope(self.wsl.clone());
        // the whole word around the cursor is completed (zsh without
        // `complete_in_word`); `accept_completion` replaces that same span
        let end = rift_core::completion::token_end(&self.buffer, self.cursor);
        // a pane on another machine: nothing from this one (its commands)
        let g = if self.remote.is_some() {
            rift_core::completion::gather_remote(&self.buffer, end)
        } else {
            rift_core::completion::gather(
                &self.buffer,
                end,
                self.cwd.as_deref(),
                self.path.as_deref().map(std::ffi::OsStr::new),
            )
        };
        let source = if let Some(remote) = &self.remote {
            match &remote.target {
                Some(t) => SlowSource::Remote(t.clone(), remote.cwd.clone()),
                // an ssh Rift cannot find: local-only, with the hint
                None => return Answer::Done(with_remote_hint(self.finish(g))),
            }
        } else {
            let query = self
                .shell
                .as_deref()
                .zip(self.cwd.as_deref())
                .and_then(|(sh, cwd)| {
                    let kind = rift_core::shell_env::ShellKind::from_program(sh);
                    rift_core::shell_complete::query(kind, &self.buffer, end, cwd)
                        .map(|q| (sh.to_string(), q))
                });
            match query {
                Some((shell, q)) => SlowSource::Shell(shell, q),
                None => return Answer::Done(self.finish(g)),
            }
        };
        Answer::Partial(
            self.finish(g.clone()),
            Box::new(SlowCompletion {
                req: self.clone(),
                gathered: g,
                end,
                source,
            }),
        )
    }
}

/// What the fast half of a request answers.
enum Answer {
    /// Rift's own candidates are the whole answer.
    Done(Vec<rift_core::completion::Completion>),
    /// Rift's own candidates now; the rest comes from the slow half.
    Partial(Vec<rift_core::completion::Completion>, Box<SlowCompletion>),
}

impl SlowCompletion {
    /// Ask the shell or the remote machine (within its budget) and merge.
    fn run(self) -> Vec<rift_core::completion::Completion> {
        let SlowCompletion {
            req,
            mut gathered,
            end,
            source,
        } = self;
        let _syntax = syntax_scope(req.kind);
        match source {
            SlowSource::Shell(shell, q) => {
                let items = rift_core::shell_complete::complete(
                    &shell,
                    &q,
                    rift_core::shell_complete::budget(&shell),
                );
                gathered.add(&items, "shell");
                req.finish(gathered)
            }
            SlowSource::Remote(target, cwd) => {
                // no live shared connection: local-only, with the hint
                let Some(socket) = rift_core::remote_complete::control_socket(&target) else {
                    return with_remote_hint(req.finish(gathered));
                };
                rift_core::remote_complete::complete_into(
                    &mut gathered,
                    &socket,
                    &target,
                    &req.buffer,
                    end,
                    &cwd,
                    rift_core::remote_complete::BUDGET,
                );
                req.finish(gathered)
            }
        }
    }
}

/// Start the thread that runs the slow half of requests (newest first;
/// older ones still queued are dropped: their answer would be discarded).
fn spawn_slow(proxy: EventLoopProxy<UserEvent>) -> std::sync::mpsc::Sender<Box<SlowCompletion>> {
    let (tx, rx) = std::sync::mpsc::channel::<Box<SlowCompletion>>();
    let spawned = std::thread::Builder::new()
        .name("completion-shell".into())
        .spawn(move || {
            while let Ok(mut job) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    job = newer;
                }
                let generation = job.req.generation;
                let items = job.run();
                let _ = proxy.send_event(UserEvent::Completions(generation, items));
            }
        });
    if let Err(e) = spawned {
        // `tx` then fails to send and the request is answered without it
        log::warn!("completion-shell thread: {e}");
    }
    tx
}

/// `items` with the [`REMOTE_HINT`] row after the word candidates.
fn with_remote_hint(
    mut items: Vec<rift_core::completion::Completion>,
) -> Vec<rift_core::completion::Completion> {
    let at = items
        .iter()
        .position(|c| c.source == "history")
        .unwrap_or(items.len());
    items.insert(
        at,
        rift_core::completion::Completion {
            insert: String::new(),
            description: REMOTE_HINT.into(),
            source: "hint",
        },
    );
    items
}

/// Pause before starting a new completion thread after one failed.
const COMPLETION_RETRY: Duration = Duration::from_secs(5);

/// Queue of the completion thread, started on the first request. Providers
/// read the filesystem and Git, so they never run on the UI thread: when the
/// thread cannot start or has died, completion pauses for
/// `COMPLETION_RETRY` and the next request after that starts a new one.
pub(super) struct CompletionWorker<T> {
    tx: Option<std::sync::mpsc::Sender<T>>,
    retry_at: Option<Instant>,
}

impl<T> Default for CompletionWorker<T> {
    fn default() -> Self {
        CompletionWorker {
            tx: None,
            retry_at: None,
        }
    }
}

impl<T> CompletionWorker<T> {
    /// Hand `req` to the thread, starting it with `spawn` when there is
    /// none. False while paused; the caller must not answer it itself.
    pub(super) fn send(
        &mut self,
        req: T,
        now: Instant,
        spawn: impl FnOnce() -> Option<std::sync::mpsc::Sender<T>>,
    ) -> bool {
        if self.tx.is_none() {
            if self.retry_at.is_some_and(|t| now < t) {
                return false;
            }
            self.tx = spawn();
        }
        if self.tx.as_ref().is_some_and(|tx| tx.send(req).is_ok()) {
            self.retry_at = None;
            return true;
        }
        self.tx = None;
        self.retry_at = Some(now + COMPLETION_RETRY);
        false
    }
}

impl App {
    /// Recompute completions + ghost for the active editor. Providers read
    /// directories and repositories, so they run on the completion thread;
    /// the result arrives as `UserEvent::Completions`. Until then the ghost
    /// only shrinks by what was typed into it.
    pub(super) fn update_completions(&mut self) {
        // a deferred Tab / ⌃→ belonged to the editor state being replaced
        self.completion_intent = None;
        self.completion_typed = std::mem::take(&mut self.edit_typed);
        // the history menu owns its pane's line while it shows the preview;
        // another pane's focus gives that pane its typed text back, and an
        // edit that bypassed the menu (a paste, ⌘A, the palette, ⌘I) makes
        // the line the user's: the menu goes, the edit stays
        self.drop_stray_history_menu();
        if self.win.completion.history_menu.is_some() {
            let previewed = self.win.completion.history_line();
            let line = self
                .win
                .tabs
                .get(self.win.active)
                .and_then(|t| t.active())
                .map(|p| p.editor.buffer.as_str());
            if previewed.is_some() && previewed == line {
                self.completion_pending = None;
                return;
            }
            self.win.completion.close();
        }
        // the panel for the new line is not asked for yet (the menu Tab
        // opened stays asked for while it follows the edit)
        if self.win.completion.tab.is_none() {
            self.win.completion.asked = false;
        }
        // The rich-input composer is prose for a program, not a command;
        // a read-only pane cannot take a suggestion or completion.
        let Some(pane) = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .filter(|p| !p.composer.open && !p.session.read_only())
        else {
            self.completion_pending = None;
            self.win.completion.close();
            return;
        };
        let kind = pane.shell_kind();
        let _syntax = syntax_scope(kind);
        let buffer = pane.editor.buffer.clone();
        let cursor = pane.editor.cursor;
        // several carets: no completion menu or ghost (they act at one)
        if buffer.trim().is_empty() || pane.editor.has_extra() {
            self.completion_pending = None;
            self.win.completion.close();
            return;
        }
        let history = pane.editor.history.clone();
        let path = pane.command_path();
        let wsl = pane.wsl_view();
        let cwd = pane.session.local_cwd();
        let last_command = pane.history.last.clone();
        let pane_id = pane.session.id;
        let asks_shell = self.config.shell_completions;
        let shell =
            (asks_shell && cwd.is_some() && !pane.in_wsl()).then(|| self.pane_program(pane));
        // a pane on another machine completes there over the shared
        // connection of the `ssh` it runs (the newest ssh block submitted
        // from the editor; cached until the pane's blocks change)
        let remote = asks_shell
            .then(|| pane.session.remote_cwd())
            .flatten()
            .map(|cwd| {
                let target = pane.session.blocks.lock().unwrap().ssh_target();
                RemoteCompletion { cwd, target }
            });
        // another pane's menu never stays up while this one's is computed
        if self.completion_pane != Some(pane_id) {
            self.win.completion.close();
            self.win.completion_buffer.clear();
        }
        // the menu Tab opened follows the edit: its results narrowed to the
        // word, or closed once the cursor left the word or the line no
        // longer starts with what it was opened on (Warp)
        if let Some(tab) = &self.win.completion.tab {
            let start = tab.start;
            let kept = cursor >= start
                && buffer
                    .get(..cursor)
                    .is_some_and(|b| b.starts_with(tab.typed.as_str()));
            let end = rift_core::completion::token_end(&buffer, cursor);
            match buffer.get(start..end) {
                Some(word) if kept => {
                    let word = word.to_string();
                    self.win.completion.refilter(&word);
                }
                _ => self.win.completion.close_menu(),
            }
        }
        let typed = buffer
            .strip_prefix(self.win.completion_buffer.as_str())
            .filter(|_| cursor == buffer.len());
        match typed {
            Some(t) if self.win.completion.ghost.starts_with(t) => {
                self.win.completion.ghost.drain(..t.len());
            }
            _ => self.win.completion.ghost.clear(),
        }
        self.completion_gen += 1;
        let request = CompletionRequest {
            generation: self.completion_gen,
            pane: pane_id,
            buffer,
            cursor,
            history,
            shell_history: self.shell_history.clone(),
            command_history: self.command_history.snapshot(),
            last_command,
            ignored: self.ignored.snapshot(),
            cwd,
            path,
            wsl,
            kind,
            shell,
            remote,
        };
        self.completion_partial = None;
        let proxy = self.proxy.clone();
        let spawn = move || {
            let (tx, rx) = std::sync::mpsc::channel::<CompletionRequest>();
            let spawned = std::thread::Builder::new()
                .name("completion".into())
                .spawn(move || {
                    // the shell / remote half, started on first use
                    let mut slow: Option<std::sync::mpsc::Sender<Box<SlowCompletion>>> = None;
                    while let Ok(mut req) = rx.recv() {
                        // only the newest request matters
                        while let Ok(newer) = rx.try_recv() {
                            req = newer;
                        }
                        let generation = req.generation;
                        match req.run() {
                            Answer::Done(items) => {
                                let _ = proxy.send_event(UserEvent::Completions(generation, items));
                            }
                            Answer::Partial(first, rest) => {
                                let _ = proxy
                                    .send_event(UserEvent::CompletionsPartial(generation, first));
                                let tx = slow.get_or_insert_with(|| spawn_slow(proxy.clone()));
                                if let Err(e) = tx.send(rest) {
                                    // that thread died: answer with Rift's own
                                    slow = None;
                                    let items = e.0.req.finish(e.0.gathered);
                                    let _ =
                                        proxy.send_event(UserEvent::Completions(generation, items));
                                }
                            }
                        }
                    }
                });
            match spawned {
                Ok(_) => Some(tx),
                Err(e) => {
                    log::warn!("completion thread: {e}");
                    None
                }
            }
        };
        if self
            .completion_worker
            .send(request.clone(), Instant::now(), spawn)
        {
            self.completion_pending = Some(request);
        } else {
            // completion is paused; editing is not
            self.completion_pending = None;
            self.win.completion.close();
        }
    }

    /// The active pane's shell reads the command line, for as long as the
    /// returned guard lives.
    pub(super) fn pane_syntax(&self) -> rift_core::shell_quote::SyntaxScope {
        syntax_scope(
            self.win
                .tabs
                .get(self.win.active)
                .and_then(|t| t.active())
                .map_or(rift_core::shell_env::ShellKind::Bash, |p| p.shell_kind()),
        )
    }

    /// Keys that read the menu or ghost (Tab, ⌃→) must see the answer to
    /// the current editor state. Providers never run on this thread, so
    /// while that answer is in flight the key is remembered and applied
    /// when it arrives; true when deferred.
    fn defer_completion_key(&mut self, intent: CompletionIntent) -> bool {
        if self.completion_pending.is_none() {
            return false;
        }
        self.completion_intent = Some(intent);
        true
    }

    /// Whether the active editor still holds exactly what `request` asked about.
    pub(super) fn editing(&self, request: &CompletionRequest) -> bool {
        self.win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .is_some_and(|p| {
                p.session.id == request.pane
                    && !p.session.read_only()
                    && p.editor.cursor == request.cursor
                    && p.editor.buffer == request.buffer
            })
    }

    /// A completion answer from the worker: applied only when it answers
    /// the latest request and the editor has not changed since.
    pub(super) fn on_completions(
        &mut self,
        generation: u64,
        items: Vec<rift_core::completion::Completion>,
    ) {
        if self
            .completion_pending
            .as_ref()
            .is_none_or(|r| r.generation != generation)
        {
            return; // superseded by a newer request
        }
        let Some(request) = self.completion_pending.take() else {
            return;
        };
        let intent = self.completion_intent.take();
        let partial_shown = self.completion_partial == Some(generation);
        self.completion_partial = None;
        if !self.editing(&request) {
            return;
        }
        // the row picked in Rift's own list stays picked
        let picked = (partial_shown && self.win.completion.selected > 0)
            .then(|| {
                self.win
                    .completion
                    .items
                    .get(self.win.completion.selected)
                    .cloned()
            })
            .flatten();
        self.completion_pane = Some(request.pane);
        self.apply_completions(&request.buffer, request.cursor, items);
        if let Some(i) = picked.and_then(|p| self.win.completion.items.iter().position(|c| *c == p))
        {
            self.win.completion.selected = i;
        }
        match intent {
            Some(CompletionIntent::Tab) => self.open_completions(),
            Some(CompletionIntent::AcceptGhostWord) => self.accept_ghost_word(),
            None => {}
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Rift's own answer while the shell or remote machine is still asked:
    /// shown at once; a deferred Tab waits for the full answer.
    pub(super) fn on_partial_completions(
        &mut self,
        generation: u64,
        items: Vec<rift_core::completion::Completion>,
    ) {
        let Some(request) = self
            .completion_pending
            .as_ref()
            .filter(|r| r.generation == generation)
            .cloned()
        else {
            return;
        };
        if !self.editing(&request) {
            return;
        }
        self.completion_partial = Some(generation);
        self.completion_pane = Some(request.pane);
        self.apply_completions(&request.buffer, request.cursor, items);
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    fn apply_completions(
        &mut self,
        buffer: &str,
        cursor: usize,
        items: Vec<rift_core::completion::Completion>,
    ) {
        // the history menu owns the line while it is open
        if self.win.completion.history_menu.is_some() {
            return;
        }
        let _syntax = self.pane_syntax();
        self.win.completion_buffer = buffer.to_string();
        self.win.completion_cursor = cursor;
        // the history pane owns the line while it is open
        if self.win.history.open {
            self.win.completion.close();
            return;
        }
        // the menu lists the word candidates; the history lines drive the
        // ghost text only
        let (words, history): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|c| c.source != "history");
        // the whole word around the cursor is what a candidate replaces
        let (start, _) = rift_core::completion::current_token(buffer, cursor);
        let end = rift_core::completion::token_end(buffer, cursor);
        let word = buffer.get(start..end).unwrap_or_default().to_string();
        // the remote hint is a note that rides along real candidates: alone
        // it is no candidate
        let words = if words.iter().any(|c| c.source != "hint") {
            words
        } else {
            Vec::new()
        };
        // ghost: best history match remainder, else the rest of the first
        // candidate going on from the word as typed; never a line the ✕
        // ignored (the whole line, exactly: Warp)
        let ignored = self.ignored.snapshot();
        let mut ghost = history
            .iter()
            .filter(|c| !ignored.contains(&c.insert))
            .find_map(|c| c.insert.strip_prefix(buffer))
            .map(str::to_string)
            .unwrap_or_default();
        if ghost.is_empty()
            && cursor == buffer.len()
            && let Some(c) = words.iter().find(|c| {
                c.source != "hint"
                    && c.insert.len() > word.len()
                    && c.insert.starts_with(&word)
                    && !ignored.contains(&format!("{buffer}{}", &c.insert[word.len()..]))
            })
        {
            ghost = c.insert[word.len()..].to_string();
        }
        if !self.config.autosuggestions {
            ghost.clear();
        }
        self.win.completion.token = word.clone();
        self.win.completion.cands = words;
        // the menu Tab opened keeps its own results (typing filters them),
        // and no ghost text shows beside it (Warp)
        if self.win.completion.tab.is_some() {
            self.win.completion.ghost.clear();
            return;
        }
        self.win.completion.ghost = ghost;
        // as you type (`completions_open_while_typing`): the menu opens on a
        // typed edit with the cursor at the end of a line of two characters
        // or more, and follows every edit while it is open
        let as_you_type = self.config.completions_open_while_typing
            && (self.completion_typed || self.win.completion.open)
            && cursor == buffer.len()
            && buffer.chars().count() >= 2;
        if as_you_type {
            let asked = self.win.completion.asked;
            let rows = CompletionUi::rows_for(&self.win.completion.cands, &word);
            self.win.completion.show(rows);
            // a ↓ into Rift's own answer still counts once the full one lands
            self.win.completion.asked = asked && self.win.completion.open;
        } else {
            self.win.completion.close_menu();
        }
    }

    /// ⌃→: accept one word of the ghost suggestion.
    pub(super) fn accept_ghost_word(&mut self) {
        if self.defer_completion_key(CompletionIntent::AcceptGhostWord) {
            return;
        }
        if self.win.completion.ghost.is_empty() {
            return;
        }
        let ghost = self.win.completion.ghost.clone();
        let word = &ghost[..rift_core::editing::ghost_word(&ghost)];
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            pane.editor.end();
            pane.editor.insert(word);
            self.win.completion.ghost.drain(..word.len());
        }
        self.update_completions();
    }

    /// Tab in the command editor: the menu's Tab when it is open; else one
    /// word or path part of the ghost text where `tab_behavior =
    /// "autosuggestion"` (→ takes the whole of it); else (and with no ghost
    /// text) the completions (Warp).
    pub(super) fn tab_key(&mut self) {
        if self.win.completion.open && self.win.completion.history_menu.is_none() {
            self.menu_tab();
            return;
        }
        if self.config.tab_behavior == rift_core::TabBehavior::Autosuggestion
            && self.accept_ghost(GhostPart::Segment)
        {
            return;
        }
        // a selection keeps Tab as it was: the ghost text goes on the end
        let ghost = self.win.completion.ghost.clone();
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
            && !pane.composer.open
            && !pane.editor.has_extra()
            && pane.editor.selection().is_some()
        {
            if !ghost.is_empty() {
                pane.editor.end();
                pane.editor.insert(&ghost);
                self.win.completion.close();
                self.update_completions();
            }
            return;
        }
        self.open_completions();
    }

    /// The span of the word the menu completes on the active command
    /// line: from where the menu Tab opened says it starts (else the word
    /// at the cursor) to the word's end.
    pub(super) fn menu_span(&self) -> Option<(usize, usize)> {
        let _syntax = self.pane_syntax();
        let p = self.win.tabs.get(self.win.active)?.active()?;
        let (buffer, cursor) = (&p.editor.buffer, p.editor.cursor);
        let start = match &self.win.completion.tab {
            Some(t) => t.start,
            None => rift_core::completion::current_token(buffer, cursor).0,
        };
        let end = rift_core::completion::token_end(buffer, cursor);
        (start <= end && buffer.is_char_boundary(start)).then_some((start, end))
    }

    /// Put `text` in place of `start..end` on the active command line,
    /// followed by a space where Warp adds one (`space`:
    /// [`rift_core::completion::space_after`]), then close the menu and
    /// complete the new line.
    fn insert_completion(&mut self, start: usize, end: usize, text: &str, space: bool) {
        if let Some(id) = self.active_pane_id()
            && self.refuse_read_only(id)
        {
            return;
        }
        let _syntax = self.pane_syntax();
        let as_you_type = self.config.completions_open_while_typing;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return;
        };
        let at_end = end == pane.editor.buffer.len();
        let mut text = text.to_string();
        if space && rift_core::completion::space_after(&text, at_end, as_you_type) {
            text.push(' ');
        }
        // through the single mutation point: makes the completion undoable
        pane.editor.replace_range(start..end, &text);
        self.win.completion.close_menu();
        self.update_completions();
    }

    /// ⏎ or a click: the selected row replaces the word (a hint row, a
    /// note, only closes the menu).
    pub(super) fn accept_selected(&mut self) {
        let Some(item) = self
            .win
            .completion
            .items
            .get(self.win.completion.selected)
            .cloned()
        else {
            return;
        };
        if item.source == "hint" {
            self.win.completion.close_menu();
            return;
        }
        let Some((start, end)) = self.menu_span() else {
            return;
        };
        self.insert_completion(start, end, &item.insert, true);
    }

    /// Tab (or ⌃Space) with the menu closed (Warp): the word at the cursor
    /// is completed from its candidates. One is inserted (no menu); several
    /// insert their common prefix and open the menu; else the menu opens,
    /// the first row selected. Only on a line with text and one caret
    /// without a selection.
    pub(super) fn open_completions(&mut self) {
        let _syntax = self.pane_syntax();
        let Some(pane) = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .filter(|p| !p.composer.open)
        else {
            return;
        };
        let ed = &pane.editor;
        if ed.buffer.trim_start().is_empty() || ed.has_extra() || ed.selection().is_some() {
            return;
        }
        let (buffer, cursor, id) = (ed.buffer.clone(), ed.cursor, pane.session.id);
        // the candidates must answer this line and cursor
        if self.completion_pending.is_none()
            && (self.win.completion_buffer != buffer
                || self.win.completion_cursor != cursor
                || self.completion_pane != Some(id))
        {
            self.update_completions();
        }
        if self.defer_completion_key(CompletionIntent::Tab) {
            return;
        }
        // nothing could be asked (completion paused)
        if self.win.completion_buffer != buffer || self.win.completion_cursor != cursor {
            return;
        }
        let (start, _) = rift_core::completion::current_token(&buffer, cursor);
        let end = rift_core::completion::token_end(&buffer, cursor);
        let Some(word) = buffer.get(start..end).map(str::to_string) else {
            return;
        };
        let cands = self.win.completion.cands.clone();
        use rift_core::completion::TabAction;
        match rift_core::completion::tab_action(&cands, &word) {
            TabAction::Nothing => {}
            TabAction::Insert(i) => self.insert_completion(start, end, &cands[i].insert, true),
            TabAction::CommonPrefix(prefix) => {
                if let Some(pane) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                {
                    pane.editor.replace_range(start..end, &prefix);
                }
                self.open_completion_menu(start, buffer[..cursor].to_string(), cands, &prefix);
                // the ghost for the new line; the menu narrows to the prefix
                self.update_completions();
            }
            TabAction::Open => {
                self.open_completion_menu(start, buffer[..cursor].to_string(), cands, &word)
            }
        }
    }

    /// Open the menu Tab asked for on `all`'s rows for `word` (starting at
    /// `start`; `typed`: the line up to the cursor it was asked on).
    fn open_completion_menu(
        &mut self,
        start: usize,
        typed: String,
        all: Vec<rift_core::completion::Completion>,
        word: &str,
    ) {
        let ui = &mut self.win.completion;
        ui.show(CompletionUi::rows_for(&all, word));
        if !ui.open {
            return;
        }
        ui.tab = Some(crate::views::completion::TabMenu { start, typed, all });
        ui.token = word.to_string();
        ui.asked = true;
        // no ghost text beside the menu (Warp)
        ui.ghost.clear();
    }

    /// Tab with the menu open (Warp): the rows matching as typed complete
    /// their common prefix when it is longer than the word (the menu closes
    /// when one such row is left), else the next row is selected.
    fn menu_tab(&mut self) {
        let Some((start, end)) = self.menu_span() else {
            return;
        };
        let Some(word) = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .and_then(|p| p.editor.buffer.get(start..end))
            .map(str::to_string)
        else {
            return;
        };
        match rift_core::completion::menu_tab(&self.win.completion.typed_rows(), &word) {
            Some((prefix, close)) => {
                if let Some(pane) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                {
                    pane.editor.replace_range(start..end, &prefix);
                }
                if close {
                    self.win.completion.close_menu();
                }
                self.update_completions();
            }
            None => self.win.completion.select_next(),
        }
    }

    /// Accept `part` of the ghost text when the one caret stands at the end
    /// of the command line (in vim's Normal mode: on its last character),
    /// without a selection. The rest of a partial accept stays the ghost.
    /// `true` when something was accepted.
    pub(super) fn accept_ghost(&mut self, part: GhostPart) -> bool {
        if self.win.completion.ghost.is_empty() {
            return false;
        }
        if let Some(id) = self.active_pane_id()
            && self.refuse_read_only(id)
        {
            return false;
        }
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
            .filter(|p| !p.composer.open)
        else {
            return false;
        };
        let ed = &mut pane.editor;
        // outside Insert no completion runs: the rest of the ghost stays
        let normal = ed
            .vim_mode()
            .is_some_and(|m| m != crate::vim::VimMode::Insert);
        if !ed.ghost_at_end() || ed.has_extra() || ed.selection().is_some() {
            return false;
        }
        let ghost = self.win.completion.ghost.clone();
        let take = match part {
            GhostPart::All => ghost.len(),
            GhostPart::Word => rift_core::editing::ghost_word(&ghost),
            GhostPart::Segment => rift_core::editing::ghost_segment(&ghost),
            GhostPart::Subword => match rift_core::editing::subword_right(&ghost, 0) {
                0 => ghost.len(),
                n => n,
            },
        };
        let text = &ghost[..take];
        ed.anchor = None;
        ed.cursor = ed.buffer.len();
        ed.insert(text);
        // what went in leaves the ghost: neither the next frame nor a key
        // before the answer for the new line takes it again
        self.win.completion.ghost.drain(..take);
        if normal {
            // Normal mode rests on the last character
            ed.cursor = crate::state::grapheme_prev(&ed.buffer, ed.buffer.len());
            // no completion runs outside Insert: the rest stays as it is
            let buffer = ed.buffer.clone();
            self.win.completion_buffer = buffer;
            self.win.completion.close_menu();
        } else {
            self.win.completion.close_menu();
            // the rest stays the ghost until the answer for the new line
            self.update_completions();
        }
        self.blink_epoch = Instant::now();
        true
    }

    /// Command corrections (local, no AI): after a failed command, offer in
    /// the empty editor what its output points to (`rift_core::corrections`:
    /// git's upstream push or suggestion, a `cd` typo, `chmod +x`, `sudo`),
    /// else the closest known command for an unknown command word.
    pub(super) fn check_correction(&mut self, pane: PaneId) {
        let enabled = self.config.command_corrections;
        let env = self.shell_env.clone();
        let Some((_, tab)) = self.find_tab_of_pane(pane) else {
            return;
        };
        let Some(p) = tab.pane_mut(pane) else { return };
        let newest = p
            .session
            .blocks
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|b| matches!(b.state, BlockState::Done { .. }))
            .map(|b| {
                let cwd = b.cwd.clone().filter(|_| !b.cwd_remote);
                (b.id, b.command.clone(), b.exit_code(), cwd)
            });
        let Some((id, cmd, exit, cwd)) = newest else {
            return;
        };
        if p.correction_checked == Some(id) {
            return;
        }
        p.correction_checked = Some(id);
        p.correction = None;
        if !enabled || exit == Some(0) || exit.is_none() || cmd.contains('\n') {
            return;
        }
        // the blocks lock is released: the output read takes it again
        let output = terminal::block_output_tail(&p.session, id)
            .map(|(text, _)| text)
            .unwrap_or_default();
        let failed = rift_core::corrections::Failed {
            command: &cmd,
            exit: exit.unwrap_or(1),
            output: &output,
            cwd: cwd.as_deref().map(std::path::Path::new),
        };
        if let Some(fix) = rift_core::corrections::correct(&failed)
            && fix != cmd
        {
            p.correction = Some(fix);
            return;
        }
        if let Some(env) = env
            // Windows mixes shells whose commands differ
            && (!cfg!(windows) || env.shell() == p.shell_kind())
            && let Some(fix) = env.suggest_correction(&cmd)
            && fix != cmd
        {
            p.correction = Some(fix);
        }
    }

    /// `complete` from the remote gateway: the providers read the
    /// filesystem and Git, so they run on a thread of their own, which
    /// answers the request.
    pub(super) fn complete_remote(&mut self, p: crate::control::Pending) {
        use crate::control::{Request, Response};
        let Request::Complete { pane, line, cursor } = p.request else {
            return;
        };
        let shell = self.shell_history.clone();
        let Some(pn) = self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) else {
            let _ = p.reply.send(Response::error("no such pane"));
            return;
        };
        if !line.is_char_boundary(cursor) {
            let _ = p.reply.send(Response::error("cursor inside a character"));
            return;
        }
        let unix = |t: std::time::SystemTime| {
            t.duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs())
        };
        let blocks: Vec<(String, Option<u64>)> = pn
            .session
            .blocks
            .lock()
            .unwrap()
            .iter()
            .filter(|b| !b.command.trim().is_empty())
            .map(|b| (b.command.clone(), b.finished_at.and_then(unix)))
            .collect();
        let editor: Vec<String> = pn
            .editor
            .history
            .iter()
            .rev()
            .take(200)
            .rev()
            .cloned()
            .collect();
        let kind = pn.shell_kind();
        let cwd = pn.session.local_cwd();
        // the pane's own $PATH (`rift-use`, a venv), as the desktop menu uses;
        // a pane on another machine gets none (an empty one): this machine's
        // commands are not there
        let path = if pn.session.remote_cwd().is_some() {
            Some(String::new())
        } else {
            pn.command_path()
        };
        let wsl = pn.wsl_view();
        let reply = p.reply;
        let ignored = self.ignored.snapshot();
        let spawned = std::thread::Builder::new()
            .name("remote-complete".into())
            .spawn(move || {
                let _syntax = syntax_scope(kind);
                let _wsl = rift_core::wsl::scope(wsl);
                let mut page = crate::remote::complete_page(
                    &line,
                    cursor,
                    &blocks,
                    &editor,
                    &shell,
                    cwd.as_deref(),
                    path.as_deref().map(std::ffi::OsStr::new),
                );
                crate::remote::without_ignored(&mut page, &ignored);
                let _ = reply.send(Response {
                    ok: true,
                    pane: Some(pane),
                    complete: Some(page),
                    ..Default::default()
                });
            });
        if let Err(e) = spawned {
            log::warn!("remote completion thread: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_worker_pauses_after_failed_start() {
        let mut w = CompletionWorker::<u32>::default();
        let t0 = Instant::now();
        let mut spawns = 0;
        assert!(!w.send(1, t0, || {
            spawns += 1;
            None
        }));
        // paused: no new start, nothing queued
        assert!(!w.send(2, t0 + Duration::from_secs(1), || panic!("respawned")));
        assert!(w.tx.is_none());
        // after the back-off a working start takes the newest request only
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(w.send(3, t0 + COMPLETION_RETRY, || {
            spawns += 1;
            Some(tx)
        }));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [3]);
        assert_eq!(spawns, 2);
        assert!(w.retry_at.is_none());
    }

    #[test]
    fn completion_worker_recovers_from_a_dead_thread() {
        let mut w = CompletionWorker::<u32>::default();
        let t0 = Instant::now();
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(w.send(1, t0, || Some(tx)));
        drop(rx); // the thread died (its receiver is gone)
        assert!(!w.send(2, t0, || panic!("a live sender needs no start")));
        assert!(!w.send(3, t0 + Duration::from_secs(1), || panic!("respawned")));
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(w.send(4, t0 + COMPLETION_RETRY, || Some(tx)));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [4]);
    }
}
