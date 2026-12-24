//! Android's entry points: `dev.botjaeger.rift.term.RiftCore`'s native
//! methods (mobile-next/modules/rift-term/android). The handle is the
//! `Box<AndroidView>` pointer as a `long`; 0 does nothing.

use std::ptr::NonNull;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JObject};
use jni::sys::{jfloat, jfloatArray, jint, jlong};
use ndk::native_window::NativeWindow;
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};

use crate::view::View;

/// A view and the window it draws into (kept alive as long as the view).
pub struct AndroidView {
    view: View,
    _window: NativeWindow,
}

impl AndroidView {
    /// The view a `RiftCore.nativeNew` handle draws with.
    pub(crate) fn view(&self) -> &View {
        &self.view
    }
}

fn with(handle: jlong, f: impl FnOnce(&mut View)) {
    // SAFETY: the handle came from Box::into_raw; calls come from the UI thread
    if let Some(v) = unsafe { (handle as *mut AndroidView).as_mut() } {
        f(&mut v.view)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeNew(
    env: JNIEnv,
    _class: JClass,
    surface: JObject,
    width: jfloat,
    height: jfloat,
    scale: jfloat,
    font_size: jfloat,
) -> jlong {
    // SAFETY: env and surface are valid for this call; from_surface takes
    // its own reference on the window
    let Some(window) = (unsafe { NativeWindow::from_surface(env.get_raw(), surface.as_raw()) })
    else {
        log::error!("nativeNew: no window for the surface");
        return 0;
    };
    let Some(ptr) = NonNull::new(window.ptr().as_ptr().cast()) else {
        return 0;
    };
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
        raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(ptr)),
    };
    let (pw, ph) = ((width * scale) as u32, (height * scale) as u32);
    // SAFETY: the window is kept in AndroidView for the view's lifetime
    match unsafe { rift_renderer::Gpu::try_new_unsafe(target, pw, ph) } {
        Ok(gpu) => Box::into_raw(Box::new(AndroidView {
            view: View::new(gpu, width, height, scale, font_size),
            _window: window,
        })) as jlong,
        Err(e) => {
            log::error!("nativeNew: {e}");
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeFree(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if handle != 0 {
        // SAFETY: from Box::into_raw, freed once
        drop(unsafe { Box::from_raw(handle as *mut AndroidView) });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeResize(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    width: jfloat,
    height: jfloat,
    scale: jfloat,
) {
    with(handle, |v| v.resize(width, height, scale));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeFeed(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    data: JByteArray,
) {
    if let Ok(bytes) = env.convert_byte_array(&data) {
        with(handle, |v| v.pane().feed(&bytes));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeFeedDemo(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    rows: jint,
) {
    with(handle, |v| {
        v.pane().feed(&crate::demo::document(rows.max(0) as usize))
    });
}

/// Spike only: show (or leave) a full-screen program's screen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeFeedDemoFullScreen(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    on: jni::sys::jboolean,
) {
    with(handle, |v| {
        let mut pane = v.pane();
        let rows = pane.screen_rows();
        pane.feed(&crate::demo::full_screen(on != 0, rows));
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetScroll(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    y: jfloat,
) {
    with(handle, |v| v.set_scroll(y));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetFps(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    fps: jfloat,
) {
    with(handle, |v| v.budget_ms = 1000.0 / fps.max(1.0));
}

/// Benches only: every frame sleeps `ms` (the counters' negative control).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetStall(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    ms: jni::sys::jint,
) {
    with(handle, |v| v.stall_ms = ms.max(0) as u32);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeContentHeight(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloat {
    let mut h = 0.0;
    with(handle, |v| h = v.content_height());
    h
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeGeneration(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jlong {
    let mut g = 0;
    with(handle, |v| g = v.pane().generation as jlong);
    g
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeRender(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |v| v.render());
}

/// `[frames, slow, last_ms, max_ms]`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeStats(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloatArray {
    let mut s = [0.0f32; 4];
    with(handle, |v| {
        s = [
            v.stats.frames as f32,
            v.stats.slow as f32,
            v.stats.last_ms,
            v.stats.max_ms,
        ]
    });
    match env.new_float_array(4) {
        Ok(arr) => {
            let _ = env.set_float_array_region(&arr, 0, &s);
            arr.into_raw()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

/// Colour emoji through the platform: Android's emoji font is COLRv1,
/// which swash cannot draw (`emoji.rs`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetPlatformEmoji(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    on: jni::sys::jboolean,
) {
    with(handle, |v| v.emoji.enabled = on != 0);
}

/// The clusters to rasterize since the last call, one per line:
/// `key\tpx\ttext` (the key as a signed decimal `long`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeTakeEmojiRequests(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jni::sys::jstring {
    let mut out = String::new();
    with(handle, |v| {
        for r in v.emoji.take_requests() {
            out.push_str(&format!("{}\t{}\t{}\n", r.key as i64, r.px, r.text));
        }
    });
    if out.is_empty() {
        return std::ptr::null_mut();
    }
    env.new_string(out)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// The picture for a request: straight RGBA, `w`×`h`. Returns whether it
/// was kept (the view then needs a frame).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativePutEmoji(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    key: jlong,
    w: jint,
    h: jint,
    rgba: JByteArray,
) -> jni::sys::jboolean {
    let (Ok(w), Ok(h)) = (u32::try_from(w), u32::try_from(h)) else {
        return 0;
    };
    let Ok(bytes) = env.convert_byte_array(&rgba) else {
        return 0;
    };
    let mut kept = false;
    with(handle, |v| kept = v.emoji.put(key as u64, w, h, bytes));
    u8::from(kept)
}

/// The platform could not draw a request: it is asked again later.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeForgetEmoji(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    key: jlong,
) {
    with(handle, |v| v.emoji.forget(key as u64));
}

fn jstring_or_null(env: &JNIEnv, s: Option<String>) -> jni::sys::jstring {
    s.and_then(|s| env.new_string(s).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

fn end_of(code: jint) -> crate::select::End {
    if code == 0 {
        crate::select::End::Start
    } else {
        crate::select::End::End
    }
}

fn code_of(end: Option<crate::select::End>) -> jint {
    match end {
        Some(crate::select::End::Start) => 0,
        Some(crate::select::End::End) => 1,
        None => -1,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetScrollX(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    x: jfloat,
) {
    with(handle, |v| v.set_scroll_x(x));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeContentWidth(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloat {
    let mut w = 0.0;
    with(handle, |v| w = v.content_width());
    w
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeFittedFontSize(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    zoom: jfloat,
) -> jfloat {
    let mut s = 0.0;
    with(handle, |v| s = v.fitted_font_size(zoom));
    s
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeFontSizeFor(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    zoom: jfloat,
    fit_font: jfloat,
    fit_cols: jint,
) -> jfloat {
    let mut s = 0.0;
    let cols = u32::try_from(fit_cols).unwrap_or(0);
    with(handle, |v| s = v.font_size_for(zoom, fit_font, cols));
    s
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetPreview(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    k: jfloat,
) {
    with(handle, |v| v.set_preview(k));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetFontSize(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    size: jfloat,
) {
    with(handle, |v| v.set_font_size(size));
}

/// The desktop theme's tokens (`ffi::rift_view_set_palette`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetPalette(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    tokens: jni::objects::JString,
) -> jni::sys::jboolean {
    let Ok(s) = env.get_string(&tokens) else {
        return 0;
    };
    let Some(p) = crate::render::Palette::from_tokens(&String::from(s)) else {
        return 0;
    };
    with(handle, |v| v.palette = p);
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeHandleAt(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> jint {
    let mut e = None;
    with(handle, |v| e = v.handle_at(x, y));
    code_of(e)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSelectWordAt(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| t = v.select_word_at(x, y));
    jstring_or_null(&env, t)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeDragHandle(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    end: jint,
    x: jfloat,
    y: jfloat,
) -> jint {
    let mut held = Some(end_of(end));
    with(handle, |v| held = Some(v.drag_handle(end_of(end), x, y)));
    code_of(held)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeEndDrag(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| t = v.end_drag());
    jstring_or_null(&env, t)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSelectAll(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| t = v.select_all());
    jstring_or_null(&env, t)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeClearSelection(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |v| v.clear_selection());
}

/// A tap on a command block's header selects or unselects the block;
/// whether it was a header.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSelectBlockAt(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    _x: jfloat,
    y: jfloat,
) -> jni::sys::jboolean {
    let mut hit = false;
    with(handle, |v| hit = v.select_block_at(y));
    u8::from(hit)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeWheelMode(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jni::sys::jboolean {
    let mut on = false;
    with(handle, |v| on = v.wheel_mode());
    u8::from(on)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSpin(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    turn: jfloat,
) -> jni::sys::jboolean {
    let mut on = false;
    with(handle, |v| on = v.spin(turn));
    u8::from(on)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeAltScreen(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jni::sys::jboolean {
    let mut on = false;
    with(handle, |v| on = v.alt_screen());
    u8::from(on)
}

/// The document row (0 = the oldest history row) a program held tall works
/// at: the cursor's, or a pager's page top ([`crate::view::work_row`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeCursorRow(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jni::sys::jint {
    let mut row = 0;
    with(handle, |v| {
        row = i32::try_from(v.cursor_row()).unwrap_or(i32::MAX)
    });
    row
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeHasSelection(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jni::sys::jboolean {
    let mut on = false;
    with(handle, |v| on = v.has_selection());
    u8::from(on)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeLinkAt(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| t = v.link_at(x, y));
    jstring_or_null(&env, t)
}

/// The screen cell at a point, packed `row << 32 | col` (row negative in
/// history), for a mouse click.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeScreenCellAt(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> jlong {
    let mut packed = 0i64;
    with(handle, |v| {
        let c = v.cell_at(x, y);
        let row = c.row as i64 - v.pane().history_rows() as i64;
        packed = (row << 32) | (c.col as i64 & 0xffff_ffff);
    });
    packed
}

/// The rows the view shows, packed `first << 32 | last`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeVisibleRows(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jlong {
    let mut packed = 0i64;
    with(handle, |v| {
        let r = v.visible_rows();
        packed = ((r.start as i64) << 32) | (r.end as i64 & 0xffff_ffff);
    });
    packed
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeRowText(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    row: jint,
) -> jni::sys::jstring {
    let mut t = None;
    let row = row.max(0) as usize;
    with(handle, |v| t = v.row_texts(row, row + 1).pop());
    jstring_or_null(&env, t)
}

/// What a screen reader says of a row as it is drawn; null when it is not.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeRowLabel(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    row: jint,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| t = v.row_label(row.max(0) as usize));
    jstring_or_null(&env, t)
}

/// The selection grown to whole words (`lines` false) or rows; its text.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeWidenSelection(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    lines: jni::sys::jboolean,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| t = v.widen_selection(lines != 0));
    jstring_or_null(&env, t)
}

/// The screen's last `max_rows` rows with text (view::screen_text).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeScreenText(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    max_rows: jint,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| {
        t = Some(v.screen_text(max_rows.max(0) as usize))
    });
    jstring_or_null(&env, t)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeRowTop(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    row: jint,
) -> jfloat {
    let mut t = 0.0;
    with(handle, |v| t = v.row_top(row.max(0) as usize));
    t
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeRowBottom(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    row: jint,
) -> jfloat {
    let mut b = 0.0;
    with(handle, |v| b = v.row_bottom(row.max(0) as usize));
    b
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeHoldPlace(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    y: jfloat,
) {
    with(handle, |v| v.hold_place(y));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativePlace(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloat {
    let mut at = -1.0;
    with(handle, |v| at = v.place().unwrap_or(-1.0));
    at
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeRowHeight(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloat {
    let mut h = 0.0;
    with(handle, |v| h = v.row_height());
    h
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeFontSize(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloat {
    let mut s = 0.0;
    with(handle, |v| s = v.font_size());
    s
}

/// What lines wider than the view do (`ffi::rift_view_set_long_lines`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetLongLines(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    mode: jint,
    asked: jint,
) -> jfloat {
    let mut y = 0.0;
    let long = crate::chrome::LongLines::from_code(mode as u32);
    with(handle, |v| y = v.set_long_lines(long, asked as u32));
    y
}

/// A tap on a block's switch (`ffi::rift_view_switch_wrap_at`); -1 off them.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSwitchWrapAt(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> jfloat {
    let mut at = -1.0;
    with(handle, |v| at = v.switch_wrap_at(x, y).unwrap_or(-1.0));
    at
}

/// The `index`th switch in view: `left top right bottom wraps command`,
/// `wraps` 0 or 1; null past the last one.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSwitch(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    index: jint,
) -> jni::sys::jstring {
    let mut t = None;
    with(handle, |v| {
        let s = v.switches().into_iter().nth(index.max(0) as usize);
        t = s.map(|([l, t, r, b], on, command)| {
            format!("{l} {t} {r} {b} {} {command}", u8::from(on))
        });
    });
    jstring_or_null(&env, t)
}

/// The block whose output moves sideways under a finger at `y`: `[id, how
/// far, the most]`; null where none does.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSideUnder(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    y: jfloat,
) -> jni::sys::jdoubleArray {
    let mut b = None;
    with(handle, |v| b = v.side_under(y));
    let Some((id, side, most)) = b else {
        return std::ptr::null_mut();
    };
    let Ok(out) = env.new_double_array(3) else {
        return std::ptr::null_mut();
    };
    let _ = env.set_double_array_region(&out, 0, &[id as f64, side.into(), most.into()]);
    out.into_raw()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftCore_nativeSetSide(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    id: jlong,
    x: jfloat,
) {
    with(handle, |v| v.set_side(id as u64, x));
}
