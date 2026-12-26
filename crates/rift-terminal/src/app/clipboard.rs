//! Copy, paste and files dropped on the window.

use super::*;

/// Writes of one copy before it counts as failed, and the wait between them
/// (`copy_rich_to_clipboard`: another process took the pasteboard meanwhile).
const COPY_TRIES: usize = 3;

const COPY_RETRY_WAIT: Duration = Duration::from_millis(10);

/// Put `text` (and `html` as the rich flavor) on the clipboard. macOS refuses a
/// write when another process (a clipboard manager, another app copying) takes
/// the pasteboard between its clear and the write ("NSPasteboard#writeObjects:
/// returned false"): measured 1.5% of copies under a pbcopy loop, none after a
/// retry.
fn write_clipboard(
    cb: &mut arboard::Clipboard,
    text: &str,
    html: Option<&str>,
) -> Result<(), arboard::Error> {
    retry_copy(|| match html {
        Some(html) => cb.set().html(html, Some(text)),
        None => cb.set_text(text),
    })
}

/// `write` up to [`COPY_TRIES`] times, [`COPY_RETRY_WAIT`] apart, until it succeeds.
fn retry_copy<E>(mut write: impl FnMut() -> Result<(), E>) -> Result<(), E> {
    let mut done = write();
    for _ in 1..COPY_TRIES {
        if done.is_ok() {
            break;
        }
        std::thread::sleep(COPY_RETRY_WAIT);
        done = write();
    }
    done
}

/// Lines of a large paste the confirmation shows.
const LARGE_PASTE_PREVIEW: usize = 5;

/// The large-paste confirmation's description: its size and line count.
pub(super) fn large_paste_description(text: &str) -> String {
    let lines = text.lines().count().max(1);
    let size = if text.len() >= 1024 * 1024 {
        format!("{:.1} MB", text.len() as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", text.len().div_ceil(1024))
    };
    format!(
        "{size}, {lines} line{}, will be pasted.",
        if lines == 1 { "" } else { "s" }
    )
}

impl App {
    /// The system clipboard, opened on first use; a backend that cannot be
    /// opened is reported once per attempt.
    pub(super) fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if let Err(e) = self.open_clipboard() {
            self.toast_error(format!("Clipboard unavailable: {e}"));
            return None;
        }
        self.clipboard.as_mut()
    }

    /// Open the system clipboard if it is not yet; why not (logged).
    fn open_clipboard(&mut self) -> Result<(), String> {
        if self.fault_clipboard {
            let e = "no clipboard backend (script fault)";
            log::warn!("clipboard unavailable: {e}");
            return Err(e.into());
        }
        if self.clipboard.is_none() {
            match arboard::Clipboard::new() {
                Ok(cb) => self.clipboard = Some(cb),
                Err(e) => {
                    log::warn!("clipboard unavailable: {e}");
                    return Err(e.to_string());
                }
            }
        }
        Ok(())
    }

    /// Copy `text`; `false` (after telling the user) when it failed.
    /// Copy the file viewer's text: with `selection`, the selected lines
    /// (the edit buffer's selection while editing) when there are some;
    /// otherwise the whole file.
    pub(super) fn copy_viewer(&mut self, selection: bool) {
        let v = &self.win.viewer;
        let picked = if !selection {
            None
        } else if let Some(e) = &v.edit {
            // a text editor's ⌘C: the selection or nothing (as its own key)
            let Some(t) = e.buffer.selected_text().map(str::to_string) else {
                return;
            };
            Some(t)
        } else {
            v.selected_text()
        };
        let (text, what) = match picked {
            Some(t) => {
                let n = t.split('\n').count();
                (
                    t,
                    format!("Copied {n} line{}", if n == 1 { "" } else { "s" }),
                )
            }
            None => match v.contents() {
                Some(t) => (t, "Copied file contents".to_string()),
                None => {
                    self.toast("Nothing to copy: this file shows no text".into());
                    return;
                }
            },
        };
        if self.copy_to_clipboard(text) {
            self.toast_done(what);
        }
    }

    pub(super) fn copy_to_clipboard(&mut self, text: String) -> bool {
        self.copy_rich_to_clipboard(text, None)
    }

    /// Copy `text`, with `html` beside it as the rich flavor when given.
    pub(super) fn copy_rich_to_clipboard(&mut self, text: String, html: Option<String>) -> bool {
        if self.headless && !self.fault_clipboard {
            self.headless_clipboard = text;
            self.headless_clipboard_html = html.unwrap_or_default();
            self.headless_files.clear();
            return true;
        }
        // a failure keeps what was copied: the toast's Retry copies it again
        let done = match self.open_clipboard() {
            Err(_) => Err("clipboard unavailable".to_string()),
            Ok(()) => match self.clipboard.as_mut() {
                Some(cb) => write_clipboard(cb, &text, html.as_deref()).map_err(|e| {
                    log::warn!("clipboard set failed: {e}");
                    e.to_string()
                }),
                None => Err("clipboard unavailable".to_string()),
            },
        };
        match done {
            Ok(()) => true,
            Err(e) => {
                self.toast_with(
                    crate::views::confirm::ToastKind::Error,
                    format!("Couldn't copy: {e}"),
                    ToastAction::RetryCopy,
                    (text, html),
                );
                false
            }
        }
    }

    /// The clipboard's text (a headless run's private one); `None` when it
    /// holds none or cannot be read.
    pub(super) fn clipboard_text(&mut self) -> Option<String> {
        if self.headless && !self.fault_clipboard {
            return Some(self.headless_clipboard.clone());
        }
        self.clipboard().and_then(|cb| cb.get_text().ok())
    }

    /// The shell that reads what is pasted into the active pane, and whether
    /// it runs inside WSL.
    fn active_shell_kind(&self) -> (rift_core::shell_env::ShellKind, bool) {
        self.win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .map_or((rift_core::shell_env::ShellKind::Bash, false), |p| {
                (p.shell_kind(), p.in_wsl())
            })
    }

    pub(super) fn paste_from_clipboard(&mut self) {
        if self.headless && !self.fault_clipboard {
            let (kind, wsl) = self.active_shell_kind();
            match input::pasted_files_text(kind, wsl, &self.headless_files) {
                Some(paths) => self.paste_paths(&paths),
                None => self.paste_text(&self.headless_clipboard.clone()),
            }
            return;
        }
        let (kind, wsl) = self.active_shell_kind();
        let Some(cb) = self.clipboard() else {
            return;
        };
        // files copied in the file manager: their paths (the clipboard's
        // text is only the file name, its image only the file's icon)
        if let Some(text) = cb
            .get()
            .file_list()
            .ok()
            .and_then(|paths| input::pasted_files_text(kind, wsl, &paths))
        {
            self.paste_paths(&text);
            return;
        }
        let text = match cb.get_text() {
            Ok(text) => text,
            // empty or non-text clipboard (an image): an empty paste, which
            // programs like Claude Code answer by reading the image
            Err(arboard::Error::ContentNotAvailable) => String::new(),
            Err(e) => {
                log::warn!("clipboard read failed: {e}");
                self.toast_error(format!("Could not paste: {e}"));
                return;
            }
        };
        self.paste_text(&text);
    }

    /// Paste `text` into the active pane: the owned editor when it is live,
    /// else the PTY (bracketed when the app asked for it; mirrored to
    /// synchronized panes). `trim_paste` drops its trailing blanks first;
    /// one over `large_paste_warning` asks first.
    pub(super) fn paste_text(&mut self, text: &str) {
        self.paste_checked(text, false, self.config.trim_paste);
    }

    /// Shell-quoted file paths (copied or dropped files): never trimmed,
    /// the space after the last one is meant.
    fn paste_paths(&mut self, text: &str) {
        self.paste_checked(text, false, false);
    }

    /// [`Self::paste_text`]; `large_ok`: the large-paste question was
    /// answered; `trim`: drop trailing blanks.
    pub(super) fn paste_checked(&mut self, text: &str, large_ok: bool, trim: bool) {
        let text = if trim && !text.is_empty() {
            let trimmed = text.trim_end();
            if trimmed.is_empty() {
                return;
            }
            trimmed
        } else {
            text
        };
        if text.is_empty() {
            // only a program reading bracketed pastes sees an empty one
            let settings = self.win.settings.open;
            // (the composer's program too: Claude Code and Codex read an
            // image on the clipboard when an empty paste arrives)
            if !settings
                && (!self.win.editor_active || self.composing_pane().is_some())
                && let Some(id) = self
                    .win
                    .tabs
                    .get(self.win.active)
                    .and_then(|t| t.active())
                    .map(|p| p.session.id)
                && !self.mac_used(id)
            {
                self.paste_here(id, text);
            }
            return;
        }
        // the key of an AI account (Settings › AI limits)
        if self.paste_into_ai_dialog(text) {
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        // the review panel's commit message
        if self.win.review.commit_focus && self.review_visible() {
            let clean = input::sanitize_editor_paste(text).replace('\t', "    ");
            self.win.review.commit_msg.push_str(&clean);
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        // a Settings text field while it is edited
        if self.paste_into_text_edit(text) {
            return;
        }
        // the relay field while it is edited (one line, no controls)
        if self.win.settings.open
            && let Some(draft) = self.win.settings.remote.relay_edit.as_mut()
        {
            if std::mem::take(&mut self.win.settings.text_all_selected) {
                draft.clear();
            }
            let clean: String = text.trim().chars().filter(|c| !c.is_control()).collect();
            if draft.len() + clean.len() <= MAX_RELAY_URL {
                draft.push_str(&clean);
            }
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        // no field is edited: the search, as typing does
        if self.paste_into_settings_search(text) {
            return;
        }
        if let Some(id) = self.active_pane_id()
            && (self.refuse_read_only(id) || (!self.win.editor_active && self.mac_used(id)))
        {
            return;
        }
        if !large_ok
            && let Some(limit) = self.config.large_paste_bytes()
            && text.len() > limit
            && let Some(pane) = self.active_pane_id()
        {
            // the dialog's preview: the first lines, secrets masked over the
            // whole text (a private key's body lines match only with its
            // header and footer)
            let preview = rift_core::secrets::mask(text)
                .lines()
                .take(LARGE_PASTE_PREVIEW)
                .map(|l| l.chars().take(200).collect())
                .collect();
            self.win.confirm = Some(ConfirmClose {
                opened: Instant::now(),
                focus_cancel: false,
                action: ConfirmAction::LargePaste {
                    pane,
                    text: text.to_string(),
                },
                commands: preview,
            });
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        let editor_active = self.win.editor_active;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return;
        };
        if editor_active {
            let clean = input::sanitize_editor_paste(text);
            if pane.editor.has_extra() {
                pane.editor.paste_at_carets(&clean);
            } else {
                pane.editor.insert(&clean);
            }
            pane.selected_block = None;
            self.update_completions();
            return;
        }
        let id = pane.session.id;
        // unbracketed: every newline presses Enter, so ask before sending
        // more than one line to any recipient without bracketed paste
        let unbracketed = self.raw_targets(id).into_iter().any(|t| {
            self.win
                .tabs
                .iter()
                .find_map(|tab| tab.pane(t))
                .is_some_and(|p| !bracketed_paste_on(p))
        });
        if unbracketed && self.config.confirm_multiline_paste && input::paste_submits_lines(text) {
            // shown and read aloud as the screen would: secrets masked
            let commands = rift_core::secrets::mask(text)
                .lines()
                .map(str::to_string)
                .collect();
            self.win.confirm = Some(ConfirmClose {
                opened: Instant::now(),
                focus_cancel: false,
                action: ConfirmAction::Paste {
                    pane: id,
                    text: text.to_string(),
                    synced: true,
                },
                commands,
            });
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        self.paste_here(id, text);
    }

    /// [`Self::paste_raw`] by someone at this computer, who used `pane`: a
    /// synchronized sibling whose program a phone has is taken back, and
    /// gets no text.
    pub(super) fn paste_here(&mut self, pane: PaneId, text: &str) {
        let mut targets = self.raw_targets(pane);
        targets.retain(|t| *t == pane || !self.mac_used(*t));
        self.paste_to(targets, text);
    }

    /// Paste into `pane`'s program and its raw synchronized siblings, each
    /// framed for its own bracketed-paste mode.
    pub(super) fn paste_raw(&mut self, pane: PaneId, text: &str) {
        self.paste_to(self.raw_targets(pane), text);
    }

    fn paste_to(&mut self, targets: Vec<PaneId>, text: &str) {
        for target in targets {
            if let Some((_, tab)) = self.find_tab_of_pane(target)
                && let Some(p) = tab.pane_mut(target)
            {
                let bracketed = bracketed_paste_on(p);
                if text.is_empty() && !bracketed {
                    continue;
                }
                let bytes = input::paste_bytes(text, bracketed);
                p.view_offset = 0;
                p.session.write(&bytes);
            }
        }
    }

    /// Files dropped on the window: their shell-quoted paths are pasted.
    pub(super) fn drop_file(&mut self, path: &std::path::Path) {
        let (kind, wsl) = self.active_shell_kind();
        let text = input::paths_text(kind, wsl, &[path.to_path_buf()]);
        self.paste_paths(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy the clipboard refused (another process took it meanwhile) is
    /// written again: two refusals still copy, three report the error.
    #[test]
    fn a_refused_copy_is_tried_again() {
        let mut calls = 0;
        let r: Result<(), &str> = retry_copy(|| {
            calls += 1;
            if calls < 3 { Err("refused") } else { Ok(()) }
        });
        assert_eq!((r, calls), (Ok(()), 3));
        let mut calls = 0;
        let r: Result<(), &str> = retry_copy(|| {
            calls += 1;
            Err("refused")
        });
        assert_eq!((r, calls), (Err("refused"), COPY_TRIES));
        let mut calls = 0;
        let _ = retry_copy(|| {
            calls += 1;
            Ok::<(), ()>(())
        });
        assert_eq!(calls, 1);
    }

    /// Rift's copy on the real macOS clipboard while another process keeps
    /// writing it (as a clipboard manager does): every copy lands. Touches
    /// the user's clipboard (saved and put back), so run by hand:
    /// `cargo test -p rift-terminal copies_land_while -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn copies_land_while_another_process_writes_the_clipboard() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let saved = std::process::Command::new("pbpaste")
            .output()
            .unwrap()
            .stdout;
        let stop = Arc::new(AtomicBool::new(false));
        let other = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut i = 0;
                while !stop.load(Ordering::Relaxed) {
                    let mut p = std::process::Command::new("pbcopy")
                        .stdin(std::process::Stdio::piped())
                        .spawn()
                        .unwrap();
                    use std::io::Write;
                    let _ = p
                        .stdin
                        .take()
                        .unwrap()
                        .write_all(format!("other{i}").as_bytes());
                    let _ = p.wait();
                    i += 1;
                }
            })
        };
        let mut cb = arboard::Clipboard::new().unwrap();
        let mut failed = Vec::new();
        for i in 0..2000 {
            let html = format!("<b>x{i}</b>");
            let r = write_clipboard(
                &mut cb,
                &format!("x{i}"),
                (i % 2 == 0).then_some(html.as_str()),
            );
            if let Err(e) = r {
                failed.push(e.to_string());
            }
        }
        stop.store(true, Ordering::Relaxed);
        other.join().unwrap();
        let mut p = std::process::Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        p.stdin.take().unwrap().write_all(&saved).unwrap();
        p.wait().unwrap();
        assert!(
            failed.is_empty(),
            "{} of 2000 copies failed: {:?}",
            failed.len(),
            failed.first()
        );
    }

    #[test]
    fn a_large_paste_is_described_by_size_and_lines() {
        assert_eq!(
            large_paste_description(&"x".repeat(6000)),
            "6 KB, 1 line, will be pasted."
        );
        assert_eq!(
            large_paste_description(&"ab\n".repeat(1_000_000)),
            "2.9 MB, 1000000 lines, will be pasted."
        );
        assert_eq!(
            large_paste_description("a\nb"),
            "1 KB, 2 lines, will be pasted."
        );
    }
}
