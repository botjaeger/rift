//! The connection's C ABI for Swift (`rift_mobile.h`, connection section);
//! Android's JNI entry points (`android_conn.rs`) wrap the same calls.
//!
//! A null handle does nothing. Any thread may call; `rift_conn_attach`
//! reads the view, so it is called on the thread that draws the view (the
//! main thread). Strings the core returns are freed with
//! [`rift_conn_string_free`].

use std::ffi::{CStr, c_char};
use std::time::Duration;

use crate::conn::{Conn, api};
use crate::view::View;

fn text<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller passes a NUL-terminated string
    unsafe { CStr::from_ptr(s) }.to_str().ok()
}

fn owned(s: Option<String>) -> *mut c_char {
    crate::ffi::c_string(s)
}

fn with<T: Default>(conn: *const Conn, f: impl FnOnce(&Conn) -> T) -> T {
    // SAFETY: the handle came from rift_conn_new and is not freed yet
    unsafe { conn.as_ref() }.map(f).unwrap_or_default()
}

/// A connection from `config` (JSON: `addresses`, `relay`, `preferRelay`,
/// `identity`, `gatewayKey`, `hello` {`name`, `platform`, `pair`}, `retry`),
/// not started. Null when the config is not usable.
///
/// # Safety
/// `config` must be a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_conn_new(config: *const c_char) -> *mut Conn {
    let Some(json) = text(config) else {
        return std::ptr::null_mut();
    };
    match api::create(json) {
        Ok(c) => Box::into_raw(Box::new(c)),
        Err(e) => {
            eprintln!("rift_conn_new: {e}");
            std::ptr::null_mut()
        }
    }
}

/// Closes the connection and ends its thread; waiters on
/// [`rift_conn_next_event`] must have returned first.
///
/// # Safety
/// `conn` must come from [`rift_conn_new`] and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_conn_free(conn: *mut Conn) {
    if !conn.is_null() {
        // SAFETY: from Box::into_raw, freed once
        drop(unsafe { Box::from_raw(conn) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_start(conn: *const Conn) {
    with(conn, |c| c.start())
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_stop(conn: *const Conn) {
    with(conn, |c| c.stop())
}

/// Stops every connection in the process (a new JS runtime, before its
/// own): those an earlier runtime left behind close their sockets.
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_stop_all() {
    crate::conn::runtime::stop_all()
}

/// Stops until a restart: `offline` while the device has no network.
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_suspend(conn: *const Conn, offline: bool) {
    with(conn, |c| c.suspend(offline))
}

/// Connects again at once (the network changed); `lan_first` starts at the
/// first LAN address.
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_restart(conn: *const Conn, lan_first: bool) {
    with(conn, |c| c.restart(lan_first))
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_reconnect_now(conn: *const Conn) {
    with(conn, |c| c.reconnect_now())
}

/// The app came back: an open connection that does not answer within 2 s
/// is replaced at once; one that waits to retry tries now.
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_check(conn: *const Conn) {
    with(conn, |c| c.check())
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_give_up(conn: *const Conn) {
    with(conn, |c| c.give_up())
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_probe(conn: *const Conn) {
    with(conn, |c| c.probe())
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_set_probing(conn: *const Conn, on: bool) {
    with(conn, |c| c.set_probing(on))
}

/// One of the app's messages (a `ClientMsg`, JSON); false when not
/// connected or not one the app may send.
///
/// # Safety
/// `json` must be a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_conn_send(conn: *const Conn, json: *const c_char) -> bool {
    let Some(json) = text(json) else {
        return false;
    };
    with(conn, |c| c.send(json))
}

/// Follows `pane`'s byte stream (a negative pane stops).
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_follow(conn: *const Conn, pane: i64) {
    with(conn, |c| c.follow(u64::try_from(pane).ok()))
}

/// The pane whose full-screen program may be held tall (a coding agent's,
/// a pager's); a negative pane: none.
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_tall_ok(conn: *const Conn, pane: i64) {
    with(conn, |c| c.tall_ok(u64::try_from(pane).ok()))
}

/// `pane`'s bytes go into the terminal `view` draws. Call on the view's
/// thread; again whenever the view was rebuilt.
///
/// # Safety
/// `view` must be a live view from `rift_view_new_metal`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_conn_attach(conn: *const Conn, pane: u64, view: *const View) {
    // SAFETY: the caller passes a live view on its own thread
    let Some(v) = (unsafe { view.as_ref() }) else {
        return;
    };
    let sink = v.shared_pane();
    with(conn, |c| c.attach(pane, sink))
}

#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_detach(conn: *const Conn, pane: u64) {
    with(conn, |c| c.detach(pane))
}

/// The next event (JSON `{"e":"state"|"hello"|"msg"|"stream_unsupported",…}`),
/// waiting at most `timeout_ms`; null when none came.
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_next_event(conn: *const Conn, timeout_ms: u32) -> *mut c_char {
    owned(with(conn, |c| {
        c.next_event(Duration::from_millis(timeout_ms.into()))
    }))
}

/// The attached terminal's `term_digest` (as the desktop's `dump` prints
/// it); null when `pane` has none.
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_digest(conn: *const Conn, pane: u64) -> *mut c_char {
    owned(with(conn, |c| c.digest(pane)))
}

/// A fresh device key pair, `{"private":…,"public":…}` (base64url).
#[unsafe(no_mangle)]
pub extern "C" fn rift_conn_new_identity() -> *mut c_char {
    owned(api::identity_json())
}

/// A pairing link's parts (JSON), or null.
///
/// # Safety
/// `link` must be a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_conn_parse_link(link: *const c_char) -> *mut c_char {
    owned(text(link).and_then(api::link_json))
}

/// # Safety
/// `s` must come from this library and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rift_conn_string_free(s: *mut c_char) {
    // SAFETY: the caller's contract is rift_string_free's
    unsafe { crate::ffi::rift_string_free(s) }
}
