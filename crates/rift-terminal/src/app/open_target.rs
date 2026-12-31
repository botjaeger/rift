//! Links and paths in the output: what is under the mouse, hint mode, opening in Rift or the OS.

use super::*;

/// Hint labels in home-row order: one letter each while they fit, two
/// letters for all of them beyond that (no label is a prefix of another).
fn hint_labels(n: usize) -> Vec<String> {
    const KEYS: &str = "asdfghjklqwertyuiopzxcvbnm";
    let keys: Vec<char> = KEYS.chars().collect();
    if n <= keys.len() {
        return keys.iter().take(n).map(|c| c.to_string()).collect();
    }
    keys.iter()
        .flat_map(|a| keys.iter().map(move |b| format!("{a}{b}")))
        .take(n)
        .collect()
}

/// A link target's URL scheme (RFC 3986: a letter, then letters, digits,
/// `+`, `-` or `.`, before the first `:`), lowercased. `None` for a path.
fn scheme_of(target: &str) -> Option<String> {
    let (scheme, _) = target.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
    .then(|| scheme.to_ascii_lowercase())
}

/// The local path a link target names: `/abs/path`, or a `file:` URL of
/// this machine (`file:/p`, `file:///p`, `file://localhost/p`).
fn local_path_of(target: &str) -> Option<std::path::PathBuf> {
    // Windows: a drive path (`C:\x`, `C:/x`) is a path, not a `c:` URL
    if cfg!(windows) && is_drive_path(target) {
        return Some(target.into());
    }
    let rest = match scheme_of(target).as_deref() {
        Some("file") => {
            let r = &target["file:".len()..];
            match r.strip_prefix("//") {
                // an authority: only this machine's
                Some(auth) => auth
                    .get(..9)
                    .filter(|h| h.eq_ignore_ascii_case("localhost"))
                    .map_or(auth, |_| &auth[9..]),
                None => r,
            }
        }
        Some(_) => return None,
        None => target,
    };
    if !rest.starts_with('/') {
        return None;
    }
    // percent-decode (file:// URLs only; plain paths keep a literal '%')
    if target.len() == rest.len() {
        return (!rift_core::sys::is_network_path(rest)).then(|| rest.into());
    }
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    let path = String::from_utf8_lossy(&out).into_owned();
    // Windows: `file:///C:/x` names `C:/x`
    if cfg!(windows)
        && let Some(drive) = path.strip_prefix('/').filter(|p| is_drive_path(p))
    {
        return Some(drive.into());
    }
    (!rift_core::sys::is_network_path(&path)).then(|| path.into())
}

/// `C:\…` or `C:/…`: an absolute path on a Windows drive.
fn is_drive_path(s: &str) -> bool {
    matches!(s.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic())
}

/// Whether opening `path` would run code (app bundles, scripts, workflows,
/// Terminal `.command` files, link files that open another target, system
/// add-ons, anything executable) instead of showing a document. A symlink is
/// judged by what it points at too: the opener follows it.
fn opens_as_program(path: &std::path::Path) -> bool {
    const PROGRAM_EXTS: &[&str] = &[
        "app",
        "command",
        "terminal",
        "workflow",
        "action",
        "scpt",
        "scptd",
        "tool",
        "sh",
        "pkg",
        "mpkg",
        "dmg",
        "jar",
        "desktop",
        "appimage",
        "fileloc",
        "webloc",
        "inetloc",
        "url",
        "prefpane",
        "saver",
        "mobileconfig",
        "bundle",
        "plugin",
        "kext",
        "osax",
        "service",
        // Windows: what the shell runs or installs when opened
        "exe",
        "com",
        "bat",
        "cmd",
        "ps1",
        "psm1",
        "msi",
        "msix",
        "appx",
        "appref-ms",
        "lnk",
        "pif",
        "scr",
        "cpl",
        "msc",
        "hta",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "reg",
        "inf",
    ];
    let program_ext = |p: &std::path::Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| PROGRAM_EXTS.contains(&e.to_ascii_lowercase().as_str()))
    };
    if program_ext(path) || rift_core::sys::canonicalize(path).is_ok_and(|real| program_ext(&real))
    {
        return true;
    }
    // Windows runs many more kinds of file than any list names (`.py`,
    // `.settingcontent-ms`, whatever an installed program registered): only
    // known documents open there
    if cfg!(windows) && !path.is_dir() && !is_document(path) {
        return true;
    }
    // an execute bit (Unix), a PATHEXT extension (Windows)
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && rift_core::sys::is_executable(path, &m))
}

/// A file whose kind shows something and runs nothing, on Windows.
fn is_document(path: &std::path::Path) -> bool {
    const DOCUMENTS: &[&str] = &[
        "txt", "md", "markdown", "log", "json", "jsonl", "yaml", "yml", "toml", "ini", "cfg",
        "conf", "csv", "tsv", "xml", "html", "htm", "pdf", "rtf", "doc", "docx", "xls", "xlsx",
        "ppt", "pptx", "odt", "ods", "odp", "epub", "png", "jpg", "jpeg", "gif", "webp", "bmp",
        "svg", "ico", "tif", "tiff", "avif", "heic", "mp3", "wav", "flac", "ogg", "m4a", "mp4",
        "mov", "mkv", "webm", "avi", "zip", "7z", "tar", "gz", "xz", "zst", "rs", "go", "c", "h",
        "cpp", "hpp", "cs", "java", "kt", "swift", "ts", "tsx", "jsx", "css", "scss", "sql",
        "lock", "diff", "patch",
    ];
    let kind = |p: &std::path::Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| DOCUMENTS.contains(&e.to_ascii_lowercase().as_str()))
    };
    kind(path) && !rift_core::sys::canonicalize(path).is_ok_and(|real| !kind(&real))
}

/// Show `path` in the file manager without running it.
pub(super) fn reveal_external(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let (opener, args): (&str, Vec<std::ffi::OsString>) =
        ("open", vec!["-R".into(), path.as_os_str().to_owned()]);
    // Explorer with the item selected (one argument: `/select,<path>`)
    #[cfg(windows)]
    let explorer = rift_core::sys::system_program("explorer.exe");
    #[cfg(windows)]
    let (opener, args): (&str, Vec<std::ffi::OsString>) = (&explorer.to_string_lossy(), {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        vec![arg]
    });
    #[cfg(all(unix, not(target_os = "macos")))]
    let (opener, args): (&str, Vec<std::ffi::OsString>) = (
        "xdg-open",
        vec![
            path.parent()
                .unwrap_or(std::path::Path::new("/"))
                .as_os_str()
                .to_owned(),
        ],
    );
    log::info!("reveal {}", path.display());
    std::process::Command::new(opener)
        .args(args)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("{opener}: {e}"))
}

/// Hand a URL or path to the OS opener (documents only, never script
/// handlers; programs are revealed, not run). `Err` says why nothing opened.
pub(super) fn open_external(target: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let opener = "open";
    // Explorer hands a document or a web link to its default app (programs
    // never get here: `opens_as_program` reveals them instead)
    #[cfg(windows)]
    let explorer = rift_core::sys::system_program("explorer.exe");
    #[cfg(windows)]
    let opener = &*explorer.to_string_lossy();
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    open_external_with(target, opener)
}

/// `target` for the log: a link without its query and its fragment, which can
/// hold a token (the page of a sign-in).
fn logged(target: &str) -> &str {
    match scheme_of(target) {
        Some(_) => target.split(['?', '#']).next().unwrap_or(target),
        None => target,
    }
}

/// [`open_external`] through `opener`.
fn open_external_with(target: &str, opener: &str) -> Result<(), String> {
    match local_path_of(target) {
        Some(path) if opens_as_program(&path) => return reveal_external(&path),
        Some(_) => {}
        // the opener takes anything with a scheme (`file:/x.app` with one
        // slash, `x-apple-…:` handlers) and reads a leading `-` as an
        // option: only web and mail links get past here
        None => match scheme_of(target) {
            Some(s) if matches!(s.as_str(), "http" | "https" | "ftp" | "mailto") => {}
            Some(s) => return Err(format!("{s}: links are not opened")),
            None => return Err("not a link or an absolute path".into()),
        },
    }
    log::info!("open {}", logged(target));
    std::process::Command::new(opener)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("{opener}: {e}"))
}

/// `path` as printed in output that ran in `dir` (`remote`: on another host,
/// so nothing resolves) -> the existing local file it names.
fn resolve_output_path(dir: Option<&str>, remote: bool, path: &str) -> Option<String> {
    if remote || rift_core::sys::is_network_path(path) {
        return None;
    }
    let resolved = if let Some(rest) = path.strip_prefix("~/") {
        let home = rift_core::sys::home_var().unwrap_or_default();
        std::path::Path::new(&home).join(rest)
    } else if std::path::Path::new(path).is_absolute() {
        std::path::PathBuf::from(path)
    } else {
        std::path::Path::new(dir?).join(path)
    };
    // `dir/./x` reads `dir/x` (in toasts, the viewer's title, the opener)
    let resolved: std::path::PathBuf = resolved.components().collect();
    resolved
        .exists()
        .then(|| resolved.to_string_lossy().into_owned())
}

impl App {
    /// The detected URL or hyperlink under the pointer in `pane_id`.
    pub(super) fn url_under_mouse(&self, pane_id: PaneId) -> Option<String> {
        let (mx, my) = self.win.mouse;
        self.win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.pane(pane_id))
            .and_then(|p| {
                p.url_hits
                    .iter()
                    .find(|(r, _)| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3])
                    .map(|(_, u)| u.clone())
            })
    }

    /// Only schemes that open documents, never script handlers.
    pub(super) fn openable_url(url: &str) -> bool {
        let scheme = url.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
        matches!(
            scheme.as_deref(),
            Some("http" | "https" | "file" | "mailto" | "ftp")
        )
    }

    /// A plain click (no drag) on a link: open it (`link_click = "open"`),
    /// else show its tooltip at once, naming ⌘-click. On a file path
    /// (`link_click = "open"` only): open it with the OS opener, the app
    /// the system picks for the file (a folder in the file manager).
    pub(super) fn click_link(&mut self, pane_id: PaneId, pressed: &PressedLink) {
        let url = match pressed {
            PressedLink::Url(url) => url,
            PressedLink::Path(path) => {
                if self
                    .path_under_mouse(pane_id)
                    .is_some_and(|(p, _)| p == *path)
                {
                    self.open_target_external(path);
                }
                return;
            }
        };
        if self.url_under_mouse(pane_id).as_deref() != Some(url) {
            return;
        }
        if self.config.link_click.trim() == "open" {
            if Self::openable_url(url) {
                self.open_target(url);
            }
            return;
        }
        let now = Instant::now();
        self.win.tip_suppressed = false;
        if let Some((_, since)) = self.win.tip_hover.as_mut() {
            *since = now.checked_sub(crate::views::tooltip::DELAY).unwrap_or(now);
        }
    }

    /// A single plain press on a link (or, with `link_click = "open"`, an
    /// existing file path): remembered until the release, which acts on it
    /// unless the press became a drag (a selection).
    pub(super) fn press_link(&mut self, pane_id: PaneId, clicks: u8) {
        self.win.link_press = (clicks == 1 && !self.win.modifiers.shift_key())
            .then(|| {
                self.url_under_mouse(pane_id)
                    .map(PressedLink::Url)
                    .or_else(|| {
                        (self.config.link_click.trim() == "open")
                            .then(|| self.path_under_mouse(pane_id))
                            .flatten()
                            .map(|(p, _)| PressedLink::Path(p))
                    })
                    .map(|l| (pane_id, l))
            })
            .flatten();
    }

    /// ⌘-click (Ctrl+click off macOS) on a detected URL opens it. Returns
    /// true when handled.
    pub(super) fn try_open_url(&mut self, pane_id: PaneId) -> bool {
        if !input::primary(self.win.modifiers) {
            return false;
        }
        let (target, at) = match self.url_under_mouse(pane_id) {
            Some(url) => {
                if !Self::openable_url(&url) {
                    return false;
                }
                (url, None)
            }
            None => match self.path_under_mouse(pane_id) {
                Some(found) => found,
                None => return false,
            },
        };
        self.open_target_at(&target, at);
        true
    }

    /// Open a link or path: an existing local file or folder where
    /// `link_editor` says, anything else with the OS opener.
    pub(super) fn open_target(&mut self, target: &str) {
        self.open_target_at(target, None);
    }

    /// [`App::open_target`] at a line (and column) printed with a path.
    pub(super) fn open_target_at(&mut self, target: &str, at: Option<(u32, Option<u32>)>) {
        let choice = self.config.link_editor.trim().to_string();
        match local_path_of(target).filter(|p| p.exists()) {
            Some(path) => self.open_file_at(&path, &choice, at),
            None => self.open_target_external(target),
        }
    }

    /// Open a link or path with the OS opener; a headless run only reports
    /// it (an opened browser or editor would take the user's focus).
    pub(super) fn open_target_external(&mut self, target: &str) {
        if self.headless && self.fault_opener {
            // the real failure path, with an opener that does not exist
            if let Err(e) = open_external_with(target, "rift-script-missing-opener") {
                self.toast_error(format!("Could not open {target}: {e}"));
            }
        } else if self.headless {
            log::info!("headless: not opening {}", logged(target));
            self.toast(format!("Headless: not opening {target}"));
        } else if let Some(path) = local_path_of(target).filter(|p| opens_as_program(p)) {
            // a program: show it in the file manager instead of running it
            match reveal_external(&path) {
                Ok(()) => self.toast_done(format!("Revealed {} (not run)", path.display())),
                Err(e) => self.toast_error(format!("Could not reveal {}: {e}", path.display())),
            }
        } else if let Err(e) = open_external(target) {
            self.toast_error(format!("Could not open {target}: {e}"));
        }
    }

    /// Open a file or folder with editor setting `choice`
    /// (`rift_core::editors`): the viewer pane, the OS opener, or an
    /// installed editor. A folder never goes to the viewer, and a missing
    /// editor falls back to the viewer (files) or the OS opener (folders)
    /// with a toast saying so.
    pub(super) fn open_file_in(&mut self, path: &std::path::Path, choice: &str) {
        self.open_file_at(path, choice, None);
    }

    /// [`App::open_file_in`] at line `at.0` (1-based) and column `at.1`:
    /// an editor's CLI takes them (`Editor::command_at`), the viewer
    /// scrolls to the line.
    pub(super) fn open_file_at(
        &mut self,
        path: &std::path::Path,
        choice: &str,
        at: Option<(u32, Option<u32>)>,
    ) {
        use rift_core::editors;
        let viewer_ok = path.is_file();
        let line = at.map(|(l, _)| l);
        let col = at.and_then(|(_, c)| c);
        match choice.trim() {
            editors::RIFT if viewer_ok => self.open_viewer_at(path, line),
            "" | editors::SYSTEM | editors::RIFT => {
                self.open_target_external(&path.to_string_lossy())
            }
            id => match editors::by_id(id).filter(|e| e.installed()) {
                // RIFT_TEST_HEADLESS_EDITOR (tests): a fake editor on PATH
                // records its arguments instead of a real one taking focus
                Some(_)
                    if self.headless && std::env::var_os("RIFT_TEST_HEADLESS_EDITOR").is_none() =>
                {
                    log::info!("headless: not opening {} in {id}", path.display());
                    self.toast(format!(
                        "Headless: not opening {} in {}",
                        path.display(),
                        editors::label(id)
                    ));
                }
                Some(editor) => {
                    let (program, args) = editor.command_at(path, line, col);
                    log::info!("open {} in {}", path.display(), editor.label);
                    let spawned = std::process::Command::new(&program)
                        .args(&args)
                        .stdin(std::process::Stdio::null())
                        .spawn();
                    if let Err(e) = spawned {
                        self.toast_error(format!(
                            "Could not open {}: {program}: {e}",
                            editor.label
                        ));
                    }
                }
                None => {
                    self.toast(format!(
                        "{} is not installed; opening here instead",
                        editors::label(id)
                    ));
                    if viewer_ok {
                        self.open_viewer_at(path, line);
                    } else {
                        self.open_target_external(&path.to_string_lossy());
                    }
                }
            },
        }
    }

    /// Resolve a path token on output line `abs` of `pane` to an existing
    /// file (absolute, `~/…`, or relative to the directory the command that
    /// printed it ran in; the pane's current one for unattributed rows).
    fn resolve_path(pane: &PaneState, abs: u64, path: &str) -> Option<String> {
        use rift_core::block::OutputDir;
        let (origin, runs) = {
            let blocks = pane.session.blocks.lock().unwrap();
            let runs = (blocks.block_at(abs)).is_none_or(|b| Some(b.id) == blocks.running());
            (blocks.output_dir(abs), runs)
        };
        let (dir, remote) = match origin {
            OutputDir::Local(dir) => (Some(dir), false),
            // ran on another host (ssh): its paths are not on this disk
            OutputDir::Remote => (None, true),
            OutputDir::Unattributed => (
                pane.session.local_cwd(),
                pane.session
                    .cwd_remote
                    .load(std::sync::atomic::Ordering::Relaxed),
            ),
        };
        let inside = pane.wsl_view().and_then(|v| v.to_windows(path));
        let path = inside.as_deref().unwrap_or(path);
        // an agent that moved names files from its new folder; what it
        // printed before is from the old one
        let moved = (runs && !remote).then(|| pane.moved_agent_dir()).flatten();
        moved
            .and_then(|d| resolve_output_path(Some(&d), false, path))
            .or_else(|| resolve_output_path(dir.as_deref(), remote, path))
    }

    /// Hint mode: label every visible link, existing path and block header
    /// of the active tab; typing a label opens it (links, paths) or selects
    /// it (blocks); ⇧ + label copies instead.
    pub(super) fn start_hints(&mut self) {
        use crate::views::terminal::RowKind;
        let mut targets: Vec<([f32; 4], HintTarget)> = Vec::new();
        if let Some(tab) = self.win.tabs.get(self.win.active) {
            for pane in &tab.panes {
                let Some(g) = pane.last_grid else { continue };
                for (rect, url) in &pane.url_hits {
                    targets.push((*rect, HintTarget::Open(url.clone())));
                }
                // the sticky header stands in for a block scrolled off the top
                if let Some((rect, block)) = pane.sticky_hit {
                    targets.push((rect, HintTarget::Block(pane.session.id, block)));
                }
                for row in &pane.rows {
                    let RowKind::Grid { abs, content_x } = row.kind else {
                        continue;
                    };
                    // a path soft-wrapped onto the next rows: one hint where
                    // it starts
                    for (col, len, token) in terminal::session_path_tokens(&pane.session, abs) {
                        if let Some(path) = Self::resolve_path(pane, abs, &token) {
                            let rect = [
                                content_x + col as f32 * g.cell_w,
                                row.y,
                                len as f32 * g.cell_w,
                                g.line_h,
                            ];
                            targets.push((rect, HintTarget::Open(path)));
                        }
                    }
                }
            }
        }
        for h in &self.win.hits {
            if let ClickTarget::Block(pane, block) = h.target {
                targets.push((h.rect, HintTarget::Block(pane, block)));
            }
        }
        if targets.is_empty() {
            self.toast("No links, paths or blocks on screen".into());
            return;
        }
        let labels = hint_labels(targets.len());
        self.win.hints = Some(HintState {
            items: labels
                .into_iter()
                .zip(targets)
                .map(|(l, (r, t))| (l, r, t))
                .collect(),
            typed: String::new(),
        });
    }

    /// Hint-mode keys. Returns true when consumed.
    pub(super) fn handle_hint_key(&mut self, event: &input::KeyPress) {
        use winit::keyboard::{Key, NamedKey};
        let Some(state) = self.win.hints.as_mut() else {
            return;
        };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.win.hints = None;
                return;
            }
            Key::Named(NamedKey::Backspace) => {
                state.typed.pop();
                return;
            }
            _ => {}
        }
        let Some(c) = event
            .text
            .as_deref()
            .and_then(|t| t.chars().next())
            .filter(char::is_ascii_alphabetic)
        else {
            return;
        };
        let copy = c.is_ascii_uppercase() || self.win.modifiers.shift_key();
        state.typed.push(c.to_ascii_lowercase());
        let typed = state.typed.clone();
        if let Some((_, _, target)) = state.items.iter().find(|(l, _, _)| *l == typed) {
            let target = target.clone();
            self.win.hints = None;
            match target {
                HintTarget::Open(t) if copy => {
                    if self.copy_to_clipboard(t) {
                        self.toast_done("Copied".into());
                    }
                }
                HintTarget::Open(t) => self.open_target(&t),
                HintTarget::Block(pane, block) => {
                    let mut sticky = false;
                    if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                        tab.active_pane = pane;
                        if let Some(p) = tab.pane_mut(pane) {
                            p.selected_block = Some(block);
                            sticky = p.sticky_hit.is_some_and(|(_, b)| b == block);
                        }
                    }
                    // its header is off screen: bring it into view
                    if sticky {
                        self.jump_to_block(pane, block);
                    }
                    if copy {
                        self.handle_action_copy_block(pane, block);
                    }
                }
            }
        } else if !state.items.iter().any(|(l, _, _)| l.starts_with(&typed)) {
            self.win.hints = None;
        }
    }

    /// An existing file or directory named by the text under the pointer
    /// (resolved like `resolve_path`), with the line and column printed
    /// beside it (`file_link`: `x:12:3`, `x(12,3)`, `File "x", line 12`…).
    pub(super) fn path_under_mouse(
        &self,
        pane_id: PaneId,
    ) -> Option<(String, crate::file_link::At)> {
        use crate::views::terminal::RowKind;
        let pane = self.win.tabs.get(self.win.active)?.pane(pane_id)?;
        let g = pane.last_grid?;
        let (mx, my) = self.win.mouse;
        let row = pane.rows[crate::views::terminal::row_at(&pane.rows, my)?];
        let RowKind::Grid { abs, content_x } = row.kind else {
            return None;
        };
        let col = ((mx - content_x) / g.cell_w).floor();
        if col < 0.0 {
            return None;
        }
        // a path the program wrapped onto an indented row (Claude Code), or
        // the terminal soft-wrapped, is one path
        terminal::session_path_lines(&pane.session, abs, col as usize)
            .into_iter()
            .find_map(|(text, i)| {
                let link = crate::file_link::link_at(&text, i)?;
                Some((Self::resolve_path(pane, abs, &link.path)?, link.at()))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_links_query_is_not_logged() {
        let page = "https://auth.example.com/authorize?state=secret&code_challenge=x#y";
        assert_eq!(logged(page), "https://auth.example.com/authorize");
        assert_eq!(logged("https://example.com/#token"), "https://example.com/");
        assert_eq!(logged("/tmp/what?.txt"), "/tmp/what?.txt");
    }

    #[test]
    fn programs_are_revealed_not_opened() {
        use std::path::Path;
        assert_eq!(
            local_path_of("file:///tmp/My%20App.app"),
            Some("/tmp/My App.app".into())
        );
        assert_eq!(local_path_of("/tmp/100%25"), Some("/tmp/100%25".into()));
        assert_eq!(local_path_of("https://example.com/x.app"), None);
        // every spelling of a local file URL is a path, so a program behind
        // one is revealed (`file:/` with one slash used to reach the opener)
        for url in [
            "file:/x/Foo.app",
            "FILE:///x/Foo.app",
            "file://localhost/x/Foo.app",
            "File://LOCALHOST/x/Foo.app",
        ] {
            assert_eq!(local_path_of(url), Some("/x/Foo.app".into()), "{url}");
        }
        assert_eq!(local_path_of("file://server/x/Foo.app"), None);
        assert_eq!(local_path_of("file:x/Foo.app"), None);
        // what never reaches the OS opener
        for target in [
            "file://server/x/Foo.app",
            "x-apple.systempreferences:com.apple.preference",
            "ssh://host",
            "-a",
            "relative/doc.txt",
        ] {
            assert!(open_external(target).is_err(), "{target}");
        }
        assert_eq!(scheme_of("HTTPS://example.com").as_deref(), Some("https"));
        assert_eq!(scheme_of("/tmp/a:b"), None);
        for p in [
            "/x/Foo.app",
            "/x/run.COMMAND",
            "/x/a.workflow",
            "/x/t.terminal",
        ] {
            assert!(opens_as_program(Path::new(p)), "{p}");
        }
        assert!(!opens_as_program(Path::new("/x/notes.txt")));
        // an executable regular file is a program whatever its name
        let dir = std::env::temp_dir().join(format!("rift-exec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("tool");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        // (on Windows a file of no known kind is one)
        assert_eq!(opens_as_program(&exe), cfg!(windows));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(opens_as_program(&exe));
            // a harmless name linking to a bundle is the bundle
            let bundle = dir.join("Foo.app");
            std::fs::create_dir_all(&bundle).unwrap();
            let link = dir.join("readme.txt");
            std::os::unix::fs::symlink(&bundle, &link).unwrap();
            assert!(opens_as_program(&link));
        }
        // link files open whatever they point at
        for p in [
            "/x/a.fileloc",
            "/x/a.webloc",
            "/x/a.inetloc",
            "/x/A.prefPane",
        ] {
            assert!(opens_as_program(Path::new(p)), "{p}");
        }
        assert!(!opens_as_program(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn output_paths_never_resolve_against_the_local_disk_when_remote() {
        let dir = std::env::temp_dir().join(format!("rift-resolve-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "").unwrap();
        let d = dir.to_str().unwrap();
        let local = resolve_output_path(Some(d), false, "src/main.rs");
        assert_eq!(
            local,
            Some(
                dir.join("src")
                    .join("main.rs")
                    .to_string_lossy()
                    .into_owned()
            )
        );
        // same names, output from another host: no local file
        assert_eq!(resolve_output_path(Some(d), true, "src/main.rs"), None);
        assert_eq!(
            resolve_output_path(Some(d), true, &format!("{d}/src/main.rs")),
            None
        );
        assert_eq!(resolve_output_path(None, true, "~/src/main.rs"), None);
        // an absolute path needs no directory when local
        assert!(resolve_output_path(None, false, &format!("{d}/src/main.rs")).is_some());
        assert_eq!(resolve_output_path(None, false, "src/main.rs"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
