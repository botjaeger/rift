//! The agent's own program in a view (OpenCode): which session the pane
//! shows, and the hidden program on it. The one case where a phone makes a
//! program start, so nothing the phone sent and no title reaches its command
//! line: the program is the one that runs in the pane, the argument the id
//! the program itself listed, in a strict pattern.

use super::Run;
use crate::control::{Request, Response};
use crate::input;
use rift_core::sys;
use rift_pty::{GridSize, Session, ShellRef, SpawnOptions, StreamSource};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the program may take to list its sessions.
const LIST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_LIST: usize = 4 << 20;
/// A program that was told to end gets this long.
const END_WAIT: Duration = Duration::from_millis(300);
/// OpenCode cuts a title of more than 40 characters to 37 and "...".
const CUT_TITLE: usize = 37;

/// The session a pane shows, and how to open it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Found {
    pub session: String,
    pub program: PathBuf,
    pub cwd: String,
    pub env: Vec<(String, String)>,
}

/// The session the agent in a pane shows. Runs its program: never on a
/// thread that must not wait.
pub(super) fn find(run: &Run) -> Option<Found> {
    let title = shown_title(&run.title)?;
    let agent = sys::foreground_group(run.shell.pid()?)?;
    let program = program_of(&sys::process_info(agent)?)?;
    // the pane's folder is of its last prompt: `cd project && opencode`
    // leaves it behind
    let cwd = sys::process_dir(agent)
        .and_then(|d| d.into_os_string().into_string().ok())
        .or_else(|| run.cwd.clone())?;
    let mut list = std::process::Command::new(&program);
    list.args(["session", "list", "--format", "json"])
        .current_dir(&cwd)
        .envs(run.env.iter().map(|(k, v)| (k, v)));
    let out = match rift_core::process::output(&mut list, None, LIST_TIMEOUT, MAX_LIST) {
        Ok(out) if out.status.success() => out.stdout,
        Ok(out) => {
            log::info!("agent views: the session list ended with {}", out.status);
            return None;
        }
        Err(e) => {
            log::info!("agent views: the session list: {e}");
            return None;
        }
    };
    let session = pick(&out, Path::new(&cwd), &title)?;
    Some(Found {
        session,
        program,
        cwd,
        env: run.env.clone(),
    })
}

/// The session title in the pane's title (`OC | title`). `None` on
/// OpenCode's start page and in a session without a title of its own: which
/// session that is cannot be told.
fn shown_title(title: &str) -> Option<String> {
    let t = title.trim().strip_prefix("OC | ")?.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// The `opencode` that process runs: the executable, or the script an
/// interpreter runs.
fn program_of(p: &sys::ProcessInfo) -> Option<PathBuf> {
    let named = |p: &Path| p.is_absolute() && p.file_stem().is_some_and(|n| n == "opencode");
    let runs =
        |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.is_file() && sys::is_executable(p, &m));
    std::iter::once(p.exe.clone())
        .chain(p.args.get(1).map(PathBuf::from))
        .find(|p| named(p) && runs(p))
}

/// The newest session of `cwd` titled `title` in the program's list.
fn pick(list: &[u8], cwd: &Path, title: &str) -> Option<String> {
    let list: Value = serde_json::from_slice(list).ok()?;
    let real = |p: &Path| sys::canonicalize(p).ok();
    let cwd = real(cwd)?;
    let here = |s: &Value| {
        let dir = s
            .get("directory")
            .or_else(|| s.pointer("/location/directory"));
        dir.and_then(Value::as_str).and_then(|d| real(Path::new(d))) == Some(cwd.clone())
    };
    let titled = |s: &Value| {
        let Some(t) = s.get("title").and_then(Value::as_str) else {
            return false;
        };
        let t = t.trim();
        t == title
            || title.strip_suffix("...").is_some_and(|cut| {
                cut.chars().count() == CUT_TITLE
                    && t.starts_with(cut)
                    && t.chars().count() > CUT_TITLE + 3
            })
    };
    let updated = |s: &Value| {
        let at = s.get("updated").or_else(|| s.pointer("/time/updated"));
        at.and_then(Value::as_f64).unwrap_or(0.0)
    };
    list.as_array()?
        .iter()
        .filter(|s| here(s) && titled(s))
        .max_by(|a, b| updated(a).total_cmp(&updated(b)))
        .and_then(|s| s.get("id")?.as_str())
        .filter(|id| valid_id(id))
        .map(str::to_string)
}

/// `ses_` and letters and digits: nothing a program could read as an option.
fn valid_id(id: &str) -> bool {
    id.strip_prefix("ses_").is_some_and(|rest| {
        (8..=64).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

/// A view's program. Dropping it ends the program.
pub(super) struct Program {
    pub session: String,
    pub source: StreamSource,
    /// `None` once it is being ended.
    pane: Mutex<Option<Session>>,
}

impl Program {
    /// Start `found` as the view `id`; `observer` hears what it does.
    pub fn start(
        found: &Found,
        id: u64,
        (cols, rows): (u16, u16),
        observer: rift_pty::Observer,
    ) -> std::io::Result<Program> {
        let program = found.program.to_string_lossy();
        let args = ["-s", found.session.as_str()];
        let (shell, args) = sys::bound_to_this_process(&program, &args)
            .ok_or_else(|| std::io::Error::other("not on this system"))?;
        let pane = Session::spawn(SpawnOptions {
            id,
            size: GridSize {
                cols: cols.into(),
                rows: rows.into(),
            },
            cell_size: (8, 16),
            shell: Some(shell),
            args,
            working_directory: Some(found.cwd.clone().into()),
            env: found.env.clone(),
            scrollback: rift_remote::STREAM_HISTORY,
            observer,
            replay: None,
            // no session service: it must not outlive the view
            service: None,
            kept: None,
            clipboard: rift_pty::ClipboardAccess::Off,
            ambiguous_wide: false,
        })?;
        Ok(Program {
            session: found.session.clone(),
            source: pane.stream_source(),
            pane: Mutex::new(Some(pane)),
        })
    }

    pub fn with<R>(&self, f: impl FnOnce(&Session) -> R) -> R {
        let pane = self.pane.lock().unwrap();
        f(pane.as_ref().expect("a program that ends has no user"))
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        if let Some(p) = self.pane.lock().unwrap().as_mut() {
            let cell = p.cell_size();
            let size = GridSize {
                cols: cols.into(),
                rows: rows.into(),
            };
            p.resize(size, cell);
        }
    }

    pub fn followed(&self) -> (bool, Option<Instant>) {
        self.source.followed()
    }

    /// The process group the program leads.
    fn group(&self) -> Option<u32> {
        match self.pane.lock().unwrap().as_ref()?.shell_ref() {
            ShellRef::Local(pid) => Some(pid),
            ShellRef::Service(_) => None,
        }
    }

    /// The program itself ended. Its terminal can stay open longer: a child
    /// it left behind may hold it (Linux), so its end is not waited for.
    pub fn ended(&self) -> bool {
        self.group().is_none_or(sys::child_ended)
    }

    /// A phone's keys, text, paste, click or scroll for it.
    pub fn input(&self, req: &Request) -> Response {
        use crate::mouse::{Encoding, LEFT, Wheel, report, wheel};
        use rift_pty::alacritty_terminal::grid::Dimensions;
        use rift_pty::alacritty_terminal::term::TermMode;
        use winit::keyboard::ModifiersState;
        let guard = self.pane.lock().unwrap();
        let Some(pane) = guard.as_ref() else {
            return Response::error("no such pane");
        };
        let (mode, cols, rows) = {
            let term = pane.term.lock();
            (*term.mode(), term.columns(), term.screen_lines())
        };
        let enc = input::session_encoding(pane, true);
        let tracks = mode.intersects(TermMode::MOUSE_MODE);
        let click = |button, pressed, (col, row): (usize, usize)| {
            let enc = Encoding {
                sgr: mode.contains(TermMode::SGR_MOUSE),
                utf8: mode.contains(TermMode::UTF8_MOUSE),
            };
            let none = ModifiersState::empty();
            if let Some(b) = report(button, pressed, false, none, col, row, enc) {
                pane.write_report(&b);
            }
        };
        match req {
            Request::RemoteInput {
                keys: Some(names), ..
            } => {
                let keys: Option<Vec<_>> =
                    names.iter().map(|n| rift_remote::Key::parse(n)).collect();
                let Some(keys) = keys.filter(|k| (1..=rift_remote::MAX_KEYS).contains(&k.len()))
                else {
                    return Response::error("bad request: 1 to 20 keys");
                };
                let presses: Vec<_> = keys.into_iter().map(input::remote_key_press).collect();
                pane.write(&input::remote_bytes(&presses, enc));
            }
            Request::RemoteInput {
                text: Some(text), ..
            } => {
                if text.len() > rift_remote::MAX_TEXT || text.chars().any(char::is_control) {
                    return Response::error(
                        "bad request: text is one line without control characters",
                    );
                }
                let presses = input::remote_text_presses(text, enc);
                pane.write(&input::remote_bytes(&presses, enc));
            }
            // it has no prompt to run a command at
            Request::RemoteInput { .. } => return Response::error("busy"),
            Request::RemotePaste { text, .. } => {
                if !crate::remote::paste_ok(text) {
                    return Response::error("bad request: a paste is text, line breaks and tabs");
                }
                let bracketed = mode.contains(TermMode::BRACKETED_PASTE);
                if !bracketed && input::paste_submits_lines(text) {
                    return Response::error(crate::remote::PASTE_ONE_LINE);
                }
                pane.write(&input::paste_bytes(text, bracketed));
            }
            Request::RemoteMouse { col, row, .. } => {
                let cell = (usize::from(*col), usize::from(*row));
                if !tracks {
                    return Response::error(crate::remote::NOT_TRACKING);
                }
                if cell.0 >= cols || cell.1 >= rows {
                    return Response::error("bad request: the cell is off the screen");
                }
                click(LEFT, true, cell);
                click(LEFT, false, cell);
            }
            Request::RemoteScroll { lines, .. } => {
                let has = |m| mode.contains(m);
                let step = wheel(
                    *lines,
                    tracks,
                    has(TermMode::ALT_SCREEN),
                    has(TermMode::ALTERNATE_SCROLL),
                    has(TermMode::APP_CURSOR),
                );
                let max = rift_remote::MAX_SCROLL_LINES.unsigned_abs();
                for _ in 0..lines.unsigned_abs().min(max) {
                    match step {
                        Wheel::Report { button, .. } => click(button, true, (cols / 2, rows / 2)),
                        Wheel::Arrows { seq, .. } => pane.write_scroll(seq),
                        Wheel::View(_) | Wheel::Nothing => break,
                    }
                }
            }
            _ => return Response::error("no such pane"),
        }
        Response {
            ok: true,
            ..Default::default()
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        end(&[self]);
    }
}

/// End `programs` before this returns: asked first, then killed with
/// everything in their process groups. A program stays unreaped until its
/// session is dropped, so its group's number is not another's meanwhile.
fn end(programs: &[&Program]) {
    let groups: Vec<u32> = programs.iter().filter_map(|p| p.group()).collect();
    if groups.is_empty() {
        return;
    }
    groups.iter().for_each(|g| sys::signal_group(*g, false));
    let until = Instant::now() + END_WAIT;
    while !programs.iter().all(|p| p.ended()) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    groups.iter().for_each(|g| sys::signal_group(*g, true));
    for p in programs {
        p.pane.lock().unwrap().take();
    }
}

pub(super) fn end_all(programs: &[Arc<Program>]) {
    end(&programs.iter().map(|p| &**p).collect::<Vec<_>>());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_picked_by_folder_and_title_and_the_newest_wins() {
        let dir = std::env::temp_dir();
        let list = |entries: &[(&str, &str, &str, u64)]| {
            let all: Vec<Value> = (entries.iter())
                .map(|(id, title, dir, at)| {
                    serde_json::json!({"id":id,"title":title,"directory":dir,"updated":at})
                })
                .collect();
            serde_json::to_vec(&all).unwrap()
        };
        let here = dir.to_str().unwrap();
        let long = "Fix the greeting of the start page and test it";
        let l = list(&[
            ("ses_aaaaaaaa1", "Fix it", here, 5),
            ("ses_aaaaaaaa2", "Fix it", here, 9),
            ("ses_aaaaaaaa3", "Fix it", "/", 99),
            ("ses_aaaaaaaa4", "Other", here, 99),
            ("ses_aaaaaaaa5", long, here, 1),
            ("--print-logs", "Bad", here, 1),
            ("ses_a;touch x", "Bad", here, 2),
        ]);
        let pick = |title: &str| pick(&l, &dir, title);
        assert_eq!(pick("Fix it").as_deref(), Some("ses_aaaaaaaa2"));
        let cut: String = long.chars().take(37).chain("...".chars()).collect();
        assert_eq!(pick(&cut).as_deref(), Some("ses_aaaaaaaa5"));
        assert_eq!(pick("Fix"), None);
        assert_eq!(pick("..."), None);
        assert_eq!(pick("Bad"), None, "an id that is none");
        assert_eq!(super::pick(b"not json", &dir, "Fix it"), None);
        // the shape of the program's own server
        let l = serde_json::json!([{"id":"ses_aaaaaaaa1","title":"Fix it",
            "location":{"directory":here},"time":{"updated":5}}]);
        let l = serde_json::to_vec(&l).unwrap();
        assert_eq!(
            super::pick(&l, &dir, "Fix it").as_deref(),
            Some("ses_aaaaaaaa1")
        );
    }

    #[test]
    fn only_a_session_title_names_a_session() {
        assert_eq!(shown_title("OC | Fix it").as_deref(), Some("Fix it"));
        for t in ["OpenCode", "OC | ", "", "Fix it"] {
            assert_eq!(shown_title(t), None, "{t}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_program_is_the_one_that_runs() {
        let dir = std::env::temp_dir().join(format!("rift-view-prog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("opencode");
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        let info = |exe: &Path, args: &[&str]| sys::ProcessInfo {
            exe: exe.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            env: Vec::new(),
        };
        let script = bin.to_str().unwrap();
        let sh = Path::new("/bin/sh");
        assert_eq!(program_of(&info(&bin, &[])), None, "not executable");
        sys::set_mode(&bin, 0o755).unwrap();
        assert_eq!(program_of(&info(&bin, &["opencode"])), Some(bin.clone()));
        assert_eq!(program_of(&info(sh, &["sh", script])), Some(bin.clone()));
        assert_eq!(program_of(&info(sh, &["sh", "opencode"])), None);
        assert_eq!(program_of(&info(sh, &["sh", "-c", script])), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
