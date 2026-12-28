//! The find bar and the block filter bar: search, steps, keys.

use super::*;

impl App {
    /// Re-run the search over the active pane and jump near the latest match.
    pub(super) fn refresh_search(&mut self, jump: bool) {
        let Some(pane) = self.win.tabs.get(self.win.active).and_then(|t| t.active()) else {
            self.win.search.set_matches(terminal::Found::default());
            return;
        };
        // only the rows the pane draws: a prompt echo (shown as the block
        // header), collapsed output and filtered-out lines would count
        // matches nobody can see
        let scope = self.win.search.scope.as_ref().map(|s| s.0);
        let mut hidden = 0;
        let found = match self.win.search.matcher() {
            Some(m) => {
                let mut shown = Self::shown_rows(pane, self.win.editor_active);
                // limited to a block: its output rows only
                if let Some(id) = scope {
                    let range = pane
                        .session
                        .blocks
                        .lock()
                        .unwrap()
                        .iter()
                        .find(|b| b.id == id)
                        .and_then(|b| b.output_range());
                    shown.retain(|abs| range.is_some_and(|(s, e)| *abs >= s && *abs < e));
                }
                // matches in the lines a block filter hides: counted and
                // said ("N hidden by the filter"), not navigable
                let filtered: Vec<rift_core::BlockId> = pane
                    .filter
                    .enabled()
                    .map(|f| f.block)
                    .filter(|b| scope.is_none_or(|s| s == *b))
                    .collect();
                if !filtered.is_empty() {
                    let set: std::collections::HashSet<u64> = shown.iter().copied().collect();
                    let rows: Vec<u64> = pane
                        .session
                        .blocks
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|b| filtered.contains(&b.id) && !b.collapsed)
                        .filter_map(|b| b.output_range())
                        .flat_map(|(s, e)| s..e)
                        .filter(|abs| !set.contains(abs))
                        .collect();
                    hidden = terminal::collect_matches(&pane.session, &rows, &m, 1).total;
                }
                terminal::collect_matches(&pane.session, &shown, &m, search::MATCH_CAP)
            }
            None => terminal::Found::default(),
        };
        self.win.search.set_matches(found);
        self.win.search.hidden = hidden;
        self.win.search_stale = false;
        self.win.search_counted = Instant::now();
        if jump && !self.win.search.matches.is_empty() {
            self.jump_to_match();
        }
    }

    /// Recount find's matches after new output without moving the view:
    /// the selected match stays selected; if scrollback dropped it, the
    /// oldest match left is selected.
    pub(super) fn refresh_search_live(&mut self) {
        let kept = self.win.search.current_anchor();
        self.refresh_search(false);
        let Some(kept) = kept else {
            return;
        };
        let matches = &self.win.search.matches;
        if let Some(i) = matches.iter().position(|m| *m == kept) {
            self.win.search.current = i;
        } else if matches.first().is_some_and(|first| kept < *first) {
            self.win.search.current = 0;
        }
    }

    /// Recount stale matches before find navigates, so it never jumps to a
    /// trimmed anchor.
    fn refresh_search_if_stale(&mut self) {
        if self.win.search_stale {
            self.refresh_search_live();
        }
    }

    fn jump_to_match(&mut self) {
        let Some((abs, _)) = self.win.search.current_anchor() else {
            return;
        };
        let editor_visible = self.win.editor_active;
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            use crate::views::terminal::DisplayLine;
            // view_offset counts display lines, not grid rows: headers,
            // collapsed output and the block filter make them differ
            let (display, _) = Self::display_list(pane, editor_visible);
            let Some(idx) = display.iter().position(|d| *d == DisplayLine::Grid(abs)) else {
                return;
            };
            let geom = Self::row_geom(pane, &display);
            // the match a dozen rows above the bottom (or as low as it goes)
            let below = display.len() - 1 - idx;
            pane.view_offset = below.saturating_sub(12).min(geom.max_offset());
        }
    }

    /// Grid rows the pane draws, oldest first (see [`Self::display_list`]).
    pub(super) fn shown_rows(pane: &PaneState, hide_prompt: bool) -> Vec<u64> {
        use crate::views::terminal::DisplayLine;
        Self::display_list(pane, hide_prompt)
            .0
            .into_iter()
            .filter_map(|d| match d {
                DisplayLine::Grid(abs) => Some(abs),
                _ => None,
            })
            .collect()
    }

    /// Find: to the previous (`back`) or next match, scrolled into view
    /// (Enter / ⇧Enter, ⌘G / ⇧⌘G, the bar's arrows).
    pub(super) fn step_match(&mut self, back: bool) {
        self.refresh_search_if_stale();
        if back {
            self.win.search.prev();
        } else {
            self.win.search.next();
        }
        self.jump_to_match();
    }

    /// Closes find (Esc, the bar's ×) and returns the pane to its bottom.
    pub(super) fn close_find(&mut self) {
        self.win.search.close();
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            pane.view_offset = 0;
        }
    }

    /// Search-mode keyboard handling.
    pub(super) fn handle_search_key(&mut self, event: &input::KeyPress, mods: ModifiersState) {
        use winit::keyboard::{Key, NamedKey};
        let shift = mods.shift_key();
        // ⌥C match case, ⌥R regex (physical key: Option composes on macOS)
        if mods.alt_key() && !mods.super_key() {
            let key = match (&event.unmodified, &event.logical_key) {
                (Some(Key::Character(s)), _) | (None, Key::Character(s)) => s.to_lowercase(),
                _ => String::new(),
            };
            match key.as_str() {
                "c" => self.win.search.case_sensitive = !self.win.search.case_sensitive,
                "r" => self.win.search.regex = !self.win.search.regex,
                _ => return,
            }
            self.refresh_search(true);
            return;
        }
        // cmd chords: ⌘G / ⇧⌘G cycle matches, ⌘A selects the query (Ctrl
        // off macOS); everything else is swallowed (never appended to the
        // query as text)
        if input::primary(mods) {
            if let Key::Character(s) = &event.logical_key
                && s.to_ascii_lowercase() == "a"
            {
                self.select_search_query();
            } else if let Key::Character(s) = &event.logical_key
                && s.to_ascii_lowercase() == "g"
            {
                self.step_match(shift);
                self.blink_epoch = Instant::now();
            }
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.close_find(),
            // F3 / ⇧F3: Warp's find next / previous on Windows and Linux
            Key::Named(NamedKey::Enter) | Key::Named(NamedKey::F3)
                if event.logical_key == Key::Named(NamedKey::Enter)
                    || !cfg!(target_os = "macos") =>
            {
                self.step_match(shift);
            }
            Key::Named(NamedKey::Backspace) => {
                if std::mem::take(&mut self.win.search.all_selected) {
                    self.win.search.query.clear();
                } else {
                    crate::state::pop_grapheme(&mut self.win.search.query);
                }
                self.refresh_search(true);
            }
            Key::Named(NamedKey::Space) => {
                self.type_into_search(" ");
            }
            _ => {
                if let Some(text) = &event.text
                    && !text.is_empty()
                    && !text.chars().any(|c| c.is_control())
                {
                    let text = text.to_string();
                    self.type_into_search(&text);
                }
            }
        }
        self.blink_epoch = Instant::now();
    }

    /// Typed text in find: it replaces a ⌘A-selected query, else appends.
    fn type_into_search(&mut self, text: &str) {
        if std::mem::take(&mut self.win.search.all_selected) {
            self.win.search.query.clear();
        }
        self.win.search.query.push_str(text);
        self.refresh_search(true);
    }

    /// ⌘A in find: select the whole query (nothing to select when empty).
    pub(super) fn select_search_query(&mut self) {
        self.win.search.all_selected = !self.win.search.query.is_empty();
        self.blink_epoch = Instant::now();
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Block-filter input: type to narrow, ⌥C / ⌥R / ⌥I toggle match case,
    /// regex and invert, ⌥↑ / ⌥↓ change the context lines; Enter keeps the
    /// filter, Esc clears it, the filter shortcut turns it off (kept).
    pub(super) fn handle_filter_key(&mut self, event: &input::KeyPress) {
        use winit::keyboard::{Key, NamedKey};
        let action = input::app_action(event, self.win.modifiers, &self.keymap);
        let mods = self.win.modifiers;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            self.win.filter_editing = false;
            self.win.search.close();
            return;
        };
        let Some(f) = pane.filter.editing_mut() else {
            self.win.filter_editing = false;
            self.win.search.close();
            return;
        };
        let block = f.block;
        // what ends the edit: Some(true) clears the filter, Some(false) keeps it
        let mut done: Option<bool> = None;
        // (the filter shortcut itself has ⌥ by default: it is no toggle)
        if mods.alt_key()
            && !mods.super_key()
            && !mods.control_key()
            && action != Some(AppAction::FilterBlock)
        {
            // physical key: Option composes on macOS
            let key = match (&event.unmodified, &event.logical_key) {
                (Some(Key::Character(s)), _) | (None, Key::Character(s)) => s.to_lowercase(),
                (_, Key::Named(NamedKey::ArrowUp)) => "up".into(),
                (_, Key::Named(NamedKey::ArrowDown)) => "down".into(),
                _ => String::new(),
            };
            match key.as_str() {
                "c" => f.case = !f.case,
                "r" => f.regex = !f.regex,
                "i" => f.invert = !f.invert,
                "up" => f.step_context(true),
                "down" => f.step_context(false),
                _ => {}
            }
            f.recompile();
        } else {
            match &event.logical_key {
                _ if action == Some(AppAction::FilterBlock) => {
                    f.enabled = false;
                    done = Some(false);
                }
                // ⌘A (Ctrl+A off macOS) selects the query, as in find
                Key::Character(s) if input::primary(mods) && s.to_ascii_lowercase() == "a" => {
                    self.win.search.all_selected = !f.query.is_empty();
                }
                Key::Named(NamedKey::Escape) => done = Some(true),
                Key::Named(NamedKey::Enter) => done = Some(f.query.is_empty()),
                Key::Named(NamedKey::Backspace) => {
                    if std::mem::take(&mut self.win.search.all_selected) {
                        f.query.clear();
                    } else {
                        crate::state::pop_grapheme(&mut f.query);
                    }
                    f.recompile();
                }
                Key::Named(NamedKey::Space) => {
                    if std::mem::take(&mut self.win.search.all_selected) {
                        f.query.clear();
                    }
                    f.query.push(' ');
                    f.recompile();
                }
                _ => {
                    if !mods.super_key()
                        && !mods.control_key()
                        && let Some(text) = &event.text
                        && !text.chars().any(|c| c.is_control())
                    {
                        // typing replaces a ⌘A-selected query
                        if std::mem::take(&mut self.win.search.all_selected) {
                            f.query.clear();
                        }
                        f.query.push_str(text);
                        f.recompile();
                    }
                }
            }
        }
        if let Some(clear) = done {
            if clear {
                pane.filter.remove(block);
            }
            pane.filter.editing = None;
            self.win.filter_editing = false;
            self.win.search.close();
        }
        let pane_id = pane.session.id;
        if self.win.filter_editing {
            // keep the filtered block's header in view while narrowing
            self.jump_to_block(pane_id, block);
        }
        self.blink_epoch = Instant::now();
    }
}
