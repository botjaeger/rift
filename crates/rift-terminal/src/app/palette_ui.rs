//! The command palette: its rows, its keys, running a row.

use super::*;

impl App {
    /// Same list (and order) `SwitchTheme(i)` indexes: builtins, then user
    /// themes — the palette used to list builtins only.
    fn theme_names() -> Vec<String> {
        rift_core::theme::available_themes()
    }

    pub(super) fn refresh_palette(&mut self) {
        use crate::views::palette::PaletteMode;
        let pane_history = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .map(|p| (*p.editor.history).clone())
            .unwrap_or_default();
        let (items, recent) = match self.win.palette.mode {
            PaletteMode::Commands => {
                let launches: Vec<String> =
                    self.launch_configs.iter().map(|l| l.name.clone()).collect();
                let mut items = palette::base_items(&Self::theme_names(), &launches, &self.keymap);
                items.extend(palette::ssh_items(&self.ssh_profiles));
                // "New tab: <name>" shows ⌃⇧N as the ⌄ menu's row does
                let mut profile_rows = palette::profile_items(&self.profiles());
                let tab_rows = profile_rows.iter_mut().filter(|r| {
                    matches!(
                        r.action,
                        PaletteAction::Profile(palette::ProfileOpen::Tab, _)
                    )
                });
                for (row, action) in tab_rows.zip(crate::views::context_menu::PROFILE_ACTIONS) {
                    row.shortcut = self
                        .keymap
                        .preferred(action)
                        .map(|b| b.chips())
                        .unwrap_or_default();
                }
                items.extend(profile_rows);
                items.extend(palette::user_action_items(
                    &self.config.actions,
                    &self.keymap,
                ));
                items.extend(self.detached_items());
                (items, pane_history)
            }
            PaletteMode::History => {
                let mut all = (*self.shell_history).clone();
                all.extend(pane_history);
                (palette::history_items(&all), Vec::new())
            }
            PaletteMode::Sessions => (self.session_items(), Vec::new()),
            PaletteMode::ReviewBase => (self.review_base_items(), Vec::new()),
            PaletteMode::SendTarget => (self.send_target_items(), Vec::new()),
            PaletteMode::TabMemory => (self.tab_memory_items(), Vec::new()),
            PaletteMode::SavePath => {
                // where a relative path goes (the dialog checks its folder)
                self.win.palette.save_dir = self
                    .win
                    .tabs
                    .get(self.win.active)
                    .and_then(|t| t.active())
                    .and_then(|p| p.session.local_cwd())
                    .map(std::path::PathBuf::from);
                self.win.palette.new_file = self.win.new_file_dir.is_some();
                if let Some(dir) = &self.win.new_file_dir {
                    self.win.palette.dialog = Some((
                        "New file".into(),
                        format!(
                            "Create an empty file in {}.",
                            editor::shorten_home(&dir.to_string_lossy())
                        ),
                    ));
                }
                let what = self.win.save_target.as_ref().map_or("", |t| t.0.as_str());
                self.win.palette_results = match &self.win.new_file_dir {
                    // the explorer's "New file…"
                    Some(dir) => palette::new_file_items(
                        explorer_menu::new_file_path(&self.win.palette.query, dir)
                            .as_deref()
                            .map_err(|e| *e),
                    ),
                    None => palette::save_items(&self.win.palette.query, what),
                };
                self.win.palette.selected = 0;
                return;
            }
            PaletteMode::Themes => {
                self.win.palette_results = self.theme_picker_items();
                let last = self.win.palette_results.len().saturating_sub(1);
                self.win.palette.selected = self.win.palette.selected.min(last);
                return;
            }
            PaletteMode::TabColor => {
                self.win.palette_results = palette::tab_color_items(&self.win.palette.query);
                self.win.palette.selected = 0;
                return;
            }
            PaletteMode::PipeOutput => {
                let output = self
                    .win
                    .pipe_target
                    .as_ref()
                    .map(|t| t.2.as_str())
                    .unwrap_or_default();
                self.win.palette_results = palette::pipe_items(&self.win.palette.query, output);
                self.win.palette.selected = 0;
                return;
            }
            PaletteMode::NewWorktree => {
                let main = self.win.worktree_from.as_ref().and_then(|f| f.1.as_deref());
                self.win.palette_results = palette::worktree_items(&self.win.palette.query, main);
                self.win.palette.selected = 0;
                return;
            }
            PaletteMode::RenameWindow => {
                self.win.palette_results = palette::rename_window_items(&self.win.palette.query);
                self.win.palette.selected = 0;
                return;
            }
        };
        self.win.palette_results = palette::rank(&items, &recent, &self.win.palette.query);
        if self.win.palette.selected >= self.win.palette_results.len() {
            self.win.palette.selected = self.win.palette_results.len().saturating_sub(1);
        }
    }

    /// Session switcher rows: every tab, every pane, and the newest
    /// finished blocks of this window (titles carry what fuzzy search
    /// should match: names, directories, running jobs, commands).
    fn session_items(&self) -> Vec<palette::Item> {
        use palette::{Item, PaletteAction, Section};
        let mut items = Vec::new();
        let row = |title: String, id: String, section: Section, action: PaletteAction| Item {
            title,
            id,
            shortcut: Vec::new(),
            section,
            action,
            mono_title: false,
        };
        // named as the strip names them (`project1 · 2`)
        let titles = self.tab_titles();
        for (ti, tab) in self.win.tabs.iter().enumerate() {
            let panes = if tab.is_split() { tab.panes.len() } else { 1 };
            let title = titles
                .get(ti)
                .cloned()
                .unwrap_or_else(|| tab.display_title());
            items.push(row(
                format!("{title} — tab {}", ti + 1),
                if ti == self.win.active {
                    "current".into()
                } else if panes > 1 {
                    format!("{panes} panes")
                } else {
                    String::new()
                },
                Section::Tabs,
                PaletteAction::FocusTab(ti),
            ));
        }
        for (ti, tab) in self.win.tabs.iter().enumerate() {
            if !tab.is_split() {
                continue;
            }
            for p in &tab.panes {
                let cwd = p
                    .session
                    .cwd
                    .lock()
                    .unwrap()
                    .as_deref()
                    .map(editor::shorten_home)
                    .unwrap_or_default();
                let job = p
                    .session
                    .has_foreground_job()
                    .then(|| p.session.foreground_job_name())
                    .flatten();
                let title = match job {
                    Some(j) => format!("{cwd} — {j}"),
                    None => cwd,
                };
                items.push(row(
                    title,
                    format!("tab {}", ti + 1),
                    Section::Panes,
                    PaletteAction::FocusPane(ti, p.session.id),
                ));
            }
        }
        let mut blocks = Vec::new();
        for (ti, tab) in self.win.tabs.iter().enumerate() {
            for p in &tab.panes {
                for b in p.session.blocks.lock().unwrap().snapshot() {
                    if let rift_core::BlockState::Done { exit, .. } = b.state
                        && !b.command.trim().is_empty()
                    {
                        blocks.push((b.id, ti, p.session.id, b.command, exit, b.cwd));
                    }
                }
            }
        }
        // tabs of this process's other windows (tab indices count across
        // windows, as the control API's do)
        let here = self.window_index();
        let mut first = 0;
        for (wi, w) in self.windows_in_order().into_iter().enumerate() {
            if wi != here {
                for (ti, t) in w.tabs.iter().enumerate() {
                    let cwd = t
                        .active()
                        .and_then(|p| p.session.cwd.lock().unwrap().clone())
                        .map(|c| editor::shorten_home(&c))
                        .unwrap_or_default();
                    let window = if w.dropdown.is_some() {
                        "hotkey window".to_string()
                    } else {
                        format!("window {}", wi + 1)
                    };
                    items.push(row(
                        format!("{} — {window}", t.display_title()),
                        cwd,
                        Section::Tabs,
                        PaletteAction::FocusWindow(std::process::id(), first + ti, t.active_pane),
                    ));
                }
            }
            first += w.tabs.len();
        }
        // tabs of other Rift processes (their control sockets)
        for (pid, _, tabs) in &self.win.other_windows {
            for t in tabs {
                let pane = t.panes.iter().find(|p| p.active).or(t.panes.first());
                let cwd = pane
                    .and_then(|p| p.cwd.as_deref())
                    .map(editor::shorten_home)
                    .unwrap_or_default();
                items.push(row(
                    format!("{} — other window", t.title),
                    cwd,
                    Section::Tabs,
                    PaletteAction::FocusWindow(*pid, t.index, pane.map(|p| p.id).unwrap_or(0)),
                ));
            }
        }
        items.extend(self.detached_items());
        // newest first across panes (ids are per pane; interleave by id)
        blocks.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (id, ti, pane, command, exit, cwd) in blocks.into_iter().take(40) {
            let status = match exit {
                Some(0) | None => String::new(),
                Some(c) => format!("exit {c} · "),
            };
            let dir = cwd.as_deref().map(editor::shorten_home).unwrap_or_default();
            items.push(row(
                command,
                format!("{status}{dir} · tab {}", ti + 1),
                Section::Blocks,
                PaletteAction::ShowBlock(ti, pane, id),
            ));
        }
        items
    }

    pub(super) fn open_palette(&mut self, mode: crate::views::palette::PaletteMode) {
        if mode == crate::views::palette::PaletteMode::Commands {
            // pick up files added while running
            let (configs, skipped) = rift_core::launch::load_all_reporting();
            self.launch_configs = configs;
            if !skipped.is_empty() && skipped != self.launch_skipped {
                let list = skipped
                    .iter()
                    .map(|s| format!("{} ({})", s.file, s.reason))
                    .collect::<Vec<_>>()
                    .join("; ");
                let what = match skipped.len() {
                    1 => "Tab config skipped".to_string(),
                    n => format!("{n} tab configs skipped"),
                };
                self.toast(format!("{what}: {list}"));
            }
            self.launch_skipped = skipped;
            self.ssh_profiles = rift_core::ssh::all_profiles(&self.config.ssh_profiles);
        }
        if mode == crate::views::palette::PaletteMode::Sessions && !self.win.windows_loading {
            self.win.windows_loading = true;
            self.win.other_windows.clear();
            let proxy = self.proxy.clone();
            let asker = self.win_id();
            std::thread::spawn(move || {
                // headless `fault slow_palette MS`: the listing takes longer
                crate::views::palette::slow_listing();
                crate::control::visit_other_windows(|window| {
                    let _ = proxy.send_event(UserEvent::WindowsLoaded(asker, vec![window], false));
                });
                let _ = proxy.send_event(UserEvent::WindowsLoaded(asker, Vec::new(), true));
            });
        }
        if matches!(
            mode,
            crate::views::palette::PaletteMode::Sessions
                | crate::views::palette::PaletteMode::Commands
        ) && !self.win.detached_loading
        {
            // shells the service keeps that no window shows
            self.win.detached_loading = true;
            let proxy = self.proxy.clone();
            let asker = self.win_id();
            std::thread::spawn(move || {
                // headless `fault slow_palette MS`: the listing takes longer
                crate::views::palette::slow_listing();
                // a service from before 0.23 keeps windows that quit listed
                // on a shell that printed nothing since
                let detached = rift_pty::service::list()
                    .into_iter()
                    .filter(|s| {
                        !s.clients
                            .iter()
                            .any(|&pid| rift_core::update::pid_alive(pid))
                    })
                    .collect();
                let _ = proxy.send_event(UserEvent::DetachedLoaded(asker, detached));
            });
        }
        self.win.palette.open = true;
        self.win.palette.mode = mode;
        self.win.palette.query.clear();
        self.win.palette.query_selected = false;
        self.win.palette.selected = 0;
        self.win.palette.switcher = false;
        self.win.palette.dialog = None;
        self.win.palette.memory_order.clear();
        self.refresh_palette();
        self.blink_epoch = Instant::now();
    }

    pub(super) fn run_palette_action(
        &mut self,
        action: PaletteAction,
        event_loop: &ActiveEventLoop,
    ) {
        self.win.palette.open = false;
        match action {
            PaletteAction::App(a) => self.handle_action(a, event_loop),
            PaletteAction::OpenSettings => {
                self.win.settings.open_page(self.win.settings.page);
            }
            PaletteAction::SwitchTheme(i) => {
                let names = rift_core::theme::available_themes();
                if let Some(name) = names.into_iter().nth(i) {
                    self.config.theme = name;
                    self.save_config();
                    self.apply_config();
                }
            }
            PaletteAction::PaneTheme(i) => {
                let name = i.and_then(|i| rift_core::theme::available_themes().into_iter().nth(i));
                self.set_active_pane_theme(name);
            }
            PaletteAction::Search => {
                self.win.search.open = true;
                self.scope_find_to_selection();
                self.refresh_search(true);
            }
            PaletteAction::OpenHistory => {
                self.open_palette(crate::views::palette::PaletteMode::History);
            }
            PaletteAction::ToggleMaskSecrets => {
                self.config.mask_secrets = !self.config.mask_secrets;
                self.save_config();
                self.apply_config();
                self.toast_done(if self.config.mask_secrets {
                    "Secrets are masked".into()
                } else {
                    "Secrets are shown".into()
                });
            }
            PaletteAction::ToggleVim => {
                self.config.vim_mode = !self.config.vim_mode;
                self.save_config();
                self.apply_config();
            }
            PaletteAction::Profile(how, name) => self.open_profile(Some(&name), how),
            PaletteAction::Launch(i) => {
                if let Some(cfg) = self.launch_configs.get(i).cloned() {
                    self.apply_launch_config(&cfg);
                }
            }
            PaletteAction::InsertCommand(cmd) => {
                if let Some(id) = self.active_pane_id()
                    && self.refuse_read_only(id)
                {
                    return;
                }
                if let Some(pane) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                {
                    pane.editor.clear();
                    pane.editor.insert(&cmd);
                }
                self.update_completions();
            }
            PaletteAction::FocusTab(i) => {
                self.win.settings.open = false;
                if i < self.win.tabs.len() {
                    self.win.active = i;
                    self.win.tabs[i].clear_activity();
                }
            }
            PaletteAction::FocusPane(ti, pane) => {
                self.win.settings.open = false;
                if let Some(tab) = self.win.tabs.get_mut(ti) {
                    self.win.active = ti;
                    tab.clear_activity();
                    if tab.pane(pane).is_some() {
                        tab.active_pane = pane;
                        if tab.zoomed.is_some() {
                            tab.zoomed = Some(pane);
                        }
                    }
                }
            }
            PaletteAction::ShowBlock(ti, pane, block) => {
                self.win.settings.open = false;
                if let Some(tab) = self.win.tabs.get_mut(ti)
                    && tab.pane(pane).is_some()
                {
                    self.win.active = ti;
                    tab.clear_activity();
                    tab.active_pane = pane;
                    if let Some(p) = tab.pane_mut(pane) {
                        p.selected_block = Some(block);
                    }
                    self.jump_to_block(pane, block);
                }
            }
            PaletteAction::RunPipe => self.run_pipe(),
            PaletteAction::CreateWorktree => self.create_worktree(),
            PaletteAction::SaveToPath => self.save_to_typed_path(),
            PaletteAction::NameWindow => self.name_window_from_palette(),
            PaletteAction::PickTheme(name) => self.keep_theme(name),
            PaletteAction::SetTabColor(color) => self.set_prompted_tab_color(color),
            PaletteAction::ReviewBase(base) => self.choose_review_base(base),
            PaletteAction::SendToPane(pane) => self.send_to_pane(pane),
            PaletteAction::AttachService(id) => {
                self.next_attach = Some(id);
                self.spawn_tab_at(None);
            }
            // another window of this process
            PaletteAction::FocusWindow(pid, _, pane) if pid == std::process::id() => {
                if self.enter_pane_window(pane) {
                    self.focus_pane_here(pane);
                } else {
                    self.toast("That window is closed".into());
                }
            }
            PaletteAction::FocusWindow(pid, tab, pane) => {
                let sock = crate::control::dir().map(|d| d.join(format!("{pid}.sock")));
                let r = sock.map(|s| {
                    crate::control::request(
                        &s,
                        &crate::control::Request::Focus {
                            tab: Some(tab),
                            pane: Some(pane),
                        },
                    )
                });
                if !matches!(r, Some(Ok(ref resp)) if resp.ok) {
                    self.toast("That window is no longer running".into());
                }
            }
            PaletteAction::Ssh(i) => {
                if let Some(p) = self.ssh_profiles.get(i).cloned() {
                    // the tab opens now; its command follows from a thread
                    // (`UserEvent::SshCommand`) and runs at the first prompt
                    self.spawn_tab_at(None);
                    let mut kind = rift_core::shell_env::ShellKind::Bash;
                    let pane = self.win.tabs.get_mut(self.win.active).map(|tab| {
                        tab.custom_title = Some(p.name.clone());
                        if let Some(p) = tab.active() {
                            kind = p.shell_kind();
                        }
                        tab.active_pane
                    });
                    self.save_session();
                    let proxy = self.proxy.clone();
                    let spawned = std::thread::Builder::new()
                        .name("ssh-profile".into())
                        .spawn(move || {
                            // shared connection (remote completions run over
                            // it), unless the user's own ssh config or args
                            // set one up
                            let control = rift_core::ssh::control_dir()
                                .filter(|_| !p.shares_connections_itself())
                                .and_then(|d| rift_core::ssh::private_control_dir(&d));
                            let command = p.command_shared(kind, control.as_deref());
                            let _ = match (pane, command) {
                                (Some(pane), Some(command)) => {
                                    proxy.send_event(UserEvent::SshCommand(pane, command))
                                }
                                (None, _) => Ok(()),
                                (_, None) => proxy.send_event(UserEvent::PtyNotice(
                                    "This shell can't take the command".into(),
                                )),
                            };
                        });
                    if let Err(e) = spawned {
                        log::warn!("ssh profile thread: {e}");
                    }
                }
            }
            PaletteAction::SshInstall(i) => {
                if let Some(p) = self.ssh_profiles.get(i).cloned() {
                    self.win.confirm = Some(ConfirmClose {
                        opened: Instant::now(),
                        focus_cancel: false,
                        commands: vec![
                            "~/.local/share/rift/rift.{bash,zsh,fish}".into(),
                            "~/.local/share/rift/complete.{bash,zsh,fish}".into(),
                            format!(
                                "~/.bashrc, ~/.zshrc: one line ending {}",
                                rift_core::ssh::RC_MARKER
                            ),
                            "~/.config/fish/conf.d/rift.fish".into(),
                        ],
                        action: ConfirmAction::InstallRemote(p),
                    });
                }
            }
            PaletteAction::RunHistory(cmd) => {
                // same path as Enter: prompt-time context, synced panes
                if let Some(id) = self.win.tabs.get(self.win.active).map(|t| t.active_pane) {
                    if !self.pane_at_prompt(id) {
                        self.toast("Wait for the shell prompt before running history".into());
                        return;
                    }
                    if self.refuse_read_only(id) {
                        return;
                    }
                    self.submit_to(id, &cmd);
                    self.submit_synced(id, &cmd);
                }
            }
        }
    }

    /// Palette-mode keyboard handling. Returns true when consumed.
    pub(super) fn handle_palette_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
    ) -> bool {
        use winit::keyboard::{Key, NamedKey};
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.win.palette.open = false;
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(m) = self.win.palette_results.get(self.win.palette.selected) {
                    let action = m.item.action.clone();
                    self.run_palette_action(action, event_loop);
                }
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.win.palette.selected = self.win.palette.selected.saturating_sub(1);
            }
            Key::Named(NamedKey::ArrowDown) => {
                if self.win.palette.selected + 1 < self.win.palette_results.len() {
                    self.win.palette.selected += 1;
                }
            }
            Key::Named(NamedKey::Tab) if !self.win.palette.mode.takes_text() => {
                let next = crate::views::palette::next_mode(self.win.palette.mode);
                self.open_palette(next);
            }
            Key::Named(NamedKey::Backspace) => {
                self.win.palette.backspace();
                self.win.palette.selected = 0;
                self.refresh_palette();
            }
            Key::Named(NamedKey::Space) => {
                self.win.palette.type_text(" ");
                self.win.palette.selected = 0;
                self.refresh_palette();
            }
            _ => {
                if let Some(text) = &event.text
                    && !text.is_empty()
                    && !text.chars().any(|c| c.is_control())
                {
                    // a prefix typed into an empty query switches mode
                    let prefix = text
                        .chars()
                        .next()
                        .filter(|_| {
                            self.win.palette.query.is_empty()
                                && text.chars().count() == 1
                                && !self.win.palette.mode.takes_text()
                        })
                        .and_then(crate::views::palette::mode_for_prefix);
                    // the prefix of the mode already shown (`>` in Actions)
                    // stays out of the query: it would match nothing
                    match prefix {
                        Some(mode) if mode == self.win.palette.mode => {}
                        Some(mode) => self.open_palette(mode),
                        None => {
                            self.win.palette.type_text(text);
                            self.win.palette.selected = 0;
                            self.refresh_palette();
                        }
                    }
                }
            }
        }
        self.blink_epoch = Instant::now();
        true
    }
}
