//! `--script` steps run against the app (see `crate::script`).

use super::*;

impl App {
    /// Run every due script step (see script.rs).
    pub(super) fn drive_script(&mut self, event_loop: &ActiveEventLoop) {
        loop {
            let now = Instant::now();
            let Some(step) = self.script.as_mut().and_then(|s| s.take_due(now)) else {
                break;
            };
            // steps act on the focused window, as typing does (`window <n>`
            // focuses one; a new window takes focus)
            self.enter_focused_window();
            let Some(window) = self.win.window.clone() else {
                break;
            };
            if matches!(
                step,
                crate::script::Step::WaitPrompt | crate::script::Step::WaitFile(..)
            ) {
                log::debug!("script: {step:?}");
            } else {
                log::info!("script: {step:?}");
            }
            self.run_step(step, event_loop, &window);
            self.sync_focus();
            // the step may have opened or closed a window: redraw the one
            // served now
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
        }
    }

    fn run_step(
        &mut self,
        step: crate::script::Step,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) {
        use crate::script::{Step, char_press, key_press};
        let press = |app: &mut App, chord: &str| {
            let Some((press, mods)) = key_press(chord) else {
                log::warn!("script: bad chord {chord:?}");
                return;
            };
            let saved = app.win.modifiers;
            app.win.modifiers = mods;
            app.on_key(&press, event_loop, window);
            app.win.modifiers = saved;
        };
        match step {
            Step::Wait(_) => {}
            Step::Key(chord) => {
                press(self, &chord);
                // the chord's modifiers are let go after it (a ⌃Tab tap)
                self.tab_switcher_modifiers();
            }
            Step::KeyRepeat(n, chord) => {
                if let Some((mut p, mods)) = key_press(&chord) {
                    let saved = self.win.modifiers;
                    self.win.modifiers = mods;
                    for i in 0..n {
                        p.repeat = i > 0;
                        self.on_key(&p, event_loop, window);
                    }
                    self.win.modifiers = saved;
                }
            }
            Step::KeyUp(chord) => {
                if let Some((mut p, mods)) = key_press(&chord) {
                    p.released = true;
                    p.text = None;
                    let saved = self.win.modifiers;
                    self.win.modifiers = mods;
                    self.on_key_release(&p);
                    self.win.modifiers = saved;
                }
            }
            Step::Type(text) => {
                for ch in text.chars() {
                    if ch == '\n' {
                        press(self, "enter");
                        continue;
                    }
                    let (p, mods) = char_press(ch);
                    let saved = self.win.modifiers;
                    self.win.modifiers = mods;
                    self.on_key(&p, event_loop, window);
                    self.win.modifiers = saved;
                }
            }
            Step::Shot(path) => self.win.capture = Some(path),
            Step::Dump(path) => {
                let mut text = self.dump_state();
                let snapshot = self.a11y_snapshot(window.scale_factor());
                text.push_str("── accessibility ──\n");
                text.push_str(&crate::a11y::describe(
                    &crate::a11y::build(&snapshot).update,
                ));
                if let Err(e) = std::fs::write(&path, text) {
                    log::warn!("script: dump {}: {e}", path.display());
                }
            }
            Step::Resize(w, h) => {
                crate::win_frame::request_inner_size(window, LogicalSize::new(w as f32, h as f32));
            }
            Step::Move(x, y) => self.on_cursor_moved((x, y), window),
            Step::Click(x, y) => {
                self.on_cursor_moved((x, y), window);
                self.on_left(ElementState::Pressed, event_loop, window);
                self.on_left(ElementState::Released, event_loop, window);
            }
            // a pointer step on a tab as last drawn: the widest target that
            // selects it (the tab itself, not an overflow chip)
            Step::AtTab { step, tab, dx } => {
                let at = self
                    .win
                    .hits
                    .iter()
                    .filter(|h| matches!(h.target, ClickTarget::TabSelect(i) if i == tab))
                    .max_by(|a, b| (a.rect[2] * a.rect[3]).total_cmp(&(b.rect[2] * b.rect[3])))
                    .map(|h| (h.rect[0] + h.rect[2] / 2.0, h.rect[1] + h.rect[3] / 2.0));
                match at {
                    Some((x, y)) => self.run_step(step.at(x + dx, y), event_loop, window),
                    None => log::warn!("script: no tab {tab} drawn"),
                }
            }
            Step::AtLabel { step, label } => match self.script_a11y_center(&label, window) {
                Some((x, y)) => self.run_step(step.at(x, y), event_loop, window),
                None => log::warn!("script: no control labelled {label:?}"),
            },
            Step::ClickOn(label) => match self.script_a11y_center(&label, window) {
                Some((x, y)) => {
                    log::info!("script: click_on {label:?} at {x:.1},{y:.1}");
                    self.on_cursor_moved((x, y), window);
                    self.on_left(ElementState::Pressed, event_loop, window);
                    self.on_left(ElementState::Released, event_loop, window);
                }
                None => log::warn!("script: click_on: no control labelled {label:?}"),
            },
            Step::DoubleClick(x, y) => {
                self.on_cursor_moved((x, y), window);
                for _ in 0..2 {
                    self.on_left(ElementState::Pressed, event_loop, window);
                    self.on_left(ElementState::Released, event_loop, window);
                }
            }
            Step::RightClick(x, y) => {
                self.on_cursor_moved((x, y), window);
                self.on_right_press(window);
                self.on_other_button(crate::mouse::RIGHT, false, window);
            }
            Step::MiddleClick(x, y) => {
                self.on_cursor_moved((x, y), window);
                self.on_other_button(crate::mouse::MIDDLE, true, window);
                self.on_other_button(crate::mouse::MIDDLE, false, window);
            }
            Step::Drag(x1, y1, x2, y2) => {
                self.on_cursor_moved((x1, y1), window);
                self.on_left(ElementState::Pressed, event_loop, window);
                self.on_cursor_moved(((x1 + x2) / 2.0, (y1 + y2) / 2.0), window);
                self.on_cursor_moved((x2, y2), window);
                self.on_left(ElementState::Released, event_loop, window);
            }
            Step::Press(x, y) => {
                self.on_cursor_moved((x, y), window);
                self.on_left(ElementState::Pressed, event_loop, window);
            }
            Step::Release(x, y) => {
                self.on_cursor_moved((x, y), window);
                self.on_left(ElementState::Released, event_loop, window);
            }
            Step::Scroll(lines, cols) => {
                // `scroll N` moves the terminal N lines whatever
                // wheel_scroll_lines is; sideways notches stay 3 columns
                let notch = self.config.wheel_lines();
                self.on_wheel(
                    MouseScrollDelta::LineDelta(cols / 3.0, lines / notch),
                    window,
                );
            }
            Step::Sh(cmd) => {
                let status = std::process::Command::new("sh")
                    .arg("-c")
                    .arg(&cmd)
                    .status();
                // a failed step is easy to miss and leaves the run's world
                // other than the script expects: warn
                if status.as_ref().is_ok_and(|s| s.success()) {
                    log::info!("script: sh {cmd:?} -> {status:?}");
                } else {
                    log::warn!("script: sh {cmd:?} failed -> {status:?}");
                }
            }
            Step::Focus(f) => {
                self.win.focused = f;
                if f {
                    self.win.used_at = Instant::now();
                }
                self.pause_fits();
                self.hotkey_window_focus(f);
                self.sync_focus();
            }
            Step::Hotkey => self.on_global_hotkey(event_loop),
            Step::A11y(action, label) => self.script_a11y_action(action, &label, event_loop),
            Step::Fault(kind) if self.headless => {
                if let Some(ms) = kind.strip_prefix("slow_load ") {
                    crate::views::viewer::set_slow_load(ms.parse().unwrap_or(0));
                } else if let Some(ms) = kind.strip_prefix("slow_palette ") {
                    crate::views::palette::set_slow_listing(ms.parse().unwrap_or(0));
                } else {
                    self.fault_clipboard = kind == "clipboard";
                    self.fault_opener = kind == "opener";
                    if kind == "none" {
                        crate::views::viewer::set_slow_load(0);
                        crate::views::palette::set_slow_listing(0);
                    }
                }
            }
            Step::Fault(_) => log::warn!("script: fault needs --headless"),
            Step::Ime(text) => self.commit_text(&text, event_loop, window),
            Step::Preedit(text) => self.win.preedit = text,
            Step::Drop(path) => self.drop_file(&path),
            Step::Paste(text) => self.paste_text(&text),
            // the headless clipboard only: a script never touches the system's
            Step::CopyFiles(paths) => {
                if self.headless {
                    self.headless_files = paths;
                }
            }
            Step::Clipboard(text) => {
                if self.headless {
                    self.headless_clipboard = text;
                    self.headless_clipboard_html.clear();
                    self.headless_files.clear();
                }
            }
            Step::Mods(spec) => {
                let mut m = ModifiersState::empty();
                for part in spec.split('+').map(str::trim) {
                    match part {
                        "shift" => m |= ModifiersState::SHIFT,
                        "ctrl" => m |= ModifiersState::CONTROL,
                        "alt" | "opt" => m |= ModifiersState::ALT,
                        "cmd" => m |= ModifiersState::SUPER,
                        _ => {}
                    }
                }
                self.win.modifiers = m;
                self.tab_switcher_modifiers();
                self.track_hint_hold();
            }
            #[cfg(target_os = "macos")]
            Step::Menu(id) => self.run_menu_command(&id, event_loop),
            #[cfg(not(target_os = "macos"))]
            Step::Menu(id) => log::warn!("script: no menu bar on this platform ({id})"),
            Step::WaitFile(path, ms) => {
                if !path.exists()
                    && let Some(s) = self.script.as_mut()
                {
                    let _ = s.rearm_wait(Duration::from_millis(100), Duration::from_millis(ms));
                }
            }
            Step::WaitPrompt => {
                // re-arm until the active pane shows its first prompt (or 15s).
                // `editor_active` alone is not enough: it also holds while a
                // shell starts (typed-ahead text waits in the command line),
                // and right after ⌘T it is still the last frame's pane's
                let prompted = self.active_pane_id().is_some_and(|id| {
                    self.find_tab_of_pane(id)
                        .and_then(|(_, tab)| tab.pane(id))
                        .is_some_and(|pane| pane.session.blocks.lock().unwrap().last().is_some())
                });
                if !(self.win.editor_active && prompted)
                    && let Some(s) = self.script.as_mut()
                {
                    let _ = s.rearm_wait(Duration::from_millis(50), Duration::from_secs(15));
                }
            }
            Step::WaitWidget(key) => {
                let bound = self
                    .active_pane_id()
                    .and_then(|id| self.find_tab_of_pane(id).and_then(|(_, tab)| tab.pane(id)))
                    .is_some_and(|pane| pane.session.widgets.lock().unwrap().bound(key));
                if !bound && let Some(s) = self.script.as_mut() {
                    let _ = s.rearm_wait(Duration::from_millis(50), Duration::from_secs(60));
                }
            }
            Step::NewWindow => self.open_new_window(event_loop),
            Step::Link(link) => self.open_link(&link, event_loop),
            Step::Window(n) => {
                if self.enter_window_index(n)
                    && let Some(id) = self.win_id()
                {
                    self.note_window_focus(id);
                } else {
                    log::warn!("script: no window {n} ({} open)", self.window_count());
                }
            }
            Step::CloseWindow => self.request_close(CloseScope::Window, event_loop),
            Step::DragTab {
                from,
                tab,
                to,
                index,
            } => self.script_drag_tab(from, tab, to, index, event_loop),
            Step::Quit => {
                self.perform_close(CloseScope::App, event_loop);
            }
        }
    }
}
