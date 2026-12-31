//! What a frame is drawn from (`FrameCtx`) and what drawing it leaves
//! (`FrameOut`).

use super::*;

/// What a frame is drawn from: read once from the app before anything draws,
/// so every surface of the frame agrees.
pub(super) struct FrameCtx {
    pub(super) w: f32,
    pub(super) h: f32,
    /// Device pixels per logical one: cell backgrounds snap to them.
    pub(super) scale: f32,
    /// The window theme.
    pub(super) theme: Theme,
    /// Where the block comparison draws (over the panes), and whether the layout is Cards.
    pub(super) compare_area: ([f32; 4], bool),
    pub(super) blink: bool,
    pub(super) text_blink_on: bool,
    pub(super) cell_w: f32,
    pub(super) cell_px: (u16, u16),
    pub(super) font_size: f32,
    pub(super) line_h: f32,
    pub(super) ligatures: bool,
    pub(super) weights: (u16, u16),
    pub(super) features: terminal::Features,
    pub(super) min_contrast: f32,
    pub(super) bold_is_bright: bool,
    pub(super) cursor_style: rift_core::CursorStyle,
    /// `cursor_hollow_unfocused`: hollow outside the focused pane of the focused window.
    pub(super) hollow_unfocused: bool,
    pub(super) window_focused: bool,
    pub(super) prompt_mode: rift_core::PromptMode,
    pub(super) input_top: bool,
    pub(super) autosuggest: bool,
    pub(super) pad: rift_core::Padding,
    pub(super) bell_flash: bool,
    pub(super) settings_open: bool,
    pub(super) active_tab_idx: usize,
    pub(super) panel_buttons: tabbar::PanelButtons,
    pub(super) notification_entries: Vec<crate::views::notifications::Entry>,
    pub(super) toast_entries: Vec<crate::views::notifications::Entry>,
    pub(super) pane_rects: Vec<PaneRect>,
    pub(super) handles: Vec<HandleRect>,
    pub(super) toast_active: Option<PaneId>,
    /// Where each pane's toasts sit: its rect and its grid's bottom, last frame.
    pub(super) toast_panes: Vec<(PaneId, [f32; 4], Option<f32>)>,
    pub(super) explorer_w: f32,
    pub(super) review_w: f32,
    pub(super) ex_rect: [f32; 4],
    pub(super) rv_rect: [f32; 4],
    pub(super) viewer_label: Option<String>,
    /// The viewer's own pane in this tab's split.
    pub(super) viewer_pane: Option<[f32; 4]>,
    /// The viewer, not the tab's active shell, has the keyboard.
    pub(super) viewer_has_focus: bool,
    pub(super) shell_label: String,
    /// A tab's status dot pulses or spins.
    pub(super) agents_animate: bool,
    pub(super) tab_infos: Vec<tabbar::TabInfo>,
    /// `false`: one tab and `tab_bar_with_one_tab` off, so no tab in the strip.
    pub(super) tabs_shown: bool,
    /// The strip's lit tab: the Settings tab (last) while it shows.
    pub(super) strip_active: usize,
    pub(super) rail_w: f32,
    pub(super) rail_rows: Vec<crate::views::rail::RailRow>,
    pub(super) rail_query: String,
    pub(super) rail_focused: bool,
    pub(super) rail_folded: bool,
    pub(super) rail_shortcut: Option<String>,
    pub(super) bar: f32,
    pub(super) strip_h: f32,
    pub(super) strip_overlay: bool,
    pub(super) close_button: rift_core::TabCloseButton,
    pub(super) close_left: bool,
    pub(super) tab_style: rift_core::TabStyle,
    pub(super) pane_dim: f32,
    pub(super) sticky_headers: bool,
    pub(super) spaced_blocks: bool,
    pub(super) block_dividers: bool,
    pub(super) jump_button: bool,
    pub(super) scrollbar_mode: rift_core::ScrollbarMode,
    /// `mask_secrets`: the patterns in force this frame.
    pub(super) masker: Option<Arc<rift_core::secrets::Masker>>,
    /// The pointer, unless a modal surface covers the window (`modal_open`).
    pub(super) chrome_mouse: Option<(f32, f32)>,
    /// The same for views that take a position: off every rect.
    pub(super) pane_mouse: (f32, f32),
    /// A tab dragged past the slop floats under the pointer.
    pub(super) lifted_tab: Option<tabbar::Lifted>,
    pub(super) confirm: Option<(ConfirmAction, Vec<String>, [bool; 2])>,
    pub(super) phones: Vec<String>,
    /// The confirmation is about a quit (it empties the last ordinary window).
    pub(super) quits: bool,
    /// "Save changes to config.toml?": the errors that disable Save.
    pub(super) config_errors: usize,
    pub(super) config_note: String,
    pub(super) filter_editing: bool,
    pub(super) shell_env: Option<Arc<rift_core::shell_env::ShellEnv>>,
    pub(super) error_underline: bool,
    /// Over a background image with translucency: bg at (1 − image opacity) × window opacity (Warp).
    pub(super) image_veil: Option<rift_core::Color>,
    /// A gradient ground (Warp gradient themes) on an opaque window without a background image.
    pub(super) ground_gradient: Option<rift_core::theme::Gradient>,
    pub(super) switcher: Option<(Vec<crate::views::tab_switcher::Row>, usize)>,
    pub(super) mark_cursor: Option<(PaneId, u64, usize)>,
    pub(super) mark_status: Option<String>,
    pub(super) ghost_ui: editor::GhostUi,
    pub(super) history_open: bool,
}

/// What the surfaces of a frame leave for the ones after them and for the
/// window: pointer targets (the first match wins) and the active command line.
pub(super) struct FrameOut {
    pub(super) hits: Vec<Hit>,
    /// Lowest priority, appended last.
    pub(super) focus_hits: Vec<Hit>,
    pub(super) block_spans: Vec<[f32; 4]>,
    /// Chips that only explain themselves on hover (Elapsed).
    pub(super) info_chips: Vec<([f32; 4], PaneId, rift_core::PromptChip)>,
    pub(super) any_running: bool,
    pub(super) editor_active: bool,
    /// Panes whose typed-ahead command runs at their first prompt.
    pub(super) typed_ahead_ready: Vec<PaneId>,
    pub(super) boot_until: Option<Instant>,
    pub(super) editor_anchor: (f32, f32),
    pub(super) editor_zone: [f32; 4],
    pub(super) editor_pane: [f32; 4],
    pub(super) editor_cols: usize,
    pub(super) ime_spot: Option<(f32, f32)>,
}

impl Default for FrameOut {
    fn default() -> Self {
        FrameOut {
            hits: Vec::new(),
            focus_hits: Vec::new(),
            block_spans: Vec::new(),
            info_chips: Vec::new(),
            any_running: false,
            editor_active: false,
            typed_ahead_ready: Vec::new(),
            boot_until: None,
            editor_anchor: (0.0, 0.0),
            editor_zone: [0.0; 4],
            editor_pane: [0.0; 4],
            editor_cols: 80,
            ime_spot: None,
        }
    }
}

impl App {
    /// Brings the window's state up to date for this frame and reads what the
    /// surfaces draw from.
    pub(super) fn frame_ctx(&mut self, w: f32, h: f32) -> FrameCtx {
        // device pixels per logical one: cell backgrounds snap to them
        let scale = self
            .win
            .window
            .as_ref()
            .map_or(1.0, |w| w.scale_factor() as f32);
        self.sync_viewer_pane();
        self.sync_history();
        self.sync_agents();
        let theme = self.theme.clone();
        // where the block comparison draws: over the panes (spec: Compare outputs)
        let compare_area = (self.pane_area(w, h), self.cards());
        let blink = self.blink_on() || !self.config.cursor_blink;
        let text_blink_on = self.text_blink_on();
        // re-armed by this frame: blinking text keeps the repaint beat going
        crate::views::terminal::BLINK_DRAWN.store(false, std::sync::atomic::Ordering::Relaxed);
        let cell_w = self.cell_w;
        let cell_px = self.cell_px();
        let font_size = self.font_size;
        let line_h = self.line_h;
        let ligatures = self.config.ligatures;
        let weights = self.config.font_weights();
        let features = terminal::intern_features(self.config.font_feature_tags());
        let min_contrast = self.config.min_contrast();
        let bold_is_bright = self.config.bold_is_bright;
        let cursor_style = self.config.cursor_style;
        // `cursor_hollow_unfocused`: hollow outside the focused pane of
        // the focused window
        let hollow_unfocused = self.config.cursor_hollow_unfocused;
        let window_focused = self.win.focused;
        let prompt_mode = self.config.prompt;
        let input_top = self.config.input_position == rift_core::InputPosition::Top;
        let autosuggest = self.config.autosuggestions && !self.win.history.open;
        let pad = self.config.paddings(false);
        let bell_flash = self
            .win
            .bell_flash
            .is_some_and(|t| t.elapsed() < BELL_FLASH);
        let settings_open = self.win.settings.open;
        let active_tab_idx = self.win.active;
        self.follow_explorer();
        self.follow_review();
        self.mark_visible_read();
        self.prune_note_toasts();
        let (toolbar_left, toolbar_right) = self.config.toolbar();
        let panel_buttons = self.panel_buttons(toolbar_left, toolbar_right, settings_open);
        let (notification_entries, toast_entries) = self.frame_notes();
        let (pane_rects, handles) = self.pane_rects(w, h);
        // where each pane's toasts sit (its grid's bottom, last frame)
        let toast_active = self.win.tabs.get(self.win.active).map(|t| t.active_pane);
        let toast_panes: Vec<(PaneId, [f32; 4], Option<f32>)> = if settings_open {
            Vec::new()
        } else {
            pane_rects
                .iter()
                .filter_map(|pr| {
                    let tab = self.win.tabs.get(self.win.active)?;
                    if tab.zoomed.is_some_and(|z| z != pr.id) {
                        return None;
                    }
                    let grid_bottom = tab
                        .pane(pr.id)?
                        .last_grid
                        .map(|g| g.y + g.rows as f32 * g.line_h);
                    Some((pr.id, pr.rect, grid_bottom))
                })
                .collect()
        };
        let (explorer_w, review_w) = self.panel_widths(w);
        let (ex_rect, rv_rect) = self.panel_rects();
        // each on its button's side: the classic edge line faces the panes
        let (ex_left, rv_left) = self.panels_on_left();
        self.win.explorer.on_right = !ex_left;
        self.win.review.on_left = rv_left;
        let viewer_label = self.win.viewer.path.as_ref().map(|p| {
            self.win
                .explorer
                .root
                .as_ref()
                .and_then(|r| p.strip_prefix(r).ok())
                .or_else(|| {
                    self.win
                        .review
                        .model()
                        .and_then(|m| p.strip_prefix(&m.root).ok())
                })
                .map(|r| r.to_string_lossy().into_owned())
                .unwrap_or_else(|| editor::shorten_home(&p.to_string_lossy()))
        });
        // the viewer's own pane in this tab's split, and whether it (rather
        // than the tab's active shell) has focus
        let viewer_pane = pane_rects
            .iter()
            .find(|p| p.id == VIEWER_PANE)
            .map(|p| p.rect)
            .filter(|_| viewer_label.is_some());
        let viewer_has_focus = self.viewer_focused();

        let configured = self.config.shell.clone();
        let shell_label = match &self.shell_label {
            Some((for_config, name)) if *for_config == configured => name.clone(),
            _ => {
                let name = rift_core::shell_integration::shell_name(configured.as_deref());
                self.shell_label = Some((configured, name.clone()));
                name
            }
        };
        // the active tab is never folded away; refused input says so once
        self.reveal_active_tab();
        self.poll_refused_input();
        self.drop_stray_history_menu();
        // every tab's one status (`tab_status`): a needs-you dot pulses,
        // unless the system reduces motion; working spins or sweeps
        let statuses: Vec<Option<crate::tab_status::TabStatus>> =
            self.win.tabs.iter().map(|t| self.tab_status(t)).collect();
        use crate::tab_status::Status;
        let has = |s: Status| statuses.iter().flatten().any(|t| t.status == s);
        let pulsing = has(Status::NeedsYou) && !crate::dropdown::motion_reduced();
        let agents_animate = pulsing || has(Status::Working);
        let pulse = if pulsing {
            let t = crate::views::glyphs::anim_secs();
            0.5 + 0.5 * (t * std::f32::consts::TAU / 1.4).cos()
        } else {
            1.0
        };
        let hints = self.tab_hints();
        self.win.hints_drawn = self.hints_due();
        let tab_infos = self.strip_infos(&statuses, &hints, pulse, &theme);
        self.win.strip_dump = tab_infos.iter().map(tabbar::describe).collect();
        // the strip's lit tab: the Settings tab (last) while it shows
        let strip_active = if self.win.settings.open && self.win.settings.tab {
            self.win.tabs.len()
        } else {
            self.win.active
        };
        let rail_w = self.rail_w();
        // the rail's rows (built only while it shows), and what the dump
        // reports of them
        let rail_rows = if rail_w > 0.0 {
            self.rail_rows(&tab_infos)
        } else {
            Vec::new()
        };
        self.win.rail_dump = rail_rows.iter().map(rail::describe).collect();
        self.win.rail.rows = rail_rows.clone();
        let (rail_query, rail_focused, rail_folded) = (
            self.win.rail.query.clone(),
            self.win.rail.focused,
            self.win.rail.folded,
        );
        let rail_shortcut = self
            .keymap
            .preferred("focus_rail_search")
            .map(|b| b.label());
        // one tab and tab_bar_with_one_tab off: no tab in the strip (its
        // buttons and + stay; the rail is gone, rail_w() is 0)
        let tabs_shown = self.tabs_shown();
        let (bar, strip_h, strip_overlay) = (self.bar_h(), self.strip_h(), self.strip_overlay());
        let close_button = self.config.tab_close_button;
        let close_left = self.config.tab_close_side == rift_core::TabCloseSide::Left;
        let tab_style = self.config.tab_style;
        let pane_dim = self.config.inactive_pane_dim();
        let sticky_headers = self.config.sticky_command_header;
        let spaced_blocks = self.config.block_spacing == rift_core::BlockSpacing::Normal;
        let block_dividers = self.config.block_dividers;
        let jump_button = self.config.jump_to_bottom_button;
        let scrollbar_mode = self.config.scrollbar;
        // `mask_secrets`: the patterns in force this frame
        let masker = rift_core::secrets::active();
        self.win.dimmed_panes = 0;
        self.win.pane_heads.clear();
        // chrome and pane hover follow the pointer unless a modal surface
        // covers them (`modal_open`), or a popover the spot under it
        let covered = self.modal_open() || self.over_popover();
        let chrome_mouse = (!covered).then_some(self.win.mouse);
        // the same for views that take a position: off every rect
        let pane_mouse = chrome_mouse.unwrap_or((f32::NAN, f32::NAN));
        // a tab dragged past the slop floats under the pointer
        let lifted_tab = self
            .win
            .tab_drag
            .filter(|d| d.live && rail_w == 0.0)
            .map(|d| tabbar::Lifted {
                index: d.index,
                x: self.win.mouse.0 - d.grab,
            });
        let confirm = self
            .win
            .confirm
            .as_ref()
            .map(|c| (c.action.clone(), c.commands.clone(), c.rings()));
        let phones = self.connected_phones();
        // the confirmation is about a quit (it empties the last ordinary window)
        let quits = confirm
            .as_ref()
            .is_some_and(|(a, _, _)| matches!(a, ConfirmAction::Close(s) if self.quits(*s)));
        // "Save changes to config.toml?": the errors that disable Save
        let config_errors = self.win.viewer.edit.as_ref().map_or(0, |e| e.errors());
        let config_note = config_errors_note(config_errors);
        let filter_editing = self.win.filter_editing;
        let shell_env = self.shell_env.clone();
        let error_underline = self.config.error_underline;
        // Warp with a background image and translucency: the image at the
        // window opacity, then bg at (1 − image opacity) × window opacity
        let image_veil = (theme.ground_alpha < 1.0
            && self.win.bg_image.as_ref().is_some_and(|p| p.has_image()))
        .then(|| {
            theme
                .bg
                .with_alpha((1.0 - self.bg_image_opacity) * theme.ground_alpha)
        });
        // a gradient ground (Warp gradient themes) on an opaque window
        // without a background image; translucent, the solid ground stays
        let ground_gradient = theme.bg_gradient.filter(|_| {
            theme.ground_alpha >= 1.0 && !self.win.bg_image.as_ref().is_some_and(|p| p.has_image())
        });

        // ⌃Tab's switcher rows and mark mode's cursor (drawn over the panes)
        let switcher = self.tab_switcher_view();
        let mark_cursor = self.win.mark.as_ref().map(|m| m.cursor());
        let mark_status = self.win.mark.as_ref().map(|m| m.status());
        // find limited to a block widens once that block is deselected
        self.settle_find_scope();
        // Settings' banner: why config.toml did not load
        self.win.settings.config_error = self.config_error.as_deref().map(config_error_summary);
        let ghost_ui = editor::GhostUi {
            mouse: self.win.mouse,
            menu_open: self.accept_key_menu_open(),
        };
        // the history pane docks over the welcome list: the list hides
        let history_open = self.win.history.open;
        // other windows and kept shells still being listed: the palette's
        // loading state
        self.win.palette.loading = self.win.windows_loading || self.win.detached_loading;
        FrameCtx {
            w,
            h,
            scale,
            theme,
            compare_area,
            blink,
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
            autosuggest,
            pad,
            bell_flash,
            settings_open,
            active_tab_idx,
            panel_buttons,
            notification_entries,
            toast_entries,
            pane_rects,
            handles,
            toast_active,
            toast_panes,
            explorer_w,
            review_w,
            ex_rect,
            rv_rect,
            viewer_label,
            viewer_pane,
            viewer_has_focus,
            shell_label,
            agents_animate,
            tab_infos,
            tabs_shown,
            strip_active,
            rail_w,
            rail_rows,
            rail_query,
            rail_focused,
            rail_folded,
            rail_shortcut,
            bar,
            strip_h,
            strip_overlay,
            close_button,
            close_left,
            tab_style,
            pane_dim,
            sticky_headers,
            spaced_blocks,
            block_dividers,
            jump_button,
            scrollbar_mode,
            masker,
            chrome_mouse,
            pane_mouse,
            lifted_tab,
            confirm,
            phones,
            quits,
            config_errors,
            config_note,
            filter_editing,
            shell_env,
            error_underline,
            image_veil,
            ground_gradient,
            switcher,
            mark_cursor,
            mark_status,
            ghost_ui,
            history_open,
        }
    }

    /// The top bar's buttons, as lit this frame.
    fn panel_buttons(
        &self,
        toolbar_left: Vec<rift_core::ToolbarItem>,
        toolbar_right: Vec<rift_core::ToolbarItem>,
        settings_open: bool,
    ) -> tabbar::PanelButtons {
        tabbar::PanelButtons {
            explorer_open: self.win.explorer.open,
            // lit only while the panel is actually on screen (never on the
            // Settings tab, which hides it)
            review_open: !settings_open
                && (self.review_maximized()
                    || self.win.review.open && self.panel_widths(self.logical_size().0).1 > 0.0),
            // the Settings tab has no repository: no counts carried over
            // from the tab before it
            // (before the review has loaded, the pane's git status says it)
            diff: self
                .win
                .review
                .model()
                .map(|m| {
                    m.staged
                        .iter()
                        .chain(&m.unstaged)
                        .fold((0, 0), |(a, d), f| (a + f.added, d + f.removed))
                })
                .or_else(|| {
                    let g = self.win.tabs.get(self.win.active)?.active()?.git.as_ref()?;
                    Some((g.added, g.removed))
                })
                .filter(|_| !settings_open),
            review_unavailable: settings_open,
            notifications_open: self.win.notifications.open,
            unread: self.unread_attention(),
            ai_open: self.win.ai_panel.open,
            more_open: self.win.context_menu.open
                && self
                    .win
                    .context_menu
                    .items
                    .first()
                    .is_some_and(|i| matches!(i.action, MenuAction::Toolbar(_))),
            ai_warns: self.ai_limits_warn(),
            update: self.update_chip().is_some(),
            remote: self.remote_chip(),
            // Windows draws its own window buttons (`caption`)
            no_window_buttons: cfg!(windows) || self.win.dropdown.is_some(),
            caption: self.caption_buttons(),
            admin: self.elevated && self.win.dropdown.is_none(),
            left: toolbar_left,
            right: toolbar_right,
            palette_open: self.win.palette.open,
            settings_open: self.win.settings.open,
            cards: self.cards(),
            rail_w: self.rail_w(),
        }
    }

    /// The popover's entries while it is open, else the toasts'.
    #[allow(clippy::type_complexity)]
    fn frame_notes(
        &self,
    ) -> (
        Vec<crate::views::notifications::Entry>,
        Vec<crate::views::notifications::Entry>,
    ) {
        let notification_entries = if self.win.notifications.open {
            self.notification_entries()
        } else {
            Vec::new()
        };
        // toasts hide under the open popover and the settings overlay
        let toast_entries: Vec<crate::views::notifications::Entry> =
            // over Settings too: an alert raised there (or Try it) would
            // otherwise run out its time unseen
            if self.win.notifications.open {
                Vec::new()
            } else {
                let now = std::time::SystemTime::now();
                self.win.note_toasts
                    .iter()
                    .filter_map(|(id, _)| {
                        if let Some(n) = self.win.app_notes.iter().find(|n| n.id == *id) {
                            use crate::views::notifications::Kind;
                            use super::super::attention::AppNoteAction;
                            // its tile: a download for an update to take, a
                            // check once updated, ✕ for what went wrong
                            let kind = match n.action {
                                AppNoteAction::Update | AppNoteAction::Sample => Kind::App,
                                AppNoteAction::WhatsNew => Kind::Finished,
                                AppNoteAction::Permissions => Kind::Failed,
                                AppNoteAction::None if n.sticky => Kind::Failed,
                                AppNoteAction::None => Kind::Notify,
                            };
                            return Some(crate::views::notifications::Entry {
                                id: n.id,
                                kind,
                                agent: None,
                                branch: None,
                                title: n.title.clone(),
                                detail: n.detail.clone(),
                                age_secs: 0,
                                unread: true,
                            });
                        }
                        let a = self.attention.iter().find(|a| a.id == *id)?;
                        let mut e = Self::entry_of(a, now);
                        // worded as its banner (`set_card_text`)
                        if let Some((title, detail)) = &a.card {
                            e.title = title.clone();
                            e.detail = detail.clone();
                        }
                        Some(e)
                    })
                    .collect()
            };
        (notification_entries, toast_entries)
    }

    /// The strip's tabs, the Settings tab last.
    fn strip_infos(
        &self,
        statuses: &[Option<crate::tab_status::TabStatus>],
        hints: &[Option<String>],
        pulse: f32,
        theme: &Theme,
    ) -> Vec<tabbar::TabInfo> {
        let titles = self.tab_titles();
        self.win
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let status = statuses[i];
                let title = titles[i].clone();
                let cwd = t.focused_cwd();
                // the detailed style's idle line: where the folder lives (the
                // whole path under a name the tab was given)
                let idle_line = match (t.custom_name(), cwd.as_deref()) {
                    (Some(_), Some(c)) => c.to_string(),
                    (None, Some(c)) => crate::tab_status::rest_of_path(c, &title),
                    _ => String::new(),
                };
                let status_pane = status
                    .filter(|s| !s.own)
                    .and_then(|s| t.panes.get(s.pane))
                    .and_then(|p| p.session.cwd.lock().unwrap().clone())
                    .map(|c| crate::tab_status::folder(&editor::shorten_home(&c)).to_string())
                    .unwrap_or_default();
                tabbar::TabInfo {
                    // the strip's and the rail's titles: secrets masked
                    title: rift_core::secrets::mask_owned(title),
                    panes: t.root.leaves().len(),
                    status,
                    pulse,
                    idle_line: rift_core::secrets::mask_owned(idle_line),
                    status_pane: rift_core::secrets::mask_owned(status_pane),
                    hint: hints[i].clone(),
                    color: self.shown_tab_color(t).map(|c| c.resolve(theme)),
                    sync: t.sync_inputs && t.is_split(),
                    editing: self
                        .win
                        .rename
                        .as_ref()
                        .filter(|(ri, _)| *ri == i)
                        .map(|(_, s)| s.clone()),
                    editing_selected: self.win.rename_fresh,
                    subtitle: t
                        .active()
                        .map(|p| {
                            // (the branch beside it is of the same folder)
                            let cwd = p
                                .work_dir()
                                .or_else(|| p.session.cwd.lock().unwrap().clone())
                                .as_deref()
                                .map(editor::shorten_home)
                                .unwrap_or_default();
                            match &p.git {
                                // a linked worktree: which one, and its branch
                                Some(g) => match &g.worktree {
                                    Some(wt) => format!("{} · {}", wt.name, g.branch),
                                    None => format!("{cwd} · {}", g.branch),
                                },
                                None => cwd,
                            }
                        })
                        .unwrap_or_default(),
                    settings: false,
                    progress: crate::progress::of_panes(&t.panes, self.config.show_progress),
                    marks: self.tab_marks(i, theme),
                    last_run: t
                        .active()
                        .and_then(|p| tabbar::LastRun::of(&p.session.blocks.lock().unwrap())),
                }
            })
            .chain(self.win.settings.tab.then(|| tabbar::TabInfo {
                panes: 0,
                idle_line: self.win.settings.page.label().into(),
                subtitle: self.win.settings.page.label().into(),
                settings: true,
                hint: hints[self.win.tabs.len()].clone(),
                ..tabbar::TabInfo::plain("Settings")
            }))
            .collect()
    }
}
