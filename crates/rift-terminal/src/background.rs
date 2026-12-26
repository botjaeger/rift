//! Shells a paired phone starts while no Rift window is open
//! (`remote_access`): the gateway keeps them in the session service and
//! serves them as one background window (pid 0) until Rift opens, which then
//! shows them as tabs (`adopt`).
//!
//! The gateway attaches to each shell like a window does — a
//! [`rift_pty::Session`] parsing the service's output into a grid and blocks
//! — so the phone reads them through the same helpers as a window's panes.
//! Their service ids are listed in `<data dir>/background-shells.json`; a
//! window starting up takes that list (and removes it), and the gateway lets
//! go of its sessions (the shells keep running in the service) as soon as a
//! window is open.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rift_pty::{GridSize, Session, SessionEvent, SpawnOptions};
use rift_remote::protocol::{OpenKind, Pane, Tab, Window};
use rift_remote::{Hold, InputError, Key};
use serde::{Deserialize, Serialize};

use crate::pane_owner::PaneOwner;

/// The most shells a phone may keep while Rift is closed.
pub const MAX_SHELLS: usize = 8;
/// The grid the gateway gives a background shell (a phone's terminal view
/// reads its screen; Rift resizes it when it adopts the shell).
const SIZE: GridSize = GridSize {
    cols: 100,
    rows: 32,
};

const CELL: (u16, u16) = (8, 16);

/// One background shell.
struct Shell {
    /// Its pane id for phones (pid 0, so the id itself).
    id: u64,
    session: Session,
    /// The shell exited (the reader thread said so).
    exited: Arc<AtomicBool>,
    /// Which phone has its full-screen program. There is no window: until
    /// one uses it, the program has [`SIZE`].
    owner: PaneOwner,
    /// How far the shell is, and the program it runs.
    boot: crate::starting::Boot,
    program: String,
}

impl Shell {
    /// Apply `owner` ([`crate::state::PaneState::settle_owner`] without a
    /// window's picture).
    fn settle(&mut self) {
        use rift_pty::stream::Owner;
        self.owner.expire(Instant::now());
        let session = &self.session;
        let program = (session.full_screen())
            .or_else(|| self.owner.agent(|| crate::state::agent_block(session)));
        self.owner.set_program(program);
        let (cols, rows) = self.owner.size((SIZE.cols, SIZE.rows));
        // the phones hear who owns it before the size it brings
        self.session
            .set_stream_owner(match (self.owner.phone(), program) {
                (Some(id), _) => Owner::Phone(id.to_string()),
                (None, Some(_)) => Owner::Computer,
                (None, None) => Owner::NoProgram,
            });
        self.session.resize(GridSize { cols, rows }, CELL);
    }
}

/// The gateway's background shells.
#[derive(Default)]
pub struct Background {
    shells: Arc<Mutex<Vec<Shell>>>,
    next: Mutex<u64>,
    failed: Mutex<crate::starting::Failures>,
}

/// `background-shells.json`: the shells for the next window to adopt.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Handoff {
    /// Session service ids, oldest first.
    pub sessions: Vec<u64>,
}

fn handoff_path() -> Option<PathBuf> {
    rift_core::shell_integration::data_dir().map(|d| d.join("background-shells.json"))
}

/// The shells left for this window, removing the list (a window starting
/// up). Unreadable or invalid lists are dropped.
pub fn adopt() -> Vec<u64> {
    let Some(path) = handoff_path() else {
        return Vec::new();
    };
    let list = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Handoff>(&b).ok())
        .map(|h| h.sessions)
        .unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    list.into_iter().take(MAX_SHELLS).collect()
}

fn write_handoff(sessions: Vec<u64>) {
    let Some(path) = handoff_path() else { return };
    if sessions.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    if let Ok(json) = serde_json::to_vec(&Handoff { sessions }) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = rift_core::sys::rename(&tmp, &path);
        }
    }
}

impl Background {
    /// Start a shell in the session service, in the home folder. `Err` when
    /// the computer refuses (`remote_access` or `durable_sessions` off, not macOS,
    /// too many shells) or the service cannot start one.
    pub fn start(&self) -> Result<u64, InputError> {
        self.start_in(None)
    }

    /// [`Self::start`] in `dir` (home when `None`).
    fn start_in(&self, dir: Option<PathBuf>) -> Result<u64, InputError> {
        let config = rift_core::Config::try_load()
            .ok()
            .flatten()
            .unwrap_or_default();
        if !(cfg!(target_os = "macos") && config.remote_access && config.durable_sessions) {
            return Err(InputError::Denied);
        }
        self.prune();
        if self.shells.lock().unwrap().len() >= MAX_SHELLS {
            return Err(InputError::Unavailable(format!(
                "at most {MAX_SHELLS} shells while Rift is closed"
            )));
        }
        let id = next_id(&mut self.next.lock().unwrap(), || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default()
        });
        let exited = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        let observer: rift_pty::Observer = Arc::new({
            let (exited, failed) = (exited.clone(), failed.clone());
            // (weak: the shells hold their sessions, and those this)
            let shells = Arc::downgrade(&self.shells);
            move |_, event| match event {
                SessionEvent::AltScreen => {
                    if let Some(shells) = shells.upgrade()
                        && let Some(s) = shells.lock().unwrap().iter_mut().find(|s| s.id == id)
                    {
                        s.settle();
                    }
                }
                SessionEvent::Exit => exited.store(true, Ordering::Release),
                SessionEvent::ServiceFailed(_) => failed.store(true, Ordering::Release),
                _ => {}
            }
        });
        let session = Session::spawn(SpawnOptions {
            id,
            size: SIZE,
            cell_size: CELL,
            shell: config.shell.clone(),
            args: Vec::new(),
            working_directory: dir.or_else(|| rift_core::sys::home_os().map(PathBuf::from)),
            env: vec![],
            scrollback: config.scrollback_lines(),
            observer,
            replay: None,
            service: Some(rift_pty::ServiceTarget::Spawn),
            kept: None,
            clipboard: rift_pty::ClipboardAccess::from_config(&config.clipboard_access),
            ambiguous_wide: config.ambiguous_width == rift_core::AmbiguousWidth::Wide,
        })
        .map_err(|e| InputError::Unavailable(format!("the session service: {e}")))?;
        // the service answers on the pane's reader thread; this is the
        // gateway's, which may wait for it (bounded by the setup deadline)
        let until = std::time::Instant::now() + rift_pty::service::SETUP_TIMEOUT * 2;
        while session.service_id().is_none()
            && !failed.load(Ordering::Acquire)
            && std::time::Instant::now() < until
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if session.service_id().is_none() {
            // never a shell only this gateway holds: Rift could not adopt it
            session.terminate();
            return Err(InputError::Unavailable(
                "the session service is not running".into(),
            ));
        }
        self.shells.lock().unwrap().push(Shell {
            id,
            session,
            exited,
            owner: PaneOwner::default(),
            boot: Default::default(),
            program: rift_core::shell_integration::resolve_shell(config.shell.as_deref()),
        });
        self.save();
        Ok(id)
    }

    /// Forget shells that exited.
    fn prune(&self) {
        for s in self.shells.lock().unwrap().iter_mut() {
            if let Some(code) = s
                .session
                .exit_status()
                .filter(|_| !s.session.service_lost())
            {
                if let Some(f) = s.boot.failed(&s.session, &s.program, code) {
                    self.failed.lock().unwrap().add(f);
                }
                s.exited.store(true, Ordering::Release);
            }
        }
        let before = self.shells.lock().unwrap().len();
        self.shells
            .lock()
            .unwrap()
            .retain(|s| !s.exited.load(Ordering::Acquire));
        if self.shells.lock().unwrap().len() != before {
            self.save();
        }
        // asked for once a second: the leases of phones that are gone end
        for s in self.shells.lock().unwrap().iter_mut() {
            s.settle();
            if s.boot.settled() {
                continue;
            }
            s.boot.look(&s.session, &s.program);
            if let Some(q) = s.boot.take_due(&s.session, crate::remote::may_operate) {
                type_command(&s.session, q.command);
            }
        }
    }

    /// The shells that did not start.
    pub fn failed(&self) -> Vec<rift_remote::protocol::PaneFailed> {
        self.failed.lock().unwrap().list()
    }

    /// What `device` holds of pane `id` ([`rift_remote::Source::fit`]).
    pub fn hold(&self, id: u64, device: &str, hold: Hold) -> Result<(), InputError> {
        self.own(id, |s| s.owner.hold(device, hold, Instant::now()))
    }

    /// `device` uses pane `id`, or takes it.
    pub fn take(&self, id: u64, device: &str) -> Result<(), InputError> {
        self.own(id, |s| {
            if s.session.full_screen().is_none()
                && let Some(block) = crate::state::agent_block(&s.session)
            {
                s.owner.set_agent(device, block);
            }
            s.owner.phone_used(device, Instant::now());
        })
    }

    fn own(&self, id: u64, change: impl FnOnce(&mut Shell)) -> Result<(), InputError> {
        let mut shells = self.shells.lock().unwrap();
        let s = (shells.iter_mut())
            .find(|s| s.id == id)
            .ok_or(InputError::NoPane)?;
        change(s);
        s.settle();
        Ok(())
    }

    fn save(&self) {
        let ids = self
            .shells
            .lock()
            .unwrap()
            .iter()
            .filter_map(|s| s.session.service_id())
            .collect();
        write_handoff(ids);
    }

    /// A window is open: let go of every shell (they keep running in the
    /// service; the window adopted them, or will from the list).
    pub fn release(&self) {
        let released = std::mem::take(&mut *self.shells.lock().unwrap());
        if !released.is_empty() {
            log::info!(
                "remote: {} background shell(s) handed to Rift",
                released.len()
            );
        }
    }

    /// The background window, when there are shells.
    pub fn window(&self) -> Option<Window> {
        self.prune();
        let shells = self.shells.lock().unwrap();
        if shells.is_empty() {
            return None;
        }
        let last = shells.len() - 1;
        let tabs = shells
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let recent = s
                    .session
                    .blocks
                    .lock()
                    .unwrap()
                    .iter()
                    .rev()
                    .find(|b| !b.command.is_empty())
                    .map(|b| (b.command.clone(), b.exit_code()));
                let job = (s.session.foreground_job_name()).filter(|_| !s.boot.starting());
                Tab {
                    index: i,
                    title: job.clone().unwrap_or_else(|| "zsh".into()),
                    active: i == last,
                    pinned: false,
                    panes: vec![Pane {
                        id: s.id,
                        active: true,
                        cwd: s.session.cwd.lock().unwrap().clone(),
                        job,
                        last_command: recent.as_ref().map(|r| r.0.clone()),
                        last_exit: recent.and_then(|r| r.1),
                        shell: None,
                        git: None,
                        chips: None,
                        waiting: None,
                        running: (!s.boot.starting())
                            .then(|| crate::views::terminal::remote_running(&s.session))
                            .flatten(),
                        start: s.boot.wire(&s.program),
                        ended: None,
                    }],
                }
            })
            .collect();
        Some(Window {
            pid: 0,
            background: true,
            tabs,
        })
    }

    /// Every shell, for the gateway to measure (`Source::usage`).
    pub fn shells(&self) -> Vec<(u64, rift_pty::session::ShellRef)> {
        let shells = self.shells.lock().unwrap();
        (shells.iter())
            .map(|s| (s.id, s.session.shell_ref()))
            .collect()
    }

    /// Run `f` on the shell of pane `id`; `None` when there is none.
    pub fn with<T>(&self, id: u64, f: impl FnOnce(&Session) -> T) -> Option<T> {
        let shells = self.shells.lock().unwrap();
        shells.iter().find(|s| s.id == id).map(|s| f(&s.session))
    }

    /// A phone's input for a background shell: there is no command line
    /// editor here, so a command is typed into the shell's own and Enter
    /// pressed; keys and text go to the shell as typed.
    pub fn input(
        &self,
        id: u64,
        device: &str,
        input: rift_remote::Input,
    ) -> Result<(), InputError> {
        use crate::remote::Route;
        self.take(id, device)?;
        if let rift_remote::Input::Command(command) = &input
            && let Some(s) = (self.shells.lock().unwrap().iter_mut()).find(|s| s.id == id)
            && !crate::starting::at_prompt(&s.session)
        {
            let queued = crate::starting::Queued {
                phone: device.into(),
                device: device.into(),
                command: command.clone(),
            };
            if s.boot.queue(&s.session, &s.program, queued) {
                return Ok(());
            }
        }
        self.with(id, |s| {
            let route = {
                use rift_pty::alacritty_terminal::term::TermMode;
                let alt = s.term.lock().mode().contains(TermMode::ALT_SCREEN);
                let job = s.has_foreground_job();
                let blocks = s.blocks.lock().unwrap();
                crate::remote::route(
                    alt,
                    blocks.last().map(|b| &b.state),
                    blocks.submit_pending(),
                    job,
                )
            };
            match input {
                rift_remote::Input::Command(cmd) => {
                    if route != Route::Editor {
                        return Err(InputError::Busy);
                    }
                    type_command(s, cmd);
                }
                rift_remote::Input::Keys(keys) => s.write(&key_bytes(s, &keys)),
                rift_remote::Input::Text(text) => {
                    if !route.takes_text() {
                        return Err(InputError::Busy);
                    }
                    s.write(text.as_bytes());
                }
                rift_remote::Input::Paste(text) => {
                    use rift_pty::alacritty_terminal::term::TermMode;
                    if !route.takes_text() {
                        return Err(InputError::Busy);
                    }
                    let bracketed = s.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
                    if !bracketed && crate::input::paste_submits_lines(&text) {
                        return Err(InputError::Unavailable(
                            crate::remote::PASTE_ONE_LINE.into(),
                        ));
                    }
                    s.write(&crate::input::paste_bytes(&text, bracketed));
                }
                rift_remote::Input::Mouse { .. } => {
                    return Err(InputError::Unavailable(crate::remote::NOT_TRACKING.into()));
                }
            }
            Ok(())
        })
        .unwrap_or(Err(InputError::NoPane))
    }

    /// `close` of a background shell (its tab holds only it): the shell
    /// ends in the service and leaves the hand-off list.
    pub fn close(&self, id: u64) -> Result<(), InputError> {
        let shell = {
            let mut shells = self.shells.lock().unwrap();
            let at = shells.iter().position(|s| s.id == id);
            at.map(|i| shells.remove(i))
        };
        let Some(shell) = shell else {
            return Err(InputError::NoPane);
        };
        shell.session.terminate();
        self.save();
        Ok(())
    }

    /// `open` next to a background shell: another background tab, in `cwd`
    /// when the phone named one.
    pub fn open(&self, id: u64, kind: OpenKind, cwd: Option<&str>) -> Result<u64, InputError> {
        if self.with(id, |_| ()).is_none() {
            return Err(InputError::NoPane);
        }
        if kind == OpenKind::Pane {
            return Err(InputError::Unavailable(
                "split panes need Rift open; this opens a tab".into(),
            ));
        }
        let dir = crate::remote::open_dir(cwd, || None).map_err(InputError::Unavailable)?;
        self.start_in(dir)
    }
}

/// Type `command` into the shell's own command line and press Enter.
fn type_command(session: &Session, command: String) {
    let mut bytes = command.into_bytes();
    bytes.push(b'\r');
    session.write(&bytes);
}

/// The bytes `keys` produce in `session`'s program, as the desktop's keys
/// would.
fn key_bytes(session: &Session, keys: &[Key]) -> Vec<u8> {
    let enc = crate::input::session_encoding(session, true);
    let presses: Vec<_> = keys
        .iter()
        .map(|k| crate::input::remote_key_press(*k))
        .collect();
    crate::input::remote_bytes(&presses, enc)
}

/// Background pane ids stay below 2^24 (`remote.rs` `LOCAL_BITS`: pid 0).
const ID_LIMIT: u64 = 1 << 24;

/// The next background pane id. Each gateway run starts at a point taken
/// from `now_secs` (not at 1): a phone that kept `host:1` from an earlier
/// run must not find its draft or pending input on another shell that
/// happens to get the same id.
fn next_id(next: &mut u64, now_secs: impl FnOnce() -> u64) -> u64 {
    if *next == 0 {
        // the lower half of the range, so a run has 2^23 ids to go up by
        *next = now_secs() % (ID_LIMIT / 2);
    }
    *next += 1;
    if *next >= ID_LIMIT {
        *next = 1;
    }
    *next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_ids_differ_between_runs_and_stay_phone_local() {
        let mut a = 0;
        let mut b = 0;
        let first_a = next_id(&mut a, || 1_760_000_000);
        let first_b = next_id(&mut b, || 1_760_000_100);
        assert_ne!(first_a, first_b, "two runs never both start at 1");
        assert_eq!(next_id(&mut a, || unreachable!()), first_a + 1);
        assert!(first_a > 0 && first_a < ID_LIMIT);
        let mut top = ID_LIMIT - 1;
        assert_eq!(next_id(&mut top, || 0), 1, "wraps below the pid bits");
        let mut zero = 0;
        assert_eq!(next_id(&mut zero, || 0), 1);
    }

    #[test]
    fn the_handoff_list_round_trips_and_bounds() {
        let h = Handoff {
            sessions: vec![3, 9],
        };
        let json = serde_json::to_string(&h).unwrap();
        assert_eq!(json, r#"{"sessions":[3,9]}"#);
        assert_eq!(serde_json::from_str::<Handoff>(&json).unwrap(), h);
    }
}
