//! The panes of a tab: grid, head, output, command line, and what sits over
//! them.

use super::*;

/// What every pane of the frame draws with.
struct Panes<'a> {
    f: &'a FrameCtx,
    out: &'a mut FrameOut,
    scene: &'a mut Scene,
    engine: &'a mut TextEngine,
    config: &'a Config,
    keymap: &'a Keymap,
    search_state: &'a mut SearchState,
    completion_open: bool,
    completion_ghost: String,
    copied: Option<(PaneId, rift_core::BlockId, Instant)>,
    /// A pane is being dragged: no head reacts to the pointer.
    dragging: bool,
    heads: &'a mut Vec<(PaneId, crate::views::pane_header::Head)>,
    dimmed: &'a mut usize,
    split: bool,
    cards: bool,
    /// A framed pane has a title bar and its own padding: each pane of a
    /// split, and every pane in the cards layout (the card's head).
    framed: bool,
    header_h: f32,
    elapsed: Option<crate::views::prompt_chips::Elapsed>,
    ed_char_w: f32,
    /// The panel docked to the active command line: the output moves out
    /// from under it (Warp).
    docked_h: Option<f32>,
}

/// One pane this frame.
struct PaneFrame<'a> {
    pr: &'a PaneRect,
    is_active_pane: bool,
    editor_vis: bool,
    /// Soft-wrap width of its command editor.
    ed_cols: usize,
    chip_rows: usize,
    /// Its shell has not shown a prompt yet.
    booting: bool,
    /// Its rect below its title bar.
    body: [f32; 4],
}

/// What a pane's output leaves for the surfaces over it.
struct Content<'a> {
    /// The pane's own colour scheme, else the window's.
    content_theme: std::borrow::Cow<'a, Theme>,
    /// Its texts start here in layer 1.
    text_start: usize,
    jump_bottom: Option<([f32; 4], rift_core::BlockId)>,
    sticky_block: Option<rift_core::BlockId>,
    sticky_open: bool,
    hovered_block: Option<rift_core::BlockId>,
}

impl App {
    /// Layers 0 to 2: the dividers and every pane of the active tab. `false`:
    /// the window has no tab to draw.
    pub(super) fn draw_panes(&mut self, f: &FrameCtx, out: &mut FrameOut) -> bool {
        let &FrameCtx {
            w,
            h,
            ref theme,
            settings_open,
            active_tab_idx,
            ref pane_rects,
            ref handles,
            viewer_has_focus,
            rail_w,
            bar,
            ..
        } = f;
        let Some(engine) = self.text.as_mut() else {
            return false;
        };
        let ed_char_w = engine.measure(
            "0",
            editor::FONT_SIZE,
            rift_renderer::mono_family(),
            rift_renderer::glyphon::Weight::NORMAL,
        );
        let config_ref = &self.config;
        let scene = &mut self.win.scene;
        let completion = &self.win.completion;
        let palette = &self.win.palette;
        let hits = &mut out.hits;
        // the panel docked to the active command line (drawn on layer 2
        // below): the output moves out from under it (Warp)
        let docked_h = if palette.open {
            None
        } else if self.win.history.open {
            Some(crate::views::history::panel_height(&self.win.history))
        } else if completion.open && !completion.items.is_empty() {
            Some(completion_view::panel_height(completion))
        } else if self.win.mark.is_some() {
            // mark mode's bar over the command line (spec: Mark mode)
            Some(crate::views::hints::MARK_BAR_H)
        } else {
            None
        };
        let Some(tab) = self.win.tabs.get_mut(active_tab_idx) else {
            return false;
        };
        let split = tab.effective_split();
        let cards = config_ref.layout == rift_core::Layout::Cards;
        terminal::CARDS.store(cards, std::sync::atomic::Ordering::Relaxed);
        // a framed pane has a title bar and its own padding: each pane of a
        // split, and every pane in the cards layout (the card's head)
        let framed = split || cards;
        let header_h = if cards { CARD_HEADER_H } else { PANE_HEADER_H };
        let clock_now = Instant::now();
        tab.sync_clock(clock_now);
        let elapsed = tab.elapsed(config_ref.elapsed_counts, clock_now);

        if split && !cards {
            // gutter fill
            scene.layer(0).rect(
                [rail_w, bar],
                [w - rail_w, h - bar],
                theme.ground(theme.bg_gutter),
                0.0,
            );
        }

        // dividers: the 1px gap between flush panes, grabbable a few px
        // either side (these hits precede the panes' own): a 1 px border
        // hairline (the design's Classic divider)
        for handle in handles.iter().filter(|_| !settings_open) {
            let [hx, hy, hw, hh] = handle.rect;
            // cards: the gap between the cards is the divider
            if !cards {
                scene.layer(0).rect([hx, hy], [hw, hh], theme.border, 0.0);
            }
            let g = crate::pane::HANDLE_GRAB;
            let grab = match handle.axis {
                Axis::Horizontal => [hx - g, hy, hw + 2.0 * g, hh],
                Axis::Vertical => [hx, hy - g, hw, hh + 2.0 * g],
            };
            hits.push(Hit {
                rect: grab,
                target: ClickTarget::HandleDrag(handle.path.clone(), handle.index),
            });
        }

        let mut panes = Panes {
            f,
            out,
            scene,
            engine,
            config: config_ref,
            keymap: &self.keymap,
            search_state: &mut self.win.search,
            completion_open: completion.open,
            completion_ghost: completion.ghost.clone(),
            copied: self.win.copied,
            dragging: self.win.pane_drag.is_some(),
            heads: &mut self.win.pane_heads,
            dimmed: &mut self.win.dimmed_panes,
            split,
            cards,
            framed,
            header_h,
            elapsed,
            ed_char_w,
            docked_h,
        };
        // the Settings tab covers the shell tab: none of its panes draw (a
        // translucent window would show them through the page)
        for pr in pane_rects.iter().filter(|_| !settings_open) {
            let Some(pane) = tab.panes.iter_mut().find(|p| p.session.id == pr.id) else {
                continue;
            };
            let is_active_pane = pr.id == tab.active_pane && !viewer_has_focus;
            let p = panes.start(pane, pr, is_active_pane);
            let view = panes.grid(pane, &p);
            if framed {
                panes.head(pane, &p);
            }
            let c = panes.content(pane, &p, &view);
            if p.booting {
                panes.placeholder(pane, &p, &c);
            }
            pane.last_exit = pane
                .session
                .blocks
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find_map(|b| b.exit_code());
            panes.command_line(pane, &p, &c);
            panes.clip(&p, &c);
            panes.overlays(pane, &p, &c);
            panes.sticky(pane, &p, &c, &view);
        }
        true
    }
}

impl<'a> Panes<'a> {
    /// Where the pane stands: at a prompt, running a program, or still starting.
    fn start(
        &mut self,
        pane: &mut PaneState,
        pr: &'a PaneRect,
        is_active_pane: bool,
    ) -> PaneFrame<'a> {
        let &FrameCtx {
            ref theme,
            cell_w,
            prompt_mode,
            pad,
            ..
        } = self.f;
        let engine = &mut *self.engine;
        let config_ref = self.config;
        let &mut Panes {
            framed,
            header_h,
            elapsed,
            ed_char_w,
            ..
        } = self;
        let editor_vis = App::editor_visible(pane);
        // soft-wrap width of this pane's command editor
        let editor_area_w = if framed {
            pr.rect[2] - PANE_PAD * 2.0
        } else {
            pr.rect[2] - pad.left - pad.right
        };
        let ed_cols =
            editor::input_cols(editor_area_w, cell_w, ed_char_w, pane.editor.vim_enabled());
        // prompt chips that do not fit one row wrap onto more (Warp)
        let chip_rows = if prompt_mode == rift_core::PromptMode::Shell {
            1
        } else {
            let views = editor::pane_chip_views(config_ref, theme, pane, elapsed);
            editor::chip_rows(engine, &views, editor_area_w)
        };
        if is_active_pane {
            self.out.editor_cols = ed_cols;
        }
        // Warp-style boot placeholder until the first prompt (not over a
        // replayed transcript). The shell's first bytes (title, OSC 7)
        // arrive before its prompt marker; hiding the placeholder then
        // flashed the grid cursor at the top. Shells without integration
        // never mark a prompt: their raw output shows after BOOT_GRACE,
        // counted from the first text on the screen (Windows' ConPTY
        // clears the screen and sets a title at once; Windows PowerShell
        // then takes seconds to its prompt, which left a blank screen)
        let booting = pane.session.blocks.lock().unwrap().last().is_none()
            && if pane
                .session
                .saw_output
                .load(std::sync::atomic::Ordering::Acquire)
                && (pane.first_output.is_some() || screen_has_text(&pane.session, 0) || {
                    // nothing readable yet: wait, but not forever
                    let bytes = *pane.first_bytes.get_or_insert_with(Instant::now);
                    let until = bytes + BOOT_TEXT_WAIT;
                    self.out.boot_until =
                        Some(self.out.boot_until.map_or(until, |u: Instant| u.min(until)));
                    Instant::now() >= until
                })
            {
                let first = *pane.first_output.get_or_insert_with(Instant::now);
                let until = first + BOOT_GRACE;
                let waiting = Instant::now() < until;
                if waiting {
                    self.out.boot_until =
                        Some(self.out.boot_until.map_or(until, |u: Instant| u.min(until)));
                }
                waiting
            } else {
                true
            };
        if is_active_pane {
            // the rich-input composer over a program owns the keys too,
            // and so does the command line while the shell starts: what
            // is typed then waits there for the first prompt (sent raw,
            // the shell echoed it and kept it out of the command line)
            self.out.editor_active = editor_vis || pane.composer.open || booting;
        }
        // the shell's first prompt: a command entered while it started
        // runs now; a shell that never marks a prompt (no integration)
        // gets what was typed as plain input once its output shows
        if editor_vis && pane.submit_when_ready {
            pane.submit_when_ready = false;
            self.out.typed_ahead_ready.push(pane.session.id);
        } else if !booting
            && !editor_vis
            && pane.session.blocks.lock().unwrap().last().is_none()
            && (pane.submit_when_ready || !pane.editor.buffer.is_empty())
        {
            let mut bytes = pane.editor.buffer.clone().into_bytes();
            if std::mem::take(&mut pane.submit_when_ready) {
                bytes.push(b'\r');
            }
            pane.editor.clear();
            pane.session.write(&bytes);
        }

        // a split pane's content sits below its title bar
        let body = if framed {
            [
                pr.rect[0],
                pr.rect[1] + header_h,
                pr.rect[2],
                pr.rect[3] - header_h,
            ]
        } else {
            pr.rect
        };
        PaneFrame {
            pr,
            is_active_pane,
            editor_vis,
            ed_cols,
            chip_rows,
            booting,
            body,
        }
    }

    /// The pane's grid; its program is resized to it.
    fn grid(&mut self, pane: &mut PaneState, p: &PaneFrame) -> GridLayout {
        let &FrameCtx {
            w,
            h,
            scale,
            text_blink_on,
            cell_w,
            cell_px,
            font_size,
            line_h,
            ligatures,
            weights,
            features,
            min_contrast,
            bold_is_bright,
            cursor_style,
            hollow_unfocused,
            window_focused,
            prompt_mode,
            input_top,
            pad,
            spaced_blocks,
            block_dividers,
            jump_button,
            scrollbar_mode,
            chrome_mouse,
            ..
        } = self.f;
        let &PaneFrame {
            pr,
            is_active_pane,
            editor_vis,
            ed_cols,
            chip_rows,
            booting,
            body,
            ..
        } = p;
        let config_ref = self.config;
        let &mut Panes {
            framed,
            header_h,
            docked_h,
            ..
        } = self;
        // (a program that came or went since the last event is applied first)
        pane.settle_owner();
        let text_area: (f32, f32);
        // the window's own grid, whoever has its program
        let desktop_grid: (usize, usize);
        let grid = {
            // inline grid_for (self is destructured)
            let rect = body;
            // a full-screen program with `alt_screen_padding` off
            // fills the pane: no padding on any side
            let bare = !editor_vis
                && !config_ref.alt_screen_padding
                && pane
                    .session
                    .term
                    .lock()
                    .mode()
                    .contains(rift_pty::alacritty_terminal::term::TermMode::ALT_SCREEN);
            let (x, y, pw, ph) = if bare {
                (rect[0], rect[1], rect[2], rect[3])
            } else if framed {
                (
                    rect[0] + PANE_PAD,
                    rect[1] + PANE_PAD,
                    rect[2] - PANE_PAD * 2.0,
                    rect[3] - PANE_PAD * 2.0,
                )
            } else {
                (
                    rect[0] + pad.left,
                    rect[1] + pad.top,
                    rect[2] - pad.left - pad.right,
                    rect[3] - pad.top,
                )
            };
            // a shell-widget hand-off keeps the editor's room: growing
            // the grid would resize the shell (SIGWINCH) while it reads
            // the trigger, which breaks the key sequence or the reply
            let handing_off = pane.session.widgets.lock().unwrap().busy();
            let editor_h = if bare {
                0.0
            } else if !editor_vis && !handing_off {
                if framed { PANE_PAD } else { pad.bottom }
            } else {
                editor::editor_height(&pane.editor.buffer, prompt_mode, ed_cols, chip_rows)
            };
            let usable_w = (pw - terminal::BLOCK_INDENT).max(cell_w);
            let usable_h = (ph - editor_h).max(line_h);
            text_area = (usable_w, usable_h);
            // input at the top: the grid starts below the editor zone
            let bottom_up = !input_top && config_ref.blocks_start == rift_core::BlocksStart::Bottom;
            let cols = (usable_w / cell_w).floor().max(2.0) as usize;
            let rows = (usable_h / line_h).floor().max(2.0) as usize;
            desktop_grid = (cols, rows);
            let program_h = if bare {
                0.0
            } else if framed {
                PANE_PAD
            } else {
                pad.bottom
            };
            let program_rows = ((ph - program_h).max(line_h) / line_h).floor().max(2.0) as usize;
            pane.program_grid = Some((cols, program_rows, cell_px));
            // the program's size: a phone's while that has it. What the
            // window draws meanwhile (its picture, or the live screen when it
            // has none) is cut to the pane
            let (cols, rows) = if pane.on_phone() {
                let (c, r) = pane.owner.size((cols, rows));
                pane.session.resize(GridSize { cols: c, rows: r }, cell_px);
                let shown = pane
                    .still
                    .as_ref()
                    .map_or_else(|| pane.session.size(), |s| s.size);
                (cols.min(shown.cols), rows.min(shown.rows))
            } else {
                pane.session.resize(GridSize { cols, rows }, cell_px);
                (cols, rows)
            };
            let y = if editor_vis && input_top {
                y + editor_h - (if framed { PANE_PAD } else { pad.top - 4.0 })
            } else if !editor_vis && bottom_up {
                // a program owns the screen (Claude Code, vim): its last
                // row sits on the bottom padding and the part of a row
                // left over goes above the grid, not under it (Warp)
                y + (usable_h - rows as f32 * line_h).max(0.0)
            } else {
                y
            };
            GridLayout {
                x,
                y,
                right: x + pw,
                cell_w,
                line_h,
                font_size,
                cols,
                rows,
                ligatures,
                weights,
                features,
                min_contrast,
                bold_is_bright,
                cursor_style: if hollow_unfocused && !(window_focused && is_active_pane) {
                    rift_core::CursorStyle::Hollow
                } else {
                    cursor_style
                },
                // the boot placeholder sits in the input zone; no stray
                // grid cursor at the top while it shows
                // (the composer too: the program's cursor hides under it)
                // (nor on a picture of a program a phone has)
                editor_owns_cursor: editor_vis || booting || pane.composer.open || pane.on_phone(),
                text_blink_on,
                // with the input at the top, blocks start under it
                bottom_up,
                mouse: chrome_mouse,
                // the link under the pointer as last drawn: a URL wrapped
                // across rows underlines on every row, not just this one
                hover_link: chrome_mouse
                    .and_then(|m| crate::views::terminal::hovered_link(&pane.url_hits, m)),
                copied: self
                    .copied
                    .filter(|(p, _, at)| *p == pr.id && at.elapsed() < COPIED_SHOWN)
                    .map(|(_, b, _)| b),
                scale,
                spaced_blocks,
                block_dividers,
                jump_button,
                scrollbar: scrollbar_mode != rift_core::ScrollbarMode::Never,
            }
        };

        pane.base_grid = Some((desktop_grid.0, desktop_grid.1, cell_px));
        pane.text_area = text_area;
        pane.layout_window = (w, h);
        match docked_h.filter(|_| is_active_pane && editor_vis) {
            Some(panel_h) => {
                let eh =
                    editor::editor_height(&pane.editor.buffer, prompt_mode, ed_cols, chip_rows);
                let (top, bottom) = if input_top {
                    let zone_top = pr.rect[1]
                        + if framed {
                            header_h + PANE_PAD - 4.0
                        } else {
                            4.0
                        };
                    (zone_top + eh, zone_top + eh + panel_h)
                } else {
                    let zone_top = pr.rect[1] + pr.rect[3] - eh;
                    (zone_top - panel_h, zone_top)
                };
                terminal::beside_panel(grid, top, bottom)
            }
            // the rich-input composer: the program's newest rows stay in
            // view above it (render only, the program keeps its size)
            None if pane.composer.open => {
                let bottom = pr.rect[1] + pr.rect[3];
                let ch = crate::views::composer::height(&pane.editor.buffer, ed_cols).min(body[3]);
                terminal::beside_panel(grid, bottom - ch, bottom)
            }
            None => grid,
        }
    }

    /// Its ground and title bar (design 02; the cards design).
    fn head(&mut self, pane: &PaneState, p: &PaneFrame) {
        let &FrameCtx {
            ref theme,
            ref shell_label,
            chrome_mouse,
            ..
        } = self.f;
        let &PaneFrame {
            pr, is_active_pane, ..
        } = p;
        let hits = &mut self.out.hits;
        let engine = &mut *self.engine;
        let scene = &mut *self.scene;
        let &mut Panes {
            cards,
            split,
            header_h,
            ..
        } = self;
        // pane chrome (design 02; the cards design)
        if cards {
            // a rounded card; the focused one of a split carries
            // a 1 px accent border (no pill: user decision
            // 2026-12-13)
            let edge = if split && is_active_pane {
                theme.accent
            } else {
                theme.border
            };
            scene.layer(0).bordered(
                [pr.rect[0], pr.rect[1]],
                [pr.rect[2], pr.rect[3]],
                theme.card_fill(),
                edge,
                crate::pane::CARD_RADIUS,
                1.0,
            );
        } else {
            // flush, square panes; focus shows as the corner mark
            // and the wash over the others (Warp's style)
            scene.layer(0).rect(
                [pr.rect[0], pr.rect[1]],
                [pr.rect[2], pr.rect[3]],
                theme.ground(theme.bg),
                0.0,
            );
        }
        // title bar: the program's title, else the command that runs
        // or ran last with its directory after it (muted), else the
        // directory: split panes in one folder tell apart
        let folder = pane
            .session
            .cwd
            .lock()
            .unwrap()
            .as_deref()
            .map(editor::shorten_home);
        let last_command = pane
            .session
            .blocks
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|b| !matches!(b.state, BlockState::Prompt) && !b.command.is_empty())
            .map(|b| rift_core::secrets::mask(&b.command).replace('\n', " ⏎ "));
        let (title, detail) = if !pane.program_title().is_empty() {
            (pane.program_title().to_string(), String::new())
        } else if let Some(cmd) = last_command {
            (cmd, folder.unwrap_or_default())
        } else {
            (
                folder.unwrap_or_else(|| profiles::program_name(pane, shell_label)),
                String::new(),
            )
        };
        let head = crate::views::pane_header::render(
            scene.layer(1),
            engine,
            theme,
            [pr.rect[0], pr.rect[1], pr.rect[2], header_h],
            &title,
            &detail,
            is_active_pane,
            pane.running(),
            pane.session.read_only(),
            chrome_mouse.filter(|_| !self.dragging),
            pr.id,
            cards,
            split,
            hits,
        );
        self.heads.push((pr.id, head));
        self.out.focus_hits.push(Hit {
            rect: pr.rect,
            target: ClickTarget::PaneFocus(pr.id),
        });
    }

    /// Its output, and the targets on it.
    fn content(&mut self, pane: &mut PaneState, p: &PaneFrame, view: &GridLayout) -> Content<'a> {
        let &FrameCtx {
            ref theme,
            prompt_mode,
            scrollbar_mode,
            ref masker,
            pane_mouse,
            filter_editing,
            ..
        } = self.f;
        let &PaneFrame {
            pr,
            is_active_pane,
            editor_vis,
            body,
            ..
        } = p;
        let hits = &mut self.out.hits;
        let engine = &mut *self.engine;
        let scene = &mut *self.scene;
        // content
        let layer = scene.layer(1);
        let text_start = layer.texts.len();
        // the pane's own colour scheme (`theme` of its profile or the
        // palette) for its content; the chrome keeps the window theme
        let content_theme: std::borrow::Cow<Theme> = match &pane.theme {
            Some((_, t)) => {
                layer.rect(
                    [body[0], body[1]],
                    [body[2], body[3]],
                    t.pane_ground(theme),
                    0.0,
                );
                std::borrow::Cow::Owned((**t).clone())
            }
            None => std::borrow::Cow::Borrowed(theme),
        };
        // the program's own default colors (OSC 4/10/11/12) and reverse
        // screen (DECSCNM: vttest, `tput flash`) apply to this pane only
        let pane_theme = terminal::pane_theme(&content_theme, &pane.session).inspect(|t| {
            layer.rect([body[0], body[1]], [body[2], body[3]], t.bg, 0.0);
        });
        let search_ctx = if self.search_state.open && is_active_pane && !filter_editing {
            self.search_state
                .matcher()
                .map(|matcher| terminal::SearchCtx {
                    matcher,
                    current: self.search_state.current_anchor(),
                    lines: self.search_state.matches.iter().map(|m| m.0).collect(),
                })
        } else {
            None
        };
        pane.settle_block_selection();
        let selected = if is_active_pane {
            pane.selected_blocks()
        } else {
            Vec::new()
        };
        let at_rest = !pane.running();
        let guess = pane.typing_overlay(!editor_vis && !pane.composer.open);
        pane.typing_drawn = guess.as_ref().map(|g| {
            let text: String = g.cells.iter().map(|c| c.ch).collect();
            let late = if g.late { " (late)" } else { "" };
            text.replace('\0', "") + late
        });
        let out = terminal::render(
            layer,
            engine,
            pane_theme.as_ref().unwrap_or(&content_theme),
            &pane.session,
            pane.still.as_deref(),
            view,
            &mut pane.view_offset,
            // shell-prompt mode keeps the shell's PS1 rows on screen
            editor_vis && prompt_mode != rift_core::PromptMode::Shell,
            search_ctx.as_ref(),
            &selected,
            Some(&pane.filter),
            masker.as_deref().map(|m| (m, &mut pane.secrets)),
            at_rest,
            guess.as_ref(),
        );
        if pane.view_offset > 0 && out.display_len > pane.last_display_len {
            pane.view_offset += out.display_len - pane.last_display_len;
        }
        // the overlay scrollbar in the pane's right padding
        if let Some(hit) = crate::views::scrollbar::frame(
            layer,
            pane_theme.as_ref().unwrap_or(&content_theme),
            &mut pane.scrollbar,
            out.scroll,
            [
                pr.rect[0] + pr.rect[2],
                view.y,
                view.rows as f32 * view.line_h,
            ],
            pane.view_offset,
            scrollbar_mode,
            pane_mouse,
        ) {
            scroll_bar::push_hit(hits, hit, pane.scrollbar.track, pr.id);
        }
        pane.last_display_len = out.display_len;
        pane.last_geom = out.geom;
        pane.last_anatomy = out.anatomy;
        pane.last_filter_bar = out.filter_bar;
        pane.hovered_block = out.hovered_block;
        pane.drawn_cursor = out.cursor;
        pane.art_cells = out.art_cells;
        pane.rows = out.rows;
        pane.last_grid = Some(*view);
        if pane.alt_screen && !out.alt_screen {
            pane.program_copy = None;
        }
        pane.alt_screen = out.alt_screen;
        // (the images are the live screen's)
        if pane.still.is_none() {
            layer.sprites.extend(terminal::image_sprites(
                &pane.session,
                &pane.rows,
                view,
                out.alt_screen,
            ));
        }
        pane.has_selection = {
            // cheap mirror: render computed to_range under the same lock
            pane.session.term.lock().selection.is_some()
        };
        self.out.any_running |= out.any_running;
        self.out.block_spans.extend(out.block_spans);
        for hb in out.hits {
            hits.push(Hit {
                rect: hb.rect,
                target: ClickTarget::Block(pr.id, hb.block),
            });
        }
        for hb in out.chevron_hits {
            hits.push(Hit {
                rect: hb.rect,
                target: ClickTarget::BlockChevron(pr.id, hb.block),
            });
        }
        for hb in out.copy_hits {
            hits.push(Hit {
                rect: hb.rect,
                target: ClickTarget::BlockCopy(pr.id, hb.block),
            });
        }
        for hb in out.menu_hits {
            hits.push(Hit {
                rect: hb.rect,
                target: ClickTarget::BlockMenu(pr.id, hb.block),
            });
        }
        for hb in out.duration_hits {
            hits.push(Hit {
                rect: hb.rect,
                target: ClickTarget::BlockDuration(pr.id, hb.block),
            });
        }
        for (rect, id) in &out.bookmark_hits {
            hits.push(Hit {
                rect: *rect,
                target: ClickTarget::JumpToBlock(pr.id, *id),
            });
        }
        let jump_bottom = out.jump_bottom;
        if let Some((rect, block)) = jump_bottom {
            hits.push(Hit {
                rect,
                target: ClickTarget::JumpToBlockEnd(pr.id, block),
            });
        }
        pane.url_hits = out.url_hits;
        pane.sticky_hit = None;
        let sticky_block = out.sticky_block;
        let hovered_block = out.hovered_block;
        let sticky_open = out.sticky_open;
        Content {
            content_theme,
            text_start,
            jump_bottom,
            sticky_block,
            sticky_open,
            hovered_block,
        }
    }

    /// "Starting zsh…" where the command line will appear.
    fn placeholder(&mut self, pane: &PaneState, p: &PaneFrame, c: &Content) {
        let &FrameCtx {
            h,
            prompt_mode,
            input_top,
            pad,
            ref shell_label,
            ..
        } = self.f;
        let &PaneFrame { pr, body, .. } = p;
        let engine = &mut *self.engine;
        let &mut Panes { framed, .. } = self;
        let content_theme = &c.content_theme;
        let layer = self.scene.layer(1);
        let shell = profiles::program_name(pane, shell_label);
        let label = format!("Starting {shell}\u{2026}");
        let buf = {
            use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, Weight};
            let mut b = Buffer::new(
                &mut engine.font_system,
                Metrics::new(editor::FONT_SIZE, editor::LINE_H),
            );
            b.set_text(
                &mut engine.font_system,
                &label,
                &Attrs::new()
                    .family(Family::Name(rift_renderer::mono_family()))
                    .weight(Weight::MEDIUM),
                Shaping::Advanced,
                None,
            );
            b
        };
        // where the input line will appear
        let (lx, zone_y) = if framed {
            (body[0] + PANE_PAD, body[1] + PANE_PAD - 4.0)
        } else {
            (pr.rect[0] + pad.left, pr.rect[1] + 4.0)
        };
        let top = if input_top {
            zone_y
        } else if framed {
            pr.rect[1] + pr.rect[3] - editor::editor_height("", prompt_mode, 1, 1)
        } else {
            h - editor::editor_height("", prompt_mode, 1, 1)
        };
        // the editor's divider, already where it will be (Warp)
        let zone_w = pr.rect[2]
            - if framed {
                PANE_PAD * 2.0
            } else {
                pad.left + pad.right
            };
        layer.hline(lx - 8.0, top, zone_w + 16.0, 1.0, content_theme.border);
        // on the chip row, where the prompt context appears first (Warp)
        let ly = top + editor::first_row_offset(prompt_mode);
        layer.text(buf, lx + editor::PAD_X, ly, content_theme.syntax.string);
    }

    /// The command line, and the welcome list above it in a fresh session.
    fn command_line(&mut self, pane: &mut PaneState, p: &PaneFrame, c: &Content) {
        let &FrameCtx {
            h,
            blink,
            cell_w,
            hollow_unfocused,
            window_focused,
            prompt_mode,
            input_top,
            autosuggest,
            pad,
            ref shell_label,
            chrome_mouse,
            ref shell_env,
            error_underline,
            ghost_ui,
            history_open,
            ..
        } = self.f;
        let &PaneFrame {
            pr,
            is_active_pane,
            editor_vis,
            ed_cols,
            chip_rows,
            booting,
            body,
            ..
        } = p;
        let hits = &mut self.out.hits;
        let engine = &mut *self.engine;
        let config_ref = self.config;
        let keymap_ref = self.keymap;
        let &mut Panes {
            cards,
            split,
            framed,
            elapsed,
            ..
        } = self;
        let content_theme = &c.content_theme;
        let layer = self.scene.layer(1);
        if editor_vis {
            let eh = editor::editor_height(&pane.editor.buffer, prompt_mode, ed_cols, chip_rows);
            let area = match (framed, input_top) {
                (true, false) => [
                    pr.rect[0] + PANE_PAD,
                    pr.rect[1] + pr.rect[3] - eh,
                    pr.rect[2] - PANE_PAD * 2.0,
                    eh,
                ],
                (true, true) => [
                    body[0] + PANE_PAD,
                    body[1] + PANE_PAD - 4.0,
                    pr.rect[2] - PANE_PAD * 2.0,
                    eh,
                ],
                (false, false) => [
                    pr.rect[0] + pad.left,
                    h - eh,
                    pr.rect[2] - pad.left - pad.right,
                    eh,
                ],
                (false, true) => [
                    pr.rect[0] + pad.left,
                    pr.rect[1] + 4.0,
                    pr.rect[2] - pad.left - pad.right,
                    eh,
                ],
            };
            let anchor = editor::render(
                layer,
                engine,
                content_theme,
                config_ref,
                pane,
                elapsed,
                area,
                cell_w,
                blink && is_active_pane,
                is_active_pane,
                hollow_unfocused && !(window_focused && is_active_pane),
                if is_active_pane && autosuggest {
                    &self.completion_ghost
                } else {
                    ""
                },
                shell_env.as_deref().filter(|_| error_underline),
                if is_active_pane {
                    pane.correction.as_deref()
                } else {
                    None
                },
                ed_cols,
                None,
                ghost_ui,
                area[1] + editor::CHIPS_TOP >= body[1],
            );
            // the ghost text's chips: the accept-key menu and the ✕
            if let Some(rect) = anchor.3.key {
                hits.push(Hit {
                    rect,
                    target: ClickTarget::GhostKey(pr.id),
                });
            }
            if let Some(rect) = anchor.3.ignore {
                hits.push(Hit {
                    rect,
                    target: ClickTarget::GhostIgnore(pr.id),
                });
            }
            if is_active_pane {
                self.out.editor_anchor = anchor.0;
                self.out.editor_zone = area;
                self.out.editor_pane = body;
                self.out.ime_spot = Some(anchor.1);
            }
            // the chips that do something when clicked
            for (chip, rect) in &anchor.2 {
                use rift_core::PromptChip as C;
                if matches!(
                    chip,
                    C::Cwd
                        | C::GitBranch
                        | C::GitDiff
                        | C::GithubPr
                        | C::Python
                        | C::Php
                        | C::Docker
                ) {
                    hits.push(Hit {
                        rect: *rect,
                        target: ClickTarget::Chip(pr.id, *chip),
                    });
                } else if *chip == C::Elapsed {
                    self.out.info_chips.push((*rect, pr.id, *chip));
                }
            }
            hits.push(Hit {
                rect: area,
                target: ClickTarget::Editor(pr.id),
            });
            // a fresh session: the welcome list above the command line,
            // until its first command; never over text the pane shows
            // (startup output), which it would cover
            let fresh = !booting
                && pane.session.blocks.lock().unwrap().is_fresh()
                && !pane_shows_text(pane);
            let above = if input_top {
                [
                    pr.rect[0],
                    area[1] + area[3],
                    pr.rect[2],
                    pr.rect[1] + pr.rect[3] - area[1] - area[3],
                ]
            } else {
                [pr.rect[0], pr.rect[1], pr.rect[2], area[1] - pr.rect[1]]
            };
            let entries = welcome_entries(keymap_ref);
            // not under the completion panel or the history pane: two
            // lists of commands at once
            if fresh
                && !split
                && !self.completion_open
                && !history_open
                && above[3] >= crate::views::welcome::height(entries.len()) + 40.0
                && above[2] >= 420.0
            {
                let cwd = pane
                    .session
                    .cwd
                    .lock()
                    .unwrap()
                    .as_deref()
                    .map(editor::shorten_home)
                    .unwrap_or_default();
                let mut subtitle = vec![profiles::program_name(pane, shell_label), cwd];
                if let Some(g) = &pane.git {
                    subtitle.push(g.branch.clone());
                }
                let rects = crate::views::welcome::render(
                    layer,
                    engine,
                    content_theme,
                    above,
                    &subtitle.join(" · "),
                    &entries,
                    chrome_mouse,
                    cards,
                );
                for (i, rect) in rects.into_iter().enumerate() {
                    hits.push(Hit {
                        rect,
                        target: ClickTarget::Welcome(i as u8),
                    });
                }
            }
        } else if is_active_pane {
            // raw mode: the program's cursor cell
            let (line, col) = {
                let term = pane.session.term.lock();
                let p = term.grid().cursor.point;
                (p.line.0, p.column.0)
            };
            let scrolled = pane
                .session
                .scrolled
                .load(std::sync::atomic::Ordering::Acquire);
            let abs = scrolled as i64 + line as i64;
            self.out.ime_spot = pane.rows.iter().find_map(|r| match r.kind {
                terminal::RowKind::Grid { abs: a, content_x } if a as i64 == abs => {
                    Some((content_x + col as f32 * cell_w, r.y))
                }
                _ => None,
            });
        }
    }

    /// Clips the pane's text to its rect.
    fn clip(&mut self, p: &PaneFrame, c: &Content) {
        let &FrameCtx {
            h,
            explorer_w,
            review_w,
            ..
        } = self.f;
        let &PaneFrame { pr, body, .. } = p;
        let &mut Panes { framed, .. } = self;
        let layer = self.scene.layer(1);
        // clip pane text to its rect
        if framed {
            for t in &mut layer.texts[c.text_start..] {
                t.bounds = Some(TextBounds {
                    left: (pr.rect[0] + 2.0) as i32,
                    top: body[1] as i32,
                    right: (pr.rect[0] + pr.rect[2] - 2.0) as i32,
                    bottom: (pr.rect[1] + pr.rect[3] - 2.0) as i32,
                });
            }
        } else if explorer_w > 0.0 || review_w > 0.0 {
            // side panels: keep long lines (editor context, output) off
            // them, intersecting any clip the text already has
            let (left, right) = (pr.rect[0] as i32, (pr.rect[0] + pr.rect[2]) as i32);
            for t in &mut layer.texts[c.text_start..] {
                let b = t.bounds.unwrap_or(TextBounds {
                    left,
                    top: 0,
                    right,
                    bottom: h as i32,
                });
                t.bounds = Some(TextBounds {
                    left: b.left.max(left),
                    right: b.right.min(right),
                    ..b
                });
            }
        }
    }

    /// Rich input, the exited and subshell cards, the jump-to-bottom button.
    fn overlays(&mut self, pane: &mut PaneState, p: &PaneFrame, c: &Content) {
        let &FrameCtx {
            ref theme,
            blink,
            cell_w,
            pad,
            chrome_mouse,
            pane_mouse,
            ..
        } = self.f;
        let &PaneFrame {
            pr,
            is_active_pane,
            ed_cols,
            body,
            ..
        } = p;
        let hits = &mut self.out.hits;
        let engine = &mut *self.engine;
        let scene = &mut *self.scene;
        let config_ref = self.config;
        let keymap_ref = self.keymap;
        let &mut Panes { framed, .. } = self;
        // rich input: the composer docked at the bottom of the pane, over
        // the program's last rows (its screen keeps its size: no resize,
        // so the program never redraws for it)
        if pane.composer.open {
            let bottom = pr.rect[1] + pr.rect[3];
            let ch = crate::views::composer::height(&pane.editor.buffer, ed_cols).min(body[3]);
            let (inset_l, inset_r) = if framed {
                (PANE_PAD, PANE_PAD)
            } else {
                (pad.left, pad.right)
            };
            let area = [
                pr.rect[0] + inset_l,
                bottom - ch,
                pr.rect[2] - inset_l - inset_r,
                ch,
            ];
            let backdrop = [pr.rect[0], bottom - ch, pr.rect[2], ch];
            let (anchor, cursor) = crate::views::composer::render(
                scene.surface(2),
                engine,
                theme,
                config_ref,
                pane,
                area,
                cell_w,
                blink && is_active_pane,
                is_active_pane,
                ed_cols,
            );
            if is_active_pane {
                self.out.editor_anchor = anchor;
                self.out.editor_zone = area;
                self.out.editor_pane = body;
                self.out.ime_spot = Some(cursor);
            }
            // over the program's rows and their targets
            hits.insert(
                0,
                Hit {
                    rect: backdrop,
                    target: ClickTarget::Editor(pr.id),
                },
            );
        }
        if let Some(code) = pane.exited {
            let close_keys = keymap_ref
                .preferred("close_pane")
                .map(|b| b.label())
                .unwrap_or_default();
            let parts = crate::views::exited::render(
                scene.surface(2),
                engine,
                theme,
                pr.rect,
                code,
                &close_keys,
                chrome_mouse,
            );
            let front: Vec<Hit> = parts
                .into_iter()
                .map(|(rect, part)| Hit {
                    rect,
                    target: ClickTarget::Exited(pr.id, part),
                })
                .collect();
            hits.splice(0..0, front);
        }
        if let Some(offer) = pane.subshell.as_ref().filter(|o| o.shown) {
            let _ = offer;
            let parts = crate::views::subshell::render(
                scene.surface(2),
                engine,
                theme,
                pr.rect,
                subshell::enable_keys(),
                chrome_mouse,
            );
            // above the rows' own targets
            let front: Vec<Hit> = parts
                .into_iter()
                .map(|(rect, part)| Hit {
                    rect,
                    target: ClickTarget::Subshell(pr.id, part),
                })
                .collect();
            hits.splice(0..0, front);
        }
        if let Some((rect, _)) = c.jump_bottom {
            // over the rows' text (layer 2), like the sticky header
            let l2 = scene.surface(2);
            let hover = pane_mouse.0 >= rect[0]
                && pane_mouse.0 < rect[0] + rect[2]
                && pane_mouse.1 >= rect[1]
                && pane_mouse.1 < rect[1] + rect[3];
            let c = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
            // a hover rings it in the accent
            l2.circle(
                c,
                rect[2] + 2.0,
                if hover { theme.accent } else { theme.border },
            );
            l2.circle(c, rect[2], theme.surface);
            crate::views::icons::draw(
                l2,
                crate::views::icons::Icon::ChevronDown,
                c,
                16.0,
                if hover {
                    theme.text_bright
                } else {
                    theme.text_ui
                },
            );
        }
    }

    /// The sticky command header, and the wash over an inactive pane.
    fn sticky(&mut self, pane: &mut PaneState, p: &PaneFrame, c: &Content, view: &GridLayout) {
        let &FrameCtx {
            ref theme,
            pane_dim,
            sticky_headers,
            pane_mouse,
            ..
        } = self.f;
        let &PaneFrame {
            pr, is_active_pane, ..
        } = p;
        let hits = &mut self.out.hits;
        let engine = &mut *self.engine;
        let scene = &mut *self.scene;
        let &mut Panes { cards, split, .. } = self;
        let content_theme = &c.content_theme;
        let (sticky_block, sticky_open, hovered_block) =
            (c.sticky_block, c.sticky_open, c.hovered_block);
        // sticky command header (active pane only; layer 2 covers row text).
        // Not over a running command followed live: its program owns the
        // whole PTY height, so the header would hide its top row (vttest,
        // progress UIs redraw there); scrolled up, it shows again.
        // (from this frame's blocks snapshot, not a second lock of them)
        let followed_live = pane.view_offset == 0 && sticky_open;
        let sticky_shown =
            sticky_block.filter(|_| is_active_pane && sticky_headers && !followed_live);
        if sticky_shown.is_some() && pane.sticky_minimized {
            // minimized (`toggle_sticky_header`): a small tab restores it
            let rect =
                sticky::render_minimized(scene.surface(2), theme, view.right, view.y, pane_mouse);
            hits.push(Hit {
                rect,
                target: ClickTarget::StickyRestore(pr.id),
            });
        } else if let Some(sticky) = sticky_shown
            && let Some(sh) = terminal::render_sticky_header(
                scene.surface(2),
                engine,
                content_theme,
                view,
                &pane.session,
                sticky,
                pane.selected_block == Some(sticky),
                hovered_block == Some(sticky),
                !pane.running(),
            )
        {
            pane.sticky_hit = Some((sh.rect, sticky));
            // its buttons act on the block as on its own header; only the
            // rest of it scrolls to the block (the first matching hit wins)
            let id = pr.id;
            let front = sh
                .chevron
                .iter()
                .map(|h| (h.rect, ClickTarget::BlockChevron(id, h.block)))
                .chain(
                    sh.copy
                        .iter()
                        .map(|h| (h.rect, ClickTarget::BlockCopy(id, h.block))),
                )
                .chain(
                    sh.menu
                        .iter()
                        .map(|h| (h.rect, ClickTarget::BlockMenu(id, h.block))),
                )
                .chain(std::iter::once((
                    sh.rect,
                    ClickTarget::JumpToBlock(id, sticky),
                )))
                .map(|(rect, target)| Hit { rect, target });
            hits.extend(front);
        }

        // inactive panes wash lighter (darker on a light theme); the
        // focused one's title bar carries the accent edge. Cards show
        // focus on the focused card's border instead.
        if split && !cards && !is_active_pane && pane_dim > 0.0 {
            scene.layer(2).rect(
                [pr.rect[0], pr.rect[1]],
                [pr.rect[2], pr.rect[3]],
                inactive_dim(theme, pane_dim),
                0.0,
            );
            *self.dimmed += 1;
        }
    }
}
