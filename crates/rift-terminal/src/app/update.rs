//! Updates: checking, downloading, installing, the restart and its first frame.

use super::*;

/// What the update dialog offers (computed when it opens).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct UpdatePlan {
    pub(super) manifest: rift_core::update::Manifest,
    pub(super) target: rift_core::update::InstallTarget,
    /// Other windows that restart with this one (pid, control socket).
    pub(super) windows: Vec<(u32, std::path::PathBuf)>,
    pub(super) description: String,
    pub(super) note: String,
    /// This install cannot update itself: the button opens the release page.
    pub(super) open_page: bool,
}

/// This window's view of updates (`rift_core::update`, `updater.rs`).
#[derive(Default)]
pub(super) struct UpdateUi {
    pub(super) status: rift_core::update::Status,
    /// The version that can be offered: downloaded ahead of time, or one
    /// this copy cannot download (it opens the release page instead), or
    /// whose download failed (the install then downloads it).
    pub(super) ready: Option<String>,
    /// The version being downloaded ahead of time.
    pub(super) fetching: Option<String>,
    /// The version whose "ready" notice was shown (once per version).
    pub(super) notified: Option<String>,
    /// The ready notice's detail for `ready` (downloaded, nothing to
    /// download, or to be downloaded by the install).
    pub(super) ready_detail: &'static str,
    /// "Later" was chosen for this version: no chip.
    pub(super) dismissed: Option<String>,
    /// Downloading, installing or restarting.
    pub(super) busy: bool,
    /// The periodic check runs while this is set.
    pub(super) auto: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Held from the download until this process exits or the install
    /// stops: one window installs at a time.
    pub(super) lock: Option<rift_core::update::InstallLock>,
    /// The window was closed while busy: quit once the update is done.
    pub(super) quit_after: bool,
    /// Set at start: `confirm_start` runs this long after the first frame.
    pub(super) confirm_after: Option<Duration>,
    /// `confirm_start` ran (it runs once).
    pub(super) start_confirmed: bool,
}

/// The installed version stays: delete the old copy (only this install's)
/// and the marker, so the update helper does not roll back.
fn keep_install(p: &rift_core::update::Pending, marker: &std::path::Path) {
    use rift_core::update;
    let target = update::install_target();
    if update::pending_matches_target(p, &target) {
        if p.old_path.is_dir() {
            let _ = std::fs::remove_dir_all(&p.old_path);
        } else {
            let _ = std::fs::remove_file(&p.old_path);
        }
    } else {
        log::warn!(
            "update marker names {} / {}, not this install: left alone",
            p.new_path.display(),
            p.old_path.display()
        );
    }
    let _ = std::fs::remove_file(marker);
}

/// A process the update helper started writes to `updates/relaunch.log`;
/// once it is confirmed, its later output goes nowhere instead of growing
/// that file for the rest of the session.
/// Windows: updates never relaunch through the helper there.
#[cfg(windows)]
fn quiet_relaunch_output() {}

#[cfg(unix)]
fn quiet_relaunch_output() {
    let Ok(null) = std::fs::OpenOptions::new().write(true).open("/dev/null") else {
        return;
    };
    use std::os::fd::AsRawFd;
    unsafe {
        libc::dup2(null.as_raw_fd(), 1);
        libc::dup2(null.as_raw_fd(), 2);
    }
}

impl App {
    /// Checks run outside scripted runs, and in one only under
    /// `RIFT_UPDATE_URL` (tests never reach the network).
    fn update_checks_allowed(&self) -> bool {
        self.script.is_none() || rift_core::update::url_overridden()
    }

    /// The version the tab-bar chip offers: an available update that was
    /// not dismissed, while nothing is being installed.
    pub(super) fn update_chip(&self) -> Option<String> {
        match &self.update.status {
            rift_core::update::Status::Available(m)
                if !self.update.busy
                    && self.update.ready.as_deref() == Some(&m.version)
                    && self.update.dismissed.as_deref() != Some(&m.version) =>
            {
                Some(m.version.clone())
            }
            _ => None,
        }
    }

    /// Settings › About's line and the tab-bar chip of every window follow
    /// the status.
    fn sync_update_view(&mut self) {
        self.each_window(|app| app.sync_window_update_view());
    }

    fn sync_window_update_view(&mut self) {
        use crate::views::settings::UpdateLine;
        use rift_core::update::Status;
        self.win.settings.update = match &self.update.status {
            Status::Idle => UpdateLine::None,
            Status::Checking => UpdateLine::Checking,
            Status::UpToDate => UpdateLine::UpToDate,
            Status::Available(m) if self.update.busy => UpdateLine::Updating(m.version.clone()),
            Status::Available(m) if self.update.ready.as_deref() != Some(&m.version) => {
                UpdateLine::Downloading(m.version.clone())
            }
            Status::Available(m) => UpdateLine::Available(m.version.clone()),
            Status::Failed(_) => UpdateLine::Failed,
        };
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Start the periodic check when `check_for_updates` is on (and stop it
    /// when it is turned off). The cached answer shows at once.
    pub(super) fn sync_update_checks(&mut self) {
        use rift_core::update;
        use std::sync::atomic::{AtomicBool, Ordering};
        let want = self.config.check_for_updates && self.update_checks_allowed();
        if !want {
            if let Some(flag) = self.update.auto.take() {
                // turned off: the chip and About's line go too
                flag.store(false, Ordering::Release);
                if !self.update.busy {
                    self.update.status = update::Status::Idle;
                    self.sync_update_view();
                }
            }
            return;
        }
        if self.update.auto.is_some() {
            return;
        }
        let overridden = update::url_overridden();
        let cache = update::load_cache();
        self.update.dismissed = cache.dismissed.clone();
        // a test manifest is always fetched fresh
        if !overridden
            && let Some(m) = cache.latest
            && matches!(self.update.status, update::Status::Idle)
        {
            self.update.status = update::evaluate(m, rift_core::changelog::VERSION);
        }
        let flag = Arc::new(AtomicBool::new(true));
        self.update.auto = Some(flag.clone());
        let proxy = self.proxy.clone();
        let started = std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                // sleep in short steps so turning checks off ends the thread
                let nap = |secs: u64| {
                    let end = Instant::now() + Duration::from_secs(secs);
                    while flag.load(Ordering::Acquire) && Instant::now() < end {
                        std::thread::sleep(Duration::from_secs(1));
                    }
                };
                let mut first = true;
                let mut seen = 0;
                while flag.load(Ordering::Acquire) {
                    let cache = update::load_cache();
                    let wait = if first && overridden {
                        0
                    } else {
                        cache.due_in(update::now())
                    };
                    first = false;
                    if wait > 0 {
                        // another window checked: take its answer
                        if cache.checked_at != seen
                            && let Some(m) = cache.latest.clone()
                        {
                            seen = cache.checked_at;
                            if proxy
                                .send_event(UserEvent::UpdateChecked(Ok(m), false))
                                .is_err()
                            {
                                return;
                            }
                        }
                        nap(wait);
                        continue;
                    }
                    let result = update::fetch(&update::manifest_url());
                    if let Ok(f) = &result {
                        update::update_cache(|c| {
                            c.checked_at = update::now();
                            c.store(f);
                        });
                        seen = update::load_cache().checked_at;
                    }
                    let result = result.map(|f| f.manifest);
                    let failed = result.is_err();
                    if proxy
                        .send_event(UserEvent::UpdateChecked(result, false))
                        .is_err()
                    {
                        return;
                    }
                    // a failure retries within the hour; a success waits
                    // for the cache to fall due
                    nap(if failed { 3600 } else { 60 });
                }
            });
        if started.is_err() {
            self.update.auto = None;
        }
    }

    /// "Check for updates" (palette, About): one check now; its answer is
    /// a notice (an update once it is downloaded).
    pub(super) fn check_for_updates_now(&mut self) {
        use rift_core::update;
        if !self.update_checks_allowed() {
            self.toast("Update checks are off in scripted runs".into());
            return;
        }
        if matches!(self.update.status, update::Status::Checking) {
            return;
        }
        self.update.status = update::Status::Checking;
        self.sync_update_view();
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let result = update::fetch(&update::manifest_url());
                if let Ok(f) = &result {
                    update::update_cache(|c| {
                        c.checked_at = update::now();
                        c.store(f);
                    });
                }
                let result = result.map(|f| f.manifest);
                let _ = proxy.send_event(UserEvent::UpdateChecked(result, true));
            })
            .ok();
    }

    pub(super) fn on_update_checked(
        &mut self,
        result: Result<rift_core::update::Manifest, String>,
        manual: bool,
    ) {
        use rift_core::update::{self, Status};
        let current = rift_core::changelog::VERSION;
        match result {
            Ok(m) => {
                let status = update::evaluate(m, current);
                if manual {
                    match &status {
                        Status::Available(_) => {
                            // asked for: the chip and the notice come back
                            // even if dismissed
                            self.update.dismissed = None;
                            self.update.notified = None;
                            update::update_cache(|c| c.dismissed = None);
                        }
                        _ => {
                            self.app_note(
                                "Rift is up to date".into(),
                                format!("v{current} is the newest version"),
                                AppNoteAction::None,
                                false,
                            );
                        }
                    }
                }
                // this is the newest: a download left from before (updated
                // another way) is not needed
                if matches!(status, Status::UpToDate)
                    && let Some(dir) = update::updates_dir()
                {
                    update::drop_ready(&dir);
                }
                self.update.status = status;
                self.prefetch_update();
            }
            Err(e) => {
                log::info!("update check: {e}");
                if manual {
                    // curl's own wording stays in the log
                    let why = if e.starts_with("malformed manifest")
                        || e == update::SIG_MISSING
                        || e == update::SIG_INVALID
                    {
                        "The release information is invalid"
                    } else if e == "curl is not installed" {
                        "curl is not installed"
                    } else {
                        "Check your connection and try again"
                    };
                    self.app_note(
                        "Couldn't check for updates".into(),
                        why.into(),
                        AppNoteAction::None,
                        false,
                    );
                }
                // a known update stays offered through a failed recheck
                if !matches!(self.update.status, Status::Available(_)) {
                    self.update.status = Status::Failed(e);
                }
            }
        }
        self.sync_update_view();
    }

    /// An available update is downloaded before it is offered: start that
    /// download (once per version) unless it is here already. A copy that
    /// cannot update itself has nothing to download: offered at once.
    fn prefetch_update(&mut self) {
        use rift_core::update::{self, InstallTarget, Status};
        let Status::Available(m) = &self.update.status else {
            return;
        };
        let version = m.version.clone();
        if self.update.ready.as_deref() == Some(&version) {
            // here already: a check asked for shows its notice again
            return self.notify_update_ready();
        }
        if self.update.busy || self.update.fetching.as_deref() == Some(&version) {
            return;
        }
        let asset = update::asset_for(m, &update::platform_key()).cloned();
        let target = update::install_target();
        let (Some(asset), Some(dir), false) = (
            asset,
            update::updates_dir(),
            matches!(target, InstallTarget::Unsupported(_)),
        ) else {
            return self.on_update_downloaded(version, Ok(false));
        };
        self.update.fetching = Some(version.clone());
        let proxy = self.proxy.clone();
        let started = std::thread::Builder::new()
            .name("update-prefetch".into())
            .spawn(move || {
                let result = update::prefetch(&dir, &asset).map(|_| true);
                let _ = proxy.send_event(UserEvent::UpdateDownloaded(version, result));
            });
        if started.is_err() {
            let version = self.update.fetching.take().unwrap_or_default();
            self.on_update_downloaded(version, Err("could not start the download".into()));
        }
    }

    /// The update is here (or could not be fetched ahead: the install
    /// downloads it then): offer it — the chip, About's button and, once
    /// per version, a notice.
    pub(super) fn on_update_downloaded(&mut self, version: String, result: Result<bool, String>) {
        if self.update.fetching.as_deref() == Some(&version) {
            self.update.fetching = None;
        }
        if let Err(e) = &result {
            log::info!("update: downloading v{version} ahead: {e}");
        }
        let current = matches!(
            &self.update.status,
            rift_core::update::Status::Available(m) if m.version == version
        );
        if !current {
            return;
        }
        self.update.ready = Some(version);
        self.update.ready_detail = match result {
            Ok(true) => "Downloaded · click to restart into it",
            // the dialog says how (the release page)
            Ok(false) => "Click to see how to update",
            Err(_) => "Click to update",
        };
        self.notify_update_ready();
        self.sync_update_view();
    }

    /// The "ready" notice for the ready version, once per version (a check
    /// asked for clears `notified`), unless it was dismissed or installs.
    fn notify_update_ready(&mut self) {
        let Some(version) = self.update.ready.clone() else {
            return;
        };
        let dismissed = self.update.dismissed.as_deref() == Some(&version);
        if self.update.busy || dismissed || self.update.notified.as_deref() == Some(&version) {
            return;
        }
        self.update.notified = Some(version.clone());
        self.drop_app_notes(AppNoteAction::Update);
        self.app_note(
            format!("Rift v{version} is ready"),
            self.update.ready_detail.into(),
            AppNoteAction::Update,
            true,
        );
    }

    /// Chip, About's button, `update_rift`: the dialog for an available
    /// update (after finding the other windows), else a check.
    pub(super) fn update_rift(&mut self) {
        if self.update.busy {
            self.app_note(
                "Rift is already updating".into(),
                String::new(),
                AppNoteAction::None,
                false,
            );
            return;
        }
        if !matches!(self.update.status, rift_core::update::Status::Available(_)) {
            self.check_for_updates_now();
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("update-survey".into())
            .spawn(move || {
                let survey = crate::updater::survey(Duration::from_millis(1500));
                let _ = proxy.send_event(UserEvent::UpdateSurvey(survey));
            })
            .ok();
    }

    /// What updating means here: which shells come back, which windows.
    fn update_plan(
        &self,
        manifest: rift_core::update::Manifest,
        survey: crate::updater::Survey,
    ) -> UpdatePlan {
        use rift_core::update::{self, InstallTarget};
        let mut target = update::install_target();
        let key = update::platform_key();
        if !matches!(target, InstallTarget::Unsupported(_))
            && update::asset_for(&manifest, &key).is_none()
        {
            target = InstallTarget::Unsupported(format!("this release has no download for {key}"));
        }
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let panes: Vec<&PaneState> = self.all_panes().collect();
        let tabs = self.all_tabs().count() + survey.tabs();
        let shells = panes.len() + survey.shells();
        let durable =
            panes.iter().filter(|p| p.session.durable()).count() + survey.durable_shells();
        let compatible = update::protocol_compatible(&manifest, rift_pty::ipc::PROTOCOL_VERSION);
        let tabs_text = plural(tabs, "tab");
        let (description, mut note, open_page) = match &target {
            InstallTarget::Unsupported(why) if why == update::MOVE_TO_APPLICATIONS => (
                format!("{why}."),
                "It runs from the disk image or a temporary copy macOS made. Drag Rift into Applications, open it from there, then update.".to_string(),
                true,
            ),
            InstallTarget::Unsupported(why) => (
                format!("This copy of Rift can't update itself: {why}."),
                "Download the new version from the release page.".to_string(),
                true,
            ),
            _ if durable > 0 && !compatible => (
                format!("Rift restarts and reopens your {tabs_text}."),
                "This update can't reattach running shells; they keep running in the background but won't reopen.".to_string(),
                false,
            ),
            _ if durable > 0 && durable == shells => (
                format!(
                    "Rift restarts. Your {tabs_text} and {} keep running and come back where they were.",
                    plural(shells, "shell")
                ),
                String::new(),
                false,
            ),
            _ if durable > 0 => (
                format!(
                    "Rift restarts and reopens your {tabs_text}. {durable} of {} keep running; the others end.",
                    plural(shells, "shell")
                ),
                String::new(),
                false,
            ),
            _ => (
                format!("Rift restarts and reopens your {tabs_text}."),
                "Open shells will end when Rift restarts. Set durable_sessions = true in config.toml to keep them.".to_string(),
                false,
            ),
        };
        if survey.unreachable > 0 && !open_page {
            let n = survey.unreachable;
            let more = if n == 1 {
                "1 window can't be reopened (its control socket is off); it stays open on the current version.".to_string()
            } else {
                format!(
                    "{n} windows can't be reopened (their control socket is off); they stay open on the current version."
                )
            };
            note = if note.is_empty() {
                more
            } else {
                format!("{note} {more}")
            };
        }
        UpdatePlan {
            manifest,
            target,
            windows: survey
                .windows
                .into_iter()
                .map(|(pid, path, _)| (pid, path))
                .collect(),
            description,
            note,
            open_page,
        }
    }

    pub(super) fn open_update_dialog(&mut self, survey: crate::updater::Survey) {
        let rift_core::update::Status::Available(m) = self.update.status.clone() else {
            return;
        };
        if self.update.busy || self.win.confirm.is_some() {
            return;
        }
        let plan = self.update_plan(m, survey);
        self.win.palette.open = false;
        self.win.context_menu.close();
        self.win.confirm = Some(ConfirmClose {
            opened: Instant::now(),
            focus_cancel: false,
            action: ConfirmAction::Update(Box::new(plan)),
            commands: Vec::new(),
        });
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Cancel / Esc on the confirm modal; "Later" on the update dialog
    /// dismisses that version (no chip until a newer one).
    pub(super) fn cancel_confirm(&mut self) {
        // a later plain quit leaves the helpers running again
        self.quit_completely = false;
        if let Some(confirm) = self.win.confirm.take() {
            match confirm.action {
                ConfirmAction::Update(plan) => {
                    let version = plan.manifest.version.clone();
                    self.update.dismissed = Some(version.clone());
                    if self.update_checks_allowed() {
                        rift_core::update::update_cache(|c| c.dismissed = Some(version));
                    }
                }
                ConfirmAction::Overwrite { what, text, .. } => self.restore_save_prompt(what, text),
                _ => {}
            }
        }
    }

    /// Update: take the install lock (one window at a time), then download,
    /// verify and install off the UI thread; Open download page: the
    /// release page in the browser.
    /// The update dialog's Update: unsaved config.toml edits (in any
    /// window) are asked about first, since the restart would drop them.
    pub(super) fn confirm_update(&mut self, plan: UpdatePlan) {
        if !plan.open_page {
            self.enter_where(|w| w.config_viewer && w.viewer.dirty());
            if self.config_leave_asks(ConfigLeave::Update(Box::new(plan.clone()))) {
                if !self.headless
                    && let Some(w) = &self.win.window
                {
                    w.focus_window();
                }
                return;
            }
        }
        self.install_update(plan);
    }

    fn install_update(&mut self, plan: UpdatePlan) {
        use rift_core::update;
        if plan.open_page {
            let url = if plan.manifest.url.starts_with("https://") {
                plan.manifest.url.clone()
            } else {
                RELEASES_PAGE.to_string()
            };
            self.open_target_external(&url);
            return;
        }
        let failed = |app: &mut Self, why: String| {
            app.app_note("Update failed".into(), why, AppNoteAction::None, false);
        };
        let Some(dir) = update::updates_dir() else {
            return failed(self, "no data directory".into());
        };
        match update::try_lock(&dir) {
            Ok(lock) => self.update.lock = Some(lock),
            Err(update::LockError::Held(pid)) => {
                log::info!("update: install lock held by {pid}");
                self.app_note(
                    "Another window is updating Rift".into(),
                    String::new(),
                    AppNoteAction::None,
                    false,
                );
                return;
            }
            Err(update::LockError::Io(e)) => return failed(self, e),
        }
        self.update.busy = true;
        self.update.quit_after = false;
        self.drop_app_notes(AppNoteAction::Update);
        let version = plan.manifest.version.clone();
        let ready = update::asset_for(&plan.manifest, &update::platform_key())
            .and_then(|a| update::ready_for(&dir, a));
        if ready.is_none() {
            // not fetched ahead (it failed, or is still under way): the
            // install downloads it now
            self.app_note(
                format!("Downloading Rift v{version}…"),
                "Rift restarts when it is installed".into(),
                AppNoteAction::None,
                false,
            );
        }
        self.sync_update_view();
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new()
            .name("update-install".into())
            .spawn(move || {
                let result = (|| {
                    let asset = update::asset_for(&plan.manifest, &update::platform_key())
                        .ok_or("this release has no download for this computer")?;
                    // what an interrupted install left (the lock is held)
                    update::sweep(&dir, &plan.target);
                    // downloaded ahead (verified again here) and moved to
                    // the download's own name, so what an interrupted
                    // install leaves (its mount point) is swept like any;
                    // else downloaded now. A fixed name: nothing from the
                    // manifest reaches a path
                    let file = update::download_path(&dir, asset);
                    let taken = update::ready_for(&dir, asset)
                        .is_some_and(|ready| rift_core::sys::rename(ready, &file).is_ok());
                    if !taken {
                        update::download(asset, &file)?;
                    }
                    let installed = update::install(
                        &plan.target,
                        &file,
                        &version,
                        rift_core::changelog::VERSION,
                    );
                    let _ = std::fs::remove_file(&file);
                    installed
                })();
                let _ = proxy.send_event(UserEvent::UpdateInstalled(result, plan.windows));
            });
        if spawned.is_err() {
            self.update.busy = false;
            self.update.lock = None;
            failed(self, "could not start the update".into());
            self.sync_update_view();
        }
    }

    /// The update stopped (failed, or undone before the restart): release
    /// the lock, say why, and quit now if a quit waited for it.
    fn abort_update(&mut self, message: String, event_loop: &ActiveEventLoop) {
        self.update.busy = false;
        self.update.lock = None;
        // "Update failed: why" reads as a title and its detail
        let (title, detail) = match message.split_once(": ") {
            Some(("Update failed", why)) => ("Update failed".to_string(), why.to_string()),
            _ => (message, String::new()),
        };
        self.app_note(title, detail, AppNoteAction::None, true);
        self.sync_update_view();
        if std::mem::take(&mut self.update.quit_after) {
            self.perform_close(CloseScope::App, event_loop);
        }
    }

    /// Installed: commit to the restart in an order where any failure
    /// leaves the old app in place and every window open — 1. the rollback
    /// marker with a fresh token, 2. this window's restart file, 3. the
    /// helper that starts the new version once this process is gone — and
    /// only then 4. ask the other windows (with the token) to save their
    /// layouts and quit.
    pub(super) fn on_update_installed(
        &mut self,
        result: Result<rift_core::update::Pending, String>,
        windows: Vec<(u32, std::path::PathBuf)>,
        event_loop: &ActiveEventLoop,
    ) {
        use rift_core::update;
        let mut pending = match result {
            Ok(p) => p,
            Err(e) => return self.abort_update(format!("Update failed: {e}"), event_loop),
        };
        let to = pending.to.clone();
        // nothing will start the new version: the old one goes back
        let undo = |pending: &update::Pending, why: String| match update::restore_old(pending) {
            Ok(()) => format!("Couldn't restart into Rift v{to} ({why}); nothing was changed"),
            Err(e) => {
                log::warn!("update: restoring the previous version: {e}");
                format!("Couldn't restart into Rift v{to} ({why})")
            }
        };
        // 1. the marker (the helper's rollback signal, the others' token)
        let marker = update::pending_path();
        let written = update::new_token()
            .map_err(|e| format!("random token: {e}"))
            .and_then(|token| {
                pending.token = token;
                let m = marker.as_deref().ok_or("no data directory")?;
                update::write_pending(m, &pending).map_err(|e| format!("{}: {e}", m.display()))
            });
        if let Err(e) = written {
            let message = undo(&pending, e);
            return self.abort_update(message, event_loop);
        }
        let marker = marker.unwrap_or_default();
        if self.update.quit_after {
            // quit was asked for during the install: no restart. The new
            // version finishes the update (the marker) on its next launch.
            self.update.busy = false;
            self.update.quit_after = false;
            self.perform_close(CloseScope::App, event_loop);
            return;
        }
        // 2. this window's layout
        let own = crate::updater::own_restart_file(self.persist_session)
            .ok_or_else(|| "no data directory".to_string())
            .and_then(|f| {
                rift_core::session_state::save_to(&f, &self.saved_session())
                    .map(|()| f.clone())
                    .map_err(|e| format!("{}: {e}", f.display()))
            });
        let own = match own {
            Ok(f) => f,
            Err(e) => {
                let _ = std::fs::remove_file(&marker);
                let message = undo(&pending, e);
                return self.abort_update(message, event_loop);
            }
        };
        // 3. the helper
        if let Err(e) = self.spawn_update_helper(&pending, &own) {
            let _ = std::fs::remove_file(&own);
            let _ = std::fs::remove_file(&marker);
            let message = undo(&pending, e);
            return self.abort_update(message, event_loop);
        }
        // 4. the other windows; then this one quits (UpdateReady)
        let proxy = self.proxy.clone();
        let token = pending.token.clone();
        let asked = std::thread::Builder::new()
            .name("update-restart".into())
            .spawn(move || {
                let n = crate::updater::restart_others(&windows, &token, Duration::from_secs(5));
                log::info!("update: {n} other window(s) saved their layouts");
                let _ = proxy.send_event(UserEvent::UpdateReady(own));
            });
        if asked.is_err() {
            // the helper is waiting for this process: quit; the other
            // windows stay open on the current version
            log::warn!("update: could not ask the other windows to restart");
            self.end_hotkey_window_shells();
            self.exit_app(event_loop);
        }
    }

    /// Start the detached helper that launches the new version (restoring
    /// this window from `own`, reopening the others) once this process is
    /// gone, and rolls back if it dies before confirming.
    fn spawn_update_helper(
        &self,
        pending: &rift_core::update::Pending,
        own: &std::path::Path,
    ) -> Result<(), String> {
        use rift_core::update;
        let exe = if pending.new_path.extension().is_some_and(|e| e == "app") {
            pending.new_path.join("Contents/MacOS/rift-terminal")
        } else {
            pending.new_path.clone()
        };
        let script = std::env::var(crate::updater::RELAUNCH_SCRIPT_ENV).ok();
        let args = update::relaunch_args(&crate::updater::launch().args, script.as_deref());
        let env = vec![
            (crate::updater::OTHERS_ENV.to_string(), "1".to_string()),
            (crate::updater::RELAUNCH_ENV.to_string(), "1".to_string()),
            (
                crate::updater::RESTORE_ENV.to_string(),
                own.to_string_lossy().into_owned(),
            ),
        ];
        let (Some(marker), Some(failed), Some(dir)) = (
            update::pending_path(),
            update::failed_path(),
            update::updates_dir(),
        ) else {
            return Err("no data directory".into());
        };
        let _ = std::fs::create_dir_all(&dir);
        // the helper keeps it under 1 MB; it holds every relaunch's output
        let log = dir.join("relaunch.log");
        update::spawn_helper(pending, &exe, &marker, &failed, &log, &args, &env, &[])
            .map_err(|e| format!("helper: {e}"))?;
        // the phones hear it is an update, not a failure
        crate::remote::announce_update();
        log::info!("update: relaunching {} after exit", exe.display());
        Ok(())
    }

    /// The other windows saved their layouts and quit: save this window's
    /// layout once more (the shells may have moved meanwhile; the earlier
    /// file stays if this fails) and quit with durable shells running.
    pub(super) fn relaunch_for_update(
        &mut self,
        own: std::path::PathBuf,
        event_loop: &ActiveEventLoop,
    ) {
        if let Err(e) = rift_core::session_state::save_to(&own, &self.saved_session()) {
            log::warn!("restart file {}: {e}", own.display());
        }
        // last, so the new window's replay starts close to it
        self.keep_scrollback();
        self.save_session();
        self.end_hotkey_window_shells();
        self.exit_app(event_loop);
    }

    /// Before an update restart: every durable pane's scrollback, for the
    /// window that reattaches its shell (`rift_pty::kept`): the service
    /// replays only its last output, which a program redrawing all the
    /// time fills with redraws.
    pub(super) fn keep_scrollback(&self) {
        // the drop-down window's shells end with this process
        let windows = std::iter::once(&*self.win).chain(self.parked.iter().map(|w| &**w));
        let panes = windows
            .filter(|w| w.dropdown.is_none())
            .flat_map(|w| w.tabs.iter().flat_map(|t| &t.panes));
        for pane in panes {
            let (Some(shell), Some(kept)) =
                (pane.session.service_id(), pane.session.kept_scrollback())
            else {
                continue;
            };
            if let Err(e) = rift_pty::kept::save(shell, &kept) {
                log::warn!("keeping pane {}'s scrollback: {e}", pane.session.id);
            }
        }
    }

    /// At start: what waits for the first frame (`confirm_start`), and how
    /// long after it — [`rift_core::update::CONFIRM_AFTER`] when this is the
    /// version an update just installed, so a crash early on still rolls
    /// back (the other windows reopen only then: a rollback reopens them on
    /// the old version instead).
    pub(super) fn plan_start_confirmation(&mut self) {
        use rift_core::update;
        let fresh_install = self.handles_update_marker()
            && update::pending_path()
                .and_then(|m| update::read_pending(&m))
                .is_some_and(|p| update::same_version(&p.to, rift_core::changelog::VERSION));
        let wait = if fresh_install {
            update::CONFIRM_AFTER
        } else {
            Duration::ZERO
        };
        self.update.confirm_after = Some(wait);
        // a window that never presents a frame (hidden on another Space;
        // headless runs present none at all) still confirms, later
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new()
            .name("update-confirm-fallback".into())
            .spawn(move || {
                std::thread::sleep(wait + Duration::from_secs(20));
                let _ = proxy.send_event(UserEvent::StartConfirmed);
            });
        // RIFT_TEST_NO_FIRST_FRAME (tests): a headless run that waits for
        // the fallback like a window that never draws
        if self.headless && std::env::var_os("RIFT_TEST_NO_FIRST_FRAME").is_none() {
            self.on_first_frame();
        }
    }

    /// The update marker is this process's business: it was started by the
    /// helper, or it is a plain launch of the main window (which finishes
    /// an update that quit instead of restarting).
    fn handles_update_marker(&self) -> bool {
        let launch = crate::updater::launch();
        launch.relaunched || self.plain_main_launch()
    }

    fn plain_main_launch(&self) -> bool {
        let launch = crate::updater::launch();
        // a scripted run persists (owns session.toml) only under
        // RIFT_PERSIST_SESSION, so it counts as a plain launch then
        self.persist_session && !launch.relaunched && launch.restore.is_none()
    }

    /// The first frame is on screen: confirm the start after the planned
    /// wait.
    pub(super) fn on_first_frame(&mut self) {
        let Some(wait) = self.update.confirm_after.take() else {
            return;
        };
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new()
            .name("update-confirm".into())
            .spawn(move || {
                std::thread::sleep(wait);
                let _ = proxy.send_event(UserEvent::StartConfirmed);
            });
        if spawned.is_err() {
            self.confirm_start();
        }
    }

    /// This process is up: finish an update that started it (delete the
    /// old copy and the marker, or report a rollback), drop the restart file
    /// it came from, and reopen the other windows — after an update, or,
    /// on a plain launch of the main window, any a crashed update left.
    pub(super) fn confirm_start(&mut self) {
        use rift_core::update;
        if std::mem::replace(&mut self.update.start_confirmed, true) {
            return;
        }
        self.update.confirm_after = None;
        self.check_helper_grant();
        let launch = crate::updater::launch();
        let current = rift_core::changelog::VERSION;
        let mut marker_left = false;
        if self.handles_update_marker()
            && let Some(marker) = update::pending_path()
            && let Some(p) = update::read_pending(&marker)
        {
            let age = std::fs::metadata(&marker)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .unwrap_or_default();
            if update::same_version(&p.to, current) {
                keep_install(&p, &marker);
                self.app_note(
                    format!("Updated to Rift v{current}"),
                    "See what's new".into(),
                    AppNoteAction::WhatsNew,
                    false,
                );
                // started by a background helper: come to the front
                if let Some(w) = self.shown_window() {
                    w.focus_window();
                }
            } else if launch.relaunched || age > Duration::from_secs(600) {
                // not the version it names (the helper put the old one back,
                // or a stale marker): clear it — never a reason to roll back
                log::warn!("update marker for v{} on v{current}: cleared", p.to);
                let _ = std::fs::remove_file(&marker);
                if launch.relaunched {
                    self.app_note(
                        format!("Couldn't update to Rift v{}", p.to),
                        format!("Still on v{current}"),
                        AppNoteAction::None,
                        true,
                    );
                }
            } else {
                // another window's update is in flight
                marker_left = true;
            }
        }
        if self.handles_update_marker()
            && let Some(failed) = update::failed_path()
            && let Some(p) = update::read_pending(&failed)
        {
            let _ = std::fs::remove_file(&failed);
            self.app_note(
                format!("Couldn't update to Rift v{}", p.to),
                format!("Still on v{current}"),
                AppNoteAction::None,
                true,
            );
        }
        if let Some(file) = &launch.restore {
            // validated in take_env: a restart file
            let _ = std::fs::remove_file(file);
        }
        // scrollback a failed restart kept and no pane took
        rift_pty::kept::remove_stale();
        // the other processes' windows open here, at the next turn of the
        // event loop (`open_queued_windows`)
        if launch.restart_others {
            let windows = crate::updater::restart_windows(launch.restore.as_deref());
            log::info!("update: reopening {} window(s)", windows.len());
            self.queued_windows.extend(windows);
        } else if self.plain_main_launch() && !marker_left {
            // windows a crashed update saved and never reopened
            let windows = crate::updater::restart_windows(None);
            if !windows.is_empty() {
                log::info!(
                    "reopening {} window(s) left by an interrupted update",
                    windows.len()
                );
            }
            self.queued_windows.extend(windows);
        }
        if launch.relaunched {
            quiet_relaunch_output();
        }
    }

    /// This process exits on purpose (a quit, its last window closed, a
    /// restart) before its start was confirmed: keep the version an update
    /// just installed. The helper otherwise reads the exit as a failed
    /// launch and rolls back. The restart files stay for the next launch.
    pub(super) fn keep_install_on_exit(&self) {
        use rift_core::update;
        if self.update.start_confirmed || !self.handles_update_marker() {
            return;
        }
        if let Some(marker) = update::pending_path()
            && let Some(p) = update::read_pending(&marker)
            && update::same_version(&p.to, rift_core::changelog::VERSION)
        {
            log::info!(
                "update: quit before the start was confirmed; v{} kept",
                p.to
            );
            keep_install(&p, &marker);
        }
    }
}
