//! Control socket requests answered by the app (see `crate::control`).

use super::*;

impl App {
    /// Tabs and panes as the control API reports them: every window's,
    /// window by window, numbered across all of them.
    pub(super) fn tabs_info(&self) -> Vec<crate::control::TabInfo> {
        use crate::control::{PaneInfo, TabInfo};
        let now = Instant::now();
        let shell_prompt = self.config.prompt == rift_core::PromptMode::Shell;
        let tabs: Vec<(usize, bool, &TabState)> = self
            .windows_in_order()
            .into_iter()
            .enumerate()
            .flat_map(|(wi, w)| {
                w.tabs
                    .iter()
                    .enumerate()
                    .map(move |(i, t)| (wi, i == w.active, t))
            })
            .collect();
        tabs.into_iter()
            .enumerate()
            .map(|(i, (window, active, t))| TabInfo {
                index: i,
                window,
                title: t.display_title(),
                active,
                pinned: t.pinned,
                panes: t
                    .panes_in_order()
                    .into_iter()
                    .map(|p| {
                        let last = p
                            .session
                            .blocks
                            .lock()
                            .unwrap()
                            .iter()
                            .rev()
                            .find(|b| !b.command.is_empty())
                            .map(|b| (b.command.clone(), b.exit_code()));
                        // computed before the literal below: its `cwd` guard lives to
                        // the end of the statement, and the chips lock `cwd` again
                        let chips = if shell_prompt {
                            Vec::new()
                        } else {
                            let elapsed = t.elapsed(self.config.elapsed_counts, now);
                            editor::pane_chip_views(&self.config, &self.theme, p, elapsed)
                                .iter()
                                .map(|v| v.wire())
                                .collect()
                        };
                        let live = p.exited.is_none();
                        PaneInfo {
                            id: p.session.id,
                            active: p.session.id == t.active_pane,
                            cwd: p.session.cwd.lock().unwrap().clone(),
                            job: p.session.foreground_job_name(),
                            last_command: last.as_ref().map(|l| l.0.clone()),
                            last_exit: last.and_then(|l| l.1),
                            durable: p.session.durable(),
                            shell: if p.in_wsl() {
                                Some("wsl".into())
                            } else {
                                p.shell_kind().wire().map(Into::into)
                            },
                            git: p.git.as_ref().map(|g| rift_remote::protocol::PaneGit {
                                branch: g.branch.clone(),
                                ahead: g.ahead as u64,
                                behind: g.behind as u64,
                                dirty: g.dirty,
                                files: g.files as u64,
                                added: g.added as u64,
                                removed: g.removed as u64,
                            }),
                            // what the desktop draws above the command line (none in
                            // shell-prompt mode), for a phone's chip row
                            chips: Some(chips),
                            // an ended pane runs nothing and asks nothing: a lost one's
                            // last block still reads as running
                            waiting: live.then(|| self.pane_waiting(p)).flatten(),
                            running: live.then(|| Self::pane_running(p)).flatten(),
                            start: live.then(|| p.boot.wire(&self.pane_program(p))).flatten(),
                            ended: p.exited.map(crate::views::exited::wire),
                        }
                    })
                    .collect(),
            })
            .collect()
    }

    /// `p`'s running command for a paired phone's Running list: when it
    /// started and its latest line; none at the prompt. A coding agent also
    /// names its session and says whether it waits at its own prompt.
    pub(super) fn pane_running(p: &PaneState) -> Option<rift_remote::protocol::PaneRunning> {
        use rift_core::notifications::{agent_title_idle, agent_title_working};
        let mut r = terminal::remote_running(&p.session)?;
        // a reattached agent's job is its version ("2.1.296"): its title
        // still carries the agent's mark
        // (and only then: an agent that quit leaves its title behind for the
        // next command, which must not read as the agent)
        let marked = (agent_title_idle(&p.title) || agent_title_working(&p.title))
            && rift_core::notifications::job_may_be_reattached_agent(
                p.session.foreground_job_name().as_deref(),
            );
        if Self::pane_agent(p).is_some() || marked {
            let title = rift_core::notifications::agent_session_title(&p.title);
            r.title = (!title.is_empty()).then(|| title.to_string());
            r.idle = !p.running();
            // said even without a title: the phone's message input
            r.agent = true;
        }
        Some(r)
    }

    /// What `p`'s running command waits for (a paired phone's "Needs you"):
    /// a password, an agent's menu on the screen, else an unread "needs your
    /// input" for the pane in the attention center (its text is the
    /// program's, bounded on the wire; the phone answers with text its user
    /// types, as in the composer).
    pub(super) fn pane_waiting(&self, p: &PaneState) -> Option<rift_remote::protocol::Waiting> {
        use rift_core::prompts::Waiting as W;
        use rift_remote::protocol::{Waiting, WaitingKind};
        let running = p.session.has_foreground_job()
            || p.session
                .blocks
                .lock()
                .unwrap()
                .last()
                .is_some_and(|b| matches!(b.state, BlockState::Running { .. }));
        if running {
            let hidden = p.session.input_hidden();
            let line = p.session.cursor_line_text();
            // menus only from a coding agent's screen: a phone's answer
            // types into the program, and any other program can print a
            // menu-shaped screen
            let rows = if Self::pane_agent(p).is_some() {
                p.session.screen_rows()
            } else {
                Vec::new()
            };
            match rift_core::prompts::waiting(hidden, &line, &rows) {
                Some(W::Password { prompt }) => {
                    return Some(Waiting {
                        kind: WaitingKind::Password,
                        prompt,
                        choices: Vec::new(),
                        selected: 0,
                        numbered: false,
                        context: Vec::new(),
                    });
                }
                Some(W::Choice(c)) => {
                    return Some(Waiting {
                        kind: WaitingKind::Choice,
                        prompt: c.prompt,
                        choices: c.choices,
                        selected: c.selected,
                        numbered: c.numbered,
                        context: c.context,
                    });
                }
                None => {}
            }
        }
        // a request the user answered since (typed anything into the pane)
        // or that outlived its command is not waiting any more
        if !running {
            return None;
        }
        let inputs = p.session.inputs();
        self.attention
            .iter()
            .rev()
            .find(|a| {
                a.pane == p.session.id
                    && !a.read
                    && a.kind == AttentionKind::Request
                    && a.inputs == inputs
            })
            .map(|a| Waiting {
                kind: WaitingKind::Input,
                prompt: if a.detail.is_empty() || a.title.is_empty() {
                    format!("{}{}", a.title, a.detail)
                } else {
                    format!("{} · {}", a.title, a.detail)
                },
                choices: Vec::new(),
                selected: 0,
                numbered: false,
                context: Vec::new(),
            })
    }

    /// `menu` / `diff` from the remote gateway: they read the filesystem
    /// and diff the repository (a large one takes seconds), so only the
    /// pane's folder is read here; a thread of their own answers.
    pub(super) fn chip_remote(&mut self, p: crate::control::Pending) {
        use crate::control::{Request, Response};
        use crate::views::chip_menu::{
            ChipKind, remote_diff, remote_docker, remote_menu, remote_pr, remote_runtimes,
        };
        use rift_remote::MenuKind;
        let pane = match &p.request {
            Request::Menu { pane, .. } | Request::Diff { pane, .. } => *pane,
            _ => return,
        };
        let mode = self.config.elapsed_counts;
        let Some((_, tab)) = self.find_tab_of_pane(pane) else {
            let _ = p.reply.send(Response::error("no such pane"));
            return;
        };
        let elapsed = tab.elapsed(mode, Instant::now());
        let started = tab.started;
        let Some(pn) = tab.pane(pane) else {
            let _ = p.reply.send(Response::error("no such pane"));
            return;
        };
        let cwd = pn.session.local_cwd();
        // the chips that read the window's own state answer at once; the
        // interpreters' installs are looked up on the thread below
        let detail = match &p.request {
            Request::Menu { kind, .. } => match kind {
                MenuKind::Pr => Some(pn.pr.as_ref().map(remote_pr).ok_or("no pull request")),
                MenuKind::Docker => Some(
                    pn.docker
                        .as_ref()
                        .map(|d| remote_docker(d, pn.shell_kind(), &pn.shell_path(&d.dir)))
                        .ok_or("no compose project"),
                ),
                MenuKind::Elapsed => Some(
                    crate::views::prompt_chips::elapsed_line(mode, started, elapsed)
                        .zip(elapsed)
                        .map(|(line, e)| rift_remote::protocol::ChipDetail::Elapsed {
                            seconds: e.time.as_secs(),
                            counting: e.counting,
                            line,
                        })
                        .ok_or("no time on this tab yet"),
                ),
                _ => None,
            },
            _ => None,
        };
        if let Some(detail) = detail {
            let _ = p.reply.send(match detail {
                Ok(detail) => Response {
                    ok: true,
                    pane: Some(pane),
                    menu: Some(rift_remote::Menu::Chip { detail }),
                    ..Default::default()
                },
                Err(why) => Response::error(why),
            });
            // a fresher `docker compose ps` for the next look
            if let (Some(dir), Some(worker)) = (cwd, &self.docker_worker)
                && matches!(
                    &p.request,
                    Request::Menu {
                        kind: MenuKind::Docker,
                        ..
                    }
                )
            {
                worker.request(pane, dir.into());
            }
            return;
        }
        let vars = pn.session.user_vars.lock().unwrap().clone();
        let (request, reply) = (p.request, p.reply);
        let spawned = std::thread::Builder::new()
            .name("remote-chip".into())
            .spawn(move || {
                let answer = match request {
                    Request::Menu {
                        kind: kind @ (MenuKind::Python | MenuKind::Php),
                        ..
                    } => {
                        let chip = if kind == MenuKind::Php {
                            ChipKind::Php
                        } else {
                            ChipKind::Python
                        };
                        let dir = cwd.as_deref().map(std::path::Path::new);
                        Response {
                            ok: true,
                            pane: Some(pane),
                            menu: Some(rift_remote::Menu::Chip {
                                detail: remote_runtimes(
                                    chip,
                                    &vars,
                                    dir.unwrap_or(std::path::Path::new("/")),
                                ),
                            }),
                            ..Default::default()
                        }
                    }
                    Request::Menu { kind, .. } => Response {
                        ok: true,
                        pane: Some(pane),
                        menu: Some(remote_menu(kind, cwd.as_deref())),
                        ..Default::default()
                    },
                    Request::Diff { path, staged, .. } => {
                        match cwd.and_then(|c| remote_diff(&c, &path, staged)) {
                            Some(diff) => Response {
                                ok: true,
                                pane: Some(pane),
                                diff: Some(diff),
                                ..Default::default()
                            },
                            None => Response::error(crate::remote::NO_CHANGE),
                        }
                    }
                    _ => return,
                };
                let _ = reply.send(answer);
            });
        if let Err(e) = spawned {
            log::warn!("remote chip thread: {e}");
        }
    }

    /// Revoke the old listener and queued requests whenever the level changes.
    pub(super) fn sync_control_server(&mut self) {
        // also when the level stays: `control_api` alone can keep it
        crate::remote_stream::set_remote_access(self.config.remote_access);
        if let Some(v) = crate::agent_views::views() {
            v.set_on(self.config.remote_access);
        }
        if !self.config.remote_access {
            self.each_window(Self::drop_phones);
        }
        let level = self.control_level();
        if self
            .control_server
            .as_ref()
            .map(|s| s.level)
            .unwrap_or(crate::control::Level::Off)
            == level
        {
            return;
        }
        self.control_server = None;
        let proxy = self.proxy.clone();
        self.control_server = crate::control::serve(level, move |p| {
            if let Some(p) = crate::remote_stream::answer_pending(p) {
                let _ = proxy.send_event(UserEvent::Control(p));
            }
        });
    }

    pub(super) fn handle_control(
        &mut self,
        req: crate::control::Request,
    ) -> crate::control::Response {
        use crate::control::{Request, Response};
        if req.level() > self.control_level() {
            return Response::error("not allowed: control permissions changed");
        }
        let ok = |pane: Option<u64>| Response {
            ok: true,
            pane,
            ..Default::default()
        };
        match req {
            Request::List | Request::Status => {
                self.look_at_starts();
                Response {
                    ok: true,
                    failed: self.failed_starts.list(),
                    pid: Some(std::process::id()),
                    version: Some(env!("CARGO_PKG_VERSION").into()),
                    // the theme phones follow (the gateway's `theme`)
                    theme: Some(crate::remote::wire_theme(&self.theme)),
                    tabs: self.tabs_info(),
                    windows: self
                        .windows_in_order()
                        .into_iter()
                        .enumerate()
                        .filter(|(_, w)| w.dropdown.is_some())
                        .map(|(window, _)| crate::control::WindowInfo {
                            window,
                            kind: "dropdown".into(),
                        })
                        .collect(),
                    ..Default::default()
                }
            }
            Request::Blocks {
                pane,
                before,
                limit,
                meta,
            } => match self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) {
                Some(p) => {
                    let page = terminal::remote_blocks(&p.session, before, limit, meta);
                    Response {
                        ok: true,
                        pane: Some(pane),
                        blocks: page.blocks,
                        has_older: Some(page.has_older),
                        oldest: page.oldest,
                        ..Default::default()
                    }
                }
                None => Response::error("no such pane"),
            },
            Request::Screen { pane, force, since } => {
                let theme = self.theme.clone();
                match self
                    .find_tab_of_pane(pane)
                    .and_then(|(_, t)| t.pane_mut(pane))
                {
                    Some(p) => {
                        // the pane's own colour scheme, as on the desktop
                        let theme = p.theme.as_ref().map_or(&theme, |(_, t)| t);
                        // the phones' own view as their `scroll` left it,
                        // never the desktop's
                        let (generation, screen) = terminal::remote_screen(
                            &p.session,
                            theme,
                            force,
                            since,
                            &mut p.remote_view,
                        );
                        Response {
                            ok: true,
                            pane: Some(pane),
                            unchanged: screen.is_none(),
                            screen: screen.flatten(),
                            generation: Some(generation),
                            ..Default::default()
                        }
                    }
                    None => Response::error("no such pane"),
                }
            }
            Request::History {
                pane,
                epoch,
                from,
                to,
            } => {
                let theme = self.theme.clone();
                match self
                    .find_tab_of_pane(pane)
                    .and_then(|(_, t)| t.pane_mut(pane))
                {
                    Some(p) => {
                        // the pane's own colour scheme, as its screens
                        let theme = p.theme.as_ref().map_or(&theme, |(_, t)| t);
                        let page = terminal::remote_history(
                            &p.session,
                            theme,
                            &mut p.remote_view,
                            epoch,
                            from,
                            to,
                        );
                        Response {
                            ok: true,
                            pane: Some(pane),
                            history: Some(page),
                            ..Default::default()
                        }
                    }
                    None => Response::error("no such pane"),
                }
            }
            Request::Output {
                pane,
                block,
                from,
                limit,
            } => match self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) {
                Some(p) => match terminal::block_output_range(&p.session, block, from, limit) {
                    Some(page) => Response {
                        ok: true,
                        pane: Some(pane),
                        output: Some(page),
                        ..Default::default()
                    },
                    None => Response::error(crate::remote::NO_BLOCK),
                },
                None => Response::error("no such pane"),
            },
            // answered off this thread (`complete_remote`, `chip_remote`)
            Request::Complete { .. } | Request::Menu { .. } | Request::Diff { .. } => {
                Response::error("answered by its own thread")
            }
            Request::Focus { tab, pane } => {
                self.win.settings.open = false;
                let target = match (tab, pane) {
                    (_, Some(p)) => self.find_tab_of_pane(p).map(|(i, _)| (i, Some(p))),
                    (Some(t), None) if t < self.win.tabs.len() => Some((t, None)),
                    (None, None) => Some((self.win.active, None)),
                    _ => None,
                };
                let Some((ti, pane)) = target else {
                    return Response::error("no such tab or pane");
                };
                self.win.active = ti;
                self.win.tabs[ti].clear_activity();
                if let Some(p) = pane {
                    self.win.tabs[ti].active_pane = p;
                }
                // the window it is in comes forward (`route_control` serves
                // it); a hidden drop-down window drops down
                self.reveal_hotkey_window();
                if let Some(id) = self.win_id() {
                    self.note_window_focus(id);
                }
                if let Some(w) = self.win.window.as_ref().filter(|_| !self.headless) {
                    w.set_minimized(false);
                    w.focus_window();
                }
                ok(Some(self.win.tabs[ti].active_pane))
            }
            Request::Split { direction, cwd } => {
                let axis = match direction.as_str() {
                    "right" => Axis::Horizontal,
                    "down" => Axis::Vertical,
                    other => return Response::error(format!("direction {other:?}: right or down")),
                };
                let Some(pane) = self.win.tabs.get(self.win.active).map(|t| t.active_pane) else {
                    return Response::error("no tab");
                };
                // a missing or nonexistent --cwd starts where a new pane would
                let cwd = cwd
                    .map(std::path::PathBuf::from)
                    .filter(|p| p.is_dir())
                    .or_else(|| self.start_dir());
                let id = self.split_pane(pane, axis, cwd);
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    tab.active_pane = id;
                }
                self.save_session();
                ok(Some(id))
            }
            // needs the event loop (a new window): opened as a user event
            Request::OpenLink { link } => {
                let _ = self.proxy.send_event(UserEvent::OpenLink(link));
                ok(None)
            }
            Request::Open { cwd, command } => {
                // a missing or nonexistent --cwd starts where a new pane would
                let cwd = cwd.map(std::path::PathBuf::from);
                self.spawn_profile_tab(cwd, self.start_dir());
                let id = self.win.tabs[self.win.active].active_pane;
                if let Some(c) = command {
                    self.pending_commands.insert(id, vec![c]);
                }
                ok(Some(id))
            }
            Request::SendText { pane, text } => {
                match self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) {
                    Some(p) if p.session.read_only() => {
                        Response::error(pane_life::READ_ONLY_TOAST.to_lowercase())
                    }
                    Some(p) => {
                        p.session.write(text.as_bytes());
                        // what it starts is this computer's; a program a
                        // phone has stays with it
                        if let Some(p) = self
                            .find_tab_of_pane(pane)
                            .and_then(|(_, t)| t.pane_mut(pane))
                            .filter(|p| p.owner.phone().is_none())
                        {
                            p.mac_used();
                        }
                        ok(Some(pane))
                    }
                    None => Response::error("no such pane"),
                }
            }
            Request::RemoteInput {
                pane,
                device,
                phone,
                command,
                keys,
                text,
            } => self.remote_input(pane, (&phone, &device), command, keys, text),
            Request::RemotePaste {
                pane,
                device,
                phone,
                text,
            } => self.remote_paste(pane, (&phone, &device), &text),
            Request::RemoteMouse {
                pane,
                phone,
                col,
                row,
            } => self.remote_mouse(pane, &phone, col, row),
            Request::RemoteClipboard { since } => {
                let copy = self
                    .phone_copy
                    .as_ref()
                    .filter(|(seq, _)| self.config.remote_clipboard && *seq > since);
                Response {
                    ok: true,
                    clipboard_seq: copy.map(|(seq, _)| *seq),
                    clipboard: copy.map(|(_, text)| text.clone()),
                    ..Default::default()
                }
            }
            Request::RemoteAgentAlerts { since } => {
                let (seq, alerts) = crate::cli_agent::phone_alerts_since(since);
                Response {
                    ok: true,
                    pid: Some(std::process::id()),
                    agent_alerts_seq: Some(seq),
                    agent_alerts: Some(alerts),
                    ..Default::default()
                }
            }
            Request::RemoteScroll {
                pane,
                phone,
                lines,
                operate,
            } => self.remote_scroll(pane, phone.as_deref(), lines, operate),
            Request::RemoteUpload {
                pane,
                device,
                phone,
                name,
                check,
            } => self.remote_upload(pane, (&phone, &device), &name, check),
            Request::RemoteOpen {
                pane,
                device,
                kind,
                cwd,
            } => self.remote_open(pane, &device, kind, cwd.as_deref()),
            Request::RemoteMove { pane, kind, to, .. } => self.remote_move(pane, kind, to),
            Request::RemoteRestart { pane, device } => self.remote_restart(pane, &device),
            // answered on the control connection's thread (`agent_views`), and
            // by its own queue (`app/say.rs`)
            Request::RemoteView { .. } | Request::RemoteUnview { .. } => {
                Response::error("this window has no views")
            }
            Request::RemoteSay { .. } => Response::error("answered by its queue"),
            // needs the event loop (closing the last tab quits): answered in `user_event`
            Request::RemoteClose { .. } => Response::error("remote-close needs the event loop"),
            Request::RemoteFit {
                pane,
                phone,
                cols,
                rows,
                keep,
            } => self.remote_fit(pane, &phone, cols, rows, keep),
            Request::RemoteTake { pane, phone } => self.remote_take(pane, &phone),
            Request::RemoteTall { pane, phone, rows } => self.remote_tall(pane, &phone, rows),
            Request::RemoteStream {
                pane, after, owner, ..
            } => {
                if !self.config.remote_access {
                    return Response::error("remote access is off");
                }
                let Some(p) = self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) else {
                    return Response::error("no such pane");
                };
                // followed on the control connection's own thread, which also
                // answers for every registered pane (`answer_pending`)
                crate::remote_stream::respond(&p.session.stream_source(), after, owner)
            }
            Request::RemoteResetElapsed { pane, .. } => {
                if !self.config.remote_access {
                    return Response::error("remote access is off");
                }
                if self.find_tab_of_pane(pane).is_none() {
                    return Response::error("no such pane");
                }
                self.reset_tab_timer_of(pane);
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
                ok(Some(pane))
            }
            Request::RemoteUsage => {
                if !self.config.remote_access {
                    return Response::error("remote access is off");
                }
                Response {
                    ok: true,
                    pid: Some(std::process::id()),
                    shells: self.pane_shells(),
                    ..Default::default()
                }
            }
            Request::RemoteAiLimits => ai_limits_ui::remote_limits(
                self.config.remote_access,
                &self.ai_limits,
                self.config.ai_limits,
                ai_limits_ui::unix_now(),
            ),
            Request::RemoteAiAlerts { since } => {
                ai_limits_ui::remote_alerts(self.config.remote_access, &self.ai_limits, since)
            }
            Request::RemoteStatus => {
                // the gateway's status changed: the chip follows at once
                self.remote.notices += 1;
                self.poll_remote(true);
                ok(None)
            }
            Request::PrepareRestart { token } => {
                // only for an update in flight from this install: its marker
                // (readable by the user only) holds the token
                use rift_core::update;
                if self.update.busy {
                    return Response::error("this window is updating Rift");
                }
                let valid = update::pending_path().is_some_and(|m| {
                    let written = std::fs::metadata(&m).and_then(|md| md.modified());
                    match (update::read_pending(&m), written) {
                        (Some(p), Ok(at)) => {
                            update::token_valid(&p, &token, at, std::time::SystemTime::now())
                        }
                        _ => false,
                    }
                });
                if !valid {
                    log::warn!("prepare-restart refused: no update in progress with that token");
                    return Response::error("not allowed: no update in progress");
                }
                let Some(file) = crate::updater::own_restart_file(self.persist_session) else {
                    return Response::error("no data directory");
                };
                if let Err(e) = rift_core::session_state::save_to(&file, &self.saved_session()) {
                    return Response::error(format!("{}: {e}", file.display()));
                }
                self.keep_scrollback();
                self.save_session();
                self.restart_requested = true;
                ok(None)
            }
        }
    }

    /// The control socket's level: `control_api`, raised so the gateway's
    /// requests are served while `remote_access` is on.
    pub(super) fn control_level(&self) -> crate::control::Level {
        crate::control::Level::effective(&self.config.control_api, self.config.remote_access)
    }
}
