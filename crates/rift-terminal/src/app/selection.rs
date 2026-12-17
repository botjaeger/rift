//! Text selection with the mouse: the press, the drag, the edge scroll, the selected text.

use super::*;

impl App {
    /// Map a mouse position to a grid Point + cell Side using the pane's
    /// frame row cache. Header and blank pad rows clamp to the nearest grid
    /// row.
    pub(super) fn grid_point_at(pane: &PaneState, mx: f32, my: f32) -> Option<(APoint, ASide)> {
        use crate::views::terminal::RowKind;
        let grid = pane.last_grid?;
        if pane.rows.is_empty() {
            return None;
        }
        // row under cursor, clamped to the visible slice
        let mut idx = crate::views::terminal::row_at_clamped(&pane.rows, my)?;
        // clamp header and pad rows to the nearest grid row
        if matches!(
            pane.rows[idx].kind,
            RowKind::Header(_) | RowKind::Pad | RowKind::Sep
        ) {
            let down = pane.rows[idx..]
                .iter()
                .position(|r| matches!(r.kind, RowKind::Grid { .. }))
                .map(|o| idx + o);
            let up = pane.rows[..idx]
                .iter()
                .rposition(|r| matches!(r.kind, RowKind::Grid { .. }));
            idx = match (up, down) {
                (Some(u), Some(d)) => {
                    if my - pane.rows[u].y < pane.rows[d].y - my {
                        u
                    } else {
                        d
                    }
                }
                (Some(u), None) => u,
                (None, Some(d)) => d,
                (None, None) => return None,
            };
        }
        let RowKind::Grid { abs, content_x } = pane.rows[idx].kind else {
            return None;
        };
        let scrolled = pane
            .session
            .scrolled
            .load(std::sync::atomic::Ordering::Acquire);
        let line = ALine((abs as i64 - scrolled as i64) as i32);
        // DECDWL/DECDHL lines draw every cell two columns wide
        let (wide_line, cols) = {
            use rift_pty::alacritty_terminal::grid::Dimensions;
            let term = pane.session.term.lock();
            let in_grid = line.0 < term.screen_lines() as i32
                && line.0 >= -(term.grid().history_size() as i32);
            let wide = in_grid && term.grid()[line].attr != 0;
            (wide, if wide { grid.cols / 2 } else { grid.cols })
        };
        let cell_w = if wide_line {
            grid.cell_w * 2.0
        } else {
            grid.cell_w
        };
        let colf = ((mx - content_x) / cell_w).max(0.0);
        let col = (colf.floor() as usize).min(cols.saturating_sub(1));
        // past the last cell the pointer is right of its text: take the
        // cell's right half so the last char is included
        let side = if colf >= cols as f32 || colf.fract() >= 0.5 {
            ASide::Right
        } else {
            ASide::Left
        };
        Some((APoint::new(line, ACol(col)), side))
    }

    /// 1, 2, or 3 for single/double/triple click.
    pub(super) fn click_count(&mut self) -> u8 {
        let now = Instant::now();
        let (mx, my) = self.win.mouse;
        let count = match self.win.last_click {
            Some((t, (px, py), c))
                if now.duration_since(t).as_millis() <= DOUBLE_CLICK_MS
                    && (mx - px).abs() <= DRAG_THRESHOLD
                    && (my - py).abs() <= DRAG_THRESHOLD =>
            {
                if c >= 3 {
                    1
                } else {
                    c + 1
                }
            }
            _ => 1,
        };
        self.win.last_click = Some((now, (mx, my), count));
        count
    }

    /// Begin selection interaction on `pane` at the current mouse position.
    pub(super) fn press_selection(&mut self, pane_id: PaneId, clicks: u8) {
        let shift = self.win.modifiers.shift_key();
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return;
        };
        // one selection at a time across panes
        for p in &mut tab.panes {
            if p.session.id != pane_id {
                p.clear_selection();
            }
        }
        let Some(pane) = tab.pane_mut(pane_id) else {
            return;
        };
        // reserve the gesture for mouse-reporting apps unless shift is held
        if !shift && pane.mouse_mode().is_some() {
            pane.clear_selection();
            return;
        }
        let (mx, my) = self.win.mouse;
        let Some((point, side)) = Self::grid_point_at(pane, mx, my) else {
            pane.clear_selection();
            return;
        };
        let scrolled = pane
            .session
            .scrolled
            .load(std::sync::atomic::Ordering::Acquire);
        match clicks {
            2 | 3 => {
                let ty = if clicks == 2 {
                    SelectionType::Semantic
                } else {
                    SelectionType::Lines
                };
                // a double-click inside a URL, path, address, number, UUID
                // or SHA selects it whole (`smart_select`), also one
                // soft-wrapped over several rows
                let abs = (point.line.0 as i64 + scrolled as i64).max(0) as u64;
                let unit = (clicks == 2)
                    .then(|| terminal::smart_unit_at(&pane.session, abs, point.column.0))
                    .flatten();
                let grid_line = |a: u64| ALine((a as i64 - scrolled as i64) as i32);
                let mut term = pane.session.term.lock();
                term.set_semantic_escape_chars(&crate::smart_select::word_boundaries(
                    &self.config.word_chars,
                    &self.config.word_delimiters,
                ));
                term.selection = Some(match unit {
                    Some(((sa, sc), (ea, ec))) => {
                        let mut sel = Selection::new(
                            SelectionType::Simple,
                            APoint::new(grid_line(sa), ACol(sc)),
                            ASide::Left,
                        );
                        sel.update(APoint::new(grid_line(ea), ACol(ec)), ASide::Right);
                        sel
                    }
                    None => Selection::new(ty, point, side),
                });
                drop(term);
                pane.has_selection = true;
                self.win.pending_sel = Some(PendingSelection {
                    pane: pane_id,
                    abs: point.line.0 as i64 + scrolled as i64,
                    col: point.column,
                    side,
                    origin: (mx, my),
                    started: true,
                    block: false,
                    focusing: false,
                });
            }
            _ => {
                // click clears; drag past threshold starts a Simple selection
                pane.clear_selection();
                self.win.pending_sel = Some(PendingSelection {
                    pane: pane_id,
                    abs: point.line.0 as i64 + scrolled as i64,
                    col: point.column,
                    side,
                    origin: (mx, my),
                    started: false,
                    block: self.win.modifiers.alt_key(),
                    focusing: false,
                });
            }
        }
    }

    /// Select the block whose output holds absolute line `abs` of `pane_id`
    /// (nothing in a full-screen program or on prompt rows); clicking the
    /// selected block again clears the selection.
    pub(super) fn select_block_at(&mut self, pane_id: PaneId, abs: i64) {
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        else {
            return;
        };
        if pane.alt_screen || abs < 0 {
            return;
        }
        let block = pane
            .session
            .blocks
            .lock()
            .unwrap()
            .block_at(abs as u64)
            .map(|b| b.id);
        if let Some(block) = block {
            if self.click_block_with_mods(pane_id, block) {
                return;
            }
            let Some(pane) = self
                .win
                .tabs
                .get_mut(self.win.active)
                .and_then(|t| t.pane_mut(pane_id))
            else {
                return;
            };
            pane.block_selection.clear();
            pane.selected_block = (pane.selected_block != Some(block)).then_some(block);
        }
    }

    /// Extend the pending/live selection to the current mouse position.
    pub(super) fn drag_selection(&mut self) {
        let Some(pending) = &mut self.win.pending_sel else {
            return;
        };
        let (mx, my) = self.win.mouse;
        if !pending.started {
            let (ox, oy) = pending.origin;
            if (mx - ox).abs() < DRAG_THRESHOLD && (my - oy).abs() < DRAG_THRESHOLD {
                return;
            }
            pending.started = true;
        }
        let pane_id = pending.pane;
        let (anchor_abs, anchor_col, anchor_side, block) =
            (pending.abs, pending.col, pending.side, pending.block);
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        else {
            return;
        };
        let Some((point, side)) = Self::grid_point_at(pane, mx, my) else {
            return;
        };
        let scrolled = pane
            .session
            .scrolled
            .load(std::sync::atomic::Ordering::Acquire);
        let anchor = APoint::new(ALine((anchor_abs - scrolled as i64) as i32), anchor_col);
        let mut term = pane.session.term.lock();
        if term.selection.is_none() {
            let ty = if block {
                SelectionType::Block
            } else {
                SelectionType::Simple
            };
            term.selection = Some(Selection::new(ty, anchor, anchor_side));
        }
        if let Some(sel) = &mut term.selection {
            sel.update(point, side);
        }
        drop(term);
        pane.has_selection = true;
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// A live selection dragged above or below its pane's rows scrolls the
    /// pane toward the pointer, faster the farther out it is; the next frame's
    /// rows then carry the selection on (`drag_selection` on each tick).
    /// Returns whether the view moved.
    fn selection_edge_scroll(&mut self) -> bool {
        let Some(pending) = self.win.pending_sel.as_ref().filter(|p| p.started) else {
            return false;
        };
        let pane_id = pending.pane;
        let my = self.win.mouse.1;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        else {
            return false;
        };
        let (Some(grid), Some(first), Some(last)) =
            (pane.last_grid, pane.rows.first(), pane.rows.last())
        else {
            return false;
        };
        if pane.alt_screen {
            return false;
        }
        let (top, bottom) = (first.y, last.y + last.h);
        let lines = |d: f32| (1 + (d / grid.line_h) as usize).min(SELECT_SCROLL_MAX);
        let max_off = pane.last_geom.max_offset();
        let before = pane.view_offset;
        if my < top {
            pane.view_offset = (pane.view_offset + lines(top - my)).min(max_off);
        } else if my > bottom {
            pane.view_offset = pane.view_offset.saturating_sub(lines(my - bottom));
        }
        pane.view_offset != before
    }

    /// A selection held past its pane's top or bottom keeps scrolling, every
    /// `SELECT_SCROLL_EVERY` while it moves the view; returns when to wake next.
    pub(super) fn tick_select_scroll(&mut self) -> Option<Instant> {
        if !self.win.pending_sel.as_ref().is_some_and(|p| p.started) {
            self.win.select_scrolled = None;
            return None;
        }
        let now = Instant::now();
        let due = self
            .win
            .select_scrolled
            .map_or(now, |t| t + SELECT_SCROLL_EVERY);
        if now < due {
            return Some(due);
        }
        self.drag_selection();
        if !self.selection_edge_scroll() {
            self.win.select_scrolled = None;
            return None;
        }
        self.win.select_scrolled = Some(now);
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
        Some(now + SELECT_SCROLL_EVERY)
    }

    /// Selected text of the active pane, if any.
    pub(super) fn selection_text(&self) -> Option<String> {
        let pane = self.win.tabs.get(self.win.active)?.active()?;
        if !pane.has_selection {
            return None;
        }
        let term = pane.session.term.lock();
        let text = term.selection_to_string().filter(|t| !t.is_empty())?;
        // never the text itself in the log: it can hold a secret
        log::debug!("selection_text: {} chars", text.chars().count());
        // masked while `mask_secrets` is on, also a secret cut by its ends
        Some(match rift_core::secrets::active() {
            Some(m) => crate::secret_mask::mask_selection(&term, &text, &m),
            None => text,
        })
    }
}
