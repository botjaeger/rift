//! Tabs and panes starting, splitting, closing, saved and restored.

use super::*;

/// The pane's screen shows a character other than blanks (its shell has
/// printed something a person can read, not only escape sequences), at or
/// below row `from`.
pub(crate) fn screen_has_text(session: &rift_pty::Session, from: usize) -> bool {
    use rift_pty::alacritty_terminal::grid::Dimensions;
    use rift_pty::alacritty_terminal::index::{Column, Line};
    let term = session.term.lock();
    let grid = term.grid();
    (from as i32..grid.screen_lines() as i32).any(|l| {
        let row = &grid[Line(l)];
        (0..grid.columns()).any(|c| !matches!(row[Column(c)].c, ' ' | '\0'))
    })
}

/// What ⇧⌘T brings back of a closed tab: its directory (a local one), the
/// user's name and colour for it, its pin and group, and its place in the
/// strip. The shell starts fresh.
#[derive(Debug, Clone)]
pub(super) struct ClosedTab {
    pub(super) cwd: Option<std::path::PathBuf>,
    pub(super) title: Option<String>,
    pub(super) color: Option<rift_core::tab_color::TabColor>,
    pub(super) pinned: bool,
    pub(super) group: Option<u64>,
    pub(super) index: usize,
}

/// Stamp a submission from the app onto the prompt block — unless one is
/// already waiting for the shell to start it: a line typed ahead of that
/// must not relabel it, and is read back from the screen when it starts.
pub(super) fn stamp_submit(
    pane: &PaneState,
    cwd: Option<String>,
    branch: Option<String>,
    cmd: &str,
) {
    let session = &pane.session;
    let mut blocks = session.blocks.lock().unwrap();
    if !blocks.submit_pending() {
        let remote = session
            .cwd_remote
            .load(std::sync::atomic::Ordering::Relaxed);
        if pane.shell_kind() == rift_core::shell_env::ShellKind::Cmd {
            blocks.stamp_submit_lines(cwd, remote, branch, cmd);
        } else {
            blocks.stamp_submit(cwd, remote, branch, cmd);
        }
    }
}

impl WindowState {
    /// The window's frame for the session file: a minimised one's from before.
    pub(super) fn frame_to_save(&self) -> Option<rift_core::session_state::SavedWindow> {
        let w = self.window.as_deref()?;
        if !cfg!(windows) || w.is_minimized() != Some(true) {
            self.normal_frame.set(App::window_frame(w));
        }
        self.normal_frame.get()
    }
}

impl App {
    pub(super) fn spawn_session(
        &mut self,
        cols: usize,
        rows: usize,
        cwd: Option<std::path::PathBuf>,
    ) -> Session {
        let id = self.next_pane;
        self.next_pane += 1;
        // the pane's profile: program, arguments, environment, and its
        // directory when the caller named none
        let (launch, identity, program, launch_error) = self.take_launch();
        // no usable directory (a launch-config pane without one, a remote
        // tab reopened, a restored pane without cwd, a removed folder): the
        // profile's, else the configured start directory, never the app
        // process's own cwd
        let cwd = cwd
            .filter(|d| d.is_dir())
            .or_else(|| launch.cwd.clone().filter(|d| d.is_dir()))
            .or_else(|| self.config.start_dir(None));
        self.spawned = Some((id, identity, program.clone()));
        // durable sessions: reattach a restored shell, else start one in
        // the session service (off this thread: a failure comes back as
        // `UserEvent::PtyServiceFailed`, see `on_service_failed`)
        let attach = self.next_attach.take();
        let durable = self.config.durable_sessions && self.durable_allowed;
        let service = durable.then_some(match attach {
            Some(id) => rift_pty::ServiceTarget::Attach(id),
            None => rift_pty::ServiceTarget::Spawn,
        });
        // a reattached shell replays its own output; no transcript on top
        let replay = self
            .next_replay
            .take()
            .filter(|_| self.config.save_transcripts && attach.is_none())
            .and_then(|id| rift_core::transcript::load(&id))
            .map(|t| (t.replay_bytes(), t.meta()));
        // a path that could not refuse (restore, a link, a window's first
        // tab) runs the global shell instead: never silently. A reattach
        // keeps whatever shell it had.
        if let Some(e) = launch_error.filter(|_| attach.is_none()) {
            self.toast_error(format!("{e}; this pane runs {program} instead"));
        }
        self.start_session(
            id,
            GridSize { cols, rows },
            cwd,
            service,
            replay,
            (&program, &launch),
        )
    }

    /// A pane's durable shell did not start: a fresh one in the service when
    /// a reattach found its shell gone, else a local shell in its place
    /// (with the input typed meanwhile). A stalled service keeps the rest of
    /// this run local, so later panes do not wait it out too. The pane keeps
    /// its profile: the same program, arguments and environment.
    pub(super) fn on_service_failed(&mut self, pane: PaneId, failure: rift_pty::ServiceFailure) {
        log::warn!("session service: {}", failure.error);
        if failure.stalled {
            self.durable_allowed = false;
        }
        let Some((size, transcript, late, launch, program)) =
            self.win.tabs.iter().find_map(|t| t.pane(pane)).map(|p| {
                (
                    p.session.size(),
                    p.transcript_id.clone(),
                    p.session.take_held_input(),
                    p.launch.clone(),
                    self.pane_program(p),
                )
            })
        else {
            return;
        };
        // a profile that no longer resolves: the global shell, never
        // silently (as `spawn_session` says it)
        let (resolved, program) = match self.resolve_launch(&launch) {
            Ok(r) => (r, program),
            Err(e) => {
                let global =
                    rift_core::shell_integration::resolve_shell(self.config.shell.as_deref());
                self.toast_error(format!("{e}; this pane runs {global} instead"));
                (Default::default(), global)
            }
        };
        let service = (failure.attach
            && !failure.stalled
            && self.config.durable_sessions
            && self.durable_allowed)
            .then_some(rift_pty::ServiceTarget::Spawn);
        let replay = (self.config.save_transcripts && !failure.attach)
            .then(|| rift_core::transcript::load(&transcript))
            .flatten()
            .map(|t| (t.replay_bytes(), t.meta()));
        let session = self.start_session(
            pane,
            size,
            failure.cwd,
            service,
            replay,
            (&program, &resolved),
        );
        if service.is_none() {
            let lost = match failure.dropped {
                0 => String::new(),
                n => format!("; {n} bytes typed meanwhile did not fit and were dropped"),
            };
            self.toast_error(format!(
                "Session service unavailable ({}); this shell is local{lost}",
                failure.error
            ));
        }
        session.write(&failure.held);
        session.write(&late);
        if let Some(p) = self.win.tabs.iter_mut().find_map(|t| t.pane_mut(pane)) {
            p.session = session;
            p.boot = Default::default();
            // another shell: another history session
            p.history = Default::default();
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Start pane `id`'s shell: in the session service (`service`), else
    /// local. `launch` is the program and the profile's arguments and
    /// environment.
    pub(super) fn start_session(
        &mut self,
        id: PaneId,
        size: GridSize,
        cwd: Option<std::path::PathBuf>,
        service: Option<rift_pty::ServiceTarget>,
        replay: Option<rift_pty::Replay>,
        launch: (&str, &rift_core::profiles::Resolved),
    ) -> Session {
        let proxy = self.proxy.clone();
        let observer: rift_pty::Observer = Arc::new(move |pane, event| {
            let _ = match event {
                SessionEvent::Wakeup => proxy.send_event(UserEvent::PtyWakeup(pane)),
                SessionEvent::Title(t) => proxy.send_event(UserEvent::PtyTitle(pane, t)),
                SessionEvent::ResetTitle => {
                    proxy.send_event(UserEvent::PtyTitle(pane, String::new()))
                }
                SessionEvent::Clipboard(text) => {
                    proxy.send_event(UserEvent::PtyClipboard(pane, text))
                }
                SessionEvent::ClipboardLoad(reply) => {
                    proxy.send_event(UserEvent::PtyClipboardLoad(pane, reply))
                }
                SessionEvent::ColorRequest(index, reply) => {
                    proxy.send_event(UserEvent::PtyColorRequest(pane, index, reply))
                }
                SessionEvent::WindowOp(params) => {
                    proxy.send_event(UserEvent::PtyWindowOp(pane, params))
                }
                SessionEvent::Exit => proxy.send_event(UserEvent::PtyExit(pane)),
                SessionEvent::AltScreen => proxy.send_event(UserEvent::PtyAltScreen(pane)),
                SessionEvent::Bell => proxy.send_event(UserEvent::PtyBell(pane)),
                SessionEvent::Notify { title, body } => {
                    proxy.send_event(UserEvent::PtyNotify(pane, title, body))
                }
                SessionEvent::AgentView { part, block } => {
                    if let Some(v) = crate::agent_views::views() {
                        v.part(pane, block, part);
                    }
                    Ok(())
                }
                SessionEvent::Notice(message) => proxy.send_event(UserEvent::PtyNotice(message)),
                SessionEvent::ServiceFailed(failure) => {
                    proxy.send_event(UserEvent::PtyServiceFailed(pane, failure))
                }
                SessionEvent::ServiceReady => proxy.send_event(UserEvent::PtyServiceReady(pane)),
            };
        });
        let (program, launch) = launch;
        let (cell_size, scrollback) = (self.cell_px(), self.config.scrollback_lines());
        let shell = Some(program.to_string());
        let clipboard = rift_pty::ClipboardAccess::from_config(&self.config.clipboard_access);
        let ambiguous_wide = self.config.ambiguous_width == rift_core::AmbiguousWidth::Wide;
        // RIFT_PANE_ID / RIFT_PANE_URL (the session service renames a
        // durable shell by its session)
        let mut env = launch.env.clone();
        env.extend(
            rift_core::uri::PaneRef::Local {
                run: rift_core::uri::run_token().into(),
                pane: id,
            }
            .env(),
        );
        // a shell reattached after an update restart: the scrollback its
        // window kept, beyond what the service retained
        let kept = match service {
            Some(rift_pty::ServiceTarget::Attach(shell)) => rift_pty::kept::take(shell),
            _ => None,
        };
        let opts = |service, replay, kept| SpawnOptions {
            id,
            size,
            cell_size,
            shell: shell.clone(),
            args: launch.args.clone(),
            working_directory: cwd.clone(),
            env: env.clone(),
            scrollback,
            observer: observer.clone(),
            replay,
            service,
            kept,
            clipboard,
            ambiguous_wide,
        };
        let session = match Session::spawn(opts(service, replay.clone(), kept)) {
            Ok(s) => s,
            Err(e) if service.is_some() => {
                log::warn!("session service: {e}");
                let s = Session::spawn(opts(None, replay, None)).expect("spawn shell");
                self.toast_error(format!(
                    "Session service unavailable ({e}); this shell is local"
                ));
                s
            }
            Err(e) => panic!("spawn shell: {e}"),
        };
        crate::remote_stream::register(id, session.stream_source());
        session
    }

    /// Transcript of `pane`'s finished blocks (restored ones included, so a
    /// history survives several relaunches, within the bounds — unless the
    /// saved transcripts were cleared since they were restored).
    fn pane_transcript(&self, pane: &PaneState) -> rift_core::transcript::Transcript {
        use rift_core::transcript::{SavedBlock, Transcript};
        let cleared = self.transcripts_cleared.contains(&pane.session.id);
        // snapshot first: block_output_text takes the blocks lock itself
        let snapshot = pane.session.blocks.lock().unwrap().snapshot();
        let blocks: Vec<SavedBlock> = snapshot
            .into_iter()
            .filter(|b| !(cleared && b.restored))
            // a background job's output is not a command to replay
            .filter(|b| !b.background)
            .filter_map(|b| match b.state {
                rift_core::BlockState::Done { exit, duration } => Some(SavedBlock {
                    // saved masked while `mask_secrets` is on
                    output: rift_core::secrets::mask_owned(
                        terminal::block_output_text(&pane.session, b.id).unwrap_or_default(),
                    ),
                    command: rift_core::secrets::mask_owned(b.command),
                    exit,
                    duration_ms: duration.as_millis() as u64,
                    cwd: b.cwd,
                    cwd_remote: b.cwd_remote,
                    finished: b
                        .finished_at
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs()),
                    branch: b.branch,
                    host: b.host,
                }),
                _ => None,
            })
            .collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        Transcript::bounded(blocks, now)
    }

    /// Write `pane`'s transcript when a block finished since the last write.
    pub(super) fn save_transcript_if_changed(&mut self, pane_id: PaneId) {
        if !self.config.save_transcripts || !self.persist_session {
            return;
        }
        let Some(pane) = self
            .win
            .tabs
            .iter()
            .flat_map(|t| &t.panes)
            .find(|p| p.session.id == pane_id)
        else {
            return;
        };
        let newest = pane
            .session
            .blocks
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|b| matches!(b.state, rift_core::BlockState::Done { .. }))
            .map(|b| b.id);
        let Some(newest) = newest else { return };
        if self.transcript_saved.get(&pane_id) == Some(&newest) {
            return;
        }
        let id = pane.transcript_id.clone();
        let t = self.pane_transcript(pane);
        rift_core::transcript::save(&id, &t);
        self.transcript_saved.insert(pane_id, newest);
    }

    /// Palette "Clear saved block transcripts": delete every file.
    pub(super) fn clear_transcripts(&mut self) {
        let n = rift_core::transcript::remove_except(&[]);
        self.transcript_saved.clear();
        let open: Vec<PaneId> = self.all_panes().map(|p| p.session.id).collect();
        self.transcripts_cleared.extend(open);
        self.toast_done(format!(
            "Deleted {n} saved transcript{}",
            if n == 1 { "" } else { "s" }
        ));
    }

    /// A tab of the default profile (`spawn_profile_tab`).
    pub(super) fn spawn_tab(&mut self) {
        let dir = self.start_dir();
        self.spawn_profile_tab(None, dir);
    }

    /// ⌘T and the + button: the default profile (refused with a toast when
    /// it cannot open).
    pub(super) fn spawn_new_tab(&mut self) {
        self.open_profile(None, crate::views::palette::ProfileOpen::Tab);
    }

    /// A tab at `cwd` where `new_tab_placement` puts it (other paths —
    /// restores, launch configs, ctl — always append).
    pub(super) fn spawn_new_tab_at(&mut self, cwd: Option<std::path::PathBuf>) {
        // the tab the user is on: the Settings tab sits after every shell tab
        let from = if self.win.settings.open && self.win.settings.tab {
            self.win.tabs.len().saturating_sub(1)
        } else {
            self.win.active
        };
        self.spawn_tab_at(cwd);
        let last = self.win.tabs.len() - 1;
        let to = from + 1;
        if self.config.new_tab_placement == rift_core::NewTabPlacement::AfterCurrent && to < last {
            let tab = self.win.tabs.remove(last);
            self.win.tabs.insert(to, tab);
            self.win.active = to;
            self.save_session();
        }
        // opened from a grouped tab: it joins that group
        if from < self.win.tabs.len() && from != self.win.active {
            self.join_group_of(from, self.win.active);
            self.save_session();
        }
    }

    /// Probe the user's shell for aliases/functions off the UI thread.
    pub(super) fn load_shell_env(&self) {
        let proxy = self.proxy.clone();
        let shell = rift_core::shell_integration::resolve_shell(self.config.shell.as_deref());
        std::thread::Builder::new()
            .name("shell-env".into())
            .spawn(move || {
                let env = rift_core::shell_env::ShellEnv::load(&shell);
                let _ = proxy.send_event(UserEvent::ShellEnvLoaded(Arc::new(env)));
            })
            .ok();
    }

    pub(super) fn spawn_tab_at(&mut self, cwd: Option<std::path::PathBuf>) {
        self.win.settings.open = false;
        let (lw, lh) = self.logical_size();
        // a new tab opens without side panels (`TabPanels::default`): its
        // shell starts at the width it keeps, not the current tab's
        let lw = lw - self.rail_w();
        let pad = self.config.paddings(false);
        let cols =
            ((lw - pad.left - pad.right - terminal::BLOCK_INDENT) / self.cell_w).max(2.0) as usize;
        let rows = ((lh - self.bar_h() - pad.top - EDITOR_H) / self.line_h).max(2.0) as usize;
        let session = self.spawn_session(cols, rows, cwd);
        self.win.tabs.push(TabState::new(self.new_pane(session)));
        self.win.active = self.win.tabs.len() - 1;
        self.sync_tab_panels();
        self.save_session();
    }

    /// Persist tabs: split layouts, cwds, custom titles, colors (atomic;
    /// called on every structural change).
    pub(super) fn save_session(&self) {
        if !self.persist_session {
            return;
        }
        self.save_session_file();
        if self.config.save_transcripts {
            let mut keep = Vec::new();
            for p in self.all_panes() {
                rift_core::transcript::save(&p.transcript_id, &self.pane_transcript(p));
                keep.push(p.transcript_id.clone());
            }
            // closed panes' transcripts go with them
            rift_core::transcript::remove_except(&keep);
        }
    }

    /// The session file alone (layout, counted time), without transcripts.
    pub(super) fn save_session_file(&self) {
        if self.persist_session {
            rift_core::session_state::save(&self.saved_session());
        }
    }

    /// After a quit: the session file keeps only the first window's frame,
    /// so the next launch opens one window with one new tab where it was;
    /// saved transcripts go with the tabs.
    pub(super) fn save_fresh_session(&self) {
        if !self.persist_session {
            return;
        }
        let mut fresh = self.saved_session();
        fresh.tabs.clear();
        fresh.active = 0;
        fresh.other_windows.clear();
        // its tabs went with the quit: so does the name they had
        fresh.window_name = None;
        rift_core::session_state::save(&fresh);
        rift_core::transcript::remove_except(&[]);
    }

    /// Every window's tabs, layouts and frame, as the session file stores
    /// them.
    pub(super) fn saved_session(&self) -> rift_core::session_state::SavedSession {
        rift_core::session_state::SavedSession::of_windows(self.saved_windows())
    }

    /// One window's tabs, layouts and frame, as the session file stores
    /// them.
    pub(super) fn saved_window(
        &self,
        win: &WindowState,
    ) -> rift_core::session_state::SavedWindowTabs {
        use rift_core::session_state::{SavedLayout, SavedTab, SavedWindowTabs};
        fn pane_cwd(p: &PaneState) -> Option<String> {
            p.session
                .cwd
                .lock()
                .unwrap()
                .clone()
                .or_else(|| p.last_git_cwd.clone())
        }
        // transcript ids are only recorded (and files only written) while
        // `save_transcripts` is on
        let transcripts = self.config.save_transcripts;
        fn layout(tab: &TabState, node: &crate::pane::PaneNode, transcripts: bool) -> SavedLayout {
            node.to_saved(&mut |id| SavedLayout::Pane {
                cwd: tab.pane(id).and_then(pane_cwd),
                focused: id == tab.active_pane,
                transcript: tab
                    .pane(id)
                    .filter(|_| transcripts)
                    .map(|p| p.transcript_id.clone()),
                service: tab.pane(id).and_then(|p| p.session.service_id()),
                launch: tab.pane(id).map(|p| p.launch.clone()).unwrap_or_default(),
                read_only: tab.pane(id).is_some_and(|p| p.session.read_only()),
            })
        }
        let (groups, tab_groups) = Self::saved_groups(win);
        let tabs = win
            .tabs
            .iter()
            .zip(tab_groups)
            .map(|(t, group)| SavedTab {
                cwd: t.active().and_then(pane_cwd),
                title: t.custom_title.clone(),
                color: t.color.map(|c| c.to_config()),
                layout: t
                    .is_split()
                    .then(|| layout(t, &t.root.without_viewer(), transcripts)),
                transcript: (transcripts && !t.is_split())
                    .then(|| t.active().map(|p| p.transcript_id.clone()))
                    .flatten(),
                service: (!t.is_split())
                    .then(|| t.active().and_then(|p| p.session.service_id()))
                    .flatten(),
                started: t.started.and_then(|s| {
                    s.duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_secs())
                }),
                counted: Some(t.clock.total(Instant::now()).as_secs()).filter(|s| *s > 0),
                launch: (!t.is_split())
                    .then(|| t.active().map(|p| p.launch.clone()))
                    .flatten()
                    .unwrap_or_default(),
                pinned: t.pinned,
                group,
                read_only: !t.is_split() && t.active().is_some_and(|p| p.session.read_only()),
            })
            .collect();
        SavedWindowTabs {
            tabs,
            active: win.active,
            window: win.frame_to_save(),
            groups,
            name: win.name.clone(),
        }
    }

    /// A window's frame in logical px (for session restore).
    fn window_frame(w: &Window) -> Option<rift_core::session_state::SavedWindow> {
        let scale = w.scale_factor();
        let pos = w.outer_position().ok()?.to_logical::<f64>(scale);
        let size = w.inner_size().to_logical::<f64>(scale);
        Some(rift_core::session_state::SavedWindow {
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
            maximized: w.is_maximized(),
            fullscreen: w.fullscreen().is_some(),
        })
    }

    /// Reopen a saved tab: its split tree, pane cwds, title and color.
    pub(super) fn restore_tab(&mut self, saved: &rift_core::session_state::SavedTab) {
        use rift_core::session_state::SavedLayout;
        fn first_cwd(l: &SavedLayout) -> Option<std::path::PathBuf> {
            match l {
                SavedLayout::Pane { cwd, .. } => cwd.clone().map(std::path::PathBuf::from),
                SavedLayout::Split { first, .. } => first_cwd(first),
            }
            .filter(|p| p.is_dir())
        }
        let top_cwd = saved.layout.as_ref().and_then(first_cwd).or_else(|| {
            saved
                .cwd
                .clone()
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_dir())
        });
        let transcript = match &saved.layout {
            Some(l) => l.first_transcript().map(str::to_string),
            None => saved.transcript.clone(),
        };
        self.next_replay = transcript.clone();
        let service = match &saved.layout {
            Some(l) => l.first_service(),
            None => saved.service,
        };
        self.next_attach = service;
        self.next_launch = Some(match &saved.layout {
            Some(l) => l.first_launch(),
            None => saved.launch.clone(),
        });
        self.spawn_tab_at(top_cwd);
        let root = self.win.tabs[self.win.active].active_pane;
        // the Elapsed clock belongs to the shell: it survives only a
        // reattach to the same live shell, and restarts with a new one
        let reattached = service.is_some()
            && self.win.tabs[self.win.active]
                .pane(root)
                .is_some_and(|p| p.session.service_id() == service);
        if let Some(id) = transcript
            && let Some(p) = self.win.tabs[self.win.active].pane_mut(root)
        {
            p.transcript_id = id;
        }
        if let Some(layout) = &saved.layout {
            let mut focus = None;
            self.build_saved(layout, root, &mut focus);
            let tab = &mut self.win.tabs[self.win.active];
            // splitting makes each new pane active: the saved focus is
            // applied once the whole tree exists
            if let Some(id) = focus {
                tab.active_pane = id;
            }
            // the weights; layouts saved as a binary tree flatten here
            tab.root.apply_saved(layout);
            if !tab.panes.iter().any(|p| p.session.id == tab.active_pane) {
                tab.active_pane = root;
            }
        }
        if saved.read_only
            && let Some(p) = self.win.tabs[self.win.active].pane(root)
        {
            p.session.set_read_only(true);
        }
        let tab = &mut self.win.tabs[self.win.active];
        tab.custom_title = saved.title.clone().filter(|t| !t.is_empty());
        tab.started = saved
            .started
            .filter(|_| reattached)
            .map(|s| std::time::UNIX_EPOCH + Duration::from_secs(s));
        // counted time is kept across restarts: the closed time is not
        // counted, and a command still running counts again from reattach
        tab.clock = rift_core::tab_clock::TabClock::from_secs(saved.counted.unwrap_or(0));
        tab.color = saved
            .color
            .as_deref()
            .and_then(rift_core::tab_color::TabColor::parse);
    }

    /// "Save current layout as launch configuration" (Warp Tab Configs): every
    /// tab's split tree + pane cwds as a Warp Tab Config TOML file (one per tab).
    pub(super) fn save_current_layout(&mut self) {
        use rift_core::launch::{LaunchConfig, LaunchLayout, LaunchTab};
        fn layout(tab: &TabState, node: &crate::pane::PaneNode) -> LaunchLayout {
            match node {
                crate::pane::PaneNode::Leaf(id) => LaunchLayout::Pane {
                    cwd: tab
                        .pane(*id)
                        .and_then(|p| p.session.local_cwd())
                        .map(std::path::PathBuf::from),
                    commands: Vec::new(),
                    focused: *id == tab.active_pane && tab.is_split(),
                    launch: tab.pane(*id).map(|p| p.launch.clone()).unwrap_or_default(),
                },
                crate::pane::PaneNode::Split { axis, children } => {
                    let vertical = *axis == Axis::Horizontal;
                    // flatten same-direction chains the way Warp nests them
                    let mut panes = Vec::new();
                    for (_, child) in children {
                        match layout(tab, child) {
                            LaunchLayout::Split {
                                vertical: v,
                                panes: inner,
                            } if v == vertical => panes.extend(inner),
                            other => panes.push(other),
                        }
                    }
                    LaunchLayout::split(vertical, panes)
                }
            }
        }
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let cfg = LaunchConfig {
            name: format!("Layout {}", utc_stamp(secs)),
            tabs: self
                .win
                .tabs
                .iter()
                .map(|t| LaunchTab {
                    title: t.custom_title.clone(),
                    color: t.color.map(|c| c.to_config()),
                    layout: layout(t, &t.root.without_viewer()),
                })
                .collect(),
            active_tab: self.win.active,
        };
        match rift_core::launch::save(&cfg) {
            Ok(paths) => {
                self.launch_configs = rift_core::launch::load_all();
                let shown = paths
                    .first()
                    .map(|p| editor::shorten_home(&p.to_string_lossy()))
                    .unwrap_or_default();
                let more = if paths.len() > 1 {
                    format!(" (+{} more)", paths.len() - 1)
                } else {
                    String::new()
                };
                self.toast_done(format!("Saved launch configuration to {shown}{more}"));
            }
            Err(e) => self.toast_error(format!("Could not save launch configuration: {e}")),
        }
    }

    /// Realize a saved pane tree inside the region held by `pane`.
    fn build_saved(
        &mut self,
        layout: &rift_core::session_state::SavedLayout,
        pane: PaneId,
        focus: &mut Option<PaneId>,
    ) {
        use rift_core::session_state::{SavedAxis, SavedLayout};
        match layout {
            SavedLayout::Pane {
                focused, read_only, ..
            } => {
                if *focused && focus.is_none() {
                    *focus = Some(pane);
                }
                if *read_only
                    && let Some(p) = self
                        .win
                        .tabs
                        .get(self.win.active)
                        .and_then(|t| t.pane(pane))
                {
                    p.session.set_read_only(true);
                }
            }
            SavedLayout::Split {
                axis,
                first,
                second,
                ..
            } => {
                fn leaf_cwd(l: &SavedLayout) -> Option<std::path::PathBuf> {
                    match l {
                        SavedLayout::Pane { cwd, .. } => cwd.clone().map(std::path::PathBuf::from),
                        SavedLayout::Split { first, .. } => leaf_cwd(first),
                    }
                    .filter(|p| p.is_dir())
                }
                let axis = match axis {
                    SavedAxis::Horizontal => Axis::Horizontal,
                    SavedAxis::Vertical => Axis::Vertical,
                };
                let transcript = second.first_transcript().map(str::to_string);
                self.next_replay = transcript.clone();
                self.next_attach = second.first_service();
                self.next_launch = Some(second.first_launch());
                let new_id = self.split_pane(pane, axis, leaf_cwd(second));
                if let Some(id) = transcript
                    && let Some(p) = self
                        .win
                        .tabs
                        .get_mut(self.win.active)
                        .and_then(|t| t.pane_mut(new_id))
                {
                    p.transcript_id = id;
                }
                self.build_saved(first, pane, focus);
                self.build_saved(second, new_id, focus);
            }
        }
    }

    /// ⌘D / ⇧⌘D: split with the default profile (refused with a toast when
    /// it cannot open).
    pub(super) fn split_active(&mut self, axis: Axis) {
        use crate::views::palette::ProfileOpen;
        if self.win.tabs.is_empty() {
            return;
        }
        let how = if axis == Axis::Horizontal {
            ProfileOpen::SplitRight
        } else {
            ProfileOpen::SplitDown
        };
        self.open_profile(None, how);
    }

    pub(super) fn split_active_at(&mut self, axis: Axis, dir: Option<std::path::PathBuf>) {
        if self.win.tabs.is_empty() {
            self.next_launch = None;
            return;
        }
        let session = self.spawn_session(60, 20, dir); // resized on next layout
        let new_id = session.id;
        let pane = self.new_pane(session);
        let tab = &mut self.win.tabs[self.win.active];
        tab.zoomed = None;
        let target = tab.active_pane;
        if tab.root.split(target, new_id, axis) {
            tab.panes.push(pane);
            tab.active_pane = new_id;
        }
        self.save_session();
    }

    pub(super) fn close_pane(&mut self, pane: PaneId, event_loop: &ActiveEventLoop) {
        let Some(tab_idx) = self
            .win
            .tabs
            .iter()
            .position(|t| t.panes.iter().any(|p| p.session.id == pane))
        else {
            return;
        };
        // an open composer's draft is offered, never sent anywhere
        self.end_composer(pane, true);
        self.ai_login_closed(pane);
        // closing a pane ends its shell even when the session service owns it
        // (declared first, so it is let go last: after the pane below)
        let mut _grid = FreeLater(None);
        if let Some(p) = self.win.tabs[tab_idx].pane(pane) {
            p.session.terminate();
            _grid.0 = Some(p.session.term.clone());
        }
        let tab = &mut self.win.tabs[tab_idx];
        if tab.panes.len() <= 1 {
            // remember the cwd for ⇧⌘T: a local one only (a remote tab's
            // path does not exist here)
            let cwd = tab
                .active()
                .and_then(|p| p.session.local_cwd().or_else(|| p.last_git_cwd.clone()));
            self.win.closed_tabs.push(ClosedTab {
                cwd: cwd.map(std::path::PathBuf::from),
                title: tab.custom_title.clone(),
                color: tab.color,
                pinned: tab.pinned,
                group: tab.group,
                index: tab_idx,
            });
            if self.win.closed_tabs.len() > 10 {
                self.win.closed_tabs.remove(0);
            }
            self.win.tabs.remove(tab_idx);
            // a rename or a drag in progress names its tab by its place
            self.win.rename =
                self.win.rename.take().and_then(|(i, name)| {
                    (i != tab_idx).then(|| (i - usize::from(i > tab_idx), name))
                });
            self.win.tab_drag = None;
            if self.win.tabs.is_empty() {
                // another window stays open: only this one closes
                if self.close_whole_window(event_loop) {
                    return;
                }
                // the drop-down window's shells end with the app (it is not
                // saved, so nothing would reattach them)
                for p in self.all_panes() {
                    p.session.terminate();
                }
                self.save_session();
                self.exit_app(event_loop);
                return;
            }
            if self.win.active > tab_idx {
                self.win.active -= 1;
            } else if self.win.active >= self.win.tabs.len() {
                self.win.active = self.win.tabs.len() - 1;
            }
            // a group left without tabs goes
            self.arrange_tabs();
            self.save_session();
            return;
        }
        tab.zoomed = None;
        tab.root.remove(pane);
        tab.panes.retain(|p| p.session.id != pane);
        if tab.active_pane == pane {
            // the first remaining shell (the viewer leaf is not one)
            tab.active_pane = tab
                .root
                .leaves()
                .into_iter()
                .find(|id| *id != VIEWER_PANE)
                .unwrap_or(tab.panes[0].session.id);
        }
        self.save_session();
    }

    /// New tab titled `title` that runs `command` at its first prompt (a
    /// normal block: ssh prompts and output stay visible and interactive).
    pub(super) fn open_tab_running(
        &mut self,
        title: &str,
        command: impl FnOnce(&PaneState) -> Option<String>,
    ) {
        self.spawn_tab_at(None);
        if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
            tab.custom_title = Some(title.to_string());
            let pane = tab.active_pane;
            match tab.active().and_then(command) {
                Some(c) => {
                    self.pending_commands.insert(pane, vec![c]);
                }
                None => self.toast_error("This shell can't take the command".into()),
            }
        }
        self.save_session();
    }

    /// Directory for a new tab/pane per `working_directory`.
    pub(super) fn start_dir(&self) -> Option<std::path::PathBuf> {
        let previous = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .and_then(|p| p.session.local_cwd());
        self.config.start_dir(previous.as_deref())
    }

    /// Open every tab/split of a launch configuration and queue its commands.
    pub(super) fn apply_launch_config(&mut self, cfg: &rift_core::launch::LaunchConfig) {
        // a pane whose profile or shell cannot open: nothing opens
        if let Err(e) = self.check_launch_config(cfg) {
            self.toast_error(format!("Launch configuration {}: {e}", cfg.name));
            return;
        }
        let first_new = self.win.tabs.len();
        for tab in &cfg.tabs {
            let (cwd, _) = Self::first_leaf(&tab.layout);
            self.next_launch = Some(profiles::first_leaf_launch(&tab.layout));
            self.spawn_tab_at(cwd.filter(|p| p.is_dir()));
            let root_pane = self.win.tabs[self.win.active].active_pane;
            if let Some(title) = &tab.title {
                self.win.tabs[self.win.active].custom_title = Some(title.clone());
            }
            // Warp's black/white have no Rift tab color; those stay unset.
            if let Some(color) = &tab.color {
                self.win.tabs[self.win.active].color = rift_core::tab_color::TabColor::parse(color);
            }
            let mut focus = None;
            self.build_layout(&tab.layout, root_pane, &mut focus);
            // Splitting makes the new pane active, so the focused pane is
            // applied once the whole tree exists.
            if let Some(id) = focus {
                self.win.tabs[self.win.active].active_pane = id;
            }
        }
        self.win.active = (first_new + cfg.active_tab).min(self.win.tabs.len().saturating_sub(1));
        self.save_session();
    }

    /// cwd + commands of the first (top-left) pane of a layout.
    fn first_leaf(
        layout: &rift_core::launch::LaunchLayout,
    ) -> (Option<std::path::PathBuf>, Vec<String>) {
        use rift_core::launch::LaunchLayout;
        match layout {
            LaunchLayout::Pane { cwd, commands, .. } => (cwd.clone(), commands.clone()),
            LaunchLayout::Split { panes, .. } => panes
                .first()
                .map(Self::first_leaf)
                .unwrap_or((None, Vec::new())),
        }
    }

    /// Realize `layout` inside the region currently held by `pane`.
    fn build_layout(
        &mut self,
        layout: &rift_core::launch::LaunchLayout,
        pane: PaneId,
        focus: &mut Option<PaneId>,
    ) {
        use rift_core::launch::LaunchLayout;
        match layout {
            LaunchLayout::Pane {
                commands, focused, ..
            } => {
                if !commands.is_empty() {
                    self.pending_commands.insert(pane, commands.clone());
                }
                if *focused && focus.is_none() {
                    *focus = Some(pane);
                }
            }
            LaunchLayout::Split { vertical, panes } => {
                let axis = if *vertical {
                    Axis::Horizontal // side by side
                } else {
                    Axis::Vertical
                };
                // pane holds panes[0]; each further child splits off the previous one
                let mut ids = vec![pane];
                let mut prev = pane;
                for child in panes.iter().skip(1) {
                    let (cwd, _) = Self::first_leaf(child);
                    self.next_launch = Some(profiles::first_leaf_launch(child));
                    let new_id = self.split_pane(prev, axis, cwd.filter(|p| p.is_dir()));
                    ids.push(new_id);
                    prev = new_id;
                }
                for (child, id) in panes.iter().zip(ids) {
                    self.build_layout(child, id, focus);
                }
            }
        }
    }

    /// Split `target` along `axis`, spawning the new pane at `cwd`.
    pub(super) fn split_pane(
        &mut self,
        target: PaneId,
        axis: Axis,
        cwd: Option<std::path::PathBuf>,
    ) -> PaneId {
        let session = self.spawn_session(60, 20, cwd); // resized on next layout
        let new_id = session.id;
        let pane = self.new_pane(session);
        let tab = &mut self.win.tabs[self.win.active];
        tab.zoomed = None;
        if tab.root.split(target, new_id, axis) {
            tab.panes.push(pane);
            tab.active_pane = new_id;
        }
        new_id
    }

    /// Send a launch configuration's queued commands once the pane's shell
    /// shows its first prompt.
    pub(super) fn flush_pending_commands(&mut self, pane: PaneId) {
        if !self.pending_commands.contains_key(&pane) {
            self.flush_phone_command(pane);
            return;
        }
        let ready = self
            .find_tab_of_pane(pane)
            .and_then(|(_, tab)| tab.pane(pane))
            .is_some_and(|p| {
                p.session
                    .saw_output
                    .load(std::sync::atomic::Ordering::Acquire)
                    && matches!(
                        p.session.blocks.lock().unwrap().last().map(|b| &b.state),
                        Some(BlockState::Prompt)
                    )
            });
        if !ready {
            return;
        }
        let Some(cmds) = self.pending_commands.remove(&pane) else {
            return;
        };
        for cmd in cmds {
            self.submit_to(pane, &cmd);
        }
    }
}
