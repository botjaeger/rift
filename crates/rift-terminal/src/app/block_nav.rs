//! Blocks by keyboard and command: jumping, selecting, bookmarks, the block filter.

use super::*;

impl App {
    /// The pane's display-line list as drawn (`build_display_list_filtered`
    /// with its block filter, soft-clear padding and bottom anchoring), and
    /// the blocks snapshot its headers index into.
    pub(super) fn display_list(
        pane: &PaneState,
        hide_prompt: bool,
    ) -> (
        Vec<crate::views::terminal::DisplayLine>,
        Vec<rift_core::Block>,
    ) {
        use crate::views::terminal::{build_display_list_filtered, filter_hidden};
        use rift_pty::alacritty_terminal::grid::Dimensions;
        use rift_pty::alacritty_terminal::term::TermMode;
        let (blocks, clear_pad) = {
            let store = pane.session.blocks.lock().unwrap();
            (store.snapshot(), store.clear_pad())
        };
        let scrolled = pane
            .session
            .scrolled
            .load(std::sync::atomic::Ordering::Acquire);
        let (screen_lines, history, live_end, alt) = {
            let term = pane.session.term.lock();
            let g = term.grid();
            // the list as drawn: bottom-anchored ones leave the blank tail out
            let live_end = pane
                .last_grid
                .filter(|g| g.bottom_up)
                .map(|_| crate::views::terminal::live_end(&term, scrolled));
            let alt = term.mode().contains(TermMode::ALT_SCREEN);
            (g.screen_lines(), g.history_size() as u64, live_end, alt)
        };
        let hidden = filter_hidden(&pane.session, Some(&pane.filter));
        let display = build_display_list_filtered(
            &blocks,
            scrolled,
            screen_lines,
            history,
            alt,
            hide_prompt,
            clear_pad,
            pane.last_grid.map_or(screen_lines, |g| g.rows),
            live_end,
            &hidden,
            pane.last_grid.is_some_and(|g| g.spaced_blocks),
            pane.last_grid.map(|g| g.line_h),
        );
        (display, blocks)
    }

    /// Display-list index of a block's header (current collapse state).
    fn header_display_index(
        pane: &PaneState,
        block: rift_core::BlockId,
        hide_prompt: bool,
    ) -> Option<(usize, crate::views::terminal::RowGeom)> {
        use crate::views::terminal::DisplayLine;
        let (display, blocks) = Self::display_list(pane, hide_prompt);
        let bi = blocks.iter().position(|b| b.id == block)?;
        let idx = display.iter().position(|d| *d == DisplayLine::Header(bi))?;
        Some((idx, Self::row_geom(pane, &display)))
    }

    /// The row geometry of `display` in `pane`'s last grid
    /// ([`crate::views::terminal::RowGeom`]).
    pub(super) fn row_geom(
        pane: &PaneState,
        display: &[crate::views::terminal::DisplayLine],
    ) -> crate::views::terminal::RowGeom {
        crate::views::terminal::RowGeom::new(display, pane.last_grid.as_ref())
    }

    /// Scroll so `block`'s header sits at the top of the viewport.
    pub(super) fn jump_to_block(&mut self, pane_id: PaneId, block: rift_core::BlockId) {
        let editor_visible = self.win.editor_active;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        else {
            return;
        };
        if let Some((idx, geom)) = Self::header_display_index(pane, block, editor_visible) {
            // view_offset counts from the bottom: the header at the top
            pane.view_offset = geom.offset_for_top(idx);
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Display-list index of a block's last visible row (collapse-aware).
    fn block_end_display_index(
        pane: &PaneState,
        block: rift_core::BlockId,
        hide_prompt: bool,
    ) -> Option<(usize, crate::views::terminal::RowGeom)> {
        use crate::views::terminal::DisplayLine;
        let (display, blocks) = Self::display_list(pane, hide_prompt);
        let bi = blocks.iter().position(|b| b.id == block)?;
        let (start, end) = (blocks[bi].prompt_start, blocks[bi].end.unwrap_or(u64::MAX));
        let idx = display.iter().rposition(|d| match d {
            DisplayLine::Header(i) => *i == bi,
            DisplayLine::Grid(abs) => *abs >= start && *abs < end,
            DisplayLine::FilterBar { block: i, .. } | DisplayLine::FilterEmpty(i) => *i == bi,
            DisplayLine::Pad | DisplayLine::Sep => false,
        })?;
        Some((idx, Self::row_geom(pane, &display)))
    }

    /// Scroll so `block`'s last row sits at the bottom of the viewport.
    pub(super) fn jump_to_block_end(&mut self, pane_id: PaneId, block: rift_core::BlockId) {
        let editor_visible = self.win.editor_active;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        else {
            return;
        };
        if let Some((idx, geom)) = Self::block_end_display_index(pane, block, editor_visible) {
            // bottom visible row = len - 1 - view_offset  ⇒  put idx there
            pane.view_offset = geom.offset_for_bottom(idx);
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Jump to the next/prev bookmarked block relative to the viewport top.
    pub(super) fn jump_bookmark(&mut self, dir: i64) {
        let editor_visible = self.win.editor_active;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return;
        };
        let marks = pane.session.blocks.lock().unwrap().bookmarks();
        if marks.is_empty() {
            return;
        }
        // current top-of-viewport display index
        let top = pane.last_geom.window(pane.view_offset).0;
        // pick first bookmark whose header index is beyond `top` in `dir`
        let mut best: Option<(usize, rift_core::BlockId)> = None;
        for id in marks {
            if let Some((idx, _)) = Self::header_display_index(pane, id, editor_visible) {
                let cmp = idx as i64 - top as i64;
                if (dir > 0 && cmp > 0) || (dir < 0 && cmp < 0) {
                    let d = cmp.unsigned_abs() as usize;
                    if best.is_none() || d < best.unwrap().0 {
                        best = Some((d, id));
                    }
                }
            }
        }
        if let Some((_, id)) = best {
            let pane_id = pane.session.id;
            self.jump_to_block(pane_id, id);
        }
    }

    /// Block filter (Warp): open the filter bar for `block` (a filter kept
    /// off comes back on with its query and toggles), or turn the filter
    /// off, keeping it, when it is on.
    pub(super) fn toggle_block_filter(&mut self, pane_id: PaneId, block: rift_core::BlockId) {
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        else {
            return;
        };
        let alive: Vec<rift_core::BlockId> = pane
            .session
            .blocks
            .lock()
            .unwrap()
            .iter()
            .map(|b| b.id)
            .collect();
        pane.filter.retain_blocks(|b| alive.contains(&b));
        match pane.filter.get_mut(block) {
            Some(f) if f.enabled => {
                f.enabled = false;
                if pane.filter.editing.take().is_some() {
                    self.win.filter_editing = false;
                    self.win.search.close();
                }
                return;
            }
            Some(f) => f.enabled = true,
            None => pane
                .filter
                .list
                .push(crate::views::block_filter::BlockFilter::new(block)),
        }
        pane.filter.editing = Some(block);
        pane.selected_block = Some(block);
        self.win.search.close();
        self.win.search.open = true;
        self.win.filter_editing = true;
        self.blink_epoch = Instant::now();
        self.jump_to_block(pane_id, block);
    }

    /// Command text of `block` (None when missing or empty).
    pub(super) fn block_command(
        &self,
        pane_id: PaneId,
        block: rift_core::BlockId,
    ) -> Option<String> {
        let pane = self.win.tabs.get(self.win.active)?.pane(pane_id)?;
        let cmd = pane
            .session
            .blocks
            .lock()
            .unwrap()
            .iter()
            .find(|b| b.id == block)
            .map(|b| b.command.clone())?;
        (!cmd.is_empty()).then_some(cmd)
    }

    /// Target for block-scoped shortcuts: the keyboard-selected block when
    /// still present, else the most recent finished block of the active pane.
    pub(super) fn selected_or_last_block(&self) -> Option<(PaneId, rift_core::BlockId)> {
        let pane = self.win.tabs.get(self.win.active)?.active()?;
        let blocks = pane.session.blocks.lock().unwrap();
        if let Some(sel) = pane.selected_block
            && blocks.iter().any(|b| b.id == sel)
        {
            return Some((pane.session.id, sel));
        }
        blocks
            .iter()
            .rev()
            .find(|b| b.suppressed_range().is_some())
            .map(|b| (pane.session.id, b.id))
    }

    /// ⌘↑ / ⌘↓: move the keyboard block selection; past the newest block the
    /// selection clears and the view snaps back to the input.
    pub(super) fn select_block(&mut self, dir: i64) {
        let editor_visible = self.win.editor_active;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return;
        };
        let eligible: Vec<rift_core::BlockId> = pane
            .session
            .blocks
            .lock()
            .unwrap()
            .iter()
            .filter(|b| b.suppressed_range().is_some())
            .map(|b| b.id)
            .collect();
        if eligible.is_empty() {
            return;
        }
        let cur = pane.selected_block.filter(|id| eligible.contains(id));
        let next = match (cur, dir) {
            (None, d) if d < 0 => Some(*eligible.last().unwrap()),
            (None, _) => None,
            (Some(id), d) => {
                let i = eligible.iter().position(|b| *b == id).unwrap() as i64 + d;
                if i < 0 {
                    Some(eligible[0]) // clamp at the oldest
                } else if (i as usize) < eligible.len() {
                    Some(eligible[i as usize])
                } else {
                    None // past the newest → back to the input
                }
            }
        };
        pane.selected_block = next;
        match next {
            Some(id) => {
                let pane_id = pane.session.id;
                let offscreen = Self::header_display_index(pane, id, editor_visible).is_some_and(
                    |(idx, geom)| {
                        let (top, end, _) = geom.window(pane.view_offset);
                        idx < top || idx >= end
                    },
                );
                if offscreen {
                    self.jump_to_block(pane_id, id);
                }
            }
            None => pane.view_offset = 0,
        }
    }

    /// ⇧ + block hint: copy that block's output.
    pub(super) fn handle_action_copy_block(&mut self, pane: PaneId, block: rift_core::BlockId) {
        let text = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.pane(pane))
            .and_then(|p| terminal::block_output_text(&p.session, block))
            .map(rift_core::secrets::mask_owned);
        if let Some(text) = text
            && self.copy_to_clipboard(text)
        {
            self.toast_done("Copied block output".into());
        }
    }
}
