//! A frame: what is drawn (`build_scene`) and the drawing (`redraw`).

use super::*;

mod dialogs;
mod frame;
mod panes;
mod surfaces;

use frame::{FrameCtx, FrameOut};

/// The wash over unfocused split panes (`inactive_pane_dim`; Warp): the pane
/// you are in stays dark.
///
/// The wash at `lift` (a dark theme's alpha): black at half of it on a light
/// theme (white would vanish on a light ground, and black reads much heavier
/// there).
fn inactive_dim(theme: &rift_core::Theme, lift: f32) -> rift_core::Color {
    if theme.is_light() {
        rift_core::Color::BLACK.with_alpha(lift / 2.0)
    } else {
        rift_core::Color::WHITE.with_alpha(lift)
    }
}

/// Whether a row the pane drew last frame holds text: a block header, or a
/// grid line with a character on it.
fn pane_shows_text(pane: &crate::state::PaneState) -> bool {
    let scrolled = pane
        .session
        .scrolled
        .load(std::sync::atomic::Ordering::Acquire);
    let term = pane.session.term.lock();
    pane.rows.iter().any(|r| match r.kind {
        crate::views::terminal::RowKind::Header(_) => true,
        crate::views::terminal::RowKind::Grid { abs, .. } => {
            crate::views::terminal::line_text(&term, scrolled, abs)
                .is_some_and(|t| !t.trim().is_empty())
        }
        _ => false,
    })
}

/// The welcome list's rows, with shortcuts from the live keymap (row `i`
/// runs `welcome_action(i)`).
pub(super) fn welcome_entries(keymap: &rift_core::Keymap) -> Vec<crate::views::welcome::Entry> {
    use crate::views::icons::Icon;
    use crate::views::welcome::Entry;
    let keys = |actions: &[&str]| {
        actions
            .iter()
            .find_map(|a| keymap.preferred(a).map(|b| b.chips()))
            .unwrap_or_default()
    };
    vec![
        Entry {
            icon: Icon::SplitRight,
            title: "Split pane",
            detail: "Run two things side by side",
            keys: keys(&["split_vertical"]),
        },
        Entry {
            icon: Icon::Search,
            title: "Command palette",
            detail: "Every action, by name",
            keys: keys(&["palette"]),
        },
        Entry {
            icon: Icon::History,
            title: "Command history",
            detail: "Search everything you ran",
            keys: crate::views::palette::history_shortcut(),
        },
        Entry {
            icon: Icon::Folder,
            title: "Files",
            detail: "Browse and read project files",
            keys: keys(&["toggle_explorer"]),
        },
        Entry {
            icon: Icon::Settings,
            title: "Settings",
            detail: "Theme, fonts, keys",
            keys: keys(&["open_settings"]),
        },
    ]
}

/// Time spent building frames' scenes (`build_scene`), for `dump`: scripted
/// performance checks compare it across a change (`scene_us`).
pub(super) mod scene_timing {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TOTAL_US: AtomicU64 = AtomicU64::new(0);
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    static MAX_US: AtomicU64 = AtomicU64::new(0);

    pub(super) fn record(took: std::time::Duration) {
        let us = took.as_micros() as u64;
        TOTAL_US.fetch_add(us, Ordering::Relaxed);
        FRAMES.fetch_add(1, Ordering::Relaxed);
        MAX_US.fetch_max(us, Ordering::Relaxed);
    }

    pub(in crate::app) fn dump() -> String {
        let frames = FRAMES.load(Ordering::Relaxed);
        format!(
            "scene_us frames={frames} mean={} max={}",
            TOTAL_US.load(Ordering::Relaxed) / frames.max(1),
            MAX_US.load(Ordering::Relaxed)
        )
    }
}

impl App {
    /// Builds the frame: each surface in drawing order, so a later one covers
    /// an earlier one on the same layer. The order of the hits decides who
    /// gets a click.
    fn build_scene(&mut self, w: f32, h: f32) {
        let f = self.frame_ctx(w, h);
        if self.text.is_none() {
            return;
        }
        let mut out = FrameOut::default();
        self.draw_strip(&f, &mut out);
        if !self.draw_panes(&f, &mut out) {
            self.win.hits = out.hits;
            self.win.block_spans = out.block_spans;
            self.win.info_chips = out.info_chips;
            return;
        }
        self.draw_side_panels(&f);
        self.draw_viewer(&f);
        self.draw_docked(&f, &mut out);
        self.draw_find(&f);
        self.draw_settings(&f, &mut out);
        self.draw_palette(&f, &mut out);
        self.draw_menus(&f, &mut out);
        self.draw_toasts(&f);
        self.draw_modals(&f, &mut out);
        self.draw_ai_dialog(&f, &mut out);
        self.draw_confirm(&f, &mut out);
        self.draw_arrangers(&f, &mut out);
        self.draw_pane_drag(&f, &mut out);

        out.hits.extend(out.focus_hits);
        self.win.hits = out.hits;
        self.win.block_spans = out.block_spans;
        self.win.info_chips = out.info_chips;
        // a background tab's spinner turns too, an indeterminate
        // progress bar sweeps, and a waiting agent's dot pulses
        self.win.any_running = out.any_running
            || self
                .win
                .tabs
                .iter()
                .any(|t| t.panes.iter().any(PaneState::running))
            || (self.config.show_progress
                && self.progress_sweeps()
                && !crate::progress::reduce_motion())
            || f.agents_animate
            // a commit or push spins in the review panel
            || self.win.review.busy.is_some();
        self.win.editor_active = out.editor_active;
        self.win.typed_ahead_ready = out.typed_ahead_ready;
        self.win.boot_until = out.boot_until;
        self.win.editor_anchor = out.editor_anchor;
        self.win.editor_cols = out.editor_cols;
    }

    /// A frame for new program output: at once, or [`OUTPUT_FRAME`] after
    /// the last one.
    pub(super) fn request_output_frame(&mut self) {
        let due = self.win.last_frame + OUTPUT_FRAME;
        if Instant::now() >= due {
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
        } else {
            self.win.output_frame_due.get_or_insert(due);
        }
    }

    pub(super) fn redraw(&mut self, window: &Window) {
        // the active tab's side panels
        self.sync_tab_panels();
        // a question or a menu about tabs that went closes with them
        self.drop_stale_question();
        if self.menu_is_stale() {
            self.win.context_menu.close();
        }
        // the theme picker's live preview (or its revert once it closed)
        self.sync_theme_preview();
        self.win.last_frame = Instant::now();
        self.win.output_frame_due = None;
        // Settings › Remote access just opened: read the gateway's files
        // now, so this frame already has the phones (the 1 s poll would
        // add them up to a second later)
        let remote_page = self.remote_page_open();
        if remote_page && !self.win.settings.remote.page_read {
            self.poll_remote(true);
        }
        self.win.settings.remote.page_read = remote_page;
        // Settings › Permissions just opened: read the grants now
        let permissions_page = self.permissions_page_open();
        if permissions_page && !self.win.settings.permissions.shown {
            self.refresh_notify_permission();
            self.refresh_permissions();
        }
        self.win.settings.permissions.shown = permissions_page;
        if self.win.search.open && self.win.search_stale {
            let due = self.win.search_counted + SEARCH_LIVE;
            if self.win.last_frame >= due {
                self.refresh_search_live();
            } else {
                // a later frame recounts, also after the output stops
                self.win.output_frame_due = Some(due);
            }
        }
        let scale = window.scale_factor() as f32;
        if self.win.gpu.is_none() {
            return;
        }
        self.request_git();

        let (pw, ph) = {
            let gpu = self.win.gpu.as_ref().unwrap();
            (gpu.config.width, gpu.config.height)
        };
        let (lw, lh) = (pw as f32 / scale, ph as f32 / scale);

        let built = Instant::now();
        self.build_scene(lw, lh);
        scene_timing::record(built.elapsed());
        // a command entered while its shell started runs at its first prompt
        for id in std::mem::take(&mut self.win.typed_ahead_ready) {
            let active = self.active_pane_id() == Some(id);
            self.editor_key_on(id, EditorKey::Submit, active);
            window.request_redraw();
        }
        #[cfg(windows)]
        self.sync_caption(lw, scale);
        self.tooltip_pass(lw, lh);
        self.track_resize_overlay();
        self.draw_resize_overlay(lw, lh);
        if let Some(spot) = self.win.ime_spot
            && self.win.ime_area_sent != Some(spot)
        {
            self.win.ime_area_sent = Some(spot);
            window.set_ime_cursor_area(
                winit::dpi::LogicalPosition::new(spot.0, spot.1),
                LogicalSize::new(self.cell_w, self.line_h),
            );
        }

        let mut all_quads = Vec::new();
        let mut ranges = Vec::new();
        for sheet in self.win.scene.sheets() {
            let start = all_quads.len() as u32;
            all_quads.extend_from_slice(sheet.quads);
            ranges.push(start..all_quads.len() as u32);
        }

        let (Some(gpu), Some(quads), Some(text), Some(sprites)) = (
            &mut self.win.gpu,
            &mut self.win.quads,
            &mut self.text,
            &mut self.win.sprites,
        ) else {
            return;
        };
        let sprite_layers: Vec<&[rift_renderer::Sprite]> =
            self.win.scene.sheets().map(|s| s.sprites).collect();
        sprites.prepare(&gpu.device, &gpu.queue, [lw, lh], &sprite_layers);
        // prepared once; drawn first in every pass (main + capture)
        if let Some(img) = self.win.bg_image.as_mut()
            && img.has_image()
        {
            // translucent (Warp): the image at the window opacity, veiled by
            // bg in `build_scene`; opaque: the image over the bg clear
            let alpha = if self.theme.ground_alpha < 1.0 {
                self.theme.ground_alpha
            } else {
                self.bg_image_opacity
            };
            img.prepare(&gpu.queue, [pw as f32, ph as f32], alpha);
        }
        let bg_image = self.win.bg_image.as_ref().filter(|p| p.has_image());

        quads.prepare(&gpu.device, &gpu.queue, [lw, lh], &all_quads);

        let text_layers: Vec<Vec<TextArea<'_>>> = self
            .win
            .scene
            .sheets()
            .map(|sheet| {
                sheet
                    .texts
                    .iter()
                    .map(|t| TextArea {
                        buffer: t.buffer.as_ref(),
                        left: t.left * scale,
                        top: t.top * scale,
                        scale,
                        bounds: t
                            .bounds
                            .map(|b| TextBounds {
                                left: (b.left as f32 * scale) as i32,
                                top: (b.top as f32 * scale) as i32,
                                right: (b.right as f32 * scale) as i32,
                                bottom: (b.bottom as f32 * scale) as i32,
                            })
                            .unwrap_or(TextBounds {
                                left: 0,
                                top: 0,
                                right: pw as i32,
                                bottom: ph as i32,
                            }),
                        default_color: t.color,
                        custom_glyphs: &[],
                    })
                    .collect()
            })
            .collect();
        text.prepare_layers(&gpu.device, &gpu.queue, (pw, ph), text_layers);
        // the window ground; with a translucent background image the image
        // and its veil are the ground (Warp draws no surface_2 under them)
        let ground = if bg_image.is_some() && self.theme.ground_alpha < 1.0 {
            self.theme.bg.with_alpha(0.0)
        } else {
            self.theme.window_ground()
        };

        // script `shot`: offscreen, so it works even when the window
        // surface is unavailable (occluded window, display asleep)
        if let Some(path) = self.win.capture.take() {
            crate::capture::capture_frame(
                gpu, quads, text, sprites, bg_image, &ranges, ground, &path,
            );
        }
        let Some(frame) = gpu.acquire() else {
            // no frame (display asleep, window occluded): the uploads queued
            // above live in wgpu's pending writes until a submit, so flush
            // them or every skipped frame leaks its staging memory
            gpu.queue.submit([]);
            text.trim();
            return;
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(gpu.clear_color(ground)),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some(img) = bg_image {
                img.render(&mut pass);
            }
            for (i, range) in ranges.iter().cloned().enumerate() {
                quads.render_range(&mut pass, range);
                sprites.render_layer(i, true, &mut pass);
                text.render_layer(i, &mut pass);
                sprites.render_layer(i, false, &mut pass);
            }
        }
        gpu.queue.submit([encoder.finish()]);
        window.pre_present_notify();
        frame.present();
        text.trim();
        if self.update.confirm_after.is_some() {
            self.on_first_frame();
        }
        // RIFT_LATENCY_LOG: key → program output → presented frame
        if let Some((t, true)) = self.latency_probe {
            log::info!(
                "latency: key-to-frame {:.2}ms",
                t.elapsed().as_secs_f64() * 1e3
            );
            self.latency_probe = None;
        }
    }
}
