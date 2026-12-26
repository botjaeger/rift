//! Scripted input driver (`rift-terminal --script <file>`).
//!
//! Synthesizes key and mouse events through the app's *real* routing
//! (`App::on_key`, `App::on_left`, …) and captures rendered frames to PNG,
//! so every UI feature can be exercised and verified headlessly and
//! repeatably — no accessibility permissions, no synthetic OS events that
//! could land in another application.
//!
//! One command per line, `#` starts a comment:
//!
//! ```text
//! wait 500                 # sleep before the next step (ms)
//! key cmd+t                # one chord (same syntax as [keybindings])
//! keyup a                  # release of a key (kitty event reporting)
//! keyrepeat 5 cmd+left     # a held key: one press, then 4 auto-repeats
//! type echo hello          # characters; `\n` submits (Enter)
//! shot /tmp/frame.png      # capture the next rendered frame
//! dump /tmp/state.txt      # write a textual state snapshot
//! resize 900 600           # logical window size
//! move 400 300             # pointer to logical coords
//! click 400 300            # left click (move + press + release)
//! click tab:2              # any pointer step (move, click, dblclick,
//!                          # rclick, mclick, press, release) at the
//!                          # centre of tab 2 as last drawn (`tab:2+30`:
//!                          # 30 px right of it), whatever the tab widths
//! dblclick on:Group 1 group, 2 tabs  # a pointer step at the centre of the
//!                          # control the accessibility tree names
//! click_on Restart         # left click at the centre of the control
//!                          # the accessibility tree labels so
//!                          # (layout-proof; a real pointer click)
//! dblclick 400 300         # double click (word selection)
//! rclick 400 300           # right click (block context menu)
//! mclick 400 300           # middle click (paste, or reported to the program)
//! drag 100 200 400 200     # left-drag between two points
//! press 100 200            # left button down at a point (hold: use `move`, `release`)
//! release 400 200          # left button up at a point
//! scroll 5                 # wheel: +N lines up, −N down
//! scroll 0 -4              # optional 2nd number: sideways, +N left, −N right
//! sh touch /tmp/x          # run a shell command synchronously
//! focus off                # pretend the window lost/gained focus
//! ime 한글                  # text committed by an input method
//! preedit 하                # IME composition in progress ("" clears)
//! drop /tmp/my file.txt     # a file dropped on the window
//! paste a\nb                # clipboard paste into the active pane (`\n` = newline)
//! copyfiles /tmp/a.txt|/tmp/b c.png  # files on the (headless) clipboard, as
//!                          # the file manager copies them; ⌘V pastes them
//! clipboard other text      # the (headless) clipboard's text, as another app
//!                          # copying it would leave it
//! menu action:new_tab       # choose a menu bar item by id (macOS)
//! mods alt                  # hold modifiers for mouse steps (`mods none`)
//! wait_prompt              # block until the shell shows its first prompt
//! wait_widget r             # block until the shell reports its ⌃R widget
//! wait_file /tmp/done 600000  # until a file exists (or the ms timeout);
//!                          # unlike `sh`, the app keeps running meanwhile
//! new_window               # open a window (as ⌘N); it takes focus
//! window 1                 # focus window 1 (0 = the first, in opening
//!                          # order)
//! close_window             # close the focused window (as its close
//!                          # button: the last one quits)
//! drag_tab 0 1 new         # drag tab 1 of window 0 out of every window
//!                          # (a window of its own)
//! drag_tab 0 1 2 0         # drag it onto window 2's tab strip, before
//!                          # its tab 0 (no index: after the last tab);
//!                          # a real press, motion and release, so with
//!                          # `--headless` (windows apart on a pretend
//!                          # desktop) the release lands where asked
//! hotkey                   # what the global hotkey does: shows or hides
//!                          # the drop-down window (`hotkey_window`); the
//!                          # shown drop-down window takes focus
//! link rift://action/new_tab?path=/tmp  # open a `rift://` link, as
//!                          # macOS or a second process hands it over
//! a11y click Match case    # an assistive-technology action request
//!                          # (click, focus, blur, expand, collapse,
//!                          # scroll_into_view, show_context_menu,
//!                          # increment, decrement) on the
//!                          # accessibility node with that label, as
//!                          # VoiceOver or Orca sends it
//! fault clipboard          # headless only: the clipboard backend is
//!                          # unavailable (`opener`: the OS opener is
//!                          # missing; `slow_load MS`: the file viewer's
//!                          # background read takes MS longer, so its
//!                          # loading state can be shot; `slow_palette MS`:
//!                          # the palette's listing of other windows takes
//!                          # MS longer, so its loading state can be shot;
//!                          # `none` clears all)
//! quit                     # exit the app
//! ```
//!
//! Steps act on the focused window, as typing does: the one `window` or
//! `new_window` (or ⌘N) focused last. `dump` lists every window.
//!
//! `--headless` (debugging/testing) keeps every window hidden and
//! unfocused: `shot` still renders offscreen, the clipboard is private to
//! the run, and links, window-manager actions and the global hotkey are
//! skipped (see `App::headless`).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use winit::keyboard::{Key, ModifiersState, NamedKey};

use crate::input::KeyPress;

impl Step {
    /// The step as the log names it: text that is pasted can be a key or a
    /// password, so only its length is told.
    pub fn logged(&self) -> String {
        match self {
            Step::Paste(t) => format!("Paste({} characters)", t.chars().count()),
            Step::Clipboard(t) => format!("Clipboard({} characters)", t.chars().count()),
            step => format!("{step:?}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Wait(u64),
    Key(String),
    /// A held chord: one press, then `n - 1` auto-repeat presses.
    KeyRepeat(u32, String),
    KeyUp(String),
    Type(String),
    Shot(PathBuf),
    Dump(PathBuf),
    Resize(u32, u32),
    Move(f32, f32),
    Click(f32, f32),
    /// A left click at the centre of the control the accessibility tree
    /// names `label` (a real pointer click, unlike `a11y click`).
    ClickOn(String),
    DoubleClick(f32, f32),
    RightClick(f32, f32),
    MiddleClick(f32, f32),
    Drag(f32, f32, f32, f32),
    Press(f32, f32),
    Release(f32, f32),
    Scroll(f32, f32),
    Sh(String),
    Focus(bool),
    Ime(String),
    Preedit(String),
    Drop(PathBuf),
    Paste(String),
    /// Files on the headless clipboard (`|`-separated paths).
    CopyFiles(Vec<PathBuf>),
    /// Text on the headless clipboard, as another app copied it.
    Clipboard(String),
    Menu(String),
    Mods(String),
    WaitPrompt,
    /// Until the shell reports its binding for a widget key.
    WaitWidget(rift_core::shell_widget::WidgetKey),
    /// Until the path exists, or the timeout (ms) passes.
    WaitFile(PathBuf, u64),
    /// Open a window (it takes focus).
    NewWindow,
    /// Focus window n (opening order, from 0).
    Window(usize),
    /// Close the focused window.
    CloseWindow,
    /// Drag a tab out of its window (opening order, tab index) onto
    /// another window's strip at an index (none: last), or, with no target
    /// window, out of every window.
    DragTab {
        from: usize,
        tab: usize,
        to: Option<usize>,
        index: Option<usize>,
    },
    /// The global hotkey's action (the drop-down window with
    /// `hotkey_window`, else the app's show/hide).
    Hotkey,
    /// Open a `rift://` link.
    Link(String),
    /// An accessibility action request on the node with this label.
    A11y(accesskit::Action, String),
    /// Headless fault injection: `clipboard`, `opener`, `slow_load MS`,
    /// `slow_palette MS` or `none`.
    Fault(String),
    /// A pointer step at tab `tab`'s centre as last drawn, `dx` px across
    /// (`click tab:2`): the step's own point is replaced when it runs.
    AtTab {
        step: Box<Step>,
        tab: usize,
        dx: f32,
    },
    /// A pointer step at the centre of the control the accessibility tree
    /// names (`dblclick on:Label`).
    AtLabel {
        step: Box<Step>,
        label: String,
    },
    Quit,
}

impl Step {
    /// This pointer step at another point (other steps unchanged).
    pub fn at(self, x: f32, y: f32) -> Step {
        match self {
            Step::Move(..) => Step::Move(x, y),
            Step::Click(..) => Step::Click(x, y),
            Step::DoubleClick(..) => Step::DoubleClick(x, y),
            Step::RightClick(..) => Step::RightClick(x, y),
            Step::MiddleClick(..) => Step::MiddleClick(x, y),
            Step::Press(..) => Step::Press(x, y),
            Step::Release(..) => Step::Release(x, y),
            other => other,
        }
    }
}

/// `tab:N`, `tab:N+D` or `tab:N-D`: the tab index and the offset.
fn tab_anchor(rest: &str) -> Option<(usize, f32)> {
    let a = rest.strip_prefix("tab:")?;
    let cut = a.find(['+', '-']).unwrap_or(a.len());
    let tab = a[..cut].parse().ok()?;
    let dx = if cut < a.len() {
        a[cut..].parse().ok()?
    } else {
        0.0
    };
    Some((tab, dx))
}

/// Delay between consecutive input steps so the app (and the shell behind
/// the PTY) can react before the next one lands.
const STEP_GAP: Duration = Duration::from_millis(40);
/// A capture needs a redraw to happen first.
const SHOT_GAP: Duration = Duration::from_millis(200);

pub struct Script {
    steps: Vec<Step>,
    idx: usize,
    due: Instant,
    /// When the current `wait_prompt` started (for its timeout).
    waiting_since: Option<Instant>,
}

impl Script {
    pub fn load(path: &std::path::Path) -> Result<Script, String> {
        let src = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let steps = parse(&src)?;
        Ok(Script {
            steps,
            idx: 0,
            // let the shell come up before the first step
            due: Instant::now() + Duration::from_millis(1500),
            waiting_since: None,
        })
    }

    pub fn is_done(&self) -> bool {
        self.idx >= self.steps.len()
    }

    /// When the next step should run (None once exhausted).
    pub fn due(&self) -> Option<Instant> {
        (!self.is_done()).then_some(self.due)
    }

    /// Re-run the step that was just taken after `delay`, unless it has
    /// been retrying for longer than `timeout`. Returns true when it gave
    /// up (the script moves on).
    pub fn rearm_wait(&mut self, delay: Duration, timeout: Duration) -> bool {
        let now = Instant::now();
        let since = *self.waiting_since.get_or_insert(now);
        if now.duration_since(since) > timeout {
            log::warn!("script: wait timed out");
            self.waiting_since = None;
            return true;
        }
        self.idx = self.idx.saturating_sub(1);
        self.due = now + delay;
        false
    }

    /// Pop the next step if it is due.
    pub fn take_due(&mut self, now: Instant) -> Option<Step> {
        if self.is_done() || now < self.due {
            return None;
        }
        let step = self.steps[self.idx].clone();
        self.idx += 1;
        if !matches!(
            step,
            Step::WaitPrompt | Step::WaitWidget(..) | Step::WaitFile(..)
        ) {
            self.waiting_since = None;
        }
        self.due = now
            + match step {
                Step::Wait(ms) => Duration::from_millis(ms),
                Step::Shot(_) => SHOT_GAP,
                _ => STEP_GAP,
            };
        Some(step)
    }
}

pub fn parse(src: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, raw) in src.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (cmd, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let bad = |what: &str| format!("line {}: {what}: {raw:?}", n + 1);
        let nums = |k: usize| -> Result<Vec<f32>, String> {
            let v: Vec<f32> = rest
                .split_whitespace()
                .map(|s| s.parse::<f32>())
                .collect::<Result<_, _>>()
                .map_err(|_| bad("expected numbers"))?;
            if v.len() != k {
                return Err(bad(&format!("expected {k} numbers")));
            }
            Ok(v)
        };
        // a pointer step anchored on a tab (`click tab:2`)
        if matches!(
            cmd,
            "move" | "click" | "dblclick" | "rclick" | "mclick" | "press" | "release"
        ) && (rest.starts_with("tab:") || rest.starts_with("on:"))
        {
            let step = match cmd {
                "move" => Step::Move(0.0, 0.0),
                "click" => Step::Click(0.0, 0.0),
                "dblclick" => Step::DoubleClick(0.0, 0.0),
                "rclick" => Step::RightClick(0.0, 0.0),
                "mclick" => Step::MiddleClick(0.0, 0.0),
                "press" => Step::Press(0.0, 0.0),
                _ => Step::Release(0.0, 0.0),
            };
            let step = Box::new(step);
            steps.push(match rest.strip_prefix("on:") {
                Some(label) if !label.trim().is_empty() => Step::AtLabel {
                    step,
                    label: label.trim().to_string(),
                },
                Some(_) => return Err(bad("expected on:LABEL")),
                None => {
                    let (tab, dx) = tab_anchor(rest).ok_or_else(|| bad("expected tab:N[+D]"))?;
                    Step::AtTab { step, tab, dx }
                }
            });
            continue;
        }
        let step = match cmd {
            "wait" => Step::Wait(rest.parse().map_err(|_| bad("expected ms"))?),
            "key" => {
                if rest.is_empty() {
                    return Err(bad("expected chord"));
                }
                Step::Key(rest.to_string())
            }
            "keyrepeat" => {
                let (n, chord) = rest
                    .split_once(' ')
                    .ok_or_else(|| bad("expected count and chord"))?;
                let n: u32 = n.parse().map_err(|_| bad("expected count"))?;
                if n == 0 || chord.trim().is_empty() {
                    return Err(bad("expected count and chord"));
                }
                Step::KeyRepeat(n, chord.trim().to_string())
            }
            "keyup" => {
                if rest.is_empty() {
                    return Err(bad("expected chord"));
                }
                Step::KeyUp(rest.to_string())
            }
            "type" => Step::Type(unescape(rest)),
            "shot" => Step::Shot(PathBuf::from(rest)),
            "dump" => Step::Dump(PathBuf::from(rest)),
            "resize" => {
                let v = nums(2)?;
                Step::Resize(v[0] as u32, v[1] as u32)
            }
            "move" => {
                let v = nums(2)?;
                Step::Move(v[0], v[1])
            }
            "click_on" if !rest.is_empty() => Step::ClickOn(rest.trim().to_string()),
            "click" => {
                let v = nums(2)?;
                Step::Click(v[0], v[1])
            }
            "dblclick" => {
                let v = nums(2)?;
                Step::DoubleClick(v[0], v[1])
            }
            "rclick" => {
                let v = nums(2)?;
                Step::RightClick(v[0], v[1])
            }
            "mclick" => {
                let v = nums(2)?;
                Step::MiddleClick(v[0], v[1])
            }
            "drag" => {
                let v = nums(4)?;
                Step::Drag(v[0], v[1], v[2], v[3])
            }
            "press" => {
                let v = nums(2)?;
                Step::Press(v[0], v[1])
            }
            "release" => {
                let v = nums(2)?;
                Step::Release(v[0], v[1])
            }
            "scroll" => {
                // optional second number: sideways (+N left, −N right)
                let v: Vec<f32> = rest
                    .split_whitespace()
                    .map(|s| s.parse::<f32>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| bad("expected numbers"))?;
                match v[..] {
                    [y] => Step::Scroll(y, 0.0),
                    [y, x] => Step::Scroll(y, x),
                    _ => return Err(bad("expected 1 or 2 numbers")),
                }
            }
            "sh" => Step::Sh(rest.to_string()),
            "focus" => Step::Focus(matches!(rest, "on" | "true" | "1")),
            "ime" => Step::Ime(unescape(rest)),
            "preedit" => Step::Preedit(unescape(rest)),
            "drop" => Step::Drop(PathBuf::from(rest)),
            "paste" => Step::Paste(unescape(rest)),
            "copyfiles" => Step::CopyFiles(rest.split('|').map(PathBuf::from).collect()),
            "clipboard" => Step::Clipboard(unescape(rest)),
            "menu" => Step::Menu(rest.to_string()),
            "mods" => Step::Mods(rest.to_string()),
            "wait_prompt" => Step::WaitPrompt,
            "wait_widget" => Step::WaitWidget(match rest {
                "r" => rift_core::shell_widget::WidgetKey::History,
                "t" => rift_core::shell_widget::WidgetKey::Files,
                "c" => rift_core::shell_widget::WidgetKey::Cd,
                _ => return Err(bad("expected r, t or c")),
            }),
            "wait_file" => {
                let (path, ms) = match rest.rsplit_once(char::is_whitespace) {
                    Some((p, ms)) if ms.parse::<u64>().is_ok() => (p, ms.parse().unwrap()),
                    _ => (rest, 60_000),
                };
                if path.is_empty() {
                    return Err(bad("expected a path"));
                }
                Step::WaitFile(PathBuf::from(path), ms)
            }
            "new_window" => Step::NewWindow,
            "window" => Step::Window(rest.parse().map_err(|_| bad("expected a window number"))?),
            "close_window" => Step::CloseWindow,
            "drag_tab" => {
                let words: Vec<&str> = rest.split_whitespace().collect();
                let num = |s: &str| s.parse::<usize>().map_err(|_| bad("expected numbers"));
                match words[..] {
                    [from, tab, "new"] => Step::DragTab {
                        from: num(from)?,
                        tab: num(tab)?,
                        to: None,
                        index: None,
                    },
                    [from, tab, to] => Step::DragTab {
                        from: num(from)?,
                        tab: num(tab)?,
                        to: Some(num(to)?),
                        index: None,
                    },
                    [from, tab, to, index] => Step::DragTab {
                        from: num(from)?,
                        tab: num(tab)?,
                        to: Some(num(to)?),
                        index: Some(num(index)?),
                    },
                    _ => return Err(bad("expected <window> <tab> <window|new> [index]")),
                }
            }
            "hotkey" => Step::Hotkey,
            "link" if !rest.is_empty() => Step::Link(rest.to_string()),
            "a11y" => {
                use accesskit::Action as A;
                let (action, label) = rest
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| bad("expected an action and a label"))?;
                let action = match action {
                    "click" => A::Click,
                    "focus" => A::Focus,
                    "blur" => A::Blur,
                    "expand" => A::Expand,
                    "collapse" => A::Collapse,
                    "scroll_into_view" => A::ScrollIntoView,
                    "show_context_menu" => A::ShowContextMenu,
                    "increment" => A::Increment,
                    "decrement" => A::Decrement,
                    other => return Err(bad(&format!("unknown a11y action {other:?}"))),
                };
                Step::A11y(action, label.trim().to_string())
            }
            "fault" => match rest.split_once(' ') {
                Some((kind @ ("slow_load" | "slow_palette"), ms))
                    if ms.trim().parse::<u64>().is_ok() =>
                {
                    Step::Fault(format!("{kind} {}", ms.trim()))
                }
                _ if matches!(rest, "clipboard" | "opener" | "none") => {
                    Step::Fault(rest.to_string())
                }
                _ => {
                    return Err(bad(
                        "expected clipboard, opener, slow_load MS, slow_palette MS or none",
                    ));
                }
            },
            "quit" => Step::Quit,
            other => return Err(bad(&format!("unknown command {other:?}"))),
        };
        steps.push(step);
    }
    Ok(steps)
}

/// `\n` → newline (Enter), `\\` → backslash; anything else verbatim.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn named(key: &str) -> Option<NamedKey> {
    Some(match key {
        "tab" => NamedKey::Tab,
        "left" => NamedKey::ArrowLeft,
        "right" => NamedKey::ArrowRight,
        "up" => NamedKey::ArrowUp,
        "down" => NamedKey::ArrowDown,
        "pageup" => NamedKey::PageUp,
        "pagedown" => NamedKey::PageDown,
        "home" => NamedKey::Home,
        "end" => NamedKey::End,
        "enter" | "return" => NamedKey::Enter,
        "escape" | "esc" => NamedKey::Escape,
        "space" => NamedKey::Space,
        "backspace" => NamedKey::Backspace,
        "delete" => NamedKey::Delete,
        "insert" => NamedKey::Insert,
        "f1" => NamedKey::F1,
        "f2" => NamedKey::F2,
        "f3" => NamedKey::F3,
        "f4" => NamedKey::F4,
        "f5" => NamedKey::F5,
        "f6" => NamedKey::F6,
        "f7" => NamedKey::F7,
        "f8" => NamedKey::F8,
        "f9" => NamedKey::F9,
        "f10" => NamedKey::F10,
        "f11" => NamedKey::F11,
        "f12" => NamedKey::F12,
        _ => return None,
    })
}

/// Turn a chord (`cmd+shift+t`, `enter`, `ctrl+c`, `a`) into the key press
/// and modifier state winit would have delivered.
pub fn key_press(chord: &str) -> Option<(KeyPress, ModifiersState)> {
    let b = rift_core::keybindings::Binding::parse(chord)?;
    let mut mods = ModifiersState::empty();
    if b.ctrl {
        mods |= ModifiersState::CONTROL;
    }
    if b.shift {
        mods |= ModifiersState::SHIFT;
    }
    if b.alt {
        mods |= ModifiersState::ALT;
    }
    if b.cmd {
        mods |= ModifiersState::SUPER;
    }
    let press = if let Some(n) = named(&b.key) {
        let text = match n {
            NamedKey::Space => Some(" ".to_string()),
            NamedKey::Enter => Some("\r".to_string()),
            NamedKey::Tab => Some("\t".to_string()),
            _ => None,
        };
        KeyPress::new(
            Key::Named(n),
            if b.ctrl || b.cmd { None } else { text },
            Some(Key::Named(n)),
        )
    } else {
        let mut c = b.key.chars();
        let ch = c.next()?;
        if c.next().is_some() {
            return None;
        }
        let ch = if b.shift { ch.to_ascii_uppercase() } else { ch };
        let s = ch.to_string();
        KeyPress::new(
            Key::Character(s.clone().into()),
            if b.ctrl || b.cmd { None } else { Some(s) },
            Some(Key::Character(b.key.clone().into())),
        )
    };
    Some((press, mods))
}

/// A plain typed character (as delivered by the OS for `type` text).
pub fn char_press(ch: char) -> (KeyPress, ModifiersState) {
    let s = ch.to_string();
    // winit reports the space bar as a named key carrying " "
    if ch == ' ' {
        return (
            KeyPress::new(Key::Named(NamedKey::Space), Some(s), None),
            ModifiersState::empty(),
        );
    }
    let mods = if ch.is_ascii_uppercase() {
        ModifiersState::SHIFT
    } else {
        ModifiersState::empty()
    };
    (
        KeyPress::new(
            Key::Character(s.clone().into()),
            Some(s.clone()),
            Some(Key::Character(s.to_lowercase().into())),
        ),
        mods,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_gets_no_pasted_text() {
        for step in [
            Step::Paste("sk-1234".into()),
            Step::Clipboard("sk-1234".into()),
        ] {
            let logged = step.logged();
            assert!(logged.contains("7 characters") && !logged.contains("sk-"));
        }
        assert_eq!(Step::Key("cmd+v".into()).logged(), r#"Key("cmd+v")"#);
    }

    #[test]
    fn wait_file_takes_an_optional_timeout() {
        let steps = parse("wait_file /tmp/a b 5000\nwait_file /tmp/c\n").unwrap();
        assert_eq!(
            steps,
            [
                Step::WaitFile(PathBuf::from("/tmp/a b"), 5000),
                Step::WaitFile(PathBuf::from("/tmp/c"), 60_000),
            ]
        );
        assert!(parse("wait_file\n").is_err());
    }

    #[test]
    fn pointer_steps_anchor_on_a_tab() {
        let steps = parse("click tab:2\nrclick tab:0+30\npress tab:1-4\n").unwrap();
        assert_eq!(
            steps,
            [
                Step::AtTab {
                    step: Box::new(Step::Click(0.0, 0.0)),
                    tab: 2,
                    dx: 0.0
                },
                Step::AtTab {
                    step: Box::new(Step::RightClick(0.0, 0.0)),
                    tab: 0,
                    dx: 30.0
                },
                Step::AtTab {
                    step: Box::new(Step::Press(0.0, 0.0)),
                    tab: 1,
                    dx: -4.0
                },
            ]
        );
        assert_eq!(Step::Click(0.0, 0.0).at(5.0, 6.0), Step::Click(5.0, 6.0));
        assert!(parse("click tab:x\n").is_err());
        assert_eq!(
            parse("dblclick on:Group 1 group, 2 tabs\n").unwrap(),
            [Step::AtLabel {
                step: Box::new(Step::DoubleClick(0.0, 0.0)),
                label: "Group 1 group, 2 tabs".into()
            }]
        );
        assert!(parse("click on:\n").is_err());
    }

    #[test]
    fn parses_every_command() {
        let src = "# comment\nwait 10\nkey cmd+t\ntype echo hi\\n\nshot /tmp/a.png\ndump /tmp/s.txt\nresize 800 600\nmove 1 2\nclick 3 4\ndblclick 5 6\nrclick 7 8\nmclick 9 10\ndrag 1 2 3 4\nscroll -3\nsh true\nfocus off\nquit\n";
        let steps = parse(src).unwrap();
        assert_eq!(steps.len(), 16);
        assert_eq!(steps[14], Step::Focus(false));
        assert_eq!(steps[10], Step::MiddleClick(9.0, 10.0));
        assert_eq!(steps[0], Step::Wait(10));
        assert_eq!(steps[2], Step::Type("echo hi\n".into()));
        assert_eq!(steps[11], Step::Drag(1.0, 2.0, 3.0, 4.0));
        assert_eq!(steps[12], Step::Scroll(-3.0, 0.0));
        assert_eq!(steps[15], Step::Quit);
    }

    #[test]
    fn type_escapes() {
        assert_eq!(unescape("a\\nb"), "a\nb");
        assert_eq!(unescape("printf 'a\\\\nb'"), "printf 'a\\nb'");
        assert_eq!(unescape("x\\q"), "x\\q");
    }

    #[test]
    fn rejects_bad_lines() {
        assert!(parse("bogus 1").is_err());
        assert!(parse("click 1").is_err());
        assert!(parse("wait x").is_err());
        assert!(parse("window").is_err());
        assert!(parse("window two").is_err());
    }

    #[test]
    fn parses_window_steps() {
        assert_eq!(
            parse(
                "new_window
window 0
window 2
close_window
hotkey
link rift://action/new_tab?path=/tmp
drag_tab 0 1 new
drag_tab 1 0 0
drag_tab 2 3 0 1
"
            )
            .unwrap(),
            [
                Step::NewWindow,
                Step::Window(0),
                Step::Window(2),
                Step::CloseWindow,
                Step::Hotkey,
                Step::Link("rift://action/new_tab?path=/tmp".into()),
                Step::DragTab {
                    from: 0,
                    tab: 1,
                    to: None,
                    index: None
                },
                Step::DragTab {
                    from: 1,
                    tab: 0,
                    to: Some(0),
                    index: None
                },
                Step::DragTab {
                    from: 2,
                    tab: 3,
                    to: Some(0),
                    index: Some(1)
                },
            ]
        );
        assert!(parse("drag_tab 0").is_err());
        assert!(parse("drag_tab 0 1 elsewhere").is_err());
        assert!(parse("drag_tab 0 1 2 3 4").is_err());
    }

    #[test]
    fn chords_become_key_presses() {
        let (p, m) = key_press("cmd+shift+t").unwrap();
        assert_eq!(p.logical_key, Key::Character("T".into()));
        assert_eq!(p.text, None);
        assert!(m.super_key() && m.shift_key());

        let (p, m) = key_press("enter").unwrap();
        assert_eq!(p.logical_key, Key::Named(NamedKey::Enter));
        assert!(m.is_empty());

        let (p, m) = key_press("ctrl+c").unwrap();
        assert_eq!(p.logical_key, Key::Character("c".into()));
        assert_eq!(p.text, None);
        assert!(m.control_key());

        let (p, _) = key_press("a").unwrap();
        assert_eq!(p.text.as_deref(), Some("a"));
        assert!(key_press("").is_none());
    }

    #[test]
    fn step_pacing() {
        let mut s = Script {
            steps: vec![Step::Wait(1000), Step::Quit],
            idx: 0,
            due: Instant::now(),
            waiting_since: None,
        };
        let t0 = Instant::now();
        assert_eq!(s.take_due(t0), Some(Step::Wait(1000)));
        // the wait step pushes the next due time out by its duration
        assert_eq!(s.take_due(t0 + Duration::from_millis(10)), None);
        assert_eq!(
            s.take_due(t0 + Duration::from_millis(1001)),
            Some(Step::Quit)
        );
        assert!(s.is_done());
        assert_eq!(s.due(), None);
    }
}
