//! Remote access: what a phone asks of a pane, pairing, its Settings page.

use super::*;

/// This window's view of the remote gateway (`remote.rs`,
/// `rift_remote::registry`): read from `<data dir>/remote/` at most once a
/// second, never per frame.
#[derive(Default)]
pub(super) struct RemoteUi {
    /// The running gateway's `status.json` (`None`: no gateway holds the
    /// lock).
    pub(super) status: Option<rift_remote::registry::Status>,
    /// `status.json`'s mtime when `status` was read (re-read on change).
    pub(super) status_mtime: Option<std::time::SystemTime>,
    /// Last poll; the next is due a second later.
    pub(super) polled: Option<Instant>,
    /// Last time this window started a gateway (at most every 5 s).
    pub(super) spawned: Option<Instant>,
    /// A start is in flight (`spawn_managed` can wait on launchd).
    pub(super) starting: Arc<std::sync::atomic::AtomicBool>,
    /// `remote-status` notices received from the gateway.
    pub(super) notices: u64,
    /// When the tab-bar chip last appeared, changed or went away.
    pub(super) chip_changed: Option<Instant>,
    /// "Try again" was pressed: the relay shows as connecting until then,
    /// though a failure that is instant (DNS) already wrote its error.
    pub(super) retry_shown_until: Option<Instant>,
}

/// How often the remote gateway's files are read.
pub(super) const REMOTE_POLL: Duration = Duration::from_secs(1);

/// A window starts a gateway at most this often.
const REMOTE_SPAWN_EVERY: Duration = Duration::from_secs(5);

/// Longest relay URL the Settings field takes, in bytes.
pub(super) const MAX_RELAY_URL: usize = 512;

impl App {
    /// Where a phone's input to `pane` goes right now.
    fn remote_route(pane: &PaneState) -> crate::remote::Route {
        use rift_pty::alacritty_terminal::term::TermMode;
        let alt = pane
            .session
            .term
            .lock()
            .mode()
            .contains(TermMode::ALT_SCREEN);
        // a program holding the terminal under a prompt whose markers lied
        // (`remote::route`) gets the input, as `pane_running` tells phones
        let job = pane.session.has_foreground_job();
        let blocks = pane.session.blocks.lock().unwrap();
        crate::remote::route(
            alt,
            blocks.last().map(|b| &b.state),
            blocks.submit_pending(),
            job,
        )
    }

    /// `remote-input` (from the gateway): a phone's command, keys or text
    /// for `pane`, accepted only while `remote_access` is on. A command
    /// needs the pane at its prompt in the editor (else `busy`) and is
    /// submitted as if typed there and Enter pressed; keys act as if
    /// pressed on the desktop, except that none builds a command line at
    /// the prompt and Enter there needs the line empty; text needs a
    /// program (else `busy`, also while a submitted command waits for the
    /// shell) and is typed into it. The desktop shows a toast naming the
    /// device (never the text).
    /// A paired phone's size for `pane` (`remote-fit`): held for
    /// `FIT_LEASE` (the gateway sends it again to keep it), `None` releases.
    pub(super) fn remote_fit(
        &mut self,
        pane: u64,
        cols: Option<u16>,
        rows: Option<u16>,
    ) -> crate::control::Response {
        use crate::control::Response;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let size = match (cols, rows) {
            (Some(c), Some(r)) => Some((
                c.clamp(*rift_remote::FIT_COLS.start(), *rift_remote::FIT_COLS.end()),
                r.clamp(*rift_remote::FIT_ROWS.start(), *rift_remote::FIT_ROWS.end()),
            )),
            (None, None) => None,
            _ => {
                return Response::error("bad request: cols and rows are both numbers or both null");
            }
        };
        let Some(i) = self.win.tabs.iter().position(|t| t.pane(pane).is_some()) else {
            return Response::error("no such pane");
        };
        if let Some(p) = self.win.tabs[i].pane_mut(pane) {
            p.fit = size.map(|(c, r)| (c, r, Instant::now()));
            p.fit_paused =
                crate::remote::window_in_use(self.win.focused, self.win.used_at.elapsed());
            if p.fit.is_none() {
                p.session.shadow_clear();
            }
            // sized now, drawn or not: a window that draws no frame (another
            // Space, display asleep) or a tab never shown would never get it
            p.apply_fit();
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
        Response {
            ok: true,
            pane: Some(pane),
            ..Default::default()
        }
    }

    pub(super) fn remote_input(
        &mut self,
        pane: u64,
        device: &str,
        command: Option<String>,
        keys: Option<Vec<String>>,
        text: Option<String>,
    ) -> crate::control::Response {
        use crate::control::Response;
        use crate::remote::Route;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let route = match self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) {
            Some(p) if p.session.read_only() => {
                return Response::error(pane_life::READ_ONLY_TOAST.to_lowercase());
            }
            Some(p) => Self::remote_route(p),
            None => return Response::error("no such pane"),
        };
        match (command, keys, text) {
            (Some(cmd), None, None) => {
                // the gateway checked it too: never a line it would not type
                if cmd.trim().is_empty()
                    || cmd.len() > rift_remote::MAX_COMMAND
                    || cmd.chars().any(char::is_control)
                {
                    return Response::error(
                        "bad request: a command is one line of text without control characters",
                    );
                }
                if route != Route::Editor {
                    return Response::error("busy");
                }
                self.remote_submit(pane, &cmd);
                self.toast_phone(Some(pane), crate::remote::ran_toast(device, &cmd));
            }
            (None, Some(names), None) => {
                if names.is_empty() || names.len() > rift_remote::MAX_KEYS {
                    return Response::error("bad request: 1 to 20 keys");
                }
                let Some(keys) = names
                    .iter()
                    .map(|n| rift_remote::Key::parse(n))
                    .collect::<Option<Vec<_>>>()
                else {
                    return Response::error("bad request: unknown key");
                };
                // Enter at the prompt submits only an empty line: a command
                // with text goes through `run` (whole, checked, toasted)
                if route == Route::Editor
                    && keys
                        .iter()
                        .any(|k| input::remote_editor_key(*k) == Some(EditorKey::Submit))
                    && self
                        .find_tab_of_pane(pane)
                        .and_then(|(_, t)| t.pane(pane))
                        .is_some_and(|p| !p.editor.buffer.is_empty())
                {
                    return Response::error(crate::remote::LINE_HAS_TEXT);
                }
                for key in &keys {
                    self.remote_key(pane, *key);
                }
                self.toast_phone(Some(pane), crate::remote::sent_toast(device, &keys));
            }
            (None, None, Some(text)) => {
                // the gateway checked it too: printable, one line, ≤ 1 KiB
                if text.is_empty()
                    || text.len() > rift_remote::MAX_TEXT
                    || text.chars().any(char::is_control)
                {
                    return Response::error(
                        "bad request: text is one line without control characters",
                    );
                }
                // at a prompt a command line goes through `run`; while a
                // submitted command waits for the shell, text would land in
                // the shell's line
                if !route.takes_text() {
                    return Response::error("busy");
                }
                self.remote_text(pane, &text);
                self.toast_phone(Some(pane), crate::remote::typed_toast(device));
            }
            _ => return Response::error("bad request: send one of a command, keys or text"),
        }
        // the phone typed: its own view follows the end again, as the
        // desktop's does when typed into
        if let Some(p) = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane_mut(pane))
        {
            p.remote_view.offset = 0;
        }
        Response {
            ok: true,
            pane: Some(pane),
            ..Default::default()
        }
    }

    /// The gateway holds `pane`'s program tall while it reads its document
    /// (`remote-tall`), or gives its size back (`None`). A window in use
    /// keeps its size: refused there.
    pub(super) fn remote_tall(&mut self, pane: u64, rows: Option<u16>) -> crate::control::Response {
        use crate::control::Response;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let Some(i) = self.win.tabs.iter().position(|t| t.pane(pane).is_some()) else {
            return Response::error("no such pane");
        };
        let in_use = crate::remote::window_in_use(self.win.focused, self.win.used_at.elapsed());
        if rows.is_some() && in_use {
            return Response::error("busy: the window is in use");
        }
        if let Some(p) = self.win.tabs[i].pane_mut(pane) {
            use rift_pty::alacritty_terminal::term::TermMode;
            let full_screen = p.session.term.lock().mode().contains(TermMode::ALT_SCREEN);
            if rows.is_some() && !full_screen {
                return Response::error("busy: the pane shows no full-screen program");
            }
            p.tall = rows.map(|r| {
                let r = r.clamp(*rift_remote::FIT_ROWS.start(), rift_remote::TALL_ROWS);
                (r, Instant::now())
            });
            p.fit_paused = in_use;
            // sized now, drawn or not (see `remote_fit`)
            p.apply_fit();
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
        Response {
            ok: true,
            pane: Some(pane),
            ..Default::default()
        }
    }

    /// Keys, clicks or the wheel reached this window: someone is at it.
    pub(super) fn note_window_used(&mut self) {
        self.win.used_at = Instant::now();
        self.pause_fits();
    }

    /// A window in use keeps its own size: a phone's fit waits while it has
    /// focus and was touched lately, and applies once it is not.
    pub(super) fn pause_fits(&mut self) {
        let in_use = crate::remote::window_in_use(self.win.focused, self.win.used_at.elapsed());
        for tab in &mut self.win.tabs {
            for p in &mut tab.panes {
                if (p.fit.is_some() || p.tall.is_some()) && p.fit_paused != in_use {
                    p.fit_paused = in_use;
                    p.apply_fit();
                }
            }
        }
    }

    /// A phone's tap: a left click at a cell of `pane`'s screen, for a
    /// program that tracks the mouse. Any other program is refused, so the
    /// tap does nothing there.
    pub(super) fn remote_mouse(
        &mut self,
        pane: u64,
        col: u16,
        row: u16,
    ) -> crate::control::Response {
        use crate::control::Response;
        use rift_pty::alacritty_terminal::grid::Dimensions;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let Some((mode, cols, rows)) = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane(pane))
            .filter(|p| !p.session.read_only())
            .map(|p| {
                let mode = p.mouse_mode();
                let term = p.session.term.lock();
                (mode, term.columns(), term.screen_lines())
            })
        else {
            return Response::error("no such pane");
        };
        let Some(mode) = mode.filter(|_| self.config.mouse_reporting) else {
            return Response::error(crate::remote::NOT_TRACKING);
        };
        // the phone sees a capture at its own size: its cells are not the
        // program's, which runs at the window's
        if self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane(pane))
            .and_then(|p| {
                p.capture_size()
                    .map(|size| terminal::capture_shown(&p.session, size))
            })
            == Some(true)
        {
            return Response::error(crate::remote::TAP_ON_CAPTURE);
        }
        if col as usize >= cols || row as usize >= rows {
            return Response::error("bad request: the cell is off the screen");
        }
        let cell = (col as usize, row as usize);
        for pressed in [true, false] {
            self.send_mouse_with(pane, mode, 0, pressed, false, cell, ModifiersState::empty());
        }
        Response {
            ok: true,
            pane: Some(pane),
            ..Default::default()
        }
    }

    /// A phone's `paste`: `text` reaches the running program as one paste,
    /// bracketed when the program asked for that. Line breaks to a program
    /// without bracketed paste would press Enter, so that is refused.
    pub(super) fn remote_paste(
        &mut self,
        pane: u64,
        device: &str,
        text: &str,
    ) -> crate::control::Response {
        use crate::control::Response;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let (route, bracketed) = match self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) {
            Some(p) if p.session.read_only() => {
                return Response::error(pane_life::READ_ONLY_TOAST.to_lowercase());
            }
            Some(p) => (
                Self::remote_route(p),
                // synced panes get it too: each must take it as a paste
                self.raw_targets(pane).into_iter().all(|t| {
                    self.find_tab_of_pane(t)
                        .and_then(|(_, tab)| tab.pane(t))
                        .is_some_and(bracketed_paste_on)
                }),
            ),
            None => return Response::error("no such pane"),
        };
        // the gateway checked it too
        if text.is_empty()
            || text.len() > rift_remote::MAX_PASTE
            || text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Response::error("bad request: a paste is text, line breaks and tabs");
        }
        if !route.takes_text() {
            return Response::error("busy");
        }
        if !bracketed && input::paste_submits_lines(text) {
            return Response::error(crate::remote::PASTE_ONE_LINE);
        }
        self.paste_raw(pane, text);
        self.toast_phone(Some(pane), crate::remote::typed_toast(device));
        if let Some(p) = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane_mut(pane))
        {
            p.remote_view.offset = 0;
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
        Response {
            ok: true,
            pane: Some(pane),
            ..Default::default()
        }
    }

    /// A phone's `scroll` of `pane` by `lines` (positive: up), as the
    /// desktop's wheel over it ([`Self::apply_wheel`]): wheel reports to a
    /// mouse-tracking program at the middle of its screen (a phone has no
    /// pointer, and holds no modifiers), arrows under alternate scroll, else
    /// the phones' own view of the pane (`remote_view`, clamped to the list
    /// their screen draws), never the desktop's. `operate`: the device may
    /// send the program input; without it only the view moves.
    pub(super) fn remote_scroll(
        &mut self,
        pane: u64,
        lines: i32,
        operate: bool,
    ) -> crate::control::Response {
        use crate::control::Response;
        use rift_pty::alacritty_terminal::grid::Dimensions;
        use rift_pty::alacritty_terminal::term::TermMode;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        if lines == 0 || lines.unsigned_abs() > rift_remote::MAX_SCROLL_LINES.unsigned_abs() {
            return Response::error("bad request: 1 to 50 lines either way");
        }
        let reporting = self.config.mouse_reporting;
        let Some((tracking, mode, cell)) = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane(pane))
            .map(|p| {
                let tracking = p.mouse_mode().is_some();
                let term = p.session.term.lock();
                (
                    tracking,
                    *term.mode(),
                    (term.columns() / 2, term.screen_lines() / 2),
                )
            })
        else {
            return Response::error("no such pane");
        };
        let wheel = crate::mouse::wheel(
            lines,
            reporting && tracking,
            mode.contains(TermMode::ALT_SCREEN),
            mode.contains(TermMode::ALTERNATE_SCROLL),
            mode.contains(TermMode::APP_CURSOR),
        );
        // every line of the phone's step (at most 50) reaches the program:
        // the desktop wheel's own bound would drop the rest of a fast flick
        let wheel = match wheel {
            crate::mouse::Wheel::Report { button, .. } => crate::mouse::Wheel::Report {
                button,
                count: lines.unsigned_abs(),
            },
            crate::mouse::Wheel::Arrows { seq, .. } => crate::mouse::Wheel::Arrows {
                seq,
                count: lines.unsigned_abs(),
            },
            other => other,
        };
        if wheel.reaches_program() && !operate {
            return Response::error(crate::remote::SCROLL_VIEW_ONLY);
        }
        if let crate::mouse::Wheel::View(lines) = wheel {
            // the phone's view: the desktop's stays where its user left it
            if let Some(p) = self
                .find_tab_of_pane(pane)
                .and_then(|(_, t)| t.pane_mut(pane))
            {
                let max = terminal::remote_scroll_max(&p.session);
                p.remote_view.scroll(lines, max);
            }
        } else if self.apply_wheel(pane, wheel, cell, ModifiersState::empty())
            && let Some(w) = &self.win.window
        {
            w.request_redraw();
        }
        Response {
            ok: true,
            pane: Some(pane),
            ..Default::default()
        }
    }

    /// A phone's pasted image or file, which the gateway saved as `name` in the
    /// uploads folder (`remote::upload_path`): its path is pasted into the
    /// program running in `pane` as a file dropped on the window is
    /// (shell-quoted, a space after), so Claude Code or Codex attach it.
    /// Never at a prompt (`busy`): a command line arrives only through `run`.
    /// `check`: only whether it would be taken now (no `name` read).
    pub(super) fn remote_upload(
        &mut self,
        pane: u64,
        device: &str,
        name: &str,
        check: bool,
    ) -> crate::control::Response {
        use crate::control::Response;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let (route, kind, wsl) = match self.find_tab_of_pane(pane).and_then(|(_, t)| t.pane(pane)) {
            Some(p) if p.session.read_only() => {
                return Response::error(pane_life::READ_ONLY_TOAST.to_lowercase());
            }
            Some(p) => (Self::remote_route(p), p.shell_kind(), p.in_wsl()),
            None => return Response::error("no such pane"),
        };
        if !route.takes_text() {
            return Response::error("busy");
        }
        if check {
            return Response {
                ok: true,
                pane: Some(pane),
                ..Default::default()
            };
        }
        let Some(path) = crate::remote::upload_path(name) else {
            return Response::error("bad request: not a file the gateway saved");
        };
        self.paste_raw(pane, &input::paths_text(kind, wsl, &[path]));
        self.toast_phone(Some(pane), crate::remote::pasted_toast(device, name));
        Response {
            ok: true,
            pane: Some(pane),
            ..Default::default()
        }
    }

    /// A phone's `open` next to `pane`: a new tab, or a split to its right,
    /// starting in the folder the phone named (`cwd`, whatever
    /// `working_directory` says: the phone showed it), else where a new pane
    /// from `pane` would. The desktop shows it, as for `rift-terminal ctl
    /// open` / `split`.
    pub(super) fn remote_open(
        &mut self,
        pane: u64,
        device: &str,
        kind: rift_remote::protocol::OpenKind,
        cwd: Option<&str>,
    ) -> crate::control::Response {
        use crate::control::Response;
        use rift_remote::protocol::OpenKind;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let Some((ti, tab)) = self.find_tab_of_pane(pane) else {
            return Response::error("no such pane");
        };
        let previous = tab.pane(pane).and_then(|p| p.session.local_cwd());
        let cwd = match crate::remote::open_dir(cwd, || self.config.start_dir(previous.as_deref()))
        {
            Ok(dir) => dir,
            Err(why) => return Response::error(why),
        };
        let id = match kind {
            OpenKind::Tab => {
                self.spawn_profile_tab(None, cwd);
                self.win.tabs[self.win.active].active_pane
            }
            OpenKind::Pane => {
                self.win.settings.open = false;
                self.win.active = ti;
                let id = self.split_pane(pane, Axis::Horizontal, cwd);
                if self.win.tabs[ti].pane(id).is_none() {
                    return Response::error("cannot split this pane");
                }
                self.save_session();
                id
            }
        };
        self.toast_phone(Some(id), crate::remote::opened_toast(device, kind));
        Response {
            ok: true,
            pane: Some(id),
            ..Default::default()
        }
    }

    /// A phone's `close`: `pane`, or its whole tab, ends without the
    /// running-command confirmation (the phone asked its user). Like ⌘W,
    /// closing the window's last tab quits it.
    pub(super) fn remote_close(
        &mut self,
        pane: u64,
        device: &str,
        kind: rift_remote::protocol::CloseKind,
        event_loop: &ActiveEventLoop,
    ) -> crate::control::Response {
        use crate::control::Response;
        use rift_remote::protocol::CloseKind;
        if !self.config.remote_access {
            return Response::error("remote access is off");
        }
        let Some((ti, _)) = self.find_tab_of_pane(pane) else {
            return Response::error("no such pane");
        };
        let scope = match kind {
            CloseKind::Pane => CloseScope::Pane(pane),
            CloseKind::Tab => CloseScope::Tab(ti),
        };
        // a phone never quits the window: closing its last shell leaves a
        // fresh tab behind (⌘W on the desktop would quit, and a quit ends
        // every shell and the saved layout); with other ordinary windows
        // open, the window closes instead (the drop-down hotkey window does
        // not count: it alone does not keep the app open)
        if self.quits(scope) {
            self.spawn_tab();
        }
        self.toast_phone(None, crate::remote::closed_toast(device, kind));
        self.perform_close(scope, event_loop);
        Response {
            ok: true,
            ..Default::default()
        }
    }

    /// A phone's command for pane `id` at its prompt: the editor's Enter
    /// path without taking the editor's draft (history, prompt-time
    /// context, the exact text for the block, synchronized siblings).
    fn remote_submit(&mut self, id: PaneId, cmd: &str) {
        if let Some(p) = self.find_tab_of_pane(id).and_then(|(_, t)| t.pane_mut(id)) {
            p.correction = None;
        }
        self.submit_to(id, cmd);
        if self.active_pane_id() == Some(id) {
            self.win.completion.close();
        }
        self.submit_synced(id, cmd);
    }

    /// A phone's key for pane `id`, as if pressed on the desktop: an editor
    /// key at a prompt (never one that inserts text: not the desktop's
    /// correction, ghost or completion paths; esc and shift+tab still act
    /// on the active pane's menu), else the bytes the pane's program asked
    /// for (cursor mode, kitty flags), to it and its raw synchronized
    /// siblings.
    fn remote_key(&mut self, id: PaneId, key: rift_remote::Key) {
        use crate::remote::Route;
        let Some(route) = self
            .find_tab_of_pane(id)
            .and_then(|(_, t)| t.pane(id))
            .map(Self::remote_route)
        else {
            return;
        };
        match route {
            Route::Editor => {
                let Some(ek) = input::remote_editor_key(key) else {
                    return;
                };
                let active = self.active_pane_id() == Some(id);
                if active && matches!(ek, EditorKey::Dismiss | EditorKey::PrevCompletion) {
                    self.handle_editor_key(ek);
                } else {
                    self.editor_key_on(id, ek, active);
                }
            }
            Route::Pending | Route::Raw => {
                let press = input::remote_key_press(key);
                self.remote_press(id, |_| vec![press.clone()]);
            }
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// A phone's text for pane `id` running a program: typed like committed
    /// (non-IME) desktop text, to it and its raw synchronized siblings, each
    /// in its program's keyboard mode ([`input::remote_text_presses`]).
    fn remote_text(&mut self, id: PaneId, text: &str) {
        self.remote_press(id, |enc| input::remote_text_presses(text, enc));
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Write a phone's presses (made for each program's keyboard mode) to
    /// pane `id` and its raw synchronized siblings, each encoded for its own
    /// program (cursor mode, kitty flags; [`input::remote_bytes`]). A
    /// phone's alt is always Meta: it never composes characters like macOS
    /// Option.
    fn remote_press(
        &mut self,
        id: PaneId,
        presses: impl Fn(input::KeyEncoding) -> Vec<(input::KeyPress, ModifiersState)>,
    ) {
        for target in self.raw_targets(id) {
            let Some(p) = self
                .find_tab_of_pane(target)
                .and_then(|(_, t)| t.pane_mut(target))
            else {
                continue;
            };
            let enc = key_encoding(p, true);
            let bytes = input::remote_bytes(&presses(enc), enc);
            if bytes.is_empty() {
                continue;
            }
            p.view_offset = 0;
            if target == id {
                p.clear_selection();
            }
            p.session.write(&bytes);
        }
    }

    /// The tab-bar chip's label while phones are connected.
    pub(super) fn remote_chip(&self) -> Option<String> {
        let clients = &self.remote.status.as_ref()?.clients;
        match clients.as_slice() {
            [] => None,
            [one] => Some(format!("Remote · {}", one.name)),
            all => Some(format!("Remote · {} devices", all.len())),
        }
    }

    /// A phone is connected to the gateway right now.
    pub(super) fn phone_connected(&self) -> bool {
        self.remote
            .status
            .as_ref()
            .is_some_and(|s| !s.clients.is_empty())
    }

    /// The phones connected right now (the quit warning names them).
    pub(super) fn connected_phones(&self) -> Vec<String> {
        self.remote
            .status
            .iter()
            .flat_map(|s| s.clients.iter())
            .map(|c| c.name.clone())
            .collect()
    }

    /// The connected devices for the chip's tooltip: `Sam's iPhone via
    /// relay, Pixel` (direct ones plain).
    pub(super) fn remote_clients_text(&self) -> String {
        self.remote
            .status
            .iter()
            .flat_map(|s| s.clients.iter())
            .map(|c| match c.via {
                rift_remote::registry::Via::Relay => format!("{} via relay", c.name),
                rift_remote::registry::Via::Lan => c.name.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Settings › Remote access is on screen.
    /// Settings › Permissions is on screen: its page, or a search (its rows
    /// match "disk", "finder", "notifications").
    pub(super) fn permissions_page_open(&self) -> bool {
        let s = &self.win.settings;
        s.open
            && crate::views::settings::Page::ALL
                .contains(&crate::views::settings::Page::Permissions)
            && (s.page == crate::views::settings::Page::Permissions || !s.query.trim().is_empty())
    }

    pub(super) fn remote_page_open(&self) -> bool {
        self.win.settings.open && self.win.settings.page == crate::views::settings::Page::Remote
    }

    /// The gateway's files need reading every second: remote access is on,
    /// a gateway runs (its chip), or the page is open.
    pub(super) fn remote_polling(&self) -> bool {
        self.config.remote_access || self.remote.status.is_some() || self.remote_page_open()
    }

    /// Read the gateway's state (at most once a second unless `force`):
    /// whether one holds the lock and, when `status.json` changed, its
    /// status; start one while remote access is on and none runs (at most
    /// every 5 s; a duplicate exits on the lock); refresh Settings › Remote
    /// access (a pairing that waited for the gateway's addresses, the
    /// devices while the page is open).
    pub(super) fn poll_remote(&mut self, force: bool) {
        use rift_remote::registry;
        let now = Instant::now();
        if !force
            && self
                .remote
                .polled
                .is_some_and(|t| now.duration_since(t) < REMOTE_POLL)
        {
            return;
        }
        self.remote.polled = Some(now);
        let Some(dir) = crate::remote::registry_dir() else {
            return;
        };
        let chip = self.remote_chip();
        if registry::gateway_running(&dir) {
            let mtime = registry::status_modified(&dir);
            if self.remote.status.is_none() || mtime != self.remote.status_mtime {
                self.remote.status = registry::read_status(&dir);
                self.remote.status_mtime = mtime;
            }
        } else {
            self.remote.status = None;
            self.remote.status_mtime = None;
            if self.config.remote_access
                && !self.admin_apart
                && self
                    .remote
                    .spawned
                    .is_none_or(|t| now.duration_since(t) >= REMOTE_SPAWN_EVERY)
                && !self
                    .remote
                    .starting
                    .swap(true, std::sync::atomic::Ordering::AcqRel)
            {
                self.remote.spawned = Some(now);
                // off this thread: registering the launchd job can wait on
                // Background Task Management or launchctl
                let (dir, starting) = (dir.clone(), self.remote.starting.clone());
                let started = std::thread::Builder::new()
                    .name("gateway-start".into())
                    .spawn(move || {
                        match crate::remote::spawn_managed(&dir) {
                            Ok(()) => log::info!("remote: started the gateway"),
                            Err(e) => log::warn!("remote: cannot start the gateway: {e}"),
                        }
                        starting.store(false, std::sync::atomic::Ordering::Release);
                    });
                if started.is_err() {
                    self.remote
                        .starting
                        .store(false, std::sync::atomic::Ordering::Release);
                }
            }
        }
        // every window's tab-bar chip and Settings page follow
        self.each_window(|app| app.sync_remote_view(&dir));
        let changed = chip != self.remote_chip();
        if changed {
            self.remote.chip_changed = Some(now);
        }
        self.each_window(|app| {
            if (changed || app.remote_page_open())
                && let Some(w) = &app.win.window
            {
                w.request_redraw();
            }
        });
    }

    /// Settings › Remote access's view of the last poll.
    fn sync_remote_view(&mut self, dir: &std::path::Path) {
        use crate::views::settings::{DeviceRow, GatewayLine};
        let on = self.config.remote_access;
        let gateway = match (&self.remote.status, on) {
            (_, false) => GatewayLine::Off,
            (None, true) => GatewayLine::Starting,
            (Some(s), true) if !s.clients.is_empty() => GatewayLine::Connected(s.clients.len()),
            (Some(s), true) => {
                GatewayLine::Listening(s.addresses.iter().map(|a| a.to_string()).collect())
            }
        };
        self.win.settings.remote.gateway = gateway;
        self.win.settings.remote.addresses = self
            .remote
            .status
            .iter()
            .flat_map(|s| s.addresses.iter().map(|a| a.to_string()))
            .collect();
        self.win.settings.remote.relay = self.relay_line();
        // a gateway that is not running leaves no tunnel to show
        self.win.settings.remote.tunnel = (on && self.config.remote_tunnel)
            .then(|| {
                self.remote
                    .status
                    .as_ref()
                    .and(crate::tunnel::read_state(dir))
            })
            .flatten();
        if !on {
            self.win.settings.remote.pairing = None;
            self.win.settings.remote.pairing_wait = false;
        }
        if self.win.settings.remote.pairing_wait
            && self
                .remote
                .status
                .as_ref()
                .is_some_and(|s| !s.addresses.is_empty())
        {
            self.start_pairing();
        }
        if !self.remote_page_open() {
            return;
        }
        if on && self.config.remote_tunnel {
            self.win.settings.remote.cloudflared = crate::tunnel::find_cloudflared();
            self.win.settings.remote.brew = crate::tunnel::has_brew();
        }
        use rift_remote::registry::Via;
        let connected: Vec<(String, Via)> = self
            .remote
            .status
            .iter()
            .flat_map(|s| s.clients.iter().map(|c| (c.device.clone(), c.via)))
            .collect();
        self.win.settings.remote.history = self.history_rows(dir);
        match rift_remote::registry::devices(dir) {
            Ok(all) => {
                self.win.settings.remote.devices_error = None;
                self.win.settings.remote.devices_loaded = true;
                self.win.settings.remote.devices = all
                    .into_iter()
                    .map(|d| {
                        use crate::views::prompt_chips::LocalTime;
                        let paired = LocalTime::at(d.paired_at).date();
                        let path = match connected.iter().find(|(id, _)| *id == d.id) {
                            Some((_, Via::Relay)) => settings::DevicePath::Relay,
                            Some((_, Via::Lan)) => settings::DevicePath::Lan,
                            None => settings::DevicePath::None,
                        };
                        let seen = if path == settings::DevicePath::None {
                            let t = LocalTime::at(d.last_seen);
                            format!("{} · last seen {} {}", path.text(), t.date(), t.time24())
                        } else {
                            path.text().to_string()
                        };
                        let about =
                            format!("{} · paired {paired}", settings::platform_name(&d.platform));
                        DeviceRow {
                            id: d.id,
                            name: d.name,
                            detail: format!("{seen} · {about}"),
                            about,
                            path,
                            view_only: d.permission == rift_remote::registry::Permission::View,
                        }
                    })
                    .collect();
            }
            Err(e) => {
                self.win.settings.remote.devices.clear();
                self.win.settings.remote.devices_error =
                    Some(format!("Could not read devices: {e}"));
            }
        }
    }

    /// Settings › Remote access › "Install" beside cloudflared: Homebrew's
    /// `brew install cloudflared` in a new tab (the gateway picks it up
    /// within seconds), else Cloudflare's download page.
    pub(super) fn install_cloudflared(&mut self) {
        let brew = crate::tunnel::BREW
            .into_iter()
            .find(|p| std::path::Path::new(p).is_file());
        let Some(brew) = brew else {
            self.open_target(crate::tunnel::DOWNLOAD_URL);
            return;
        };
        self.win.settings.open = false;
        self.spawn_tab_at(None);
        if let Some(pane) = self.win.tabs.get(self.win.active).map(|t| t.active_pane) {
            self.pending_commands
                .insert(pane, vec![format!("{brew} install cloudflared")]);
        }
    }

    /// "Pair a phone": a one-time link for the gateway's addresses (waits
    /// for them when the gateway is still starting).
    /// Settings › Remote access: withdraw the shown pairing code (its secret
    /// stops working) and stop waiting to show one.
    pub(super) fn cancel_pairing(&mut self) {
        let view = &mut self.win.settings.remote;
        view.pairing_wait = false;
        let Some(p) = view.pairing.take() else {
            return;
        };
        if let Some(dir) = crate::remote::registry_dir()
            && let Err(e) = rift_remote::registry::cancel_pairing(&dir, &p.url)
        {
            self.toast_error(format!("Could not withdraw the pairing code: {e}"));
        }
    }

    pub(super) fn start_pairing(&mut self) {
        use rift_remote::registry::{self, Permission};
        if !self.config.remote_access {
            return;
        }
        let Some(dir) = crate::remote::registry_dir() else {
            return;
        };
        let addresses = self
            .remote
            .status
            .as_ref()
            .map(|s| s.addresses.clone())
            .unwrap_or_default();
        // the running gateway's relay (the tunnel's while it is on), else
        // the configured one, as `rift-terminal remote pair` has it
        let tunnel = self.config.remote_tunnel;
        let relay = self
            .remote
            .status
            .as_ref()
            .and_then(|s| s.relay.as_ref())
            .map(|r| r.url.clone())
            .or_else(|| self.config.relay().filter(|_| !tunnel).map(str::to_string));
        let view = &mut self.win.settings.remote;
        // a link without the tunnel's address would only work on this network
        if addresses.is_empty() || (tunnel && relay.is_none()) {
            view.pairing = None;
            view.pairing_wait = true;
            return;
        }
        view.pairing_wait = false;
        let permission = if view.view_only {
            Permission::View
        } else {
            Permission::Operate
        };
        match registry::start_pairing_via(
            &dir,
            &addresses,
            relay.as_deref(),
            &crate::remote::hostname(),
            permission,
        ) {
            Ok(link) => {
                view.pairing = Some(crate::views::settings::PairingView {
                    qr: registry::qr_matrix(&link.url),
                    url: link.url,
                    expires_at: link.expires_at,
                });
            }
            Err(e) => {
                view.pairing = None;
                self.toast_error(format!("Could not start pairing: {e}"));
            }
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Revoke (after the confirm dialog): the device's connections close
    /// within a second and its key is refused from then on.
    pub(super) fn revoke_device(&mut self, id: &str, name: &str) {
        let Some(dir) = crate::remote::registry_dir() else {
            return;
        };
        match rift_remote::registry::revoke(&dir, id) {
            Ok(true) => self.toast_done(format!("Revoked {name}")),
            Ok(false) => self.toast(format!("{name} was already removed")),
            Err(e) => self.toast_error(format!("Could not revoke {name}: {e}")),
        }
        self.poll_remote(true);
    }

    /// Operate / View only (Operate after the confirm dialog): the device's
    /// connections close within a second and reconnect with it.
    pub(super) fn set_device_permission(&mut self, id: &str, name: &str, view: bool) {
        use rift_remote::registry::{self, Permission};
        let Some(dir) = crate::remote::registry_dir() else {
            return;
        };
        let p = if view {
            Permission::View
        } else {
            Permission::Operate
        };
        match registry::set_permission(&dir, id, p) {
            Ok(true) if view => self.toast_done(format!("{name} can now only watch")),
            Ok(true) => self.toast_done(format!("{name} can now run commands")),
            Ok(false) => self.toast(format!("{name} was removed")),
            Err(e) => self.toast_error(format!("Could not change {name}: {e}")),
        }
        self.poll_remote(true);
    }

    /// End editing the relay field: save it when it is empty (no relay) or
    /// a ws:// / wss:// URL; anything else is dropped with a toast. Returns
    /// whether it was saved.
    pub(super) fn commit_relay_edit(&mut self) -> bool {
        let Some(text) = self.win.settings.remote.relay_edit.take() else {
            return false;
        };
        let text = text.trim().to_string();
        if !text.is_empty()
            && let Err(e) = rift_remote::relay::RelayUrl::parse(&text)
        {
            self.toast_error(format!("Relay not saved: {e}"));
            return false;
        }
        if text != self.config.remote_relay {
            self.config.remote_relay = text;
            self.save_config();
            self.apply_config();
        }
        self.poll_remote(true);
        true
    }

    /// Keys while the relay field is edited: text, ⌫, ⏎ (save; an invalid
    /// URL stays in the field), Esc (cancel). Other keys end the edit
    /// (saved when valid) and act as usual.
    pub(super) fn relay_edit_key(&mut self, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        let Some(draft) = self.win.settings.remote.relay_edit.as_mut() else {
            return false;
        };
        let mods = self.win.modifiers;
        if settings_text::select_all_key(
            &mut self.win.settings.text_all_selected,
            draft,
            event,
            mods,
        ) {
            return true;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.win.settings.remote.relay_edit = None,
            Key::Named(NamedKey::Enter) => {
                let text = draft.trim().to_string();
                match rift_remote::relay::RelayUrl::parse(&text) {
                    Err(e) if !text.is_empty() => {
                        self.toast_error(format!("Relay: {e}"));
                    }
                    _ => {
                        self.commit_relay_edit();
                    }
                }
            }
            Key::Named(NamedKey::Backspace) => {
                // ⌘⌫ (Ctrl+Backspace off macOS) or ⌥⌫ clears
                if input::primary(mods) || mods.alt_key() {
                    draft.clear();
                } else {
                    draft.pop();
                }
            }
            _ if mods.super_key() || mods.control_key() => {
                // ⌘V pastes into the field; other chords end the edit
                let action = input::app_action(event, mods, &self.keymap);
                if action == Some(AppAction::Paste) {
                    self.paste_from_clipboard();
                    return true;
                }
                self.commit_relay_edit();
                return false;
            }
            Key::Named(NamedKey::Tab) => {
                self.commit_relay_edit();
                return false;
            }
            _ => match &event.text {
                Some(t)
                    if !t.is_empty()
                        && !t.chars().any(char::is_control)
                        && draft.len() + t.len() <= MAX_RELAY_URL =>
                {
                    draft.push_str(t);
                }
                _ => {}
            },
        }
        true
    }

    /// Settings › Remote access's relay line from the gateway's status.
    pub(super) fn relay_line(&self) -> crate::views::settings::RelayLine {
        use crate::views::settings::RelayLine;
        use rift_remote::registry::RelayState;
        if !self.config.remote_access {
            // a relay that is set says so, rather than "No relay"
            return if self.config.relay().is_some() || self.config.remote_tunnel {
                RelayLine::Stopped
            } else {
                RelayLine::Off
            };
        }
        if self.config.relay().is_none() && !self.config.remote_tunnel {
            if self.config.remote_access && !self.config.remote_relay.trim().is_empty() {
                // only the default relay under RIFT_NO_DEFAULT_RELAY
                return RelayLine::Scripted;
            }
            return RelayLine::Off;
        }
        let host = |url: &str| {
            rift_remote::relay::RelayUrl::parse(url)
                .map(|u| u.host)
                .unwrap_or_else(|_| url.to_string())
        };
        match self.remote.status.as_ref().and_then(|s| s.relay.as_ref()) {
            None => RelayLine::Connecting(self.config.relay().map(host).unwrap_or_default()),
            Some(r) => match r.state {
                RelayState::Connected => RelayLine::Connected {
                    host: host(&r.url),
                    latency_ms: r.latency_ms,
                },
                RelayState::Connecting => RelayLine::Connecting(host(&r.url)),
                RelayState::Error
                    if self
                        .remote
                        .retry_shown_until
                        .is_some_and(|t| Instant::now() < t) =>
                {
                    RelayLine::Connecting(host(&r.url))
                }
                RelayState::Error => RelayLine::Error {
                    host: host(&r.url),
                    reason: r.error.clone().unwrap_or_else(|| "Relay error".into()),
                    // whole seconds left, rounded up; none once it is due
                    retry_in: r.retry_at_ms.and_then(|at| {
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_millis() as u64);
                        at.checked_sub(now)
                            .filter(|ms| *ms > 0)
                            .map(|ms| ms.div_ceil(1000))
                    }),
                },
            },
        }
    }
}
