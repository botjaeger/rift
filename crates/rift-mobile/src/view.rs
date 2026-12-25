//! A native view's GPU surface and its frame: the platform layer owns the
//! scroll physics and calls [`View::set_scroll`] then [`View::render`] once
//! per display frame; nothing here waits on the network.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use rift_renderer::glyphon::{TextArea, TextBounds};
use rift_renderer::{Gpu, QuadPipeline, Scene, SpritePipeline, TextEngine};

use crate::emoji::EmojiCache;
use crate::find::Found;
use crate::select::{Cell, End};

/// The fitted text size's bounds, in points, and the zoom's.
pub const MIN_FONT: f32 = 7.0;
pub const MAX_FONT: f32 = 14.0;
pub const MIN_ZOOM: f32 = 0.6;
pub const MAX_ZOOM: f32 = 2.0;
/// The primary screen's text size at zoom 1, in points: the size the app
/// counts the columns it asks the computer for at (`FIT_BASE_FONT`).
pub const WRAP_FONT: f32 = 11.0;
/// A handle answers a touch this wide around its knob (points).
const HANDLE_REACH: f32 = 44.0;

use crate::chrome::{FADE, LongLines, SWITCH_REACH};
use crate::render::{self, Cells, Fold, PAD_X, Palette};
use crate::term::Pane;
use crate::typing::Shown;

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

/// The terminal as the stream left it (a poisoned lock still holds a usable
/// grid).
fn real(pane: &SharedPane) -> MutexGuard<'_, Pane> {
    pane.lock().unwrap_or_else(|e| e.into_inner())
}

/// The terminal as a view shows it.
fn show(pane: &SharedPane) -> Shown<'_> {
    Shown::new(real(pane))
}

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
    /// The pane's fold ([`render::fold`]) or its layout
    /// ([`crate::chrome::place_as`]), and what they were worked out for: the
    /// output's generation, its rows, the view's height and width, the text
    /// size, what long lines do, whether a guess is on it.
    #[allow(clippy::type_complexity)]
    fold: std::cell::RefCell<(
        (u64, usize, u32, u32, u32, LongLines, bool),
        Fold,
        Option<Arc<crate::chrome::Chrome>>,
    )>,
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
    /// The platform magnifies the dragged text itself (iOS: the system's
    /// UITextLoupeSession): the core draws no loupe of its own.
    pub system_loupe: bool,
    /// The display's frame budget in ms (8.3 at 120 Hz).
    pub budget_ms: f32,
    /// Benches only: every frame sleeps this long, the negative control
    /// that proves the slow-frame and hitch counters see a stall.
    pub stall_ms: u32,
    pub stats: FrameStats,
    /// Colour emoji the platform draws (on for Android).
    pub emoji: EmojiCache,
    /// Find's query and matches (none while Find is closed).
    found: Found,
    /// How far round a running block's ring is (0..1).
    turn: f32,
    /// A place in the document kept over a new layout ([`Port::place`]).
    place: Option<(Cell, f32)>,
    /// What lines wider than the view do, and how many times the app chose
    /// that.
    long: LongLines,
    asked: u32,
}

impl View {
    pub fn new(gpu: Gpu, width: f32, height: f32, scale: f32, font_size: f32) -> View {
        let format = gpu.config.format;
        let quads = QuadPipeline::new(&gpu.device, format);
        let sprites = SpritePipeline::new(&gpu.device, format);
        let mut text = TextEngine::new(&gpu.device, &gpu.queue, format);
        let cells = Cells::new(&mut text, font_size);
        let per_pt = text.mono_cell_width(100.0) / 100.0;
        let cols = (((width - PAD_X * 2.0) / cells.width).floor() as usize).max(2);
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
            fold: std::cell::RefCell::new((
                (u64::MAX, 0, 0, 0, 0, LongLines::Auto, false),
                Fold::NONE,
                None,
            )),
            per_pt,
            width,
            height,
            scale,
            scroll_y: 0.0,
            scroll_x: 0.0,
            preview: 1.0,
            handles: false,
            loupe: None,
            system_loupe: false,
            budget_ms: 1000.0 / 60.0,
            stall_ms: 0,
            stats: FrameStats::default(),
            emoji: EmojiCache::default(),
            found: Found::default(),
            turn: 0.0,
            place: None,
            long: LongLines::Auto,
            asked: 0,
        }
    }

    /// The app's choice for lines wider than the view, its `asked`th: a new
    /// one ends the blocks' own switches ([`crate::blocks::Marks::ask`]).
    /// Returns the scroll offset that keeps the view's first row.
    pub fn set_long_lines(&mut self, long: LongLines, asked: u32) -> f32 {
        self.wrap_again(|v, pane| {
            (v.long, v.asked) = (long, asked);
            pane.marks.ask(asked)
        })
    }

    /// A tap at a point of the view: on a block's switch its long lines wrap,
    /// or no longer do. Returns the scroll offset that keeps the view's first
    /// row; None off the switches.
    pub fn switch_wrap_at(&mut self, x: f32, y: f32) -> Option<f32> {
        let (id, wraps) = {
            let pane = self.pane();
            self.port(&pane).switch_at(x, y)?
        };
        Some(self.wrap_again(|_, pane| {
            pane.marks.set_wrap(id, !wraps);
            true
        }))
    }

    /// Whether a point of the view is on a block's switch.
    pub fn on_switch(&self, x: f32, y: f32) -> bool {
        let pane = self.pane();
        self.port(&pane).switch_at(x, y).is_some()
    }

    /// The switches in view, for a screen reader: where a finger reaches
    /// each (`[left, top, right, bottom]`), whether long lines wrap, and its
    /// block's command.
    pub fn switches(&self) -> Vec<([f32; 4], bool, String)> {
        let pane = self.pane();
        self.port(&pane).switches(self.width)
    }

    /// `change`s what decides how rows wrap (true: a block's own switch); the
    /// row under the header kept at the view's top (or at the top) stays
    /// there.
    fn wrap_again(&mut self, change: impl FnOnce(&mut View, &mut Pane) -> bool) -> f32 {
        let pane = Arc::clone(&self.pane);
        let mut pane = show(&pane);
        let port = self.port(&pane);
        let y = port.stuck_h();
        let place = port.hold(&pane, y);
        if change(self, &mut pane) {
            pane.generation += 1;
        }
        let port = self.port(&pane);
        let end = render::content_height(&pane, &port.cells) * port.k - port.height;
        (port.held(&pane, place) - y).clamp(0.0, end.max(0.0))
    }

    /// The block whose output moves sideways under a finger at view point
    /// `y`: its id, how far it is moved and the most it can be, in points.
    pub fn side_under(&self, y: f32) -> Option<(u64, f32, f32)> {
        let pane = self.pane();
        self.port(&pane).side_under(&pane, y)
    }

    /// Block `id`'s output is `x` points moved sideways.
    pub fn set_side(&mut self, id: u64, x: f32) {
        let cells = x / self.preview / self.cells.width;
        self.pane().marks.set_side(id, cells);
    }

    /// How tall the header kept at the view's top is, in points; 0 without
    /// one.
    pub fn stuck_height(&self) -> f32 {
        let pane = self.pane();
        self.port(&pane).stuck_h()
    }

    /// Moves an unwrapped output so the current match on it is in the view.
    fn show_match(&mut self) {
        let Some(m) = self.found.current() else {
            return;
        };
        let pane = Arc::clone(&self.pane);
        let mut pane = show(&pane);
        if let Some((id, x)) = self
            .port(&pane)
            .side_for(&pane, (m.start, m.end), self.width)
        {
            pane.marks.set_side(id, x / self.preview / self.cells.width);
        }
    }

    /// Keep the place in the document at view point `y`, before a new text
    /// size or width wraps its rows again: [`View::place`] finds it.
    pub fn hold_place(&mut self, y: f32) {
        let pane = Arc::clone(&self.pane);
        let pane = show(&pane);
        self.place = Some(self.port(&pane).hold(&pane, y));
    }

    /// Where the kept place is now, in drawn points from the document's top.
    pub fn place(&self) -> Option<f32> {
        let pane = self.pane();
        Some(self.port(&pane).held(&pane, self.place?))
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

    /// The terminal as this view shows it, locked: with what was typed and
    /// is not answered yet ([`Shown`]).
    pub fn pane(&self) -> Shown<'_> {
        show(&self.pane)
    }

    /// The terminal as the stream left it, locked.
    pub fn fed_pane(&self) -> MutexGuard<'_, Pane> {
        real(&self.pane)
    }

    /// Changes to the picture since the view started; looked at once a
    /// frame, so a guess turns late (or goes) without output too.
    pub fn generation(&self) -> u64 {
        let mut pane = self.fed_pane();
        pane.typing_tick();
        pane.generation
    }

    /// A handle to the terminal for whatever feeds it.
    pub fn shared_pane(&self) -> SharedPane {
        Arc::clone(&self.pane)
    }

    /// The terminal as a stored snapshot (snapshot.rs) of at most
    /// `max_bytes`; None while it holds nothing from the computer.
    pub fn snapshot(&self, max_bytes: usize) -> Option<String> {
        self.fed_pane().snapshot(max_bytes)
    }

    /// Paints a stored snapshot until the computer's repaint replaces it:
    /// only into a terminal nothing fed yet (never over live output), and
    /// only a snapshot this version wrote. Whether it was painted.
    pub fn restore(&mut self, data: &[u8]) -> bool {
        crate::snapshot::restore(&mut self.fed_pane(), data)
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
        let pane = self.pane();
        render::content_height(&pane, &self.geo(&pane)) * self.preview
    }

    /// Where the view rests while it follows the newest output, in drawn
    /// points from the document's top ([`follow_offset`]).
    pub fn follow_offset(&self) -> f32 {
        let k = self.preview;
        let pane = self.pane();
        follow_offset(&pane, &self.geo(&pane), self.height / k) * k
    }

    /// Find `query` (empty: Find closed, no matches); the current match is
    /// the newest. Returns the count.
    pub fn find(&mut self, query: &str) -> usize {
        let pane = Arc::clone(&self.pane);
        let pane = show(&pane);
        self.found.set(&pane, query);
        drop(pane);
        self.show_match();
        self.found.matches.len()
    }

    /// Find again after the document changed (no-op while Find is closed).
    pub fn find_refresh(&mut self) -> usize {
        let pane = Arc::clone(&self.pane);
        let pane = show(&pane);
        self.found.refresh(&pane);
        self.found.matches.len()
    }

    /// The next match (`delta` 1) or the previous (-1), round past the ends.
    pub fn find_step(&mut self, delta: i32) {
        let pane = Arc::clone(&self.pane);
        let pane = show(&pane);
        self.found.step(delta, &pane);
        drop(pane);
        self.show_match();
    }

    /// Find's count and the current match's index (0 with none).
    pub fn find_state(&self) -> (usize, usize) {
        (self.found.matches.len(), self.found.current)
    }

    /// The current match's box in view points, `[left, top, right, bottom]`
    /// (as [`selection_box`]); None without one.
    pub fn find_bounds(&self) -> Option<[f32; 4]> {
        let m = self.found.current()?;
        let pane = self.pane();
        Some(self.port(&pane).selection_box(&pane, (m.start, m.end)))
    }

    /// The document's width in points: the pane's columns at this size on
    /// the alternate screen; the primary one wraps to the view.
    pub fn content_width(&self) -> f32 {
        let pane = self.pane();
        if !pane.alt_screen() {
            return self.width;
        }
        self.cells.doc_width(pane.cols()) * self.preview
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
        fitted_size(self.width, self.pane().cols(), self.per_pt, zoom)
    }

    /// The size to draw at for `zoom`: [`WRAP_FONT`] times it on the primary
    /// screen, whose rows wrap. A full-screen program's ([`font_for`]):
    /// fitted to the width, or the size the computer counted when it sized
    /// the program for this view (`fit_cols` columns at `fit_font` pt for
    /// zoom 1; 0 when not).
    pub fn font_size_for(&self, zoom: f32, fit_font: f32, fit_cols: u32) -> f32 {
        let (alt, cols) = {
            let pane = self.pane();
            (pane.alt_screen(), pane.cols())
        };
        if !alt {
            return zoomed(WRAP_FONT, zoom);
        }
        font_for(self.fitted_font_size(zoom), cols, zoom, fit_font, fit_cols)
    }

    /// The document cell under a point of the view (points).
    pub fn cell_at(&self, x: f32, y: f32) -> Cell {
        let pane = self.pane();
        self.port(&pane).cell_at(&pane, x, y)
    }

    /// The selection handle within reach (44 pt) of a point, nearest first.
    pub fn handle_at(&self, x: f32, y: f32) -> Option<End> {
        let pane = self.pane();
        let (a, b) = pane.selection()?;
        let port = self.port(&pane);
        let top = port.stuck_h();
        let dist = |c: Cell, end: End| {
            let [kx, ky] = port.knob_at(&pane, c, end);
            if top > 0.0 && ky < top {
                // under the header kept at the top: not drawn
                return f32::MAX;
            }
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
        let mut pane = self.pane();
        let cell = self.port(&pane).cell_on(&pane, x, y)?;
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
        if !self.system_loupe {
            self.loupe = Some(([x, y], cell));
        }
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

    /// The selection's box in view points, `[left, top, right, bottom]`
    /// ([`selection_box`]); None without a selection.
    pub fn selection_bounds(&self) -> Option<[f32; 4]> {
        let pane = self.pane();
        let ends = pane.selection()?;
        Some(self.port(&pane).selection_box(&pane, ends))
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
        let pane = self.pane();
        pane.link_at(self.port(&pane).cell_on(&pane, x, y)?)
    }

    /// What a screen reader says of document row `row` ([`row_label`]).
    pub fn row_label(&self, row: usize) -> Option<String> {
        let pane = self.pane();
        row_label(&pane, &self.geo(&pane), row)
    }

    /// Rows `first..last` of the document as text, for screen readers.
    pub fn row_texts(&self, first: usize, last: usize) -> Vec<String> {
        let pane = self.pane();
        (first..last.min(pane.total_rows()))
            .map(|r| pane.row_text(r))
            .collect()
    }

    /// The document row a program held tall works at, which the view keeps
    /// in sight ([`work_row`]: the cursor's, a pager's page top).
    pub fn cursor_row(&self) -> usize {
        work_row(&self.pane())
    }

    /// The screen's last `max_rows` rows with text, as [`screen_text`].
    pub fn screen_text(&self, max_rows: usize) -> String {
        screen_text(&self.pane(), max_rows)
    }

    /// The document rows the view shows now: `first..last`.
    pub fn visible_rows(&self) -> std::ops::Range<usize> {
        let pane = self.pane();
        self.port(&pane).visible_rows(&pane)
    }

    /// A row's top in view points (for a screen reader's element frame).
    pub fn row_top(&self, row: usize) -> f32 {
        let pane = self.pane();
        self.port(&pane).row_top(row)
    }

    /// Its bottom: a wrapped row takes several drawn ones.
    pub fn row_bottom(&self, row: usize) -> f32 {
        let pane = self.pane();
        self.port(&pane).row_bottom(row)
    }

    pub fn row_height(&self) -> f32 {
        self.cells.height * self.preview
    }

    /// The document as the view shows it now.
    fn port(&self, pane: &Pane) -> Port {
        Port {
            cells: self.geo(pane),
            scroll_x: self.scroll_x,
            scroll_y: self.scroll_y,
            height: self.height,
            k: self.preview,
        }
    }

    /// The cells with the pane's fold ([`render::fold`]), worked out again
    /// only when the output, its rows, the view's size or the text's changed.
    fn geo(&self, pane: &Pane) -> Cells {
        let view_h = self.height / self.preview;
        let view_w = self.width / self.preview;
        let key = (
            pane.generation,
            pane.total_rows(),
            view_h.to_bits(),
            view_w.to_bits(),
            self.cells.font_size.to_bits(),
            self.long,
            pane.guessing(),
        );
        let mut held = self.fold.borrow_mut();
        if held.0 != key {
            let view = [view_w, view_h];
            let chrome = crate::chrome::place_as(pane, &self.cells, view, self.long).map(Arc::new);
            *held = (key, render::fold(pane, &self.cells, view_h), chrome);
        }
        Cells {
            fold: held.1,
            chrome: held.2.clone(),
            ..self.cells.clone()
        }
    }

    /// A tap at a point of the view: on a block's header it selects the
    /// block, or unselects it (each block on its own, as on the desktop).
    /// Whether it was a header.
    pub fn select_block_at(&mut self, y: f32) -> bool {
        let pane = Arc::clone(&self.pane);
        let mut pane = show(&pane);
        let Some(id) = self.port(&pane).header_at(y) else {
            return false;
        };
        pane.marks.toggle(id);
        pane.generation += 1;
        true
    }

    /// Turn a running block's ring to `turn` (0..1). True while one shows,
    /// so the host draws again; nothing to draw otherwise.
    pub fn spin(&mut self, turn: f32) -> bool {
        self.turn = turn.rem_euclid(1.0);
        let pane = Arc::clone(&self.pane);
        let pane = show(&pane);
        let k = self.preview;
        let (top, height) = (self.scroll_y / k, self.height / k);
        self.geo(&pane)
            .chrome
            .as_ref()
            .is_some_and(|c| c.ring_shows(top, top + height))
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
        let mut pane = show(&pane);
        // another terminal may show since the app chose (a stored one, the
        // shell under a program's picture)
        if pane.marks.ask(self.asked) {
            pane.generation += 1;
        }
        let cells = self.geo(&pane);
        render::draw(
            &pane,
            &self.palette,
            &mut self.text,
            &cells,
            render::Viewport {
                scroll_y: self.scroll_y / k,
                width,
                height,
                scale: self.scale * k,
                scroll_x: self.scroll_x / k,
                handles: self.handles,
                loupe: self.loupe,
                find: Some(&self.found),
                turn: self.turn,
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

/// The pane's text digest, as the desktop dump's `term_digest` (the
/// connection's digest and the view's are this one).
pub fn digest(pane: &Pane) -> String {
    crate::conn::digest::text_digest(&pane.term, crate::conn::digest::HISTORY)
}

/// The document row the cursor is on (0 = the oldest history row): where a
/// program held tall works, so the view can show it there and not at the
/// bottom of its thousand rows.
pub fn cursor_row(pane: &Pane) -> usize {
    pane.history_rows() + usize::try_from(pane.term.grid().cursor.point.line.0).unwrap_or(0)
}

/// The row a full-screen program works at, which a view showing it held
/// tall keeps in sight: its cursor's, except a pager's (less, man, git's
/// pager): its cursor sits in the prompt on the screen's last row, under a
/// page drawn from the screen's first row, and the page's top is what it
/// shows first, as the computer's window does. A short document's page is
/// its lines, then `~` filler down to that prompt a thousand rows down.
/// A program that hides the cursor (Claude Code draws its own) works at its
/// newest rows (its last row with text): its hidden cursor is no place to show,
/// and moving it while the program redraws jumped the view up the document.
pub fn work_row(pane: &Pane) -> usize {
    let cursor = cursor_row(pane);
    if pane.alt_screen() && !pane.cursor_shown() {
        (0..pane.total_rows())
            .rev()
            .find(|&r| !pane.row_text(r).is_empty())
            .unwrap_or(cursor)
    } else if pane.alt_screen() && cursor + 1 == pane.total_rows() {
        pane.history_rows()
    } else {
        cursor
    }
}

/// The newest row that holds anything: the cursor's, or a row with text
/// under it (a completion menu, a status line).
pub fn last_used_row(pane: &Pane) -> usize {
    let cursor = cursor_row(pane);
    (cursor + 1..pane.total_rows())
        .rev()
        .find(|&r| !pane.row_text(r).is_empty())
        .unwrap_or(cursor)
}

/// Where a view `view_h` points tall rests while it follows the newest
/// output (points from the document's top): the document's end, its last row in
/// use at the bottom (`c`'s layout leaves a shell's blank rows under its prompt
/// out, and puts a short document at the view's bottom).
pub fn follow_offset(pane: &Pane, c: &Cells, view_h: f32) -> f32 {
    (render::content_height(pane, c) - view_h).max(0.0)
}

/// The text size that fits `cols` columns (`per_pt` wide a point of size)
/// between the insets of a view `width` points wide, kept between 7 and 14
/// pt, times `zoom`.
pub fn fitted_size(width: f32, cols: usize, per_pt: f32, zoom: f32) -> f32 {
    let fit = (width - 2.0 * PAD_X) / (cols.max(1) as f32 * per_pt);
    // 5 % steps: a pinch re-lays the cells a dozen times, not on every
    // touch event; 100 % stays the exact fit
    let zoom = (zoom.clamp(MIN_ZOOM, MAX_ZOOM) * 20.0).round() / 20.0;
    fit.clamp(MIN_FONT, MAX_FONT) * zoom
}

/// The document as a view shows it: every point of the view to a cell of the
/// pane and back. Points are drawn ones: scrolled, and `k` times the laid-out
/// cells' while a pinch previews them.
pub struct Port {
    pub cells: Cells,
    pub scroll_x: f32,
    pub scroll_y: f32,
    /// The view's height.
    pub height: f32,
    pub k: f32,
}

impl Port {
    /// The document cell under a point.
    pub fn cell_at(&self, pane: &Pane, x: f32, y: f32) -> Cell {
        let k = self.k;
        self.cells
            .cell_at(pane, x / k, (y + self.scroll_y) / k, self.scroll_x / k)
    }

    /// The document point drawn at `y`: a header kept at the view's top is
    /// over the rows there.
    fn drawn_y(&self, y: f32) -> f32 {
        let (y, top) = (y / self.k, self.scroll_y / self.k);
        match &self.cells.chrome {
            Some(c) => c.drawn_y(y, top),
            None => y + top,
        }
    }

    /// The cell drawn at a point, if any ([`Cells::cell_on`]).
    pub fn cell_on(&self, pane: &Pane, x: f32, y: f32) -> Option<Cell> {
        let k = self.k;
        self.cells
            .cell_on(pane, x / k, self.drawn_y(y), self.scroll_x / k)
    }

    /// The block whose header is at `y`.
    pub fn header_at(&self, y: f32) -> Option<u64> {
        let chrome = self.cells.chrome.as_ref()?;
        Some(chrome.header_under(self.drawn_y(y))?.id)
    }

    /// How tall the header kept at the view's top is.
    pub fn stuck_h(&self) -> f32 {
        let chrome = self.cells.chrome.as_ref();
        chrome.map_or(0.0, |c| c.stuck_h(self.scroll_y / self.k)) * self.k
    }

    /// The block whose switch a finger at a point reaches, and whether its
    /// long lines wrap.
    pub fn switch_at(&self, x: f32, y: f32) -> Option<(u64, bool)> {
        let c = self.cells.chrome.as_ref()?;
        let (x, top) = (x / self.k, self.scroll_y / self.k);
        // the header kept at the top first: its switch reaches past its band
        let at = |b: &crate::chrome::Placed| (b.id, b.flat.is_none());
        let stuck = c.stuck(top).and_then(|b| {
            let y = y / self.k + top - b.down(top);
            c.switch_under(&self.cells, x, y).filter(|s| s.id == b.id)
        });
        stuck
            .or_else(|| {
                let b = c.switch_under(&self.cells, x, y / self.k + top)?;
                (b.down(top) == 0.0).then_some(b)
            })
            .map(at)
    }

    /// [`View::switches`] of a view `width` points wide.
    pub fn switches(&self, width: f32) -> Vec<([f32; 4], bool, String)> {
        let Some(c) = &self.cells.chrome else {
            return Vec::new();
        };
        let top = self.scroll_y / self.k;
        let boxed = |b: &crate::chrome::Placed| {
            let [x, y, w, h] = b.switch(&self.cells, width / self.k)?;
            let y = y + b.down(top) - top;
            if y + h <= 0.0 || y >= self.height / self.k {
                return None;
            }
            let (mx, my) = (x + w / 2.0, y + h / 2.0);
            let [rx, ry] = SWITCH_REACH.map(|r| r / 2.0);
            let area = [mx - rx, my - ry, mx + rx, my + ry].map(|v| v * self.k);
            Some((area, b.flat.is_none(), b.command.clone()))
        };
        c.blocks.iter().filter_map(boxed).collect()
    }

    /// [`View::side_under`].
    pub fn side_under(&self, pane: &Pane, y: f32) -> Option<(u64, f32, f32)> {
        if y < self.stuck_h() {
            return None;
        }
        let chrome = self.cells.chrome.as_ref()?;
        let (id, side, max) = chrome.flat_under(pane, (y + self.scroll_y) / self.k)?;
        Some((id, side * self.k, max * self.k))
    }

    /// The block whose output must move sideways to show `ends` in a view
    /// `width` points wide, and how far then; None when they are in view, or
    /// on rows that wrap.
    pub fn side_for(&self, pane: &Pane, ends: (Cell, Cell), width: f32) -> Option<(u64, f32)> {
        let b = self.cells.chrome.as_ref()?.flat_at(ends.0.row)?;
        let max = b.flat? * self.k;
        let side = self.cells.chrome.as_ref()?.side_at(pane, ends.0.row) * self.k;
        let [left, _] = self.knob_at(pane, ends.0, End::Start);
        let [right, _] = self.knob_at(pane, ends.1, End::End);
        // clear of the fades, and of the end the fade does not reach
        let left_free = if side > 0.0 { FADE } else { 0.0 };
        let right_free = if side < max { width - FADE } else { width };
        if left >= left_free && right <= right_free {
            return None;
        }
        Some((b.id, (side + left - 1.5 * FADE).clamp(0.0, max)))
    }

    /// Where a handle's knob sits.
    pub fn knob_at(&self, pane: &Pane, c: Cell, end: End) -> [f32; 2] {
        let k = self.k;
        render::knob_at(
            pane,
            &self.cells,
            self.scroll_x / k,
            self.scroll_y / k,
            c,
            end,
        )
        .map(|v| v * k)
    }

    pub fn selection_box(&self, pane: &Pane, ends: (Cell, Cell)) -> [f32; 4] {
        let k = self.k;
        selection_box(
            pane,
            &self.cells,
            self.scroll_x / k,
            self.scroll_y / k,
            ends,
        )
        .map(|v| v * k)
    }

    /// The document rows in view: `first..last`.
    pub fn visible_rows(&self, pane: &Pane) -> std::ops::Range<usize> {
        let rows = self.cells.rows(pane);
        let (top, bottom) = (
            (self.scroll_y + self.stuck_h()) / self.k,
            (self.scroll_y + self.height) / self.k,
        );
        // a row that only touches an edge is not in view (nor one whose
        // block's padding is all that shows)
        let mut first = self.cells.row_at(top);
        if self.cells.row_y(first) + self.cells.row_h(first) <= top + 0.5 {
            first += 1;
        }
        let mut last = match &self.cells.chrome {
            Some(c) => c.last_row_at(pane, bottom - 0.5),
            None => self.cells.row_at(bottom - 0.5),
        };
        if self.cells.row_y(last) < bottom - 0.5 {
            last += 1;
        }
        first.min(rows)..last.clamp(first.min(rows), rows)
    }

    pub fn row_top(&self, row: usize) -> f32 {
        self.cells.row_y(row) * self.k - self.scroll_y
    }

    /// The place in the document at view point `y`: the cell its row starts
    /// at, and how far under that row's top it is, in rows.
    pub fn hold(&self, pane: &Pane, y: f32) -> (Cell, f32) {
        // the row's first cell, also of one moved sideways
        let cell = self.cell_at(pane, f32::NEG_INFINITY, y);
        let top = self.cells.spot(pane, cell, false, 0.0)[1];
        (
            cell,
            ((y + self.scroll_y) / self.k - top) / self.cells.height,
        )
    }

    /// Where a place is in this layout, in drawn points from the document's
    /// top.
    pub fn held(&self, pane: &Pane, (cell, under): (Cell, f32)) -> f32 {
        let top = self.cells.spot(pane, cell, false, 0.0)[1];
        (top + under * self.cells.height) * self.k
    }

    /// The bottom of the last drawn row with cells of `row`.
    pub fn row_bottom(&self, row: usize) -> f32 {
        (self.cells.row_y(row) + self.cells.row_h(row)) * self.k - self.scroll_y
    }
}

/// What a screen reader says of document row `row`: a block's header as it is
/// drawn (its command and what it came to, not the shell's prompt), else the
/// row's text. None for a row that is not drawn.
pub fn row_label(pane: &Pane, c: &Cells, row: usize) -> Option<String> {
    if row >= c.rows(pane) || c.folded(row) {
        return None;
    }
    let Some(b) = c.chrome.as_ref().and_then(|c| c.header_at(row)) else {
        return Some(pane.row_text(row));
    };
    Some(if b.inserted {
        format!("{}\n{}", b.label(), pane.row_text(row))
    } else {
        b.label()
    })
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

/// The box a selection from `a` to `b` covers in view points, `[left, top,
/// right, bottom]`: from its first row's top to its last row's bottom; on
/// one row from its first cell to its last, over several rows as drawn
/// their full width. Where the floating selection bar goes.
pub fn selection_box(
    pane: &Pane,
    c: &Cells,
    scroll_x: f32,
    scroll_y: f32,
    (a, b): (Cell, Cell),
) -> [f32; 4] {
    let [left, top] = c.spot(pane, a, false, scroll_x);
    let [right, last] = c.spot(pane, b, true, scroll_x);
    // over several rows as drawn (a command wraps in its header)
    let (left, right) = if last > top {
        (
            c.col_x(0.0) - c.sideways(scroll_x),
            c.col_x(c.cols(pane) as f32) - c.sideways(scroll_x),
        )
    } else {
        (left, right)
    };
    [left, top - scroll_y, right, last + c.height - scroll_y]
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
        zoomed(fit_font, zoom)
    } else {
        fitted
    }
}

/// `font` times the zoom, in tenths of a point.
fn zoomed(font: f32, zoom: f32) -> f32 {
    (font * zoom.clamp(MIN_ZOOM, MAX_ZOOM) * 10.0).round() / 10.0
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

    /// `cells` as a view `h` points tall lays `p` out (`View::geo`).
    fn laid(p: &Pane, cells: &Cells, h: f32) -> Cells {
        Cells {
            fold: render::fold(p, cells, h),
            chrome: crate::chrome::place(p, cells, [390.0, h]).map(Arc::new),
            ..cells.clone()
        }
    }

    /// The last used row's bottom in a view `h` points tall that follows.
    fn foot(p: &Pane, c: &Cells, h: f32) -> f32 {
        c.row_y(last_used_row(p)) + c.height - follow_offset(p, c, h)
    }

    #[test]
    fn short_output_sits_at_the_views_bottom_and_grows_upward() {
        let c = cells10();
        // a fresh shell: one prompt line of a 40-row screen, 8 pt off the bottom
        let mut p = Pane::new(40, 40);
        p.feed(b"$ ");
        for h in [416.0, 300.0, 100.0] {
            let g = laid(&p, &c, h);
            assert_eq!(foot(&p, &g, h), h - 8.0, "{h}");
            // the blank rows under it are no content: nothing to scroll
            assert_eq!(render::content_height(&p, &g), h);
        }
        let top = |p: &Pane| laid(p, &c, 416.0).row_y(0);
        let one = top(&p);
        p.feed(b"ls\r\nfile\r\n$ ");
        assert_eq!(top(&p), one - 2.0 * c.height, "it grows upward");
        // output past the view: the newest row at the bottom, the rest above
        for i in 0..20 {
            p.feed(format!("line {i}\r\n").as_bytes());
        }
        let g = laid(&p, &c, 100.0);
        assert_eq!((g.row_y(0), foot(&p, &g, 100.0)), (c.pad, 92.0));
        assert_eq!(
            render::content_height(&p, &g),
            2.0 * c.pad + 23.0 * c.height
        );
        // a menu drawn under the prompt counts
        p.feed(b"\x1b[s\x1b[30;1Hmenu\x1b[u");
        assert_eq!(last_used_row(&p), 29);
        assert_eq!(foot(&p, &laid(&p, &c, 100.0), 100.0), 92.0);
        // long history: as before, from its first row, following its end
        let mut long = Pane::new(40, 10);
        for i in 0..200 {
            long.feed(format!("line {i}\r\n").as_bytes());
        }
        let g = laid(&long, &c, 416.0);
        assert_eq!(g.row_y(0), c.pad);
        assert_eq!(foot(&long, &g, 416.0), 408.0);
    }

    #[test]
    fn short_blocks_sit_at_the_views_bottom_too() {
        let c = cells10();
        let p = crate::chrome::tests::fed(2, false);
        for h in [600.0, 300.0] {
            let g = laid(&p, &c, h);
            assert_eq!(render::content_height(&p, &g), h);
            // 12 pt under the last output, as on the board
            assert_eq!(foot(&p, &g, h), h - crate::chrome::PAD_BOTTOM);
            assert!(!g.chrome.as_ref().unwrap().blocks[0].hairline);
        }
        // taller than the view: from its top, following its end
        let g = laid(&p, &c, 60.0);
        assert_eq!(g.row_y(0), crate::chrome::PAD_TOP);
        assert_eq!(foot(&p, &g, 60.0), 60.0 - crate::chrome::PAD_BOTTOM);
    }

    #[test]
    fn full_screen_programs_fill_from_the_top() {
        let c = cells10();
        let mut own = Pane::new(40, 20);
        own.feed(b"$ htop\r\n\x1b[?1049h\x1b[Htop");
        let g = laid(&own, &c, 600.0);
        assert_eq!((g.row_y(0), g.row_at(9.0)), (c.pad, 0));
        // every row of its screen counts, blank or not
        assert_eq!(render::content_height(&own, &g), 216.0);
        assert_eq!(follow_offset(&own, &g, 100.0), 116.0);
        // held tall
        own.resize(40, 1000);
        let g = laid(&own, &c, 600.0);
        assert_eq!(g.row_y(0), c.pad);
        assert_eq!(render::content_height(&own, &g), 10_016.0);
    }

    // ⌃L: the old rows go to history; the prompt starts over at the bottom, with nothing over it
    #[test]
    fn a_cleared_screen_starts_afresh_with_its_history_out_of_sight() {
        let c = cells10();
        let blocks = |p: &mut Pane| {
            for i in 0..12 {
                p.feed(format!("\x1b]133;A\x07$ \x1b]133;B\x07c{i}\r\n\x1b]133;C;cmdline_url=c{i}\x07o\r\n\x1b]133;D;0\x07").as_bytes());
            }
        };
        for with_blocks in [false, true] {
            let mut p = Pane::new(40, 10);
            if with_blocks {
                blocks(&mut p);
            } else {
                for i in 0..30 {
                    p.feed(format!("old {i}\r\n").as_bytes());
                }
            }
            p.feed(b"\x1b[H\x1b[2J\x1b]133;A\x07$ ");
            let hist = p.history_rows();
            assert!(hist > 0 && p.fresh_row() == hist);
            for h in [80.0, 300.0] {
                let g = laid(&p, &c, h);
                let off = follow_offset(&p, &g, h);
                assert!(
                    g.row_y(hist - 1) + c.height <= off,
                    "history above the view"
                );
                assert!(foot(&p, &g, h) >= h - crate::chrome::PAD_BOTTOM);
                for r in 0..=hist {
                    if !g.folded(r) {
                        assert_eq!(g.row_at(g.row_y(r) + 1.0), r, "row {r}");
                    }
                }
            }
            // a reflow keeps its row; output past the view closes the space
            p.resize(30, 10);
            assert_eq!(p.fresh_row(), p.history_rows());
            for i in 0..40 {
                p.feed(format!("new {i}\r\n").as_bytes());
            }
            let at = p.fresh_row();
            let g = laid(&p, &c, 300.0);
            assert!(g.row_y(at) - g.row_y(at - 1) < 40.0);
        }
    }

    // ⌃L in zsh and bash: the prompt is drawn again with no 133;A of its own; the next command's
    // header stood on the old prompt's row, out of sight over its output
    #[test]
    fn a_command_after_a_cleared_screen_has_its_header_in_view() {
        let mut p = crate::chrome::tests::fed(6, false);
        p.feed(b"\x1b]133;D;0\x07\x1b]133;A\x07~ % \x1b]133;B\x07");
        p.feed(b"\x1b[H\x1b[2J~ % \x1b]133;B\x07");
        let open = p.marks.last().unwrap();
        assert_eq!(open.prompt, p.row_abs(p.fresh_row()));
        p.feed(b"ls\r\n\x1b]133;C;cmdline_url=ls\x07a b\r\n\x1b]133;D;0\x07");
        let g = laid(&p, &cells10(), 400.0);
        let b = g.chrome.as_ref().unwrap().blocks.last().unwrap().clone();
        assert_eq!((b.command.as_str(), b.row), ("ls", p.fresh_row()));
        assert!(b.header_y > follow_offset(&p, &g, 400.0));
        // a command that clears the screen itself keeps its header's row
        let row = p.fresh_row();
        p.feed(
            b"\x1b]133;A\x07~ % \x1b]133;B\x07w\r\n\x1b]133;C;cmdline_url=w\x07x\r\n\x1b[H\x1b[2Jy",
        );
        assert!(p.marks.last().unwrap().prompt < p.row_abs(p.fresh_row()));
        assert!(p.fresh_row() > row);
    }

    // the blank space over short output took its taps and holds to the first row: a link there
    // opened from anywhere above it, a hold picked a word far from the finger
    #[test]
    fn the_blank_space_over_short_output_holds_no_cell() {
        let mut plain = Pane::new(40, 30);
        plain.feed(b"https://example.com/x\r\n$ ");
        let mut cleared = Pane::new(40, 30);
        cleared.feed(&b"old\r\n".repeat(50));
        cleared.feed(b"\x1b[H\x1b[2J$ new");
        let mut blocks_cleared = crate::chrome::tests::fed(9, false);
        blocks_cleared.feed(b"\x1b]133;D;0\x07\x1b[H\x1b[2J\x1b]133;A\x07$ ");
        for p in [
            plain,
            cleared,
            crate::chrome::tests::fed(1, false),
            blocks_cleared,
            agent_tall(2),
        ] {
            let height = 600.0;
            let g = laid(&p, &cells10(), height);
            let port = Port {
                scroll_x: 0.0,
                scroll_y: follow_offset(&p, &g, height),
                cells: g,
                height,
                k: 1.0,
            };
            let first = port.visible_rows(&p).start;
            assert_eq!(first, p.fresh_row(), "no row over the view counts as shown");
            for y in [0.5, 20.0, port.row_top(first) - 12.0] {
                assert_eq!(port.cell_on(&p, 30.0, y), None, "{y}");
                // a handle dragged there goes to the nearest row shown
                assert_eq!(port.cell_at(&p, 30.0, y).row, first, "{y}");
            }
            let on = port.row_top(first) + 1.0;
            assert_eq!(port.cell_on(&p, 30.0, on), Some(port.cell_at(&p, 30.0, on)));
        }
        // a header over a command its rows do not hold: no word of the hidden prompt
        let mut p = Pane::new(40, 30);
        p.feed(b"\x1b]133;A\x07prompt here\r\n\x1b]133;C;cmdline_url=other\x07out\r\n");
        let g = laid(&p, &cells10(), 100.0);
        let y = g.chrome.as_ref().unwrap().blocks[0].header_y + 2.0;
        assert_eq!(g.cell_on(&p, 14.0, y, 0.0), None);
    }

    #[test]
    fn a_screen_reader_hears_each_drawn_row_once_as_it_is_drawn() {
        // a prompt of two rows: its header stands for both
        let mut p = Pane::new(40, 30);
        p.feed(b"\x1b]133;A\x07~/code\r\n$ \x1b]133;B\x07false\r\n\x1b]133;C;cmdline_url=false\x07out\r\n\x1b]133;D;1\x07\x1b]133;A\x07$ ");
        let g = laid(&p, &cells10(), 300.0);
        let said: Vec<_> = (0..p.total_rows()).map(|r| row_label(&p, &g, r)).collect();
        assert!(
            said[0]
                .as_deref()
                .unwrap()
                .starts_with("false, failed, exit code 1, ")
        );
        assert_eq!(said[1], None, "the prompt's second row is not drawn");
        assert_eq!(said[2].as_deref(), Some("out"));
        // the open prompt is not drawn: the message box is the input
        assert_eq!(said[3], None);
        assert!(said[4..].iter().all(Option::is_none), "nor the blank ones");
        // its element reaches to the next row's top: never empty for a drawn row
        for r in (0..3).filter(|&r| said[r].is_some()) {
            assert!(g.row_y(r + 1) - g.row_y(r) >= g.row_h(r));
        }
    }

    /// Around the height that fills the view, in one column and in a long
    /// history: every point of the view answers with a cell of the document,
    /// and the rows in view are the ones the follow position shows.
    #[test]
    fn every_length_of_output_fills_the_view_from_the_bottom() {
        for cols in [1, 40] {
            for lines in (0..45).chain([5000]) {
                let mut p = Pane::new(cols, 30);
                for _ in 0..lines {
                    p.feed(b"x\r\n");
                }
                let g = laid(&p, &cells10(), 300.0);
                let end = follow_offset(&p, &g, 300.0);
                for scroll_y in [0.0, end / 2.0, end] {
                    let port = Port {
                        cells: g.clone(),
                        scroll_x: 0.0,
                        scroll_y,
                        height: 300.0,
                        k: 1.0,
                    };
                    let rows = port.visible_rows(&p);
                    assert!(rows.len() <= 31, "{cols} {lines} {rows:?}");
                    if scroll_y == end {
                        assert_eq!(rows.end, last_used_row(&p) + 1, "{cols} {lines}");
                        let under = port.row_top(rows.end - 1) + 10.0;
                        assert!((288.0..=300.1).contains(&under), "{cols} {lines}: {under}");
                    }
                    for y in (-20..=340).step_by(7) {
                        let cell = port.cell_at(&p, 9.0, y as f32);
                        assert!(cell.row < p.total_rows() && cell.col < cols);
                    }
                }
            }
        }
    }

    /// Every point of the view goes to the cell drawn there and back: short
    /// and long output, with blocks and without, at each zoom, as the view's
    /// height changes (the keyboard), scrolled to the end, midway and to the
    /// top, and while a pinch previews a size.
    #[test]
    fn every_row_in_view_maps_to_its_cells_and_back() {
        let mut plain = Pane::new(40, 30);
        plain.feed(b"$ ls\r\nfile\r\n$ ");
        let mut long = Pane::new(40, 30);
        for i in 0..200 {
            long.feed(format!("line {i} of output\r\n").as_bytes());
        }
        let mut cleared = Pane::new(40, 30);
        cleared.feed(&b"old\r\n".repeat(50));
        cleared.feed(b"\x1b[H\x1b[2J$ new");
        let panes = [
            plain,
            long,
            cleared,
            crate::chrome::tests::fed(1, false),
            crate::chrome::tests::fed(30, true),
        ];
        let mut checked = 0;
        for (n, p) in panes.iter().enumerate() {
            for zoom in [0.6, 1.0, 2.0] {
                let font = 11.0 * zoom;
                let cells = Cells {
                    font_size: font,
                    width: font * 0.6,
                    height: (font * 1.4).round(),
                    ..cells10()
                };
                for (height, k) in [(620.0, 1.0), (280.0, 1.0), (620.0, 1.3), (280.0, 0.7)] {
                    let g = laid(p, &cells, height / k);
                    let content = render::content_height(p, &g) * k;
                    let end = follow_offset(p, &g, height / k) * k;
                    assert!((end - (content - height).max(0.0)).abs() < 0.1);
                    for scroll_y in [end, end / 2.0, 0.0] {
                        let port = Port {
                            cells: g.clone(),
                            scroll_x: 5.0,
                            scroll_y,
                            height,
                            k,
                        };
                        let what =
                            format!("pane {n} zoom {zoom} height {height} k {k} at {scroll_y}");
                        let rows = port.visible_rows(p);
                        assert!(rows.end <= last_used_row(p) + 1, "{what}");
                        if scroll_y == end {
                            assert_eq!(rows.end, last_used_row(p) + 1, "{what}");
                        }
                        for row in rows.clone().filter(|&r| !g.folded(r)) {
                            // in view: not above the view, nor under it
                            let top = port.row_top(row);
                            assert!(top + g.row_h(row) * k > 0.0, "{what} row {row}");
                            assert!(top < height, "{what} row {row}");
                        }
                        for row in rows.filter(|&r| !g.folded(r)) {
                            for col in [0, 3, 17] {
                                checked += 1;
                                let cell = Cell { row, col };
                                let [l, t, r, b] = port.selection_box(p, (cell, cell));
                                let at = port.cell_at(p, (l + r) / 2.0, (t + b) / 2.0);
                                let header = g.chrome.as_ref().and_then(|c| c.header_at(row));
                                if header.is_some() {
                                    // a header draws the command, not the prompt
                                    // before it: the same place maps back to itself
                                    assert_eq!(at.row, row, "{what}");
                                    let again = port.selection_box(p, (at, at));
                                    assert_eq!(again[1], t, "{what}");
                                    assert!(port.header_at((t + b) / 2.0).is_some());
                                } else {
                                    assert_eq!(at, cell, "{what}");
                                    assert!((t - port.row_top(row)).abs() < 0.01);
                                    assert_eq!(port.header_at((t + b) / 2.0), None);
                                }
                                // the handles sit on the box's corners
                                let [x0, y0] = port.knob_at(p, cell, End::Start);
                                let [x1, y1] = port.knob_at(p, cell, End::End);
                                assert_eq!([x0, y0, x1, y1], [l, t, r, b], "{what}");
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 2000, "{checked}");
    }

    /// A view `w` by `h` points at the end of `p`, its cells 6 pt wide.
    fn port_of(p: &Pane, w: f32, h: f32) -> Port {
        port_as(p, w, h, LongLines::Auto)
    }

    fn port_as(p: &Pane, w: f32, h: f32, long: LongLines) -> Port {
        let cells = Cells {
            fold: render::fold(p, &cells10(), h),
            chrome: crate::chrome::place_as(p, &cells10(), [w, h], long).map(Arc::new),
            ..cells10()
        };
        Port {
            scroll_x: 0.0,
            scroll_y: follow_offset(p, &cells, h),
            cells,
            height: h,
            k: 1.0,
        }
    }

    /// The middle of `cell` in the view.
    fn middle(port: &Port, p: &Pane, cell: Cell) -> [f32; 2] {
        let [x, y] = port.knob_at(p, cell, End::Start);
        [x + 3.0, y + 5.0]
    }

    // 20 columns: 24 pt of insets and 120 of text
    const NARROW: f32 = 144.0;

    #[test]
    fn a_selection_over_a_wrapped_rows_break_copies_one_line() {
        let mut p = Pane::new(80, 10);
        p.feed(b"alpha beta gamma delta epsilon\r\nnext");
        let port = port_of(&p, NARROW, 100.0);
        // "alpha beta gamma " | "delta epsilon"
        let (gamma, delta) = (Cell { row: 0, col: 11 }, Cell { row: 0, col: 21 });
        let (a, b) = (middle(&port, &p, gamma), middle(&port, &p, delta));
        assert_eq!((a[0], b[0]), (12.0 + 66.0 + 3.0, 12.0 + 24.0 + 3.0));
        assert_eq!(b[1] - a[1], 10.0, "the next drawn row");
        assert_eq!(port.cell_at(&p, a[0], a[1]), gamma);
        assert_eq!(port.cell_at(&p, b[0], b[1]), delta);
        p.select_word(gamma).unwrap();
        p.move_end(End::End, delta).unwrap();
        assert_eq!(p.selected_text().as_deref(), Some("gamma delta"));
        // the bar's box: both drawn rows, the text's whole width
        let [l, t, r, bottom] = port.selection_box(&p, p.selection().unwrap());
        assert_eq!((l, r, bottom - t), (12.0, 132.0, 20.0));
    }

    #[test]
    fn a_match_over_a_break_is_drawn_on_both_rows() {
        let mut p = Pane::new(80, 10);
        p.feed(b"alpha beta gamma delta epsilon");
        let mut found = Found::default();
        found.set(&p, "gamma delta");
        let m = found.current().expect("one match");
        let cols = m.cols_on(0, p.cols()).unwrap();
        let port = port_of(&p, NARROW, 100.0);
        let chrome = port.cells.chrome.as_ref().unwrap();
        let on: Vec<_> = chrome
            .drawn(&p, 0.0, 100.0)
            .into_iter()
            .flat_map(|(_, pieces)| pieces)
            .map(|c| c.cols.start.max(cols.start)..c.cols.end.min(cols.end))
            .collect();
        assert_eq!(on, [11..17, 17..22]);
        // its box is in view: Find scrolls to it
        let [_, t, _, b] = port.selection_box(&p, (m.start, m.end));
        assert!(t >= 0.0 && b <= 100.0 && b - t == 20.0);
    }

    #[test]
    fn a_link_over_a_break_opens_from_both_parts() {
        let url = "https://example.com/a/long/path";
        // wrapped by the phone alone, and by the computer too
        for cols in [80, 24] {
            let mut p = Pane::new(cols, 10);
            p.feed(format!("see {url} there").as_bytes());
            let port = port_of(&p, NARROW, 100.0);
            let mut rows = std::collections::BTreeSet::new();
            for i in 4..4 + url.len() {
                let cell = Cell {
                    row: i / cols,
                    col: i % cols,
                };
                let [x, y] = middle(&port, &p, cell);
                rows.insert(y as i32);
                let at = port.cell_on(&p, x, y).unwrap();
                assert_eq!(p.link_at(at).as_deref(), Some(url), "{cols}: {i}");
            }
            assert_eq!(rows.len(), 2, "{cols}");
        }
    }

    #[test]
    fn the_cursor_is_drawn_after_the_text_it_follows() {
        let mut p = Pane::new(80, 10);
        p.feed(b"$ echo alpha beta gamma");
        let spot = |p: &Pane| {
            let port = port_of(p, NARROW, 100.0);
            let cell = Cell {
                row: cursor_row(p),
                col: p.term.grid().cursor.point.column.0,
            };
            let [x, y] = port.knob_at(p, cell, End::Start);
            // exactly one drawn row holds it
            let chrome = port.cells.chrome.as_ref().unwrap();
            let drawn = chrome.drawn(p, 0.0, 1000.0);
            let held = drawn.iter().flat_map(|(_, c)| c);
            let held = held.filter(|c| c.row == cell.row && c.cols.contains(&cell.col));
            assert_eq!(held.count(), 1);
            (x, y)
        };
        // "$ echo alpha beta " | "gamma": five cells in, on the last row
        assert_eq!(spot(&p), (12.0 + 30.0, 82.0));
        // at the edge it goes to a row of its own
        p.feed(b"\r\n01234567890123456789");
        assert_eq!(spot(&p), (12.0, 82.0));
        // and it is back on the first row with a carriage return
        p.feed(b"\r");
        assert_eq!(spot(&p), (12.0, 82.0));
        p.feed(b"\r\n\x1b[A");
        assert_eq!(spot(&p).0, 12.0);
    }

    /// Wrapped output keeps its newest row at the view's bottom: as it grows,
    /// as the phone turns, and as the computer's window changes.
    #[test]
    fn the_view_follows_the_end_of_wrapped_output() {
        let mut p = Pane::new(80, 10);
        let ends = |p: &Pane, w: f32, h: f32| {
            let port = port_of(p, w, h);
            let last = last_used_row(p);
            assert_eq!(port.row_bottom(last), h - 8.0, "{w} {h}");
            assert_eq!(port.visible_rows(p).end, last + 1);
            port
        };
        for i in 0..60 {
            p.feed(format!("line {i} has words enough to wrap on a phone\r\n").as_bytes());
            ends(&p, NARROW, 200.0);
        }
        // turned: fewer drawn rows, the same end
        let tall = render::content_height(&p, &ends(&p, NARROW, 200.0).cells);
        let wide = render::content_height(&p, &ends(&p, 600.0, 100.0).cells);
        assert!(wide < tall / 2.0, "{wide} {tall}");
        // the computer's window narrower, then wider: the same lines here
        for cols in [30, 120] {
            p.resize(cols, 10);
            let port = ends(&p, NARROW, 200.0);
            assert_eq!(render::content_height(&p, &port.cells), tall, "{cols}");
        }
    }

    // scrolled up, a turn of the phone or a pinch kept the offset's share of the
    // document: with the rows wrapped again, that was another part of it
    #[test]
    fn the_place_read_stays_put_as_the_rows_wrap_again() {
        let mut p = Pane::new(80, 10);
        for i in 0..100 {
            let words = if i < 50 {
                "short"
            } else {
                "words enough to wrap twice on a phone"
            };
            p.feed(format!("line {i} {words}\r\n").as_bytes());
        }
        let mut port = port_of(&p, NARROW, 200.0);
        port.scroll_y /= 2.0;
        let y = 100.0;
        let read = port.cell_at(&p, 0.0, y);
        let place = port.hold(&p, y);
        for w in [600.0, 300.0] {
            let mut turned = port_of(&p, w, 200.0);
            turned.scroll_y = turned.held(&p, place) - y;
            assert_eq!(turned.cell_at(&p, 0.0, y).row, read.row, "{w}");
        }
        // the same layout: the very same point
        assert_eq!(port.held(&p, place) - port.scroll_y, y);
    }

    #[test]
    fn a_blocks_output_wraps_under_the_same_header() {
        let mut p = Pane::new(80, 30);
        p.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C;cmdline_url=ls\x07");
        // wide enough for the switch the long output's header has
        let header = |p: &Pane| {
            let port = port_of(p, 200.0, 60.0);
            let b = port.cells.chrome.as_ref().unwrap().blocks[0].clone();
            (
                b.header_h,
                b.band_h,
                b.lines,
                b.bottom - b.band_y - b.band_h,
            )
        };
        p.feed(b"one two\r\n\x1b]133;D;0\x07");
        let short = header(&p);
        assert_eq!(short.3, 10.0 + crate::chrome::PAD_BOTTOM);
        let mut q = Pane::new(80, 30);
        q.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C;cmdline_url=ls\x07");
        q.feed(b"one two three four five six seven\r\n\x1b]133;D;0\x07");
        let long = header(&q);
        assert_eq!((long.0, long.1, &long.2), (short.0, short.1, &short.2));
        assert_eq!(long.3, 20.0 + crate::chrome::PAD_BOTTOM, "two drawn rows");
    }

    #[test]
    fn the_fitted_text_runs_between_the_12_pt_insets() {
        // 55 columns of 0.6 em in 390 pt: 366 of them for the text
        let font = fitted_size(390.0, 55, 0.6, 1.0);
        assert!((font - 366.0 / 33.0).abs() < 0.001, "{font}");
        let c = Cells {
            font_size: font,
            width: font * 0.6,
            ..cells10()
        };
        assert_eq!(c.col_x(0.0), 12.0);
        assert!((c.doc_width(55) - 390.0).abs() < 0.01, "no sideways scroll");
        // plain output and a block's share the edge
        let p = crate::chrome::tests::fed(1, false);
        let g = laid(&p, &c, 300.0);
        assert!(g.chrome.is_some());
        let at = |row| g.spot(&p, Cell { row, col: 0 }, false, 0.0)[0];
        assert_eq!(at(1), 12.0);
        // the bounds and the zoom as before
        assert_eq!(fitted_size(390.0, 300, 0.6, 1.0), MIN_FONT);
        assert_eq!(fitted_size(390.0, 10, 0.6, 2.0), MAX_FONT * 2.0);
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

    // sweep D 2026-12-11: `seq 1 400 | less` held tall opened on a wall of `~` (rows 970-1000
    // of its thousand: the prompt and the filler over it), never the document's top
    #[test]
    fn a_pager_held_tall_is_shown_from_its_pages_top_not_its_prompt() {
        // less on a thousand rows: 400 lines, `~` filler, `(END)` and the cursor on the last row
        let mut less = Pane::new(20, 1000);
        less.feed(b"\x1b[?1049h\x1b[H");
        for i in 1..=400 {
            less.feed(format!("{i}\r\n").as_bytes());
        }
        for _ in 401..1000 {
            less.feed(b"~\r\n");
        }
        less.feed(b"(END)");
        assert_eq!(cursor_row(&less), 999);
        assert_eq!(work_row(&less), 0);
        assert_eq!(less.row_text(work_row(&less)), "1");
        // an agent's input box above its footer: its cursor
        let mut agent = Pane::new(20, 1000);
        agent.feed(b"\x1b[?1049h\x1b[1;1Hhead\x1b[999;1Hfooter\x1b[3;3H");
        assert_eq!(work_row(&agent), 2);
        // a shell at the bottom of its screen is no pager: the cursor
        let mut shell = Pane::new(20, 5);
        shell.feed(b"\x1b[5;1H$ ");
        assert_eq!(work_row(&shell), 4);
    }

    /// Claude Code held 1000 rows tall: `chat` rows of chat from the top,
    /// one blank row between messages, the input box and footer at the foot.
    fn agent_tall(chat: usize) -> Pane {
        let mut p = Pane::new(40, 1000);
        p.feed(b"\x1b[?1049h\x1b[?25l\x1b[H");
        for i in 0..chat {
            if i % 3 == 2 {
                p.feed(b"\r\n");
            } else {
                p.feed(format!("line {i}\r\n").as_bytes());
            }
        }
        p.feed(b"\x1b[996;1H-----\x1b[997;1H> \x1b[998;1H-----\x1b[1000;1Hmanual mode on");
        p
    }

    fn cells10() -> Cells {
        Cells {
            font_size: 10.0,
            width: 6.0,
            height: 10.0,
            pad: 8.0,
            fold: Fold::NONE,
            chrome: None,
        }
    }

    fn gap(start: usize, len: usize) -> render::Gap {
        render::Gap { start, len }
    }

    // 2026-12-17 phone: OpenCode centres its start page in the rows it has; held tall, some 490
    // blank rows stayed above its logo, a dozen screens of nothing to scroll through
    #[test]
    fn a_start_page_centred_in_a_thousand_rows_has_no_blank_screens_around_it() {
        let c = cells10();
        let mut p = Pane::new(40, 1000);
        p.feed(b"\x1b[?1049h\x1b[480;1Hlogo\x1b[490;1H\xe2\x94\x83 Ask anything\x1b[999;1H1 MCP");
        let f = render::fold(&p, &c, 400.0);
        assert_eq!(f.gaps().collect::<Vec<_>>(), [gap(1, 478), gap(491, 507)]);
        let g = Cells {
            fold: f,
            ..c.clone()
        };
        assert_eq!(render::content_height(&p, &g), 400.0, "nothing to scroll");
        assert_eq!(follow_offset(&p, &g, 400.0), 0.0);
        // its parts sit together at the view's foot, every drawn row found where it is drawn
        assert_eq!(g.row_y(998) - g.row_y(489), 2.0 * c.height);
        assert_eq!(g.row_y(999) + c.height + c.pad, 400.0);
        for r in [0, 479, 480, 489, 490, 998, 999] {
            assert!(!g.folded(r), "row {r}");
            assert_eq!(g.row_at(g.row_y(r) + 1.0), r, "row {r}");
        }
        assert!(g.folded(1) && g.folded(478) && g.folded(491) && g.folded(997));
        // a dialog over it splits the space above: both parts fold
        p.feed(b"\x1b[250;1HCommands");
        let f = render::fold(&p, &c, 400.0);
        assert_eq!(
            f.gaps().collect::<Vec<_>>(),
            [gap(1, 248), gap(251, 228), gap(491, 507)]
        );
        // a document's own blank lines stay
        p.feed(b"\x1b[H\x1b[2Jone\x1b[30;1Htwo\x1b[999;1H1 MCP");
        let f = render::fold(&p, &c, 400.0);
        assert_eq!(f.gaps().collect::<Vec<_>>(), [gap(31, 967)]);
    }

    // 2026-12-11 phone, Stitch "Top bar · Claude short chat": held tall, a short chat sat at the
    // top of the thousand rows and the phone opened on blank rows over the input box
    #[test]
    fn a_short_chat_held_tall_sits_over_the_input_box() {
        let c = cells10();
        // 600 rows of chat (more than a screen): the blank run to row 994 is one blank row
        let p = agent_tall(600);
        let f = render::fold(&p, &c, 400.0);
        assert_eq!(
            (f.gaps().collect::<Vec<_>>(), f.lead),
            (vec![gap(600, 395)], 0.0)
        );
        let g = Cells {
            fold: f,
            ..c.clone()
        };
        // the input box's row comes two rows under the chat's last row
        assert_eq!(g.row_y(996) - g.row_y(598), 3.0 * c.height);
        assert_eq!(g.row_y(600), g.row_y(995));
        assert!(g.folded(700) && !g.folded(599) && !g.folded(995));
        for r in [0, 598, 599, 995, 996, 999] {
            assert_eq!(g.row_at(g.row_y(r) + 1.0), r, "row {r}");
        }
        // following: the view's foot is the footer, the chat right over the input box
        let end = follow_offset(&p, &g, 400.0);
        assert_eq!(end, render::content_height(&p, &g) - 400.0);
        assert!(g.row_y(590) > end, "the chat's last rows are in view");
        // one message: the whole document is shorter than the view, at its foot
        let p = agent_tall(2);
        let f = render::fold(&p, &c, 400.0);
        assert_eq!(f.gaps().collect::<Vec<_>>(), [gap(3, 992)]);
        let g = Cells {
            fold: f,
            ..c.clone()
        };
        assert_eq!(render::content_height(&p, &g), 400.0);
        assert_eq!(follow_offset(&p, &g, 400.0), 0.0);
        assert_eq!(g.row_y(999) + c.height + c.pad, 400.0);
        assert_eq!(g.row_at(5.0), 0, "the space above the document is row 0's");
    }

    #[test]
    fn only_a_tall_programs_blank_run_over_its_last_rows_folds() {
        let c = cells10();
        // a long chat fills the thousand rows: single blank rows between messages stay
        let full = agent_tall(995);
        assert_eq!(render::fold(&full, &c, 400.0), Fold::NONE);
        // vim's `~` filler is no blank run
        let mut vim = Pane::new(20, 1000);
        vim.feed(b"\x1b[?1049h\x1b[Hone\r\n");
        for _ in 1..999 {
            vim.feed(b"~\r\n");
        }
        vim.feed(b"\"f\" 1L");
        assert_eq!(render::fold(&vim, &c, 400.0), Fold::NONE);
        // a shell's blank rows under its prompt, and a program at its own size, never fold
        let mut shell = Pane::new(20, 1000);
        shell.feed(b"$ ls\r\n\r\n\r\n\r\n$ ");
        assert_eq!(render::fold(&shell, &c, 400.0).folded_rows(), 0);
        let mut own = Pane::new(20, 40);
        own.feed(b"\x1b[?1049h\x1b[Hchat\x1b[38;1H> \x1b[40;1Hfooter");
        assert_eq!(render::fold(&own, &c, 400.0), Fold::NONE);
    }

    // 2026-12-11 phone: Claude Code held tall hides the cursor and leaves it in its input box
    // (row 997 of 1000) or wherever its last redraw ended: a tab opened a row short of the end
    // (↓ shown, the footer cut) and typing jumped the view up the document
    #[test]
    fn a_hidden_cursor_held_tall_works_at_the_newest_rows() {
        let mut agent = Pane::new(20, 1000);
        agent.feed(b"\x1b[?1049h\x1b[?25l\x1b[1;1Hchat\x1b[997;1H> \x1b[999;1Hfooter\x1b[997;3H");
        assert_eq!(cursor_row(&agent), 996);
        assert_eq!(work_row(&agent), 998);
        // parked on the screen's last row: no pager's page top
        agent.feed(b"\x1b[1000;1H");
        assert_eq!(work_row(&agent), 998);
        // parked up the screen mid-redraw: still the newest rows
        agent.feed(b"\x1b[5;1H");
        assert_eq!(work_row(&agent), 998);
        // the cursor shown again: its row
        agent.feed(b"\x1b[?25h");
        assert_eq!(work_row(&agent), 4);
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

    #[test]
    fn the_selection_box_covers_its_rows_from_the_scrolled_view() {
        let c = Cells {
            font_size: 10.0,
            width: 6.0,
            height: 14.0,
            pad: 8.0,
            fold: Fold::NONE,
            chrome: None,
        };
        let mut p = Pane::new(40, 10);
        p.feed(b"a\r\nb\r\nc\r\nd\r\ne");
        let one_row = (Cell { row: 3, col: 2 }, Cell { row: 3, col: 4 });
        // cells 2..=4 of row 3, the view scrolled 20 pt down and 6 pt right
        assert_eq!(
            selection_box(&p, &c, 6.0, 20.0, one_row),
            [
                12.0 + 12.0 - 6.0,
                8.0 + 42.0 - 20.0,
                12.0 + 30.0 - 6.0,
                8.0 + 56.0 - 20.0
            ]
        );
        // over two rows: the pane's whole width
        let two_rows = (Cell { row: 3, col: 30 }, Cell { row: 4, col: 1 });
        let [left, top, right, bottom] = selection_box(&p, &c, 0.0, 0.0, two_rows);
        assert_eq!((left, right), (12.0, 12.0 + 240.0));
        assert_eq!((top, bottom), (8.0 + 42.0, 8.0 + 70.0));
        // all of a short screen: to its last row in use, not the blank ones
        let all = p.select_all().unwrap();
        let g = laid(&p, &c, 300.0);
        assert_eq!(selection_box(&p, &g, 0.0, 0.0, all)[3], 300.0 - 8.0);
    }

    /// Feeds a finished command and its output.
    fn ran(p: &mut Pane, command: &str, out: &str) {
        begun(p, command, out);
        p.feed(b"\x1b]133;D;0\x07");
    }

    fn begun(p: &mut Pane, command: &str, out: &str) {
        let url = command.replace(' ', "%20");
        let head =
            format!("\x1b]133;A\x07$ \x1b]133;B\x07{command}\r\n\x1b]133;C;cmdline_url={url}\x07");
        p.feed(head.as_bytes());
        p.feed(out.replace('\n', "\r\n").as_bytes());
    }

    /// A table of `rows` rows, each 90 cells: twice a phone's width and more,
    /// a wide character and a link in it.
    fn table(rows: usize) -> String {
        let mut out = format!(
            "{:<20}{:<12}{:<38}{:<20}\n",
            "NAME", "STATE", "URL", "PORTS"
        );
        for i in 0..rows {
            let state = ["漢字 up", "Exited", "Up"][i % 3];
            let pad = if i % 3 == 0 { 10 } else { 12 };
            out += &format!(
                "{:<20}{state:<pad$}{:<38}{:<20}\n",
                format!("service-{}", i * 7),
                format!("https://a.example/{i}"),
                format!("{}->5432/tcp", 9000 + i)
            );
        }
        out
    }

    fn chrome(port: &Port) -> &crate::chrome::Chrome {
        port.cells.chrome.as_ref().unwrap()
    }

    /// How each block is drawn: None without a long line, else whether its
    /// long lines wrap.
    fn wraps(p: &Pane, long: LongLines) -> Vec<Option<bool>> {
        let port = port_as(p, 390.0, 600.0, long);
        let of = |b: &crate::chrome::Placed| b.wide.then_some(b.flat.is_none());
        chrome(&port).blocks.iter().map(of).collect()
    }

    /// A short output, a table, a log and an open prompt.
    fn mixed() -> Pane {
        let mut p = Pane::new(160, 40);
        ran(&mut p, "echo ok", "ok\n");
        ran(&mut p, "docker ps", &table(3));
        let log: String = (0..4)
            .map(|i| format!("2026-12-24 10:00:0{i} INFO  request {i} took {i} ms and then some words more to be long\n"))
            .collect();
        ran(&mut p, "tail app.log", &log);
        p.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07");
        p
    }

    #[test]
    fn a_table_goes_past_the_edge_and_a_log_wraps_until_told_otherwise() {
        let mut p = mixed();
        assert_eq!(
            wraps(&p, LongLines::Auto),
            [None, Some(false), Some(true), None]
        );
        assert_eq!(
            wraps(&p, LongLines::Wrap),
            [None, Some(true), Some(true), None]
        );
        assert_eq!(
            wraps(&p, LongLines::Scroll),
            [None, Some(false), Some(false), None]
        );
        // the switch of one block goes before the choice for all, on that
        // block alone
        let table = p.marks.list[1].id;
        p.marks.set_wrap(table, true);
        for (long, log) in [(LongLines::Auto, true), (LongLines::Scroll, false)] {
            assert_eq!(wraps(&p, long), [None, Some(true), Some(log), None]);
        }
        // the next choice ends it; the same one told again does not
        assert!(p.marks.ask(1));
        assert_eq!(wraps(&p, LongLines::Auto)[1], Some(false));
        p.marks.set_wrap(table, true);
        assert!(!p.marks.ask(1));
        assert_eq!(wraps(&p, LongLines::Auto)[1], Some(true));
        // a view wide enough for all of it has no switch
        let port = port_of(&p, 1200.0, 600.0);
        assert!(chrome(&port).blocks.iter().all(|b| !b.wide));
        assert!(port.switches(1200.0).is_empty());
    }

    #[test]
    fn rows_outside_blocks_wrap_whatever_was_chosen() {
        let mut p = Pane::new(160, 40);
        p.feed(table(4).replace('\n', "\r\n").as_bytes());
        for long in [LongLines::Auto, LongLines::Scroll] {
            let port = port_as(&p, 390.0, 600.0, long);
            assert!(port.cells.row_h(1) > port.cells.height, "{long:?}");
        }
    }

    #[test]
    fn a_moved_outputs_points_and_cells_are_each_others() {
        let mut p = mixed();
        let id = p.marks.list[1].id;
        for side in [0.0, 13.0, 21.5, 400.0] {
            p.marks.set_side(id, side);
            let port = port_of(&p, 390.0, 600.0);
            let b = chrome(&port).blocks[1].clone();
            let moved = (side * 6.0).min(b.flat.unwrap());
            assert_eq!(chrome(&port).side_at(&p, b.out), moved);
            let mut seen = 0;
            for row in b.out..b.end_row {
                let y = port.row_top(row) + 5.0;
                for i in 0..62 {
                    let x = 13.0 + i as f32 * 6.0;
                    let c = port.cell_at(&p, x, y);
                    assert_eq!(c.row, row);
                    let [left, ..] = port.selection_box(&p, (c, c));
                    let at = (x + moved - 12.0) / 6.0;
                    // (past the row's text it is its last cell)
                    if at < 80.0 {
                        assert_eq!(c.col, at as usize, "{side} {row} {x}");
                    }
                    assert!(at >= 80.0 || (left..left + 6.1).contains(&x), "{x} {left}");
                    if port.cell_on(&p, x, y).is_some() {
                        assert_eq!(port.cell_on(&p, x, y), Some(c));
                        seen += 1;
                    }
                }
            }
            assert!(seen > 100, "{side}: {seen}");
            // the blocks beside it stay where they are
            for other in [0, 2] {
                let out = chrome(&port).blocks[other].out;
                assert_eq!(chrome(&port).side_at(&p, out), 0.0);
                assert_eq!(port.cell_at(&p, 13.0, port.row_top(out) + 5.0).col, 0);
            }
        }
        // the link in its third column, moved into view, is tapped there
        p.marks.set_side(id, 20.0);
        let port = port_of(&p, 390.0, 600.0);
        let row = chrome(&port).blocks[1].out + 2;
        let c = port
            .cell_on(&p, 12.0 + 14.5 * 6.0, port.row_top(row) + 5.0)
            .unwrap();
        assert_eq!((c.row, c.col), (row, 34));
        assert_eq!(p.link_at(c).as_deref(), Some("https://a.example/1"));
        // a row of it copies as one line, all of it
        p.select_word(c).unwrap();
        widen(&mut p, true).unwrap();
        let text = p.selected_text().unwrap();
        assert!(text.starts_with("service-7 ") && text.trim_end().ends_with("9001->5432/tcp"));
        assert!(!text.trim_end().contains('\n'), "{text:?}");
    }

    #[test]
    fn the_switch_takes_its_44_points_and_none_beside_them() {
        let p = mixed();
        let port = port_of(&p, 390.0, 600.0);
        let ids: Vec<u64> = p.marks.list.iter().map(|b| b.id).collect();
        let all = port.switches(390.0);
        assert_eq!(all.len(), 2);
        for (i, (area, wraps, command)) in all.iter().enumerate() {
            let [l, t, r, b] = *area;
            assert!(r - l >= 44.0 && b - t >= 44.0 && r <= 390.0, "{area:?}");
            assert_eq!(command, ["docker ps", "tail app.log"][i]);
            assert_eq!(*wraps, i == 1);
            for (x, y) in [
                (l + 1.0, t + 1.0),
                (r - 1.0, b - 1.0),
                ((l + r) / 2.0, (t + b) / 2.0),
            ] {
                assert_eq!(port.switch_at(x, y), Some((ids[i + 1], i == 1)), "{x} {y}");
            }
            for (x, y) in [
                (l - 1.0, (t + b) / 2.0),
                ((l + r) / 2.0, t - 1.0),
                ((l + r) / 2.0, b + 1.0),
            ] {
                assert_eq!(port.switch_at(x, y), None, "{x} {y}");
                // the header beside it is still the header
                if x < l {
                    assert_eq!(port.header_at(y), Some(ids[i + 1]));
                }
            }
        }
    }

    #[test]
    fn a_tall_blocks_header_stays_at_the_top_over_its_rows() {
        let mut p = Pane::new(160, 40);
        ran(&mut p, "kubectl get pods", &table(100));
        ran(&mut p, "echo ok", "ok\n");
        let id = p.marks.list[0].id;
        let mut port = port_of(&p, 390.0, 300.0);
        let b = chrome(&port).blocks[0].clone();
        assert!(b.sticks && !chrome(&port).blocks[1].sticks);
        // at its own place nothing is kept
        port.scroll_y = b.band_y;
        assert_eq!(port.stuck_h(), 0.0);
        for scroll in [b.band_y + 1.0, 300.0, 700.0] {
            port.scroll_y = scroll;
            assert_eq!(port.stuck_h(), b.band_h, "{scroll}");
            assert_eq!(port.header_at(b.band_h / 2.0), Some(id));
            // its switch is in reach, its command under the finger
            let [(area, false, _)] = &port.switches(390.0)[..] else {
                panic!()
            };
            let y = (area[1] + area[3]) / 2.0;
            assert!((0.0..b.band_h).contains(&y));
            assert_eq!(port.switch_at(area[0] + 5.0, y), Some((id, false)));
            let c = (0..50)
                .find_map(|i| port.cell_on(&p, i as f32 * 6.0, y))
                .unwrap();
            assert!(c.row < b.out, "the command's own cell: {c:?}");
            // the first row a screen reader hears is under it, and there a
            // finger moves the output, on the header none
            let first = port.visible_rows(&p).start;
            assert!(port.row_top(first) + 10.0 > b.band_h, "{scroll}");
            assert!(port.side_under(&p, b.band_h + 5.0).is_some());
            assert!(port.side_under(&p, y).is_none());
        }
        // it goes with the block's last rows, and is gone under the next one
        port.scroll_y = b.bottom - b.band_h / 2.0;
        assert_eq!(port.stuck_h(), b.band_h / 2.0);
        port.scroll_y = b.bottom;
        assert_eq!(port.stuck_h(), 0.0);
        // a block no taller than the view has none
        let port = port_of(&p, 390.0, 4000.0);
        assert!(chrome(&port).blocks.iter().all(|b| !b.sticks));
    }

    #[test]
    fn the_row_at_the_top_stays_when_the_switch_changes() {
        let mut p = Pane::new(160, 40);
        ran(&mut p, "docker ps", &table(100));
        let id = p.marks.list[0].id;
        let mut port = port_of(&p, 390.0, 300.0);
        port.scroll_y = 500.0;
        for wrap in [true, false, true] {
            let y = port.stuck_h();
            let (row, place) = (port.cell_at(&p, 0.0, y).row, port.hold(&p, y));
            p.marks.set_wrap(id, wrap);
            let mut next = port_of(&p, 390.0, 300.0);
            next.scroll_y = next.held(&p, place) - y;
            assert_eq!(next.stuck_h(), y);
            assert_eq!(next.cell_at(&p, 0.0, y).row, row, "{wrap}");
            port = next;
        }
    }

    #[test]
    fn a_running_table_stays_where_it_was_moved_while_rows_come() {
        let mut p = Pane::new(160, 40);
        let rows = table(200);
        let mut rows = rows.split_inclusive('\n');
        begun(
            &mut p,
            "docker stats",
            &rows.by_ref().take(3).collect::<String>(),
        );
        let id = p.marks.list[0].id;
        assert_eq!(wraps(&p, LongLines::Auto), [Some(false)]);
        p.marks.set_side(id, 20.0);
        for r in rows {
            p.feed(r.replace('\n', "\r\n").as_bytes());
            // the next line half written: the cursor is on it
            p.feed(b"half");
            let port = port_of(&p, 390.0, 300.0);
            let out = chrome(&port).blocks[0].out;
            assert_eq!(chrome(&port).side_at(&p, out + 1), 120.0);
            assert_eq!(p.marks.list[0].table, Some(true));
            p.feed(b"\r\x1b[K");
        }
        // turned, the same cells are at the left edge, or as many as fill the
        // view; and turned back they are again
        for (w, side) in [(400.0, 120.0), (500.0, 28.0), (390.0, 120.0)] {
            let port = port_of(&p, w, 200.0);
            let out = chrome(&port).blocks[0].out;
            assert_eq!(chrome(&port).side_at(&p, out + 1), side);
        }
    }

    #[test]
    fn a_match_off_to_the_side_is_moved_into_view() {
        let mut p = mixed();
        let id = p.marks.list[1].id;
        let row = chrome(&port_of(&p, 390.0, 600.0)).blocks[1].out + 1;
        let at = |from: usize, to: usize| (Cell { row, col: from }, Cell { row, col: to });
        let shown = |p: &Pane, ends| {
            let [l, _, r, _] = port_of(p, 390.0, 600.0).selection_box(p, ends);
            l >= 0.0 && r <= 390.0
        };
        let right = at(70, 78);
        assert!(!shown(&p, right));
        let (b, x) = port_of(&p, 390.0, 600.0)
            .side_for(&p, right, 390.0)
            .unwrap();
        assert_eq!(b, id);
        p.marks.set_side(id, x / 6.0);
        assert!(shown(&p, right));
        // in view: it stays; back at the start: to the start
        assert!(
            port_of(&p, 390.0, 600.0)
                .side_for(&p, right, 390.0)
                .is_none()
        );
        let left = at(0, 6);
        let (_, x) = port_of(&p, 390.0, 600.0).side_for(&p, left, 390.0).unwrap();
        assert_eq!(x, 0.0);
        // rows that wrap have nothing to move
        let log = chrome(&port_of(&p, 390.0, 600.0)).blocks[2].out;
        let ends = (Cell { row: log, col: 70 }, Cell { row: log, col: 75 });
        assert!(
            port_of(&p, 390.0, 600.0)
                .side_for(&p, ends, 390.0)
                .is_none()
        );
    }
}
