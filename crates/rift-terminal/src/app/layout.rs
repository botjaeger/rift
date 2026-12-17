//! Where things are: panels, panes, the strip, in logical pixels.

use super::*;

impl App {
    pub(super) fn logical_size(&self) -> (f32, f32) {
        let scale = self
            .win
            .window
            .as_ref()
            .map(|w| w.scale_factor() as f32)
            .unwrap_or(1.0);
        let gpu = self.win.gpu.as_ref().unwrap();
        (
            gpu.config.width as f32 / scale,
            gpu.config.height as f32 / scale,
        )
    }

    /// Editor is shown when shell integration is live (last block is a
    /// prompt) and no full-screen app is running.
    pub(super) fn editor_visible(pane: &PaneState) -> bool {
        use rift_pty::alacritty_terminal::term::TermMode;
        // a pane kept after its program exited has no command line
        if pane.exited.is_some() {
            return false;
        }
        let alt = pane
            .session
            .term
            .lock()
            .mode()
            .contains(TermMode::ALT_SCREEN);
        if alt || pane.session.widgets.lock().unwrap().busy() {
            return false;
        }
        let blocks = pane.session.blocks.lock().unwrap();
        !blocks.submit_pending()
            && matches!(
                blocks.last().map(|b| b.state.clone()),
                Some(BlockState::Prompt)
            )
    }

    /// Blinking text's visible phase (SGR 5; its own beat, slower than the
    /// cursor's).
    pub(super) fn text_blink_on(&self) -> bool {
        (self.blink_epoch.elapsed().as_millis() / TEXT_BLINK.as_millis()).is_multiple_of(2)
    }

    pub(super) fn blink_on(&self) -> bool {
        (self.blink_epoch.elapsed().as_millis() / BLINK_INTERVAL.as_millis()).is_multiple_of(2)
    }

    /// Width taken by the vertical tab rail (0 with tabs on top).
    /// Cell size in physical pixels (text-area size replies and inline
    /// image sizing: programs compute image cell spans from these).
    pub(super) fn cell_px(&self) -> (u16, u16) {
        let scale = self
            .win
            .window
            .as_ref()
            .map(|w| w.scale_factor() as f32)
            .unwrap_or(1.0);
        (
            (self.cell_w * scale).round() as u16,
            (self.line_h * scale).round() as u16,
        )
    }

    pub(super) fn rail_w(&self) -> f32 {
        match self.config.tab_layout {
            rift_core::TabLayout::Vertical if self.tabs_shown() && self.win.rail.folded => {
                tabbar::RAIL_FOLDED_W
            }
            rift_core::TabLayout::Vertical if self.tabs_shown() => tabbar::RAIL_W,
            _ => 0.0,
        }
    }

    /// The tabs show (strip tabs or the vertical rail): more than one tab,
    /// counting the Settings tab, or `tab_bar_with_one_tab`.
    pub(super) fn tabs_shown(&self) -> bool {
        self.config.tab_bar_with_one_tab
            || self.win.tabs.len() + usize::from(self.win.settings.tab) > 1
    }

    /// Widths of the open side panels (explorer, review; each on its
    /// button's side, `panels_on_left`) in a
    /// window `w` wide. A panel that would squeeze the panes under
    /// `MIN_CONTENT_W` is hidden, review first.
    pub(super) fn panel_widths(&self, w: f32) -> (f32, f32) {
        const MIN_CONTENT_W: f32 = 360.0;
        let room = w - self.rail_w();
        let mut ex = if self.win.explorer.open {
            crate::views::explorer::EXPLORER_W
        } else {
            0.0
        };
        let mut rv = if self.win.review.open {
            crate::views::review_panel::REVIEW_W
        } else {
            0.0
        };
        if room - ex - rv < MIN_CONTENT_W {
            rv = 0.0;
        }
        if room - ex - rv < MIN_CONTENT_W {
            ex = 0.0;
        }
        (ex, rv)
    }

    /// Left edge and width of the pane area (between rail/explorer and
    /// the review panel).
    fn content_span(&self, w: f32) -> (f32, f32) {
        let (ex, rv) = self.panel_widths(w);
        // each panel on its button's side (`Config::panel_on_left`)
        let (ex_left, rv_left) = self.panels_on_left();
        let x0 = self.rail_w() + if ex_left { ex } else { 0.0 } + if rv_left { rv } else { 0.0 };
        (x0, w - self.rail_w() - ex - rv)
    }

    /// Whether Files and Changes open left of the panes (each on its
    /// button's side of the toolbar).
    pub(super) fn panels_on_left(&self) -> (bool, bool) {
        use rift_core::ToolbarItem;
        (
            self.config.panel_on_left(ToolbarItem::Explorer),
            self.config.panel_on_left(ToolbarItem::Review),
        )
    }

    /// Rects of the visible explorer and review panels (zero width = hidden).
    /// Classic: the explorer flush on the left, the review on the right.
    /// Cards: both on the right (Changes outermost), each a card with the
    /// card gap on its right and below.
    pub(super) fn panel_rects(&self) -> ([f32; 4], [f32; 4]) {
        let (w, h) = self.logical_size();
        let (ex, rv) = self.panel_widths(w);
        let rail = self.rail_w();
        let bar = self.bar_h();
        // each on its button's side; on one side the explorer is outermost
        // on the left, Changes outermost on the right
        let (ex_left, rv_left) = self.panels_on_left();
        let ex_x = if ex_left {
            rail
        } else {
            w - ex - if rv_left { 0.0 } else { rv }
        };
        let rv_x = if rv_left {
            rail + if ex_left { ex } else { 0.0 }
        } else {
            w - rv
        };
        if self.cards() {
            let g = crate::pane::CARD_GAP;
            // a card keeps the gap on its outer side (a left card on its
            // left, a right one on its right); the panes' inset gives the
            // gap between
            let card = |x: f32, cw: f32, left: bool| {
                if cw > 0.0 {
                    [if left { x + g } else { x }, bar, cw - g, h - bar - g]
                } else {
                    [x, bar, 0.0, h - bar]
                }
            };
            let review = if self.review_maximized() {
                [rail + g, bar, w - rail - 2.0 * g, h - bar - g]
            } else {
                card(rv_x, rv, rv_left)
            };
            return (card(ex_x, ex, ex_left), review);
        }
        let review = if self.review_maximized() {
            [rail, bar, w - rail, h - bar]
        } else {
            [rv_x, bar, rv, h - bar]
        };
        ([ex_x, bar, ex, h - bar], review)
    }

    /// The review panel covers the panes (its ⤢ button). The pane layout
    /// behind it does not change, so no shell is resized.
    pub(super) fn review_maximized(&self) -> bool {
        self.win.review.open && self.win.review.maximized && !self.win.settings.open
    }

    /// The review panel is on screen: beside the panes (the window leaves it
    /// room) or maximized.
    pub(super) fn review_visible(&self) -> bool {
        self.review_maximized()
            || self.win.review.open
                && !self.win.settings.open
                && self.panel_widths(self.logical_size().0).1 > 0.0
    }

    /// The pointer is over the maximized review panel.
    pub(super) fn over_maximized_review(&self) -> bool {
        let (mx, my) = self.win.mouse;
        let r = self.panel_rects().1;
        self.review_maximized() && mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3]
    }

    /// Layout the active tab's panes within the content area.
    pub(super) fn pane_rects(&self, w: f32, h: f32) -> (Vec<PaneRect>, Vec<HandleRect>) {
        let mut panes = Vec::new();
        let mut handles = Vec::new();
        let Some(tab) = self.win.tabs.get(self.win.active) else {
            return (panes, handles);
        };
        let area = self.pane_area(w, h);
        // ⇧⌘⏎ zoom: the zoomed pane takes the whole content rect (no handles
        // → no drag targets); hidden panes keep streaming, just not laid out
        if let Some(z) = tab.zoomed
            && tab.is_split()
            && tab.panes.iter().any(|p| p.session.id == z)
        {
            panes.push(PaneRect { id: z, rect: area });
            return (panes, handles);
        }
        if tab.root.is_split() {
            // flush panes (Warp): the whole content rect, 1px dividers; the
            // viewer pane is one of the leaves. Cards pull each pane back
            // from its neighbours (`pane::as_cards`).
            tab.root.layout(area, &mut panes, &mut handles, vec![]);
            if self.cards() {
                crate::pane::as_cards(&mut panes, area);
            }
        } else {
            panes.push(PaneRect {
                id: tab.active_pane,
                rect: area,
            });
        }
        (panes, handles)
    }

    /// The cards layout is on (`layout = "cards"`).
    pub(super) fn cards(&self) -> bool {
        self.config.layout == rift_core::Layout::Cards
    }

    /// The rect the panes share: the content span under the top bar, inset
    /// by the card gap on the sides and the bottom in the cards layout.
    pub(super) fn pane_area(&self, w: f32, h: f32) -> [f32; 4] {
        let (x0, w) = self.content_span(w);
        let top = self.bar_h();
        if self.cards() {
            let g = crate::pane::CARD_GAP;
            [x0 + g, top, (w - 2.0 * g).max(0.0), (h - top - g).max(0.0)]
        } else {
            [x0, top, w, h - top]
        }
    }
}
