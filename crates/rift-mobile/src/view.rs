//! A native view's GPU surface and its frame: the platform layer owns the
//! scroll physics and calls [`View::set_scroll`] then [`View::render`] once
//! per display frame; nothing here waits on the network.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use rift_renderer::glyphon::{TextArea, TextBounds};
use rift_renderer::{Gpu, QuadPipeline, Scene, SpritePipeline, TextEngine};

use crate::emoji::EmojiCache;
use crate::select::{Cell, End};

/// The fitted text size's bounds, in points, and the zoom's.
pub const MIN_FONT: f32 = 7.0;
pub const MAX_FONT: f32 = 14.0;
pub const MIN_ZOOM: f32 = 0.6;
pub const MAX_ZOOM: f32 = 2.0;
/// A handle answers a touch this wide around its knob (points).
const HANDLE_REACH: f32 = 44.0;

use crate::render::{self, Cells, Palette};
use crate::term::Pane;

/// Frame-time counters the app's diagnostics read.
#[derive(Debug, Default, Clone, Copy)]
pub struct FrameStats {
    pub frames: u64,
    /// Frames whose CPU work (scene + upload + submit) took longer than
    /// the display's frame budget.
    pub slow: u64,
    pub last_ms: f32,
    pub max_ms: f32,
}

/// A terminal that a view draws and a stream feeds.
pub type SharedPane = Arc<Mutex<Pane>>;

pub struct View {
    gpu: Gpu,
    quads: QuadPipeline,
    sprites: SpritePipeline,
    text: TextEngine,
    scene: Scene,
    /// Shared with whatever feeds it (the connection's stream thread).
    pane: SharedPane,
    pub palette: Palette,
    pub cells: Cells,
    /// A cell's width per point of font size (the font never changes).
    per_pt: f32,
    /// Points.
    width: f32,
    height: f32,
    /// Physical pixels per point.
    scale: f32,
    /// Points from the document's top to the view's top.
    scroll_y: f32,
    /// Points from the document's left edge to the view's (a pane wider
    /// than the view).
    scroll_x: f32,
    /// A pinch under way draws the laid-out cells this much larger (no
    /// reshaping, only glyphs at the new pixel size); the cells are laid
    /// out again once, when the fingers lift. 1 otherwise.
    preview: f32,
    /// The selection shows its handles (after a hold).
    handles: bool,
    /// A handle is being dragged: the loupe's point and cell.
    loupe: Option<([f32; 2], Cell)>,
    /// The display's frame budget in ms (8.3 at 120 Hz).
    pub budget_ms: f32,
    /// Benches only: every frame sleeps this long, the negative control
    /// that proves the slow-frame and hitch counters see a stall.
    pub stall_ms: u32,
    pub stats: FrameStats,
    /// Colour emoji the platform draws (on for Android).
    pub emoji: EmojiCache,
}

impl View {
    pub fn new(gpu: Gpu, width: f32, height: f32, scale: f32, font_size: f32) -> View {
        let format = gpu.config.format;
        let quads = QuadPipeline::new(&gpu.device, format);
        let sprites = SpritePipeline::new(&gpu.device, format);
        let mut text = TextEngine::new(&gpu.device, &gpu.queue, format);
        let cells = Cells::new(&mut text, font_size);
        let per_pt = text.mono_cell_width(100.0) / 100.0;
        let cols = (((width - cells.pad * 2.0) / cells.width).floor() as usize).max(2);
        let rows = (((height - cells.pad * 2.0) / cells.height).floor() as usize).max(1);
        View {
            gpu,
            quads,
            sprites,
            text,
            scene: Scene::default(),
            pane: Arc::new(Mutex::new(Pane::new(cols, rows))),
            palette: Palette::default(),
            cells,
            per_pt,
            width,
            height,
            scale,
            scroll_y: 0.0,
            scroll_x: 0.0,
            preview: 1.0,
            handles: false,
            loupe: None,
            budget_ms: 1000.0 / 60.0,
            stall_ms: 0,
            stats: FrameStats::default(),
            emoji: EmojiCache::default(),
        }
    }

    /// The view's size changed (rotation, keyboard).
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.width = width;
        self.height = height;
        self.scale = scale;
        self.gpu.resize(
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        );
    }

    /// The terminal, locked (a poisoned lock still holds a usable grid).
    pub fn pane(&self) -> MutexGuard<'_, Pane> {
        self.pane.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A handle to the terminal for whatever feeds it.
    pub fn shared_pane(&self) -> SharedPane {
        Arc::clone(&self.pane)
    }

    /// The terminal as a stored snapshot (snapshot.rs) of at most
    /// `max_bytes`; None while it holds nothing from the computer.
    pub fn snapshot(&self, max_bytes: usize) -> Option<String> {
        self.pane().snapshot(max_bytes)
    }

    /// Paints a stored snapshot until the computer's repaint replaces it:
    /// only into a terminal nothing fed yet (never over live output), and
    /// only a snapshot this version wrote. Whether it was painted.
    pub fn restore(&mut self, data: &[u8]) -> bool {
        crate::snapshot::restore(&mut self.pane(), data)
    }

    pub fn set_scroll(&mut self, y: f32) {
        self.scroll_y = y;
    }

    /// Sideways, for a pane wider than the view.
    pub fn set_scroll_x(&mut self, x: f32) {
        self.scroll_x = x;
    }

    /// The document's height in points (the native scroll view's content),
    /// as drawn (with a pinch's preview scale).
    pub fn content_height(&self) -> f32 {
        render::content_height(&self.pane(), &self.cells) * self.preview
    }

    /// The document's width in points: the pane's columns at this size.
    pub fn content_width(&self) -> f32 {
        (self.cells.pad * 2.0 + self.pane().cols() as f32 * self.cells.width) * self.preview
    }

    /// Draw the laid-out cells `k` times larger while a pinch is under way
    /// (1 ends it). Scroll offsets stay in drawn points.
    pub fn set_preview(&mut self, k: f32) {
        // 2 % steps: glyphs are drawn afresh per pixel size
        self.preview = if k.is_finite() {
            (k.clamp(0.25, 4.0) * 50.0).round() / 50.0
        } else {
            1.0
        };
    }

    pub fn font_size(&self) -> f32 {
        self.cells.font_size
    }

    /// Draw at another size (pinch zoom, the fitted size).
    pub fn set_font_size(&mut self, size: f32) {
        let size = size.clamp(MIN_FONT * MIN_ZOOM, MAX_FONT * MAX_ZOOM);
        if (size - self.cells.font_size).abs() > f32::EPSILON {
            self.cells = Cells::new(&mut self.text, size);
        }
    }

    /// The size that fits the pane's columns in the view's width, kept
    /// between 7 and 14 pt, times `zoom` (60–200 %): a wider pane than
    /// fits at 7 pt scrolls sideways.
    pub fn fitted_font_size(&self, zoom: f32) -> f32 {
        let cols = self.pane().cols().max(1) as f32;
        let fit = (self.width - self.cells.pad * 2.0) / (cols * self.per_pt);
        // 5 % steps: a pinch re-lays the cells a dozen times, not on every
        // touch event; 100 % stays the exact fit
        let zoom = (zoom.clamp(MIN_ZOOM, MAX_ZOOM) * 20.0).round() / 20.0;
        fit.clamp(MIN_FONT, MAX_FONT) * zoom
    }

    /// The size to draw at for `zoom` ([`font_for`]): fitted to the width,
    /// or the size the computer counted when it sized the program for this
    /// view (`fit_cols` columns at `fit_font` pt for zoom 1; 0 when not).
    pub fn font_size_for(&self, zoom: f32, fit_font: f32, fit_cols: u32) -> f32 {
        let cols = self.pane().cols();
        font_for(self.fitted_font_size(zoom), cols, zoom, fit_font, fit_cols)
    }

    /// The document cell under a point of the view (points).
    pub fn cell_at(&self, x: f32, y: f32) -> Cell {
        let c = &self.cells;
        let col = ((x + self.scroll_x - c.pad) / c.width).floor().max(0.0) as usize;
        let row = ((y + self.scroll_y - c.pad) / c.height).floor().max(0.0) as usize;
        let pane = self.pane();
        Cell {
            row: row.min(pane.total_rows().saturating_sub(1)),
            col: col.min(pane.cols().saturating_sub(1)),
        }
    }

    /// The selection handle within reach (44 pt) of a point, nearest first.
    pub fn handle_at(&self, x: f32, y: f32) -> Option<End> {
        let (a, b) = self.pane().selection()?;
        let dist = |c: Cell, end: End| {
            let [kx, ky] = render::knob_at(&self.cells, self.scroll_x, self.scroll_y, c, end);
            ((kx - x).powi(2) + (ky - y).powi(2)).sqrt()
        };
        let (ds, de) = (dist(a, End::Start), dist(b, End::End));
        let reach = HANDLE_REACH / 2.0;
        match (ds <= reach, de <= reach) {
            (true, true) if de < ds => Some(End::End),
            (true, _) => Some(End::Start),
            (false, true) => Some(End::End),
            _ => None,
        }
    }

    /// A hold at a point: select the word there and show the handles.
    /// Returns the selected text (the caller copies it).
    pub fn select_word_at(&mut self, x: f32, y: f32) -> Option<String> {
        let cell = self.cell_at(x, y);
        let mut pane = self.pane();
        pane.select_word(cell)?;
        let text = pane.selected_text();
        drop(pane);
        self.handles = true;
        text
    }

    /// A handle dragged to a point: its end moves there and the loupe
    /// follows the finger. Nothing is copied until [`View::end_drag`].
    /// Returns the end the finger holds now: dragged past the other one,
    /// the start becomes the end (and the other way round).
    pub fn drag_handle(&mut self, end: End, x: f32, y: f32) -> End {
        let cell = self.cell_at(x, y);
        let moved = self.pane().move_end(end, cell);
        self.loupe = Some(([x, y], cell));
        match moved {
            Some((a, b)) if a == cell && b != cell => End::Start,
            Some((_, b)) if b == cell => End::End,
            _ => end,
        }
    }

    /// The handle was let go: the loupe goes, the new range is copied.
    pub fn end_drag(&mut self) -> Option<String> {
        self.loupe = None;
        self.pane().selected_text()
    }

    /// Select the whole screen ([`select_screen`]: a program held tall, the
    /// rows in view).
    pub fn select_all(&mut self) -> Option<String> {
        let in_view = self.visible_rows();
        let mut pane = self.pane();
        select_screen(&mut pane, in_view)?;
        let text = pane.selected_text();
        drop(pane);
        self.handles = true;
        text
    }

    /// The selection grown to whole words at both ends, or (`lines`) to
    /// whole rows; the handles show. Returns the new text (the caller
    /// copies it), None without a selection.
    pub fn widen_selection(&mut self, lines: bool) -> Option<String> {
        let mut pane = self.pane();
        widen(&mut pane, lines)?;
        let text = pane.selected_text();
        drop(pane);
        self.handles = true;
        text
    }

    /// Drags and flings are wheel steps for the program (a full-screen
    /// program at its own size), not local scrolling.
    pub fn wheel_mode(&self) -> bool {
        self.pane().wheel_goes_to_program()
    }

    /// A full-screen program shows (at its own size or held tall): a pull
    /// past the document's ends goes to it as the wheel.
    pub fn alt_screen(&self) -> bool {
        self.pane().alt_screen()
    }

    /// The pane's columns as the computer has them: more than the phone
    /// asked for (its fit) while the computer's window is in use.
    pub fn pane_cols(&self) -> usize {
        self.pane().cols()
    }

    /// Whether anything is selected (output can clear a selection).
    pub fn has_selection(&self) -> bool {
        self.pane().selection().is_some()
    }

    pub fn clear_selection(&mut self) {
        self.pane().clear_selection();
        self.handles = false;
        self.loupe = None;
    }

    /// The link under a point (OSC 8 or an http(s) URL in the text).
    pub fn link_at(&self, x: f32, y: f32) -> Option<String> {
        let cell = self.cell_at(x, y);
        self.pane().link_at(cell)
    }

    /// Rows `first..last` of the document as text, for screen readers.
    pub fn row_texts(&self, first: usize, last: usize) -> Vec<String> {
        let pane = self.pane();
        (first..last.min(pane.total_rows()))
            .map(|r| pane.row_text(r))
            .collect()
    }

    /// The document row the cursor is on, as [`cursor_row`].
    pub fn cursor_row(&self) -> usize {
        cursor_row(&self.pane())
    }

    /// The screen's last `max_rows` rows with text, as [`screen_text`].
    pub fn screen_text(&self, max_rows: usize) -> String {
        screen_text(&self.pane(), max_rows)
    }

    /// The document rows the view shows now: `first..last`.
    pub fn visible_rows(&self) -> std::ops::Range<usize> {
        let c = &self.cells;
        let first = ((self.scroll_y - c.pad) / c.height).floor().max(0.0) as usize;
        let last = ((self.scroll_y + self.height - c.pad) / c.height)
            .ceil()
            .max(0.0) as usize;
        let total = self.pane().total_rows();
        first.min(total)..last.min(total)
    }

    /// A row's top in view points (for a screen reader's element frame).
    pub fn row_top(&self, row: usize) -> f32 {
        self.cells.pad + row as f32 * self.cells.height - self.scroll_y
    }

    pub fn row_height(&self) -> f32 {
        self.cells.height
    }

    /// Draw one frame at the current scroll position.
    pub fn render(&mut self) {
        let start = Instant::now();
        if self.stall_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(self.stall_ms.into()));
        }
        // a pinch's preview: the same layout over a smaller (or larger)
        // stretch of the document, at a larger (or smaller) pixel scale
        let k = self.preview;
        let (width, height) = (self.width / k, self.height / k);
        let pane = Arc::clone(&self.pane);
        let pane = pane.lock().unwrap_or_else(|e| e.into_inner());
        render::draw(
            &pane,
            &self.palette,
            &mut self.text,
            &self.cells,
            render::Viewport {
                scroll_y: self.scroll_y / k,
                width,
                height,
                scale: self.scale * k,
                scroll_x: self.scroll_x / k,
                handles: self.handles,
                loupe: self.loupe,
            },
            &mut self.emoji,
            &mut self.scene,
        );
        drop(pane);
        let mut all = Vec::new();
        let mut ranges = Vec::new();
        for layer in &self.scene.layers {
            let s = all.len() as u32;
            all.extend_from_slice(&layer.quads);
            ranges.push(s..all.len() as u32);
        }
        let (pw, ph) = (self.gpu.config.width, self.gpu.config.height);
        self.quads
            .prepare(&self.gpu.device, &self.gpu.queue, [width, height], &all);
        let scale = self.scale * k;
        let layers: Vec<Vec<TextArea<'_>>> = self
            .scene
            .layers
            .iter()
            .map(|layer| {
                layer
                    .texts
                    .iter()
                    .map(|t| TextArea {
                        buffer: t.buffer.as_ref(),
                        left: t.left * scale,
                        top: t.top * scale,
                        scale,
                        bounds: TextBounds {
                            left: 0,
                            top: 0,
                            right: pw as i32,
                            bottom: ph as i32,
                        },
                        default_color: t.color,
                        custom_glyphs: &[],
                    })
                    .collect()
            })
            .collect();
        let sprite_layers: Vec<&[rift_renderer::Sprite]> = self
            .scene
            .layers
            .iter()
            .map(|l| l.sprites.as_slice())
            .collect();
        self.sprites.prepare(
            &self.gpu.device,
            &self.gpu.queue,
            [width, height],
            &sprite_layers,
        );
        self.text
            .prepare_layers(&self.gpu.device, &self.gpu.queue, (pw, ph), layers);
        let Some(frame) = self.gpu.acquire() else {
            self.gpu.queue.submit([]);
            self.text.trim();
            return;
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("phone terminal"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.gpu.clear_color(self.palette.bg)),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for (i, range) in ranges.iter().cloned().enumerate() {
                self.quads.render_range(&mut pass, range);
                self.sprites.render_layer(i, true, &mut pass);
                self.text.render_layer(i, &mut pass);
                self.sprites.render_layer(i, false, &mut pass);
            }
        }
        self.gpu.queue.submit([encoder.finish()]);
        frame.present();
        self.text.trim();
        let ms = start.elapsed().as_secs_f32() * 1000.0;
        self.stats.frames += 1;
        self.stats.last_ms = ms;
        self.stats.max_ms = self.stats.max_ms.max(ms);
        if ms > self.budget_ms {
            self.stats.slow += 1;
        }
    }
}

/// The document row the cursor is on (0 = the oldest history row): where a
/// program held tall works, so the view can show it there and not at the
/// bottom of its thousand rows.
/// The pane's text digest, as the desktop dump's `term_digest` (the
/// connection's digest and the view's are this one).
pub fn digest(pane: &Pane) -> String {
    crate::conn::digest::text_digest(&pane.term, crate::conn::digest::HISTORY)
}

pub fn cursor_row(pane: &Pane) -> usize {
    pane.history_rows() + usize::try_from(pane.term.grid().cursor.point.line.0).unwrap_or(0)
}

/// The text of the pane's screen (not its history), one row a line with
/// trailing blanks cut: its rows below the last one with text dropped, then
/// at most the last `max_rows` (a program held tall draws 1000). What the
/// app reads off a full-screen program: the links on it, an agent's input box.
pub fn screen_text(pane: &Pane, max_rows: usize) -> String {
    let first = pane.history_rows();
    let mut rows: Vec<String> = (first..pane.total_rows())
        .map(|r| pane.row_text(r))
        .collect();
    while rows.last().is_some_and(|r| r.is_empty()) {
        rows.pop();
    }
    let skip = rows.len().saturating_sub(max_rows);
    rows[skip..].join("\n")
}

/// Grow the pane's selection to whole words at both ends, or (`lines`) to
/// whole rows. None without a selection.
pub fn widen(pane: &mut Pane, lines: bool) -> Option<(Cell, Cell)> {
    let (a, b) = pane.selection()?;
    if lines {
        let last = pane.cols().saturating_sub(1);
        pane.move_end(End::Start, Cell { row: a.row, col: 0 })?;
        return pane.move_end(
            End::End,
            Cell {
                row: b.row,
                col: last,
            },
        );
    }
    // each end's word (a blank cell keeps that end where it is)
    let end = pane.select_word(b).map_or(b, |(_, e)| e);
    let start = pane.select_word(a).map_or(a, |(s, _)| s);
    if pane.selection().is_none() {
        // the start was blank: select from it again
        pane.select_all()?;
    }
    pane.move_end(End::Start, start)?;
    pane.move_end(End::End, end)
}

/// The font size for `zoom`. `fitted`: the size that fits the pane's `cols`
/// to the width, times the zoom. When the computer sized the program for
/// this view (it asked `fit_cols` columns, counted at `fit_font` pt times the
/// zoom) and the pane is within them, the cells are that size: the columns
/// already shrank for the zoom, and fitting them to the width and zooming
/// again would count it twice (the text running past the view's edge).
pub fn font_for(fitted: f32, cols: usize, zoom: f32, fit_font: f32, fit_cols: u32) -> f32 {
    let fit_cols = usize::try_from(fit_cols).unwrap_or(usize::MAX);
    if fit_font > 0.0 && fit_cols > 0 && cols <= fit_cols {
        (fit_font * zoom.clamp(MIN_ZOOM, MAX_ZOOM) * 10.0).round() / 10.0
    } else {
        fitted
    }
}

/// What All selects: the whole document, except for a program held tall (a
/// thousand rows, most of them past what it draws, vim's `~` rows): there
/// the rows in view (`in_view`), the screen as the phone shows it.
pub fn select_screen(pane: &mut Pane, in_view: std::ops::Range<usize>) -> Option<(Cell, Cell)> {
    let all = pane.select_all()?;
    let held_tall = pane.alt_screen() && !pane.wheel_goes_to_program();
    if !held_tall || in_view.is_empty() {
        return Some(all);
    }
    let last = pane.cols().saturating_sub(1);
    pane.move_end(
        End::Start,
        Cell {
            row: in_view.start,
            col: 0,
        },
    )?;
    pane.move_end(
        End::End,
        Cell {
            row: in_view.end - 1,
            col: last,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widen_grows_a_selection_to_words_then_to_rows() {
        let mut p = Pane::new(30, 5);
        p.feed(b"alpha beta gamma\r\ndelta epsilon");
        // "ta gam": from inside beta to inside gamma
        p.select_word(Cell { row: 0, col: 6 }).unwrap();
        p.move_end(End::Start, Cell { row: 0, col: 8 }).unwrap();
        p.move_end(End::End, Cell { row: 0, col: 13 }).unwrap();
        assert_eq!(p.selected_text().as_deref(), Some("ta gam"));
        widen(&mut p, false).unwrap();
        assert_eq!(p.selected_text().as_deref(), Some("beta gamma"));
        p.move_end(End::End, Cell { row: 1, col: 2 }).unwrap();
        widen(&mut p, true).unwrap();
        assert_eq!(
            p.selected_text().as_deref(),
            Some("alpha beta gamma\ndelta epsilon")
        );
        p.clear_selection();
        assert!(widen(&mut p, true).is_none());
    }

    #[test]
    fn the_digest_follows_the_text_and_counts_history() {
        let mut a = Pane::new(20, 3);
        let mut b = Pane::new(20, 3);
        for i in 0..6 {
            a.feed(format!("row {i}\r\n").as_bytes());
            b.feed(format!("row {i}\r\n").as_bytes());
        }
        assert_eq!(digest(&a), digest(&b));
        assert_eq!(digest(&a).len(), 16);
        // a line gone into history differs, though the screens match
        let mut c = Pane::new(20, 3);
        for i in 1..6 {
            c.feed(format!("row {i}\r\n").as_bytes());
        }
        assert_eq!(screen_text(&a, 10), screen_text(&c, 10));
        assert_ne!(digest(&a), digest(&c));
    }

    #[test]
    fn screen_text_is_the_screen_without_history_or_trailing_blank_rows() {
        let mut p = Pane::new(20, 5);
        for i in 0..8 {
            p.feed(format!("line {i}\r\n").as_bytes());
        }
        // 8 lines and the cursor's row: lines 0-3 went into history
        assert_eq!(screen_text(&p, 100), "line 4\nline 5\nline 6\nline 7");
        assert_eq!(screen_text(&p, 2), "line 6\nline 7");
        let mut tall = Pane::new(20, 1000);
        tall.feed(b"\x1b[?1049h\x1b[1;1Hhead\x1b[3;1H\xe2\x9d\xaf [Image #1]  ");
        assert_eq!(screen_text(&tall, 120), "head\n\n\u{276f} [Image #1]");
        assert_eq!(screen_text(&Pane::new(20, 5), 10), "");
    }

    #[test]
    fn cursor_row_counts_the_history_and_the_screen_line() {
        let mut p = Pane::new(20, 5);
        assert_eq!(cursor_row(&p), 0);
        for i in 0..8 {
            p.feed(format!("line {i}\r\n").as_bytes());
        }
        // 4 rows went into history; the cursor is on the screen's last row
        assert_eq!(p.history_rows(), 4);
        assert_eq!(cursor_row(&p), 8);
        // a program held tall: its cursor near the top of a thousand rows
        let mut tall = Pane::new(20, 1000);
        tall.feed(b"\x1b[?1049h\x1b[3;5Hx");
        assert_eq!(cursor_row(&tall), 2);
        tall.feed(b"\x1b[900;1H");
        assert_eq!(cursor_row(&tall), 899);
    }

    #[test]
    fn a_program_sized_for_the_view_is_drawn_at_the_size_it_was_counted_at() {
        // asked 43 columns at 11 pt × 1.32: drawn at 14.5 pt, not the
        // width's fit (14) zoomed again (18.2)
        assert_eq!(font_for(18.2, 43, 1.32, 11.0, 43), 14.5);
        assert_eq!(font_for(18.2, 40, 1.32, 11.0, 43), 14.5);
        // wider than asked (not resized yet, or the computer in use): the width's fit
        assert_eq!(font_for(9.0, 80, 1.32, 11.0, 43), 9.0);
        // no size asked
        assert_eq!(font_for(12.0, 43, 1.0, 0.0, 0), 12.0);
        assert_eq!(font_for(12.0, 43, 1.0, 11.0, 0), 12.0);
        // the zoom's bounds hold
        assert_eq!(font_for(5.0, 20, 9.0, 11.0, 43), 22.0);
    }

    #[test]
    fn all_selects_the_rows_in_view_of_a_program_held_tall() {
        // vim held a thousand rows tall: its text, then `~` to the foot
        let mut tall = Pane::new(20, 1000);
        tall.feed(b"\x1b[?1049h\x1b[1;1Hone\r\ntwo\r\nthree\r\n~\r\n~");
        select_screen(&mut tall, 1..3).unwrap();
        assert_eq!(tall.selected_text().as_deref(), Some("two\nthree"));
        // nothing in view known: the whole screen, all thousand rows
        select_screen(&mut tall, 0..0).unwrap();
        let all = tall.selected_text().unwrap();
        assert!(all.starts_with("one\ntwo\nthree\n~\n~"));
        assert!(all.lines().count() > 900);

        // at its own size (and the primary screen) All is the whole document
        let mut own = Pane::new(20, 5);
        own.feed(b"\x1b[?1049h\x1b[1;1Hone\r\ntwo\r\nthree");
        select_screen(&mut own, 1..2).unwrap();
        assert_eq!(own.selected_text().unwrap().trim_end(), "one\ntwo\nthree");
        let mut primary = Pane::new(20, 3);
        primary.feed(b"a\r\nb\r\nc\r\nd\r\ne");
        select_screen(&mut primary, 3..5).unwrap();
        assert_eq!(primary.selected_text().as_deref(), Some("a\nb\nc\nd\ne"));
    }
}
