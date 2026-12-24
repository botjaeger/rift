//! The C ABI the iOS app calls (Swift through `rift_mobile.h`); Android's
//! JNI entry points (`android.rs`) wrap the same calls.
//!
//! Every function takes the handle `rift_view_new_metal` (or the Android
//! constructor) returned; a null handle does nothing. All calls come from
//! the platform's main thread (the display link / Choreographer).

use crate::view::View;

/// Frame-time counters, as C sees them.
#[repr(C)]
pub struct RiftFrameStats {
    pub frames: u64,
    pub slow: u64,
    pub last_ms: f32,
    pub max_ms: f32,
}

/// A view drawing into `layer`, a `CAMetalLayer*` the caller keeps alive
/// until [`rift_view_free`]. `width`/`height` in points, `scale` pixels per
/// point. Null when the GPU cannot be set up.
///
/// # Safety
/// `layer` must be a valid `CAMetalLayer*`.
#[cfg(target_vendor = "apple")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_new_metal(
    layer: *mut std::ffi::c_void,
    width: f32,
    height: f32,
    scale: f32,
    font_size: f32,
) -> *mut View {
    if layer.is_null() {
        return std::ptr::null_mut();
    }
    let target = wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer);
    let (pw, ph) = ((width * scale) as u32, (height * scale) as u32);
    // SAFETY: the caller keeps the layer alive until rift_view_free
    match unsafe { rift_renderer::Gpu::try_new_unsafe(target, pw, ph) } {
        Ok(gpu) => Box::into_raw(Box::new(View::new(gpu, width, height, scale, font_size))),
        Err(e) => {
            // no logger is installed on iOS: stderr reaches the device log
            eprintln!("rift_view_new_metal: {e}");
            std::ptr::null_mut()
        }
    }
}

fn with(view: *mut View, f: impl FnOnce(&mut View)) {
    // SAFETY: the handle came from Box::into_raw and is used on one thread
    if let Some(v) = unsafe { view.as_mut() } {
        f(v)
    }
}

/// # Safety
/// `view` must come from a constructor and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_free(view: *mut View) {
    if !view.is_null() {
        // SAFETY: from Box::into_raw, freed once
        drop(unsafe { Box::from_raw(view) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_resize(view: *mut View, width: f32, height: f32, scale: f32) {
    with(view, |v| v.resize(width, height, scale));
}

/// Bytes of the pane's stream, in order.
///
/// # Safety
/// `data` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_feed(view: *mut View, data: *const u8, len: usize) {
    if data.is_null() {
        return;
    }
    // SAFETY: the caller passes len readable bytes
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    with(view, |v| v.pane().feed(bytes));
}

/// The desktop resized the pane.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_resize_pane(view: *mut View, cols: u32, rows: u32) {
    with(view, |v| v.pane().resize(cols as usize, rows as usize));
}

/// Spike and benches: a 5000-row busy document.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_feed_demo(view: *mut View, rows: u32) {
    with(view, |v| {
        v.pane().feed(&crate::demo::document(rows as usize))
    });
}

/// Spike only: show (or leave) a full-screen program's screen.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_feed_demo_full_screen(view: *mut View, on: bool) {
    with(view, |v| {
        let mut pane = v.pane();
        let rows = pane.screen_rows();
        pane.feed(&crate::demo::full_screen(on, rows));
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_scroll(view: *mut View, y: f32) {
    with(view, |v| v.set_scroll(y));
}

/// The display's refresh rate, for the slow-frame count.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_fps(view: *mut View, fps: f32) {
    with(view, |v| v.budget_ms = 1000.0 / fps.max(1.0));
}

/// Benches only: every frame sleeps `ms` (the counters' negative control).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_stall(view: *mut View, ms: u32) {
    with(view, |v| v.stall_ms = ms);
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_content_height(view: *mut View) -> f32 {
    let mut h = 0.0;
    with(view, |v| h = v.content_height());
    h
}

/// Changes since the view started (the content height follows them).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_generation(view: *mut View) -> u64 {
    let mut g = 0;
    with(view, |v| g = v.pane().generation);
    g
}

/// The view's text digest (16 hex), as the desktop dump's `term_digest`:
/// tests compare the phone with the window. Free with rift_string_free.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_digest(view: *mut View) -> *mut std::ffi::c_char {
    let mut d = None;
    with(view, |v| d = Some(crate::view::digest(&v.pane())));
    c_string(d)
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_render(view: *mut View) {
    with(view, |v| v.render());
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_stats(view: *mut View) -> RiftFrameStats {
    let mut s = RiftFrameStats {
        frames: 0,
        slow: 0,
        last_ms: 0.0,
        max_ms: 0.0,
    };
    with(view, |v| {
        s = RiftFrameStats {
            frames: v.stats.frames,
            slow: v.stats.slow,
            last_ms: v.stats.last_ms,
            max_ms: v.stats.max_ms,
        }
    });
    s
}

/// A string the core hands out (a NUL in it is left out); free it with
/// [`rift_string_free`].
pub(crate) fn c_string(s: Option<String>) -> *mut std::ffi::c_char {
    s.and_then(|s| std::ffi::CString::new(s.replace('\0', "")).ok())
        .map_or(std::ptr::null_mut(), std::ffi::CString::into_raw)
}

/// # Safety
/// `s` must come from this library and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_string_free(s: *mut std::ffi::c_char) {
    if !s.is_null() {
        // SAFETY: from CString::into_raw, freed once
        drop(unsafe { std::ffi::CString::from_raw(s) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_scroll_x(view: *mut View, x: f32) {
    with(view, |v| v.set_scroll_x(x));
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_content_width(view: *mut View) -> f32 {
    let mut w = 0.0;
    with(view, |v| w = v.content_width());
    w
}

/// The text size that fits the pane's columns, times `zoom`.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_fitted_font_size(view: *mut View, zoom: f32) -> f32 {
    let mut s = 0.0;
    with(view, |v| s = v.fitted_font_size(zoom));
    s
}

/// The size to draw at for `zoom`: [`crate::view::WRAP_FONT`] times it for
/// shell output; for a full-screen program the fitted size, or, while within
/// the `fit_cols` columns the computer was asked for (0: none), the
/// `fit_font` size they were counted at times `zoom`.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_font_size_for(
    view: *mut View,
    zoom: f32,
    fit_font: f32,
    fit_cols: u32,
) -> f32 {
    let mut s = 0.0;
    with(view, |v| s = v.font_size_for(zoom, fit_font, fit_cols));
    s
}

/// A pinch under way: draw the laid-out cells `k` times larger (1 ends it).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_preview(view: *mut View, k: f32) {
    with(view, |v| v.set_preview(k));
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_font_size(view: *mut View, size: f32) {
    with(view, |v| v.set_font_size(size));
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_font_size(view: *mut View) -> f32 {
    let mut s = 0.0;
    with(view, |v| s = v.font_size());
    s
}

/// The desktop theme's tokens: `fg bg accent text_dim selection`, the 16
/// ANSI colours, then `cursor` (optional: the accent without it) and
/// `text_muted success error` (optional: Dark Default's), hex, separated by
/// spaces. Returns whether they parsed.
///
/// # Safety
/// `tokens` must be a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_set_palette(
    view: *mut View,
    tokens: *const std::ffi::c_char,
) -> bool {
    // NULL is no theme: the default
    let s = if tokens.is_null() {
        Default::default()
    } else {
        // SAFETY: the caller passes a NUL-terminated string
        unsafe { std::ffi::CStr::from_ptr(tokens) }.to_string_lossy()
    };
    let Some(p) = crate::render::Palette::from_tokens(&s) else {
        return false;
    };
    with(view, |v| v.palette = p);
    true
}

fn end_code(e: Option<crate::select::End>) -> i32 {
    match e {
        Some(crate::select::End::Start) => 0,
        Some(crate::select::End::End) => 1,
        None => -1,
    }
}

/// The selection handle within reach of a point: 0 start, 1 end, -1 none.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_handle_at(view: *mut View, x: f32, y: f32) -> i32 {
    let mut e = None;
    with(view, |v| e = v.handle_at(x, y));
    end_code(e)
}

/// A hold: select the word at a point. The selected text (copy it), or
/// NULL when the point holds no word.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_select_word_at(
    view: *mut View,
    x: f32,
    y: f32,
) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = v.select_word_at(x, y));
    c_string(t)
}

/// A handle (0 start, 1 end) dragged to a point; returns the end the
/// finger holds now (they swap when one passes the other).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_drag_handle(view: *mut View, end: i32, x: f32, y: f32) -> i32 {
    let end = if end == 0 {
        crate::select::End::Start
    } else {
        crate::select::End::End
    };
    let mut held = Some(end);
    with(view, |v| held = Some(v.drag_handle(end, x, y)));
    end_code(held)
}

/// The handle was let go: the new selection's text (copy it).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_end_drag(view: *mut View) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = v.end_drag());
    c_string(t)
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_select_all(view: *mut View) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = v.select_all());
    c_string(t)
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_clear_selection(view: *mut View) {
    with(view, |v| v.clear_selection());
}

/// A tap at a point of the view (points): on a command block's header it
/// selects the block or unselects it. Whether it was a header (the tap is
/// taken).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_select_block_at(view: *mut View, x: f32, y: f32) -> bool {
    let _ = x;
    let mut hit = false;
    with(view, |v| hit = v.select_block_at(y));
    hit
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_wheel_mode(view: *mut View) -> bool {
    let mut on = false;
    with(view, |v| on = v.wheel_mode());
    on
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_alt_screen(view: *mut View) -> bool {
    let mut on = false;
    with(view, |v| on = v.alt_screen());
    on
}

/// The pane's columns as the computer has them (0 before any).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_pane_cols(view: *mut View) -> u32 {
    let mut cols = 0;
    with(view, |v| cols = v.pane_cols() as u32);
    cols
}

/// The document row (0 = the oldest history row) a program held tall works
/// at, which the view keeps in sight: the cursor's, or a pager's page top
/// ([`crate::view::work_row`]).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_cursor_row(view: *mut View) -> u32 {
    let mut row = 0;
    with(view, |v| {
        row = u32::try_from(v.cursor_row()).unwrap_or(u32::MAX)
    });
    row
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_has_selection(view: *mut View) -> bool {
    let mut on = false;
    with(view, |v| on = v.has_selection());
    on
}

/// The selection's box in view points (`left`, `top`, `right`, `bottom`);
/// false, and the box untouched, without a selection.
///
/// # Safety
/// `out` must have room for four floats, or be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_selection_bounds(view: *mut View, out: *mut f32) -> bool {
    if out.is_null() {
        return false;
    }
    let mut b = None;
    with(view, |v| b = v.selection_bounds());
    let Some(b) = b else { return false };
    // SAFETY: the caller passes room for four floats.
    unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), out, 4) };
    true
}

/// Turn a running block's ring to `turn` (0..1). True while one shows: the
/// host draws the next frame then.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_spin(view: *mut View, turn: f32) -> bool {
    let mut on = false;
    with(view, |v| on = v.spin(turn));
    on
}

/// The platform draws the loupe over a dragged handle itself (iOS: the
/// system's UITextLoupeSession): the core draws none.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_system_loupe(view: *mut View, on: bool) {
    with(view, |v| v.system_loupe = on);
}

/// The link at a point, or NULL.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_link_at(view: *mut View, x: f32, y: f32) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = v.link_at(x, y));
    c_string(t)
}

/// The cell under a point, for a mouse click: `row` counts from the top of
/// the screen (negative in history), `col` from the left.
///
/// # Safety
/// The out pointers must be writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_screen_cell_at(
    view: *mut View,
    x: f32,
    y: f32,
    row: *mut i32,
    col: *mut i32,
) {
    with(view, |v| {
        let c = v.cell_at(x, y);
        let history = v.pane().history_rows() as i64;
        // SAFETY: the caller passes writable pointers (or NULL)
        unsafe {
            if let Some(r) = row.as_mut() {
                *r = (c.row as i64 - history) as i32;
            }
            if let Some(k) = col.as_mut() {
                *k = c.col as i32;
            }
        }
    });
}

/// The rows the view shows now, `*first..*last`, for screen readers.
///
/// # Safety
/// The out pointers must be writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_visible_rows(view: *mut View, first: *mut u32, last: *mut u32) {
    with(view, |v| {
        let r = v.visible_rows();
        // SAFETY: the caller passes writable pointers (or NULL)
        unsafe {
            if let Some(f) = first.as_mut() {
                *f = r.start as u32;
            }
            if let Some(l) = last.as_mut() {
                *l = r.end as u32;
            }
        }
    });
}

/// What a screen reader says of a document row as it is drawn (a command
/// block's header: its command and result); NULL for a row that is not drawn.
/// Free with rift_string_free.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_row_label(view: *mut View, row: u32) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = v.row_label(row as usize));
    c_string(t)
}

/// A document row's text (for "Copy the screen").
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_row_text(view: *mut View, row: u32) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| {
        t = v.row_texts(row as usize, row as usize + 1).pop()
    });
    c_string(t)
}

/// The selection grown to whole words (`lines` false) or rows; its text,
/// NULL without a selection. Free with rift_string_free.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_widen_selection(view: *mut View, lines: bool) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = v.widen_selection(lines));
    c_string(t)
}

/// The screen's last `max_rows` rows with text (view::screen_text), one a
/// line; free with rift_string_free.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_screen_text(view: *mut View, max_rows: u32) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = Some(v.screen_text(max_rows as usize)));
    c_string(t)
}

/// The terminal as a stored snapshot (snapshot.rs) of at most `max_bytes`;
/// null while it holds nothing from the computer. Free with
/// rift_string_free.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_snapshot(view: *mut View, max_bytes: u32) -> *mut std::ffi::c_char {
    let mut t = None;
    with(view, |v| t = v.snapshot(max_bytes as usize));
    c_string(t)
}

/// Paints a stored snapshot (untrusted: checked, and only into a terminal
/// nothing fed yet); whether it was painted.
///
/// # Safety
/// `data` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_restore(view: *mut View, data: *const u8, len: usize) -> bool {
    if data.is_null() {
        return false;
    }
    // SAFETY: the caller passes len readable bytes
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    let mut ok = false;
    with(view, |v| ok = v.restore(bytes));
    ok
}

/// The terminal shows a stored snapshot, nothing from the computer yet.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_restored(view: *mut View) -> bool {
    let mut r = false;
    with(view, |v| r = v.pane().restored);
    r
}

/// A document row's top in view points, and the row height.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_row_top(view: *mut View, row: u32) -> f32 {
    let mut t = 0.0;
    with(view, |v| t = v.row_top(row as usize));
    t
}

/// The bottom of the last drawn row a document row takes (its text wraps).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_row_bottom(view: *mut View, row: u32) -> f32 {
    let mut b = 0.0;
    with(view, |v| b = v.row_bottom(row as usize));
    b
}

/// Keep the place in the document at view point `y` over a new text size or
/// width; `rift_view_place`: where it is then, in points from the document's
/// top (-1: none kept).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_hold_place(view: *mut View, y: f32) {
    with(view, |v| v.hold_place(y));
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_place(view: *mut View) -> f32 {
    let mut at = -1.0;
    with(view, |v| at = v.place().unwrap_or(-1.0));
    at
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_view_row_height(view: *mut View) -> f32 {
    let mut h = 0.0;
    with(view, |v| h = v.row_height());
    h
}

/// Where the view rests while it follows the newest output (points from
/// the document's top): the last row in use at the view's bottom.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_follow_offset(view: *mut View) -> f32 {
    let mut y = 0.0;
    with(view, |v| y = v.follow_offset());
    y
}

/// Find `query` in the document (NULL or empty: Find closed). The current
/// match is the newest. Returns the count.
///
/// # Safety
/// `query` must be a NUL-terminated string, or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_find(view: *mut View, query: *const std::ffi::c_char) -> u32 {
    let q = if query.is_null() {
        Default::default()
    } else {
        // SAFETY: the caller passes a NUL-terminated string
        unsafe { std::ffi::CStr::from_ptr(query) }.to_string_lossy()
    };
    let mut n = 0;
    with(view, |v| n = v.find(&q));
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Find again after the document changed; the count.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_find_refresh(view: *mut View) -> u32 {
    let mut n = 0;
    with(view, |v| n = v.find_refresh());
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The next match (`delta` 1) or the previous (-1), round past the ends.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_find_step(view: *mut View, delta: i32) {
    with(view, |v| v.find_step(delta));
}

/// The current match's index (0-based; 0 without matches).
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_find_current(view: *mut View) -> u32 {
    let mut i = 0;
    with(view, |v| i = v.find_state().1);
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// The current match's box in view points (`left`, `top`, `right`,
/// `bottom`); false, and the box untouched, without one.
///
/// # Safety
/// `out` must have room for four floats, or be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_find_bounds(view: *mut View, out: *mut f32) -> bool {
    if out.is_null() {
        return false;
    }
    let mut b = None;
    with(view, |v| b = v.find_bounds());
    let Some(b) = b else { return false };
    // SAFETY: the caller passes room for four floats.
    unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), out, 4) };
    true
}

/// What lines wider than the view do (0 auto, 1 wrap, 2 scroll) and how many
/// times the app chose that: a new count ends the blocks' own switches.
/// Returns the scroll offset that keeps the view's first row.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_long_lines(view: *mut View, mode: u32, asked: u32) -> f32 {
    let mut y = 0.0;
    let long = crate::chrome::LongLines::from_code(mode);
    with(view, |v| y = v.set_long_lines(long, asked));
    y
}

/// A tap at a point: on a block's switch its long lines wrap, or no longer
/// do. Returns the scroll offset that keeps the view's first row; -1 off the
/// switches.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_switch_wrap_at(view: *mut View, x: f32, y: f32) -> f32 {
    let mut at = -1.0;
    with(view, |v| at = v.switch_wrap_at(x, y).unwrap_or(-1.0));
    at
}

/// Whether a point is on a block's switch.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_on_switch(view: *mut View, x: f32, y: f32) -> bool {
    let mut on = false;
    with(view, |v| on = v.on_switch(x, y));
    on
}

/// The `index`th switch in view, for a screen reader: its block's command
/// (NULL past the last one; free with rift_string_free), where a finger
/// reaches it (`left`, `top`, `right`, `bottom`) and whether long lines wrap.
///
/// # Safety
/// `area` must have room for four floats and `wraps` be writable, or be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_switch(
    view: *mut View,
    index: u32,
    area: *mut f32,
    wraps: *mut bool,
) -> *mut std::ffi::c_char {
    let mut s = None;
    with(view, |v| s = v.switches().into_iter().nth(index as usize));
    let Some((at, on, command)) = s else {
        return std::ptr::null_mut();
    };
    // SAFETY: the caller passes room for them (or NULL)
    unsafe {
        if !area.is_null() {
            std::ptr::copy_nonoverlapping(at.as_ptr(), area, 4);
        }
        if let Some(w) = wraps.as_mut() {
            *w = on;
        }
    }
    c_string(Some(command))
}

/// The block whose output moves sideways under a finger at `y`: its id, how
/// far it is moved and the most it can be; false (nothing written) where
/// none does.
///
/// # Safety
/// The out pointers must be writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_view_side_under(
    view: *mut View,
    y: f32,
    id: *mut u64,
    side: *mut f32,
    most: *mut f32,
) -> bool {
    let mut b = None;
    with(view, |v| b = v.side_under(y));
    let Some(b) = b else { return false };
    // SAFETY: the caller passes writable pointers (or NULL)
    unsafe {
        if let Some(i) = id.as_mut() {
            *i = b.0;
        }
        if let Some(s) = side.as_mut() {
            *s = b.1;
        }
        if let Some(m) = most.as_mut() {
            *m = b.2;
        }
    }
    true
}

/// Block `id`'s output is `x` points moved sideways.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_set_side(view: *mut View, id: u64, x: f32) {
    with(view, |v| v.set_side(id, x));
}

/// How tall the header kept at the view's top is; 0 without one.
#[unsafe(no_mangle)]
pub extern "C" fn rift_view_stuck_height(view: *mut View) -> f32 {
    let mut h = 0.0;
    with(view, |v| h = v.stuck_height());
    h
}
