//! The connection's JNI entry points: `dev.botjaeger.rift.term.RiftConn`'s
//! native methods (mobile-next/modules/rift-term/android). The handle is the
//! `Box<Conn>` pointer as a `long`; 0 does nothing. Same calls as
//! `ffi_conn.rs`.

use std::time::Duration;

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jlong, jstring};

use crate::android::AndroidView;
use crate::conn::{Conn, api};

fn with<T: Default>(handle: jlong, f: impl FnOnce(&Conn) -> T) -> T {
    // SAFETY: the handle came from nativeNew and is not freed yet
    unsafe { (handle as *const Conn).as_ref() }
        .map(f)
        .unwrap_or_default()
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    env.get_string(s).ok().map(String::from)
}

fn jstr(env: &mut JNIEnv, s: Option<String>) -> jstring {
    s.and_then(|s| env.new_string(s).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeNew(
    mut env: JNIEnv,
    _class: JClass,
    config: JString,
) -> jlong {
    let Some(json) = string(&mut env, &config) else {
        return 0;
    };
    match api::create(&json) {
        Ok(c) => Box::into_raw(Box::new(c)) as jlong,
        Err(e) => {
            log::error!("RiftConn.nativeNew: {e}");
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeFree(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if handle != 0 {
        // SAFETY: from Box::into_raw, freed once
        drop(unsafe { Box::from_raw(handle as *mut Conn) });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeStart(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |c| c.start())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeStop(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |c| c.stop())
}

/// Every connection in the process (`rift_conn_stop_all`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeStopAll(
    _env: JNIEnv,
    _class: JClass,
) {
    crate::conn::runtime::stop_all()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeSuspend(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    offline: jboolean,
) {
    with(handle, |c| c.suspend(offline != 0))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeRestart(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    lan_first: jboolean,
) {
    with(handle, |c| c.restart(lan_first != 0))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeReconnectNow(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |c| c.reconnect_now())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeCheck(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |c| c.check())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeGiveUp(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |c| c.give_up())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeProbe(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with(handle, |c| c.probe())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeSetProbing(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    on: jboolean,
) {
    with(handle, |c| c.set_probing(on != 0))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeSend(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    json: JString,
) -> jboolean {
    let Some(json) = string(&mut env, &json) else {
        return 0;
    };
    with(handle, |c| c.send(&json)) as jboolean
}

/// A negative pane stops following.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeFollow(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    pane: jlong,
) {
    with(handle, |c| c.follow(u64::try_from(pane).ok()))
}

/// The pane whose full-screen program may be held tall; a negative pane:
/// none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeTallOk(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    pane: jlong,
) {
    with(handle, |c| c.tall_ok(u64::try_from(pane).ok()))
}

/// `pane`'s bytes go into the terminal `view` (a `RiftCore.nativeNew`
/// handle) draws. Call on the UI thread; again
/// whenever the view was rebuilt. False when the view was not found.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeAttach(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    pane: jlong,
    view: jlong,
) -> jboolean {
    // SAFETY: the caller passes a live RiftCore.nativeNew handle, on the UI thread
    let Some(v) = (unsafe { (view as *const AndroidView).as_ref() }) else {
        log::error!("RiftConn.nativeAttach: no view for the handle");
        return 0;
    };
    let sink = v.view().shared_pane();
    with(handle, |c| c.attach(pane as u64, sink));
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeDetach(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    pane: jlong,
) {
    with(handle, |c| c.detach(pane as u64))
}

/// The next event (JSON), waiting at most `timeout_ms`; null when none came.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeNextEvent(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    timeout_ms: jlong,
) -> jstring {
    let e = with(handle, |c| {
        c.next_event(Duration::from_millis(timeout_ms.max(0) as u64))
    });
    jstr(&mut env, e)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeDigest(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    pane: jlong,
) -> jstring {
    let d = with(handle, |c| c.digest(pane as u64));
    jstr(&mut env, d)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeNewIdentity(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    jstr(&mut env, api::identity_json())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_botjaeger_rift_term_RiftConn_nativeParseLink(
    mut env: JNIEnv,
    _class: JClass,
    link: JString,
) -> jstring {
    let l = string(&mut env, &link).and_then(|l| api::link_json(&l));
    jstr(&mut env, l)
}
