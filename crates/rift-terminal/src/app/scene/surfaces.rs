//! The surfaces around and over the panes: strip, side panels, viewer, find
//! bar, Settings, palette, menus.

use super::*;

impl App {
    /// The ground, then the tab strip or the rail.
    pub(super) fn draw_strip(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            w,
            h,
            ref theme,
            blink,
            active_tab_idx,
            ref panel_buttons,
            ref tab_infos,
            tabs_shown,
            strip_active,
            rail_w,
            ref rail_rows,
            ref rail_query,
            rail_focused,
            rail_folded,
            ref rail_shortcut,
            bar,
            strip_overlay,
            close_button,
            close_left,
            tab_style,
            chrome_mouse,
            lifted_tab,
            image_veil,
            ref ground_gradient,
            ..
        } = f;
        let &mut FrameOut { ref mut hits, .. } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let config_ref = &self.config;
        let scene = &mut self.win.scene;
        let strip_tabs: &[tabbar::TabInfo] = if tabs_shown { tab_infos } else { &[] };
        scene.clear();
        if let Some(veil) = image_veil {
            scene.layer(0).rect([0.0, 0.0], [w, h], veil, 0.0);
        } else if let Some(g) = ground_gradient {
            scene
                .layer(0)
                .gradient([0.0, 0.0], [w, h], g.from, g.to, g.vertical, 0.0);
        }
        // ── layer 0: chrome ──
        let mut over = rift_renderer::Layer::default();
        if rail_w > 0.0 {
            tabbar::render(
                scene.layer(0),
                &mut over,
                engine,
                theme,
                &[],
                active_tab_idx,
                w,
                blink,
                panel_buttons.clone(),
                chrome_mouse,
                None,
                close_button,
                close_left,
                tab_style,
                hits,
            );
            crate::views::rail::render(
                scene.layer(0),
                engine,
                theme,
                tab_infos,
                rail_rows,
                strip_active,
                crate::views::rail::Search {
                    query: rail_query,
                    focused: rail_focused,
                    folded: rail_folded,
                    shortcut: rail_shortcut.as_deref(),
                },
                h,
                config_ref.layout == rift_core::Layout::Cards,
                blink,
                close_button,
                chrome_mouse,
                hits,
            );
        } else if strip_overlay {
            // a hidden strip slid in at the top edge (`tab_bar`): over the
            // panes and their overlays, under the menus
            let mut bar_layer = rift_renderer::Layer::default();
            tabbar::render(
                &mut bar_layer,
                &mut over,
                engine,
                theme,
                strip_tabs,
                strip_active,
                w,
                blink,
                panel_buttons.clone(),
                chrome_mouse,
                lifted_tab,
                close_button,
                close_left,
                tab_style,
                hits,
            );
            let l4 = scene.layer(4);
            l4.shadow(
                [0.0, 0.0],
                [w, tabbar::bar_h()],
                rift_core::Color::BLACK.with_alpha(0.45),
                0.0,
                12.0,
            );
            // opaque under a translucent window: the panes never show through
            l4.rect([0.0, 0.0], [w, tabbar::bar_h()], theme.bg_chrome, 0.0);
            l4.append(bar_layer);
        } else if bar > 0.0 {
            tabbar::render(
                scene.layer(0),
                &mut over,
                engine,
                theme,
                strip_tabs,
                strip_active,
                w,
                blink,
                panel_buttons.clone(),
                chrome_mouse,
                lifted_tab,
                close_button,
                close_left,
                tab_style,
                hits,
            );
        }
        // the lifted tab floats over everything below the menus
        scene.layer(5).append(over);
    }

    /// Layer 1: the side panels beside the panes (a maximized review: layer 3).
    pub(super) fn draw_side_panels(&mut self, f: &FrameCtx) {
        let &FrameCtx {
            ref theme,
            settings_open,
            explorer_w,
            review_w,
            ex_rect,
            rv_rect,
            chrome_mouse,
            ..
        } = f;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;

        let cards = self.config.layout == rift_core::Layout::Cards;
        // cards: each panel is a card (the explorer's at the window's
        // opacity, the review's solid), drawn here; the panel draws inside
        // its border
        let panel_card = |layer: &mut rift_renderer::Layer, r: [f32; 4], fill: rift_core::Color| {
            layer.bordered(
                [r[0], r[1]],
                [r[2], r[3]],
                fill,
                theme.border,
                crate::pane::CARD_RADIUS,
                1.0,
            );
            [r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0]
        };
        self.win.explorer_hits = if explorer_w > 0.0 && !settings_open {
            let rect = if cards {
                panel_card(scene.layer(1), ex_rect, theme.card_fill())
            } else {
                ex_rect
            };
            crate::views::explorer::render(
                scene.layer(1),
                engine,
                theme,
                &mut self.win.explorer,
                rect,
                cards,
            )
        } else {
            Vec::new()
        };
        // under a modal the review panel lights no row or hunk toolbar
        let review_pointer = self.win.review.pointer;
        if chrome_mouse.is_none() {
            self.win.review.pointer = None;
        }
        self.win.review_hits =
            if self.win.review.open && self.win.review.maximized && !settings_open {
                // over the panes and their overlays (layer 2), under the palette
                let rect = if cards {
                    panel_card(scene.surface(3), rv_rect, theme.card())
                } else {
                    rv_rect
                };
                crate::views::review_panel::render(
                    scene.surface(3),
                    engine,
                    theme,
                    &mut self.win.review,
                    rect,
                    cards,
                )
            } else if review_w > 0.0 && !settings_open {
                let rect = if cards {
                    panel_card(scene.layer(1), rv_rect, theme.card())
                } else {
                    rv_rect
                };
                crate::views::review_panel::render(
                    scene.layer(1),
                    engine,
                    theme,
                    &mut self.win.review,
                    rect,
                    cards,
                )
            } else {
                Vec::new()
            };
        self.win.review.pointer = review_pointer;
    }

    /// Layer 2: the file viewer in its own pane of the split; then the visual bell.
    pub(super) fn draw_viewer(&mut self, f: &FrameCtx) {
        let &FrameCtx {
            w,
            h,
            ref theme,
            bell_flash,
            settings_open,
            ref viewer_label,
            viewer_pane,
            viewer_has_focus,
            pane_dim,
            ..
        } = f;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;
        let cards = self.config.layout == rift_core::Layout::Cards;
        self.win.viewer_hits.clear();
        self.win.viewer_rect = [0.0; 4];
        if let (Some(label), Some(rect), false) = (&viewer_label, viewer_pane, settings_open) {
            self.win.viewer_rect = rect;
            self.win.viewer_hits = crate::views::viewer::render(
                scene.layer(2),
                engine,
                theme,
                &mut self.win.viewer,
                label,
                rect,
                viewer_has_focus,
            );
            // focus marks as for a shell pane (`pane_header`: the 2 px
            // accent top rule in a Classic split only); the dim goes one
            // layer up so it also covers the viewer's own text (layer 2 text
            // draws above layer 2 quads)
            if viewer_has_focus {
                if !cards {
                    scene
                        .layer(2)
                        .rect([rect[0], rect[1]], [rect[2], 2.0], theme.accent, 0.0);
                }
            } else if pane_dim > 0.0 {
                scene.layer(3).rect(
                    [rect[0], rect[1]],
                    [rect[2], rect[3]],
                    inactive_dim(theme, pane_dim),
                    0.0,
                );
                self.win.dimmed_panes += 1;
            }
        }

        // visual bell: brief full-window flash, over Settings and dialogs
        // too (on layer 2 the Settings page hid all but the tab bar)
        if bell_flash {
            scene
                .layer(6)
                .rect([0.0, 0.0], [w, h], theme.fg.with_alpha(0.10), 0.0);
        }
    }

    /// Layer 2: what docks to the command line (history pane, completions), and
    /// text an input method is composing.
    pub(super) fn draw_docked(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            ref theme,
            font_size,
            line_h,
            chrome_mouse,
            ..
        } = f;
        let &mut FrameOut {
            ref mut hits,
            editor_active,
            editor_zone,
            editor_pane,
            ime_spot,
            ..
        } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;
        let completion = &mut self.win.completion;
        let palette = &mut self.win.palette;
        // ── layer 2: history pane, docked like the completion panel ──
        if editor_active && self.win.history.open && !palette.open {
            // first in the hit list: the panel covers rows (the welcome
            // list) whose hits would otherwise take its clicks
            let mut panel_hits = Vec::new();
            crate::views::history::render(
                scene.surface(2),
                engine,
                theme,
                &self.win.history,
                editor_zone,
                editor_pane,
                chrome_mouse,
                &mut panel_hits,
            );
            hits.splice(0..0, panel_hits);
        }
        // ── layer 2: completion popup (above editor) ──
        if editor_active && completion.open && !palette.open && !self.win.history.open {
            let mut panel_hits = Vec::new();
            completion_view::render(
                scene.surface(2),
                engine,
                theme,
                completion,
                editor_zone,
                editor_pane,
                chrome_mouse,
                &mut panel_hits,
            );
            hits.splice(0..0, panel_hits);
        }

        // ── layer 2: IME composition (preedit) at the cursor ──
        if !self.win.preedit.is_empty()
            && let Some((px, py)) = ime_spot
        {
            let size = if editor_active {
                editor::FONT_SIZE
            } else {
                font_size
            };
            let tw = engine.measure(
                &self.win.preedit,
                size,
                rift_renderer::mono_family(),
                rift_renderer::glyphon::Weight::NORMAL,
            );
            let layer2 = scene.surface(2);
            layer2.rect(
                [px - 1.0, py - 1.0],
                [tw + 2.0, line_h.max(20.0)],
                theme.bg,
                2.0,
            );
            layer2.rect([px, py + size + 3.0], [tw, 1.5], theme.accent, 0.0);
            let buf = {
                use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping};
                let mut b = Buffer::new(&mut engine.font_system, Metrics::new(size, size * 1.4));
                b.set_text(
                    &mut engine.font_system,
                    &self.win.preedit,
                    &Attrs::new().family(Family::Name(rift_renderer::mono_family())),
                    Shaping::Advanced,
                    None,
                );
                b
            };
            layer2.text(buf, px, py, theme.fg);
        }
        self.win.ime_spot = ime_spot;
    }

    /// Layer 3: the find bar, over the sticky headers' text (layer 2) and the
    /// inactive-pane dim; a maximized review panel (also layer 3, drawn first)
    /// would be covered, so then it stays under it.
    pub(super) fn draw_find(&mut self, f: &FrameCtx) {
        let &FrameCtx {
            w,
            ref theme,
            blink,
            settings_open,
            active_tab_idx,
            bar,
            filter_editing,
            ..
        } = f;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;
        let tabs = &self.win.tabs;
        let search_state = &mut self.win.search;
        if search_state.open && !settings_open {
            let search_layer = if self.win.review.open && self.win.review.maximized {
                2
            } else {
                3
            };
            let filter = tabs
                .get(active_tab_idx)
                .and_then(|t| t.active())
                .and_then(|p| {
                    let f = p.filter.editing()?.clone();
                    // the lines it keeps, for the counter
                    let shown = filter_editing
                        .then(|| terminal::filter_hidden(&p.session, Some(&p.filter)))
                        .and_then(|h| h.counts.iter().find(|c| c.0 == f.block).map(|c| c.1));
                    // inline under its block's header while that is in view
                    Some((f, shown, p.last_filter_bar))
                });
            let chips = match (filter_editing, filter) {
                (true, Some((f, shown, at))) => {
                    let context = format!("±{}", f.context);
                    // matching lines (kept lines with context or invert)
                    let counter = f.counter(shown);
                    search::render(
                        scene.surface(search_layer),
                        engine,
                        theme,
                        &f.query,
                        &counter,
                        f.error.as_deref().map(search::error_message).as_deref(),
                        Some("filter"),
                        w,
                        bar,
                        blink,
                        &[
                            ("Aa", f.case),
                            (".*", f.regex),
                            ("!~", f.invert),
                            (&context, f.context > 0),
                        ],
                        search_state.all_selected,
                        None,
                        false,
                        at,
                    )
                }
                _ => search::render(
                    scene.surface(search_layer),
                    engine,
                    theme,
                    &search_state.query,
                    &search::counter(search_state),
                    search_state
                        .error
                        .as_deref()
                        .map(search::error_message)
                        .as_deref(),
                    None,
                    w,
                    bar,
                    blink,
                    &[
                        ("Aa", search_state.case_sensitive),
                        (".*", search_state.regex),
                    ],
                    search_state.all_selected,
                    search_state.scope.as_ref().map(|(_, cmd)| cmd.as_str()),
                    true,
                    None,
                ),
            };
            (self.win.search_chips, self.win.search_nav) = chips;
        } else {
            self.win.search_chips.clear();
            self.win.search_nav.clear();
        }
    }

    /// Layer 3: the Settings tab's page.
    pub(super) fn draw_settings(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        if f.settings_open {
            self.sync_ai_accounts();
            self.remember_settings_page();
            self.win.settings.os_light = self.os_light;
        }
        let &FrameCtx {
            w,
            h,
            ref theme,
            blink,
            settings_open,
            ref viewer_label,
            viewer_has_focus,
            rail_w,
            bar,
            strip_h,
            chrome_mouse,
            ..
        } = f;
        let &mut FrameOut {
            ref mut hits,
            ref mut focus_hits,
            ..
        } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let config_ref = &self.config;
        let keymap_ref = &self.keymap;
        let scene = &mut self.win.scene;
        let settings_names = &mut self.win.settings_names;
        let settings_stops = &mut self.win.settings_stops;
        let settings_state = &mut self.win.settings;
        if settings_open {
            // it covers the content area: only the tab strip (and rail)
            // stays clickable beside its controls
            let mut area = [rail_w, bar, w - rail_w, h - bar];
            hits.retain(|h| h.rect[1] + h.rect[3] <= strip_h || h.rect[0] + h.rect[2] <= rail_w);
            // config.toml opened from Settings: beside the page, in this tab
            if self.win.config_viewer
                && let Some(label) = &viewer_label
            {
                let vw = (area[2] * 0.45).clamp(320.0, (area[2] - 360.0).max(320.0));
                area[2] -= vw;
                let rect = [area[0] + area[2], area[1], vw, area[3]];
                self.win.viewer_rect = rect;
                self.win.viewer_hits = crate::views::viewer::render(
                    scene.layer(3),
                    engine,
                    theme,
                    &mut self.win.viewer,
                    label,
                    rect,
                    viewer_has_focus,
                );
                scene
                    .layer(3)
                    .rect([rect[0], rect[1]], [1.0, rect[3]], theme.border, 0.0);
            }
            focus_hits.clear();
            let mut list = rift_renderer::Layer::default();
            settings_state.view_h = area[3];
            settings_state.content_h = settings::render(
                scene.layer(3),
                &mut list,
                engine,
                theme,
                settings_state,
                config_ref,
                keymap_ref,
                area,
                chrome_mouse,
                blink,
                hits,
                settings_names,
                settings_stops,
            );
            scene.layer(4).append(list);
            // keyboard focus ring around the focused control
            if let Some(focus) = &settings_state.focus
                && let Some(hit) = hits.iter().find(|h| h.target == *focus)
            {
                crate::views::components::focus_ring(scene.layer(3), theme, hit.rect);
            }
        }
    }

    /// Layer 4: the command palette, mark mode's cursor and bar, the tab switcher.
    pub(super) fn draw_palette(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            w,
            h,
            ref theme,
            blink,
            ref switcher,
            mark_cursor,
            ref mark_status,
            ..
        } = f;
        let &mut FrameOut {
            ref mut hits,
            editor_active,
            editor_zone,
            editor_pane,
            ..
        } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;
        let tabs = &self.win.tabs;
        let palette = &mut self.win.palette;
        let palette_results = &mut self.win.palette_results;
        let palette_row_hits = &mut self.win.palette_row_hits;
        // ── layer 4: command palette ──
        palette_row_hits.clear();
        if palette.open {
            palette::render(
                scene.surface(4),
                engine,
                theme,
                palette,
                palette_results,
                w,
                h,
                blink,
                hits,
                palette_row_hits,
            );
        }

        // mark mode's block cursor, on its row as drawn this frame
        if let Some((id, line, col)) = mark_cursor
            && let Some(p) = tabs
                .iter()
                .flat_map(|t| t.panes.iter())
                .find(|p| p.session.id == id)
            && let Some(g) = p.last_grid
            && let Some((y, content_x)) = p.rows.iter().find_map(|r| match r.kind {
                terminal::RowKind::Grid { abs, content_x } if abs == line => Some((r.y, content_x)),
                _ => None,
            })
        {
            let x = content_x + col as f32 * g.cell_w;
            scene.layer(2).bordered(
                [x, y],
                [g.cell_w, g.line_h],
                theme.accent.with_alpha(0.35),
                theme.accent,
                1.0,
                1.5,
            );
        }
        // mark mode's bar, right above the command line it docks over
        if let Some(status) = &mark_status
            && editor_active
            && editor_pane[2] > 0.0
        {
            let bar_h = crate::views::hints::MARK_BAR_H;
            crate::views::hints::mark_bar(
                scene.surface(2),
                engine,
                theme,
                [
                    editor_pane[0],
                    editor_zone[1] - bar_h,
                    editor_pane[2],
                    bar_h,
                ],
                status,
            );
        }
        // ⌃Tab's most-recently-used switcher
        self.win.tab_switcher_rows = match &switcher {
            Some((rows, highlight)) => crate::views::tab_switcher::render(
                scene.surface(4),
                engine,
                theme,
                rows,
                *highlight,
                w,
                h,
            ),
            None => Vec::new(),
        };
    }

    /// Layer 5: menus, the notifications popover or its toasts, hint labels.
    pub(super) fn draw_menus(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            w,
            h,
            ref theme,
            blink,
            ref notification_entries,
            ref toast_entries,
            bar,
            ..
        } = f;
        let &mut FrameOut { ref mut hits, .. } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let keymap_ref = &self.keymap;
        let scene = &mut self.win.scene;
        // notifications popover, dropped from the inbox button; toasts stack
        // in the same corner while it is closed; menus open over both
        // a popover drops from its button, or from the » that holds it
        let anchors = |h: &&Hit, item: rift_core::ToolbarItem| match &h.target {
            ClickTarget::ToggleNotifications => item == rift_core::ToolbarItem::Notifications,
            ClickTarget::ToggleAiLimits => item == rift_core::ToolbarItem::AiLimits,
            ClickTarget::ToolbarMore(more) => more.contains(&item),
            _ => false,
        };
        let anchor = hits
            .iter()
            .find(|h| anchors(h, rift_core::ToolbarItem::Notifications))
            .map(|h| h.rect)
            .unwrap_or([w - 80.0, 7.0, 28.0, 28.0]);
        // badges rasterize brand marks at device resolution
        let scale = self
            .win
            .window
            .as_ref()
            .map_or(1.0, |w| w.scale_factor() as f32);
        if self.win.notifications.open {
            self.win.notifications_hits = crate::views::notifications::render(
                scene.surface(5),
                engine,
                theme,
                &mut self.win.notifications,
                notification_entries,
                anchor[0] + anchor[2] + 4.0,
                anchor[1] + anchor[3] + 6.0,
                w,
                h,
                scale,
            );
        } else {
            self.win.notifications_hits = Default::default();
        }
        // the AI limits popover, dropped from the gauge
        if self.win.ai_panel.open {
            let anchor = hits
                .iter()
                .find(|h| anchors(h, rift_core::ToolbarItem::AiLimits))
                .map(|h| h.rect)
                .unwrap_or([w - 80.0, 7.0, 28.0, 28.0]);
            self.win.ai_panel_hits = crate::views::ai_limits::render(
                scene.surface(5),
                engine,
                theme,
                &mut self.win.ai_panel,
                &crate::views::ai_limits::Shown {
                    entries: self.ai_limits.entries(),
                    texts: rift_core::ai_limits::Texts::new(self.config.ai_limits),
                    now: super::super::ai_limits_ui::unix_now(),
                },
                anchor[0] + anchor[2] + 4.0,
                anchor[1] + anchor[3] + 6.0,
                [w, h],
                self.win.mouse,
            );
        } else {
            self.win.ai_panel_hits = Default::default();
        }
        // under the open AI limits panel, so that neither covers the other
        let toast_top = if self.win.ai_panel.open {
            let c = self.win.ai_panel_hits.card;
            c[1] + c[3] + 10.0
        } else {
            anchor[1] + anchor[3] + 10.0
        };
        self.win.note_toast_hits = crate::views::notifications::render_toasts(
            scene.surface(5),
            engine,
            theme,
            toast_entries,
            toast_top,
            w,
            scale,
        );
        // ── layer 6: context menu (over a toast) ──
        if self.win.context_menu.open {
            self.win.context_menu_hits = context_menu::render(
                scene.surface(6),
                engine,
                theme,
                &self.win.context_menu,
                keymap_ref,
                w,
                h,
            );
        } else {
            self.win.context_menu_hits.clear();
        }
        (self.win.chip_menu_card, self.win.chip_menu_rows) = match &self.win.chip_menu {
            Some(menu) => crate::views::chip_menu::render(
                scene.surface(5),
                engine,
                theme,
                menu,
                [w, h],
                bar + 4.0,
                self.win.mouse,
                blink,
            ),
            None => ([0.0; 4], Vec::new()),
        };
        if let Some(hs) = &self.win.hints {
            let items: Vec<(&str, [f32; 4], bool)> = hs
                .items
                .iter()
                .map(|(l, r, t)| (l.as_str(), *r, matches!(t, HintTarget::Open(_))))
                .collect();
            crate::views::hints::render(scene.surface(5), engine, theme, &items, &hs.typed, w, bar);
        }
    }
}
