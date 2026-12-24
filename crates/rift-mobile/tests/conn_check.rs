//! The check of an open connection when the app comes back
//! ([`Client::check`]): its socket can be dead without saying so.

mod common;

use common::*;
use rift_mobile::conn::client::*;
use serde_json::json;

/// Open, its first ping answered.
fn connected() -> T {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome());
    t.recv(0, json!({"t":"pong","n":1}));
    t
}

/// How long until socket 0 is closed.
fn closed_after(t: &mut T) -> u64 {
    let at = t.now;
    while !t.gw(0).closed {
        assert!(t.now - at < 200_000, "never closed");
        t.advance(1);
    }
    t.now - at
}

#[test]
fn without_a_check_a_dead_socket_is_found_only_at_the_idle_timeout() {
    let mut t = connected();
    t.call(|c, now, net| c.reconnect_now(now, net));
    assert_eq!(closed_after(&mut t), IDLE_TIMEOUT_MS);
}

#[test]
fn a_dead_socket_is_replaced_2_s_after_the_check_with_no_backoff() {
    let mut t = connected();
    t.advance(1_000);
    let pings = t.gw(0).sent_t("ping").len();
    t.call(|c, now, net| c.check(now, net));
    assert_eq!(t.gw(0).sent_t("ping").len(), pings + 1, "asked at once");
    assert_eq!(closed_after(&mut t), CHECK_TIMEOUT_MS);
    assert_eq!(t.gws.len(), 2, "dialed in the same moment");
    assert_eq!(t.status(), "connecting");
    assert_eq!(t.client.conn_state().attempt, 0);
    t.connect(1);
    t.recv(1, welcome());
    assert_eq!(t.status(), "open");
    // the new connection is not being checked
    t.recv(1, json!({"t":"pong","n":3}));
    t.advance(CHECK_TIMEOUT_MS * 2);
    assert!(!t.gw(1).closed);
}

#[test]
fn a_socket_that_breaks_during_the_check_is_replaced_at_once_too() {
    let mut t = connected();
    t.call(|c, now, net| c.check(now, net));
    t.error(0, Some("connection reset by peer"));
    t.drop_sock(0);
    assert_eq!(t.gws.len(), 2);
}

#[test]
fn an_answer_in_time_keeps_the_connection_and_its_normal_idle_timeout() {
    // any message counts, not only the pong
    for answer in [
        json!({"t":"pong","n":2}),
        json!({"t":"topology","windows":[]}),
    ] {
        let mut t = connected();
        t.call(|c, now, net| c.check(now, net));
        t.advance(CHECK_TIMEOUT_MS - 1);
        t.recv(0, answer);
        assert_eq!(closed_after(&mut t), IDLE_TIMEOUT_MS);
        assert_eq!(t.gws.len(), 1, "and then the usual backoff");
        t.advance(backoff_delay(0, 0.5));
        assert_eq!(t.gws.len(), 2);
    }
}

#[test]
fn a_check_never_gives_a_silent_connection_more_time() {
    let mut t = connected();
    t.advance(IDLE_TIMEOUT_MS - 500);
    t.call(|c, now, net| c.check(now, net));
    assert_eq!(closed_after(&mut t), 500);
    // nor does a second one
    let mut t = connected();
    t.call(|c, now, net| c.check(now, net));
    t.advance(1_500);
    t.call(|c, now, net| c.check(now, net));
    assert_eq!(closed_after(&mut t), 500);
}

#[test]
fn a_check_does_not_cut_an_image_going_out() {
    let mut t = connected();
    let chunk =
        json!({"t":"upload","id":"u1","pane":12,"size":3,"offset":0,"data":"AAAA"}).to_string();
    assert!(t.send(&chunk));
    t.call(|c, now, net| c.check(now, net));
    t.advance(UPLOAD_LIVE_MS - 1);
    assert!(!t.gw(0).closed, "the pong waits behind the chunks");
    t.recv(0, json!({"t":"ack","id":"u1","ok":true}));
    assert_eq!(closed_after(&mut t), IDLE_TIMEOUT_MS);

    // a dead one ends with the upload's own time, as without a check
    let mut t = connected();
    assert!(t.send(&chunk));
    t.call(|c, now, net| c.check(now, net));
    assert_eq!(closed_after(&mut t), UPLOAD_LIVE_MS);
}

#[test]
fn a_check_while_waiting_to_retry_tries_now_and_leaves_other_states_alone() {
    let mut t = connected();
    t.drop_sock(0);
    assert_eq!(t.status(), "closed");
    t.call(|c, now, net| c.check(now, net));
    assert_eq!((t.status(), t.gws.len()), ("connecting", 2));
    // connecting: that try goes on with its own deadline
    t.call(|c, now, net| c.check(now, net));
    t.advance(CHECK_TIMEOUT_MS + 1);
    assert_eq!((t.status(), t.gws.len()), ("connecting", 2));
    t.call(|c, now, net| c.stop(now, net));
    t.call(|c, now, net| c.check(now, net));
    t.advance(60_000);
    assert_eq!((t.status(), t.gws.len()), ("closed", 2));
}
