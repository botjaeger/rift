//! The Settings tab: its keys, select lists and sliders.

use super::*;

impl App {
    /// A Settings select's options as (config value, label), and the
    /// current value.
    fn select_options(&self, id: &str) -> (Vec<(String, String)>, String) {
        use rift_core::notifications::{available_sounds, sound_dirs};
        let n = &self.config.notifications;
        let open = self.form_profile();
        match id {
            // "": none (the Shell path)
            "default_profile" => {
                let none = crate::views::settings::NO_DEFAULT_PROFILE.to_string();
                let options = std::iter::once((String::new(), none))
                    .chain(
                        self.config
                            .profiles
                            .iter()
                            .map(|p| (p.name.trim().to_string(), p.name.clone())),
                    )
                    .collect();
                let current = self.config.default_profile.as_deref().unwrap_or("");
                (options, current.trim().to_string())
            }
            "profile.color" => {
                use crate::views::settings::profile_color_label;
                let mut options: Vec<(String, String)> = std::iter::once("")
                    .chain(rift_core::profiles::TAB_COLOR_NAMES)
                    .map(|c| (c.to_string(), profile_color_label(Some(c))))
                    .collect();
                let current = open
                    .and_then(|p| p.color.as_deref())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                // a #rrggbb from config.toml stays listed
                if !options.iter().any(|(v, _)| *v == current) {
                    options.push((current.clone(), current.clone()));
                }
                (options, current)
            }
            "profile.icon" => {
                use crate::views::settings::profile_icon_label;
                let mut options: Vec<(String, String)> = std::iter::once("")
                    .chain(crate::views::glyphs::NAMES)
                    .map(|i| (i.to_string(), profile_icon_label(Some(i))))
                    .collect();
                let current = open
                    .and_then(|p| p.icon.as_deref())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                if !options.iter().any(|(v, _)| *v == current) {
                    options.push((current.clone(), profile_icon_label(Some(&current))));
                }
                (options, current)
            }
            "profile.theme" => {
                let names = rift_core::theme::available_themes();
                let labels = rift_core::theme::picker_labels(&names);
                let options = std::iter::once((String::new(), "Window theme".to_string()))
                    .chain(names.into_iter().zip(labels))
                    .collect();
                let current = open.and_then(|p| p.theme.clone()).unwrap_or_default();
                (options, current)
            }
            "theme" | "theme_light" => {
                // each row lists its own kind, and the one it has now
                let light = id == "theme_light";
                let current = if light {
                    self.config.light_theme().to_string()
                } else {
                    self.config.dark_theme()
                };
                let names = rift_core::theme::available_themes();
                let labels = rift_core::theme::picker_labels(&names);
                let options = names
                    .into_iter()
                    .zip(labels)
                    .filter(|(n, _)| {
                        *n == current
                            || rift_core::theme::try_load_by_name(n)
                                .is_ok_and(|t| t.is_light() == light)
                    })
                    .collect();
                (options, current)
            }
            "font_family" => (
                self.text
                    .as_ref()
                    .map(|t| t.monospace_families())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|f| (f.clone(), f))
                    .collect(),
                self.config.font_family.clone(),
            ),
            "app_icon" => (
                rift_core::AppIcon::ALL
                    .iter()
                    .map(|i| (i.name().to_string(), i.label().to_string()))
                    .collect(),
                self.config.app_icon.name().to_string(),
            ),
            "link_editor" | "file_editor" => {
                use rift_core::editors;
                let current = if id == "link_editor" {
                    &self.config.link_editor
                } else {
                    &self.config.file_editor
                };
                let mut options: Vec<(String, String)> = [editors::SYSTEM, editors::RIFT]
                    .into_iter()
                    .chain(editors::installed().into_iter().map(|e| e.id))
                    .map(|id| (id.to_string(), editors::label(id)))
                    .collect();
                // an editor set in config.toml but not installed stays listed
                let current = current.trim().to_ascii_lowercase();
                if !current.is_empty() && !options.iter().any(|(v, _)| *v == current) {
                    options.push((current.clone(), editors::label(&current)));
                }
                (options, current)
            }
            _ if id.starts_with("notifications.sound") => {
                let mut names = available_sounds(&sound_dirs());
                if id != "notifications.sound" {
                    // per-event pickers start with "Same as Sound"
                    names.insert(0, String::new());
                }
                let current = match id {
                    "notifications.sound_finished" => &n.sound_finished,
                    "notifications.sound_failed" => &n.sound_failed,
                    "notifications.sound_attention" => &n.sound_attention,
                    _ => &n.sound,
                };
                (
                    names
                        .into_iter()
                        .map(|s| {
                            let label = crate::views::settings::sound_label(&s);
                            (s, label)
                        })
                        .collect(),
                    current.trim().to_string(),
                )
            }
            _ => (Vec::new(), String::new()),
        }
    }

    /// Open select `id`'s list with the current value highlighted.
    pub(super) fn open_select(&mut self, id: &'static str) {
        let (options, current) = self.select_options(id);
        if options.is_empty() {
            return;
        }
        let current = options
            .iter()
            .position(|(v, _)| v.eq_ignore_ascii_case(&current));
        self.win.settings.dropdown = Some(crate::views::settings::Dropdown {
            id,
            options,
            highlight: current.unwrap_or(0),
            current,
        });
    }

    /// Set select `id` to `value`; a sound plays so it can be heard.
    pub(super) fn set_select(&mut self, id: &str, value: String) {
        // a profile's: checked and saved (or refused) by `edit_profile`
        if let Some(field) = id.strip_prefix("profile.")
            && let Some(i) = self.win.settings.profile_open
        {
            let v = (!value.is_empty()).then_some(value);
            let edited = self.edit_profile(i, |p| match field {
                "color" => p.color = v,
                "icon" => p.icon = v,
                "theme" => p.theme = v,
                _ => {}
            });
            if let Err(e) = edited {
                self.win.settings.profile_error = Some(e);
            }
            return;
        }
        let n = &mut self.config.notifications;
        match id {
            "default_profile" => {
                self.config.default_profile = (!value.is_empty()).then_some(value);
            }
            "theme" => self.config.set_dark_theme(&value),
            "theme_light" => self.config.set_light_theme(&value),
            "font_family" => self.config.font_family = value,
            "app_icon" => match rift_core::AppIcon::from_name(&value) {
                Some(icon) => self.config.app_icon = icon,
                None => return,
            },
            "link_editor" => self.config.link_editor = value,
            "file_editor" => self.config.file_editor = value,
            "notifications.sound_finished" => n.sound_finished = value,
            "notifications.sound_failed" => n.sound_failed = value,
            "notifications.sound_attention" => n.sound_attention = value,
            "notifications.sound" => n.sound = value,
            _ => return,
        }
        if id.starts_with("notifications.sound") {
            self.play_sound_setting(id);
        }
        self.save_config();
        self.apply_config();
    }

    pub(super) fn handle_settings_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) -> bool {
        use crate::views::settings;
        use winit::keyboard::{Key, NamedKey};

        // an open select list: ↑ ↓ move, ⏎ picks, Esc closes
        if let Some(dd) = self.win.settings.dropdown.as_mut() {
            let n = dd.options.len();
            match &event.logical_key {
                Key::Named(NamedKey::ArrowUp) => dd.highlight = dd.highlight.saturating_sub(1),
                Key::Named(NamedKey::ArrowDown) => {
                    dd.highlight = (dd.highlight + 1).min(n.saturating_sub(1))
                }
                Key::Named(NamedKey::Enter | NamedKey::Space) => {
                    let dd = self.win.settings.dropdown.take().unwrap_or_default();
                    if let Some((value, _)) = dd.options.get(dd.highlight) {
                        self.set_select(dd.id, value.clone());
                    }
                }
                _ => self.win.settings.dropdown = None,
            }
            return true;
        }
        // the relay field takes the keys while it is edited
        if self.relay_edit_key(event) {
            return true;
        }
        // so does a text field
        if self.collection_record_key(event) {
            return true;
        }
        if self.text_edit_key(event) || self.settings_search_key(event) {
            return true;
        }
        // ⌥↑ / ⌥↓ move a focused profile row
        {
            let m = self.win.modifiers;
            if m.alt_key()
                && !m.super_key()
                && !m.control_key()
                && let Key::Named(k @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) =
                    &event.logical_key
                && (self.move_focused_profile(*k == NamedKey::ArrowUp)
                    || self.move_focused_account(*k == NamedKey::ArrowUp))
            {
                return true;
            }
        }
        let recording = self.win.settings.recording.is_some();
        if !recording && self.handle_settings_focus_key(event, event_loop, window) {
            return true;
        }
        if self.win.settings.page == settings::Page::Keybindings
            && self.handle_keybindings_key(event)
        {
            return true;
        }
        let mods = self.win.modifiers;
        let action = input::app_action(event, mods, &self.keymap);
        // Esc clears the search first, then closes the Settings tab
        if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
            if self.win.settings.query.is_empty() {
                self.close_settings_tab();
            } else {
                self.win.settings.query.clear();
                self.win.settings.scroll = 0.0;
            }
            return true;
        }
        match action {
            Some(AppAction::OpenSettings) => {
                self.win.settings.open = false;
                self.win.settings.focus = None;
                return true;
            }
            // ⌘W in the Settings tab closes it
            Some(AppAction::ClosePane) => {
                self.close_settings_tab();
                return true;
            }
            // the terminal's scroll keys (plain Home / End / PageUp /
            // PageDown) move between and scroll the pages here, below
            Some(
                AppAction::ScrollPageUp
                | AppAction::ScrollPageDown
                | AppAction::ScrollTop
                | AppAction::ScrollBottom,
            ) => {}
            // Settings has its own text to select and to paste into
            Some(a @ (AppAction::SelectAll | AppAction::Paste)) => {
                self.handle_action(a, event_loop);
                return true;
            }
            // tabs, palette and the rest act as from any tab (leaving this one)
            Some(a) => {
                self.win.settings.open = false;
                self.win.settings.focus = None;
                self.handle_action(a, event_loop);
                return true;
            }
            None => {}
        }
        // typing searches every page (Keybindings filters its own list)
        let plain = !mods.control_key() && !mods.super_key() && !mods.alt_key();
        if plain && self.win.settings.page != settings::Page::Keybindings {
            match &event.logical_key {
                Key::Named(NamedKey::Backspace) if !self.win.settings.query.is_empty() => {
                    crate::state::pop_grapheme(&mut self.win.settings.query);
                    self.win.settings.scroll = 0.0;
                    return true;
                }
                Key::Named(NamedKey::Space) if !self.win.settings.query.is_empty() => {
                    self.win.settings.query.push(' ');
                    return true;
                }
                _ => {
                    if let Some(text) = &event.text
                        && !text.is_empty()
                        && !text.chars().any(|c| c.is_control() || c == ' ')
                    {
                        self.win.settings.query.push_str(text);
                        self.win.settings.scroll = 0.0;
                        self.win.settings.focus = None;
                        return true;
                    }
                }
            }
        }
        match event.logical_key {
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => {
                self.win.settings.move_page(-1);
                true
            }
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => {
                self.win.settings.move_page(1);
                true
            }
            Key::Named(NamedKey::Home) => {
                self.win
                    .settings
                    .open_page(crate::views::settings::Page::General);
                true
            }
            Key::Named(NamedKey::End) => {
                self.win
                    .settings
                    .open_page(crate::views::settings::Page::About);
                true
            }
            Key::Named(NamedKey::PageUp | NamedKey::PageDown) => {
                let direction = if matches!(event.logical_key, Key::Named(NamedKey::PageUp)) {
                    10.0
                } else {
                    -10.0
                };
                self.win.settings.scroll_by(direction);
                true
            }
            _ => false,
        }
    }

    /// Keyboard operation of the page controls: Tab / ⇧Tab move the focus,
    /// Space / Enter press the focused control, ← / → adjust a focused
    /// slider, Esc drops the focus (the next Esc closes Settings).
    fn handle_settings_focus_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) -> bool {
        use crate::views::settings;
        use winit::keyboard::{Key, NamedKey};
        let mods = self.win.modifiers;
        if mods.super_key() || mods.control_key() || mods.alt_key() {
            return false;
        }
        let order = settings::focus_order(&self.win.hits);
        // every control of the page, also scrolled away (page coordinates)
        let mut stops = settings::focus_order(
            &self
                .win
                .settings_stops
                .iter()
                .map(|(target, rect)| Hit {
                    rect: *rect,
                    target: target.clone(),
                })
                .collect::<Vec<_>>(),
        );
        // controls outside the scrolled body last
        let fixed: Vec<_> = order
            .iter()
            .filter(|(t, _)| !stops.iter().any(|(s, _)| s == t))
            .cloned()
            .collect();
        let scrolled = stops.len();
        stops.extend(fixed);
        // a control that left the page (re-laid out) loses the focus; one
        // merely scrolled away keeps it
        if let Some(f) = &self.win.settings.focus
            && !stops.iter().any(|(t, _)| t == f)
        {
            self.win.settings.focus = None;
        }
        // on screen: what Space / Enter press
        let focused = self
            .win
            .settings
            .focus
            .clone()
            .and_then(|f| order.iter().find(|(t, _)| *t == f).cloned());
        match (&event.logical_key, focused) {
            (Key::Named(NamedKey::Tab), _) => {
                let delta = if mods.shift_key() { -1 } else { 1 };
                let next = settings::next_focus(&stops, self.win.settings.focus.as_ref(), delta);
                if let Some(rect) = next
                    .as_ref()
                    .and_then(|n| stops[..scrolled].iter().find(|(t, _)| t == n))
                    .map(|(_, r)| *r)
                {
                    self.scroll_settings_into_view(rect);
                }
                self.win.settings.focus = next;
            }
            (Key::Named(NamedKey::Escape), _) if self.win.settings.focus.is_some() => {
                self.win.settings.focus = None
            }
            (
                Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown),
                Some((ClickTarget::RemoteHistoryList, _)),
            ) => {
                let rows = if matches!(event.logical_key, Key::Named(NamedKey::ArrowUp)) {
                    1
                } else {
                    -1
                };
                self.win.settings.scroll_history(rows);
            }
            // the theme grid: the arrows walk the cards (← → in reading
            // order, ↑ ↓ to the nearest card in the row above or below)
            (
                Key::Named(
                    NamedKey::ArrowLeft
                    | NamedKey::ArrowRight
                    | NamedKey::ArrowUp
                    | NamedKey::ArrowDown,
                ),
                Some((ClickTarget::SettingsTheme(_), _)),
            ) => {
                let cards: Vec<(ClickTarget, [f32; 4])> = stops[..scrolled]
                    .iter()
                    .filter(|(t, _)| matches!(t, ClickTarget::SettingsTheme(_)))
                    .cloned()
                    .collect();
                let step = match &event.logical_key {
                    Key::Named(NamedKey::ArrowLeft) => settings::GridStep::Left,
                    Key::Named(NamedKey::ArrowRight) => settings::GridStep::Right,
                    Key::Named(NamedKey::ArrowUp) => settings::GridStep::Up,
                    _ => settings::GridStep::Down,
                };
                if let Some(next) =
                    settings::grid_step(&cards, self.win.settings.focus.as_ref(), step)
                {
                    if let Some((_, rect)) = cards.iter().find(|(t, _)| *t == next) {
                        self.scroll_settings_into_view(*rect);
                    }
                    self.win.settings.focus = Some(next);
                }
            }
            (
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight),
                Some((ClickTarget::SettingsSlider(id), _)),
            ) => {
                let step = if matches!(event.logical_key, Key::Named(NamedKey::ArrowLeft)) {
                    -1.0
                } else {
                    1.0
                };
                self.step_slider(id, step);
            }
            (key, Some((target, rect)))
                if press_key(key) && !matches!(target, ClickTarget::SettingsSlider(_)) =>
            {
                // press it through the normal pointer routing
                let saved = self.win.mouse;
                self.win.mouse = (rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0);
                self.on_left(ElementState::Pressed, event_loop, window);
                self.on_left(ElementState::Released, event_loop, window);
                self.win.mouse = saved;
                // a pressed ↺ disappears: the focus moves on to its control
                if matches!(target, ClickTarget::SettingsReset(_)) {
                    self.win.settings.focus = settings::next_focus(&stops, Some(&target), 1);
                }
            }
            // focused but scrolled away: the first key brings it back
            (key, None) if press_key(key) && self.win.settings.focus.is_some() => {
                if let Some(rect) = self
                    .win
                    .settings
                    .focus
                    .as_ref()
                    .and_then(|f| stops[..scrolled].iter().find(|(t, _)| t == f))
                    .map(|(_, r)| *r)
                {
                    self.scroll_settings_into_view(rect);
                }
            }
            _ => return false,
        }
        window.request_redraw();
        true
    }

    /// Scroll the Settings page so the control at `rect` (page coordinates:
    /// screen y at scroll 0) sits inside the body, clamped like the wheel.
    fn scroll_settings_into_view(&mut self, rect: [f32; 4]) {
        let (_, lh) = self.logical_size();
        let (view_top, view_bottom) = (self.bar_h() + 12.0, lh - 34.0 - 12.0);
        let s = &mut self.win.settings;
        let y = rect[1] - s.scroll;
        if y < view_top {
            s.scroll -= view_top - y;
        } else if y + rect[3] > view_bottom {
            s.scroll += y + rect[3] - view_bottom;
        }
        s.scroll = s.scroll.clamp(0.0, s.max_scroll());
    }

    /// Keybindings page keys: while recording, the next chord becomes the
    /// action's shortcut (Esc cancels, ⌫ unbinds); otherwise typing filters.
    /// Returns true when consumed.
    fn handle_keybindings_key(&mut self, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        let mods = self.win.modifiers;
        if let Some(action) = self.win.settings.recording.clone() {
            let plain = !mods.control_key() && !mods.alt_key() && !mods.super_key();
            match &event.logical_key {
                Key::Named(NamedKey::Escape) if plain => {
                    self.win.settings.recording = None;
                    return true;
                }
                Key::Named(NamedKey::Backspace) if plain && !mods.shift_key() => {
                    self.win.settings.recording = None;
                    self.config
                        .keybindings
                        .insert(action.clone(), "none".into());
                    self.save_config();
                    self.apply_config();
                    self.toast(format!("{action} unbound"));
                    return true;
                }
                _ => {}
            }
            let key = match (&event.unmodified, &event.logical_key) {
                (Some(Key::Character(s)), Key::Character(_)) if mods.alt_key() => {
                    Some(s.to_lowercase())
                }
                _ => input::key_string(event),
            };
            let Some(key) = key else {
                return true; // a bare modifier: keep waiting
            };
            let function_key = key.len() > 1 && !matches!(key.as_str(), "space" | "enter" | "tab");
            if plain && !function_key {
                self.toast(if cfg!(target_os = "macos") {
                    "Shortcuts need ⌘, ⌃ or ⌥ (or a function/navigation key)".into()
                } else {
                    "Shortcuts need Ctrl or Alt (or a function/navigation key)".into()
                });
                return true;
            }
            let binding = rift_core::keybindings::Binding {
                ctrl: mods.control_key(),
                shift: mods.shift_key(),
                alt: mods.alt_key(),
                cmd: mods.super_key(),
                key,
            };
            self.win.settings.recording = None;
            let chord = binding.chord();
            // the chord moves: whoever had it keeps its other shortcuts
            let mut note = String::new();
            if let Some(i) = self
                .keymap
                .conflict(&binding, &action)
                .and_then(rift_core::actions::keymap_index)
            {
                // an `[[actions]]` key: this binding wins over it, the
                // action keeps its key in config.toml
                let name = self
                    .config
                    .actions
                    .get(i)
                    .map(|a| a.name.trim().to_string());
                note = format!(" (over action {:?})", name.unwrap_or_default());
            } else if let Some(other) = self.keymap.conflict(&binding, &action).map(str::to_string)
            {
                let rest = self
                    .keymap
                    .bindings_for(&other)
                    .into_iter()
                    .find(|b| **b != binding)
                    .map(|b| b.chord());
                self.config
                    .keybindings
                    .insert(other.clone(), rest.unwrap_or_else(|| "none".into()));
                note = format!(" (moved from {other})");
            }
            self.config.keybindings.insert(action.clone(), chord);
            self.save_config();
            self.apply_config();
            let shown = binding.label();
            self.toast_done(format!("{action} → {shown}{note}"));
            return true;
        }
        // type-to-filter
        if mods.super_key() || mods.control_key() {
            return false;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Backspace) if !self.win.settings.kb_filter.is_empty() => {
                crate::state::pop_grapheme(&mut self.win.settings.kb_filter);
                self.win.settings.scroll = 0.0;
                true
            }
            Key::Named(NamedKey::Escape) if !self.win.settings.kb_filter.is_empty() => {
                self.win.settings.kb_filter.clear();
                true
            }
            Key::Named(NamedKey::Space) => {
                self.win.settings.kb_filter.push(' ');
                true
            }
            Key::Character(_) => match &event.text {
                Some(t) if !t.chars().any(char::is_control) => {
                    self.win.settings.kb_filter.push_str(t);
                    self.win.settings.scroll = 0.0;
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// One keyboard (or assistive-technology) step of Settings slider `id`:
    /// `dir` +1 right, −1 left, 5 % of its track; saved like a drag.
    pub(super) fn step_slider(&mut self, id: &str, dir: f32) {
        let t = match id {
            "line_height" => (self.config.line_height() - 1.0) / 1.2,
            "window_opacity" => settings::opacity_slider(self.config.opacity()),
            "window_blur" => settings::blur_slider(self.config.blur()),
            "inactive_pane_dim" => settings::dim_slider(self.config.inactive_pane_dim),
            id if id.starts_with("collection.") => self.collection_color_value(id),
            _ => return,
        };
        self.set_slider(id, (t + 0.05 * dir).clamp(0.0, 1.0));
        if !id.starts_with("collection.") {
            self.save_config();
        }
    }

    /// Settings slider value (0..1) → config field.
    pub(super) fn set_slider(&mut self, id: &str, t: f32) {
        if id.starts_with("collection.") {
            self.collection_color_slider(id, t);
            return;
        }
        match id {
            "line_height" => self.config.line_height = ((1.0 + 1.2 * t) * 100.0).round() / 100.0,
            // whole percents and pixels, as Warp's sliders
            "window_opacity" => self.config.window_opacity = (1.0 + 99.0 * t).round() / 100.0,
            "window_blur" => self.config.window_blur = (1.0 + 63.0 * t).round() as u8,
            "inactive_pane_dim" => self.config.inactive_pane_dim = (1.0 + 39.0 * t).round() as u8,
            _ => return,
        }
        self.apply_config();
    }
}
