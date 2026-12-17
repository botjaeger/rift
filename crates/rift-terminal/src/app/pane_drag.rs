//! Dragging a pane by its header to another place.

use super::*;

impl App {
    /// Pointer coordinate along the tab strip's axis (x for the top bar,
    /// y for the vertical rail).
    pub(super) fn tab_drag_coord(&self) -> f32 {
        if self.config.tab_layout == rift_core::TabLayout::Vertical {
            self.win.mouse.1
        } else {
            self.win.mouse.0
        }
    }

    /// Pointer moved during a pane-header press: go live past the slop and
    /// track the drop target under the pointer.
    pub(super) fn track_pane_drag(&mut self) {
        let (mx, my) = self.win.mouse;
        let Some(d) = self.win.pane_drag.as_ref() else {
            return;
        };
        let (pane, from) = (d.pane, d.from_tab);
        let live = d.live || (mx - d.press.0).hypot(my - d.press.1) > PANE_DRAG_SLOP;
        let target = if live {
            self.pane_drop_at(pane, from, mx, my)
        } else {
            None
        };
        // held over another tab: open it, so the pane can land among its panes
        let hover_tab = match (target, d.hover_tab) {
            (Some(PaneDrop::Tab(j)), Some((k, since))) if j == k => Some((j, since)),
            (Some(PaneDrop::Tab(j)), _) => Some((j, Instant::now())),
            _ => None,
        };
        if let Some(d) = self.win.pane_drag.as_mut() {
            d.live = live;
            d.target = target;
            d.hover_tab = hover_tab;
        }
        if let Some((j, since)) = hover_tab
            && since.elapsed() >= TAB_HOVER_OPEN
            && j != self.win.active
        {
            self.switch_tab(j);
            if let Some(d) = self.win.pane_drag.as_mut() {
                d.hover_tab = None;
            }
        }
    }

    /// Where `pane` (of tab `from`) would land if released at the point.
    fn pane_drop_at(&self, pane: PaneId, from: usize, mx: f32, my: f32) -> Option<PaneDrop> {
        let hit = self
            .win
            .hits
            .iter()
            .find(|h| h.contains(mx, my))
            .map(|h| h.target.clone());
        // the Settings tab takes no panes
        if let Some(ClickTarget::SettingsClose) = hit {
            return None;
        }
        if let Some(ClickTarget::TabSelect(j) | ClickTarget::TabClose(j)) = hit {
            return (j < self.win.tabs.len() && (j != from || j != self.win.active))
                .then_some(PaneDrop::Tab(j));
        }
        let rail = self.rail_w();
        let in_strip = if rail > 0.0 {
            mx < rail && my > self.strip_h()
        } else {
            my < self.strip_h()
        };
        if in_strip {
            // a tab of its own needs a shell left behind; the viewer never
            // stands alone
            let alone = self.win.tabs.get(from).is_none_or(|t| t.panes.len() <= 1);
            return (pane != VIEWER_PANE && !alone).then_some(PaneDrop::NewTab);
        }
        let (lw, lh) = self.logical_size();
        let (rects, _) = self.pane_rects(lw, lh);
        let r = rects.iter().find(|r| {
            mx >= r.rect[0]
                && mx < r.rect[0] + r.rect[2]
                && my >= r.rect[1]
                && my < r.rect[1] + r.rect[3]
        })?;
        if r.id == pane {
            return None;
        }
        // the viewer leaf has one id in every tab: no landing beside another
        // tab's viewer, nor the viewer into a tab that already shows one
        if from != self.win.active
            && (r.id == VIEWER_PANE
                || (pane == VIEWER_PANE
                    && self
                        .win
                        .tabs
                        .get(self.win.active)
                        .is_some_and(|t| t.root.contains(VIEWER_PANE))))
        {
            return None;
        }
        // the middle third swaps (same tab only); elsewhere the nearest half
        Some(
            if from == self.win.active && crate::pane::Edge::in_centre(r.rect, mx, my) {
                PaneDrop::Swap(r.id)
            } else {
                PaneDrop::Pane(r.id, crate::pane::Edge::nearest(r.rect, mx, my))
            },
        )
    }

    /// Move `pane` out of tab `from` to `target` (pane header drag and drop).
    /// A shell keeps its session; a tab left without shells goes away.
    pub(super) fn drop_pane(&mut self, pane: PaneId, from: usize, target: PaneDrop) {
        if !self
            .win
            .tabs
            .get(from)
            .is_some_and(|t| t.root.contains(pane))
        {
            return;
        }
        let viewer = pane == VIEWER_PANE;
        // a pane of another tab (that tab was opened by hovering it): land
        // beside it there
        let mut beside = None;
        let to = match target {
            PaneDrop::Swap(onto) => {
                let tab = &mut self.win.tabs[from];
                if onto == pane || !tab.root.contains(onto) {
                    return;
                }
                tab.zoomed = None;
                tab.root.swap(pane, onto);
                self.save_session();
                return;
            }
            PaneDrop::Pane(onto, edge) if !self.win.tabs[from].root.contains(onto) => {
                let Some(to) = self.win.tabs.iter().position(|t| t.root.contains(onto)) else {
                    return;
                };
                beside = Some((onto, edge));
                Some(to)
            }
            PaneDrop::Pane(onto, edge) => {
                let tab = &mut self.win.tabs[from];
                if onto == pane {
                    return;
                }
                tab.zoomed = None;
                tab.root.remove(pane);
                tab.root.insert(onto, pane, edge);
                if viewer {
                    self.win.viewer_focus = true;
                } else {
                    tab.active_pane = pane;
                    self.win.viewer_focus = false;
                }
                self.save_session();
                return;
            }
            PaneDrop::Tab(to) if to == from || to >= self.win.tabs.len() => return,
            PaneDrop::Tab(to) => Some(to),
            PaneDrop::NewTab => None,
        };
        // out of the source tab
        let src = &mut self.win.tabs[from];
        let empties = !viewer && src.panes.len() <= 1;
        if to.is_none() && (viewer || empties) {
            return;
        }
        let state = src
            .panes
            .iter()
            .position(|p| p.session.id == pane)
            .map(|i| src.panes.remove(i));
        if !empties {
            src.zoomed = None;
            src.root.remove(pane);
            if src.active_pane == pane {
                src.active_pane = src
                    .root
                    .leaves()
                    .into_iter()
                    .find(|id| *id != VIEWER_PANE)
                    .unwrap_or(src.panes[0].session.id);
            }
        }
        // into the destination
        let dest = match to {
            Some(to) => {
                let dst = &mut self.win.tabs[to];
                dst.zoomed = None;
                let anchor = dst.active_pane;
                let placed = match beside {
                    Some((onto, edge)) => dst.root.insert(onto, pane, edge),
                    None => dst.root.split(anchor, pane, Axis::Horizontal),
                };
                if !placed {
                    dst.root.insert_root(pane, crate::pane::Edge::Right, 0.5);
                }
                if let Some(state) = state {
                    dst.panes.push(state);
                    dst.active_pane = pane;
                }
                to
            }
            None => {
                let Some(state) = state else { return };
                self.win.tabs.insert(from + 1, TabState::new(state));
                from + 1
            }
        };
        let dest = if empties {
            self.win.tabs.remove(from);
            if dest > from { dest - 1 } else { dest }
        } else {
            dest
        };
        self.win.rename = None;
        self.win.viewer_focus = viewer;
        self.switch_tab(dest);
    }
}
